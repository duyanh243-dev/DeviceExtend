using System;
using System.Runtime.InteropServices;
using System.Threading;
using System.Threading.Tasks;
using Windows.Foundation;
using Windows.Media;
using Windows.Media.Audio;
using Windows.Media.Render;

namespace DeviceExtend
{
    [ComImport]
    [Guid("5B0D3235-4DBA-4D44-865E-8F1D0E4FD04D")]
    [InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    internal unsafe interface IMemoryBufferByteAccess
    {
        void GetBuffer(out byte* buffer, out uint capacity);
    }

    // PCM 16-bit stream from the PC (8-byte header: rate u32, channels u16, bits u16) played through an AudioGraph.
    // Keeps playing continuously in the background when the screen is turned off (requires backgroundMediaPlayback).
    // Automatically rebuilds AudioGraph and reconnects TCP if Windows Mobile resets the audio endpoint or socket.
    internal sealed class AudioPlayer
    {
        private const int PrebufferMs = 40;
        private const int MaxFillMs = 160;
        private const int TrimToMs = 60;

        private readonly object _stateLock = new object();
        private readonly object _ringLock = new object();

        private volatile bool _running;
        private volatile bool _userPaused;
        private int _sessionGen;

        private string _host;
        private int _port;
        private Action _failBlock;

        private TcpConn _conn;
        private bool _connAlive;
        private bool _reconnecting;
        private bool _graphBuilding;

        private AudioGraph _graph;
        private AudioFrameInputNode _node;

        private int _inRate, _inCh, _frameBytes, _outRate, _outCh;
        private int _prebufferFrames, _maxFillFrames, _trimFrames;

        private byte[] _ring;
        private int _head, _count;
        private bool _playing;
        private double _pos = 1.0;
        private float _prevL, _prevR, _nextL, _nextR;

        private int _underruns, _trims;

        public bool IsUserPaused { get { return _userPaused; } }

        public void Start(string host, int port, Action failBlock)
        {
            int gen;
            lock (_stateLock)
            {
                if (_running) return;
                _running = true;
                _userPaused = false;
                _host = host;
                _port = port;
                _failBlock = failBlock;
                _reconnecting = true;
                gen = ++_sessionGen;
            }
            Task.Run(() => ConnectAndLoopAsync(gen, true));
        }

        public void SetUserPaused(bool paused)
        {
            lock (_stateLock)
            {
                if (!_running) return;
                _userPaused = paused;
            }
            if (paused)
            {
                ResetRingBuffer();
            }
            else
            {
                EnsureAlive();
            }
        }

        // Called on screen-on / app resume to recover seamlessly if the OS invalidated AudioGraph or TCP while locked.
        public void EnsureAlive()
        {
            int gen;
            bool needReconnect = false;
            bool needGraph = false;
            AudioGraph existingGraph = null;
            AudioFrameInputNode existingNode = null;

            lock (_stateLock)
            {
                if (!_running || _userPaused) return;
                gen = _sessionGen;

                bool socketDead = !_connAlive || _conn == null || _conn.IsClosed;
                if (socketDead)
                {
                    if (!_reconnecting)
                    {
                        _reconnecting = true;
                        needReconnect = true;
                    }
                }
                else if (_graph == null && !_graphBuilding && _inRate > 0 && _frameBytes > 0)
                {
                    _graphBuilding = true;
                    needGraph = true;
                }
                else
                {
                    existingGraph = _graph;
                    existingNode = _node;
                }
            }

            if (needReconnect)
            {
                ResetRingBuffer();
                Task.Run(() => ConnectAndLoopAsync(gen, false));
            }
            else if (needGraph)
            {
                ResetRingBuffer();
                Task.Run(() => CreateAndStartGraphAsync(gen));
            }
            else if (existingGraph != null)
            {
                try
                {
                    if (existingNode != null) existingNode.Start();
                    existingGraph.Start();
                }
                catch (Exception)
                {
                    OnGraphError(existingGraph, null);
                }
            }
        }

        public void Stop()
        {
            TcpConn oldConn;
            AudioGraph oldGraph;
            AudioFrameInputNode oldNode;
            lock (_stateLock)
            {
                _running = false;
                _userPaused = false;
                _connAlive = false;
                _reconnecting = false;
                _graphBuilding = false;
                _sessionGen++;

                oldConn = _conn;
                _conn = null;
                oldGraph = _graph;
                oldNode = _node;
                _graph = null;
                _node = null;
            }
            ResetRingBuffer();
            if (oldConn != null) oldConn.Dispose();
            DisposeGraph(oldGraph, oldNode);
        }

        public string TakeStatsString()
        {
            int und = Interlocked.Exchange(ref _underruns, 0);
            int trim = Interlocked.Exchange(ref _trims, 0);
            int bufMs = 0;
            lock (_ringLock)
            {
                if (_frameBytes > 0 && _inRate > 0) bufMs = _count / _frameBytes * 1000 / _inRate;
            }
            return "aud und " + und + " trim " + trim + " buf " + bufMs + "ms" + (_userPaused ? " (paused)" : "");
        }

        private void ResetRingBuffer()
        {
            lock (_ringLock)
            {
                _head = 0;
                _count = 0;
                _playing = false;
                _pos = 1.0;
                _prevL = 0f;
                _prevR = 0f;
                _nextL = 0f;
                _nextR = 0f;
            }
        }

        private void DisposeGraph(AudioGraph graph, AudioFrameInputNode node)
        {
            try
            {
                if (node != null)
                {
                    node.QuantumStarted -= OnQuantum;
                    node.Stop();
                }
            }
            catch (Exception) { }
            try
            {
                if (graph != null)
                {
                    graph.UnrecoverableErrorOccurred -= OnGraphError;
                    graph.Stop();
                    graph.Dispose();
                }
            }
            catch (Exception) { }
        }

        #region Setup and network

        private async Task ConnectAndLoopAsync(int gen, bool isInitial)
        {
            TcpConn c = null;
            try
            {
                int[] delays = isInitial ? new[] { 0 } : new[] { 0, 300, 700, 1300 };
                byte[] header = null;

                for (int attempt = 0; attempt < delays.Length; attempt++)
                {
                    if (delays[attempt] > 0)
                    {
                        await Task.Delay(delays[attempt]).ConfigureAwait(false);
                    }
                    if (!IsGenActive(gen))
                    {
                        lock (_stateLock)
                        {
                            if (_sessionGen == gen) _reconnecting = false;
                        }
                        return;
                    }

                    TcpConn candidate = await TcpConn.ConnectAsync(_host, _port, 5000).ConfigureAwait(false);
                    if (candidate == null) continue;
                    if (!IsGenActive(gen))
                    {
                        candidate.Dispose();
                        lock (_stateLock)
                        {
                            if (_sessionGen == gen) _reconnecting = false;
                        }
                        return;
                    }

                    header = await candidate.ReadExactAsync(8).ConfigureAwait(false);
                    if (header == null)
                    {
                        candidate.Dispose();
                        continue;
                    }
                    c = candidate;
                    break;
                }

                if (c == null || header == null)
                {
                    lock (_stateLock)
                    {
                        if (_sessionGen == gen) _reconnecting = false;
                    }
                    if (isInitial && IsGenActive(gen) && _failBlock != null) _failBlock();
                    return;
                }

                int inRate = (int)BitConverter.ToUInt32(header, 0);
                int inCh = BitConverter.ToUInt16(header, 4);
                int bits = BitConverter.ToUInt16(header, 6);
                if (bits != 16 || inCh < 1 || inRate < 8000 || inRate > 192000)
                {
                    c.Dispose();
                    lock (_stateLock)
                    {
                        if (_sessionGen == gen) _reconnecting = false;
                    }
                    if (isInitial && IsGenActive(gen) && _failBlock != null) _failBlock();
                    return;
                }

                TcpConn prevConn;
                bool startGraph = false;
                lock (_stateLock)
                {
                    if (!_running || _sessionGen != gen)
                    {
                        c.Dispose();
                        return;
                    }
                    prevConn = _conn;
                    _conn = c;
                    _connAlive = true;
                    _reconnecting = false;

                    _inRate = inRate;
                    _inCh = inCh;
                    _frameBytes = inCh * 2;
                    _prebufferFrames = inRate * PrebufferMs / 1000;
                    _maxFillFrames = inRate * MaxFillMs / 1000;
                    _trimFrames = inRate * TrimToMs / 1000;

                    if (_graph == null && !_graphBuilding)
                    {
                        _graphBuilding = true;
                        startGraph = true;
                    }
                }
                if (prevConn != null && prevConn != c) prevConn.Dispose();

                lock (_ringLock)
                {
                    if (_ring == null || _ring.Length != inRate * inCh * 2)
                    {
                        _ring = new byte[inRate * inCh * 2];
                    }
                    _head = 0;
                    _count = 0;
                    _playing = false;
                    _pos = 1.0;
                }

                if (startGraph)
                {
                    await CreateAndStartGraphAsync(gen).ConfigureAwait(false);
                }

                while (IsGenActive(gen))
                {
                    byte[] data = await c.ReadSomeAsync(16384).ConfigureAwait(false);
                    if (data == null) break;
                    if (_userPaused) continue;
                    Push(data);
                }
            }
            catch (Exception)
            {
                if (isInitial && IsGenActive(gen) && _failBlock != null)
                {
                    bool hasGraph;
                    lock (_stateLock) { hasGraph = _graph != null; }
                    if (!hasGraph) _failBlock();
                }
            }
            finally
            {
                if (c != null) c.Dispose();
                bool scheduleRetry = false;
                lock (_stateLock)
                {
                    if (_sessionGen == gen)
                    {
                        _reconnecting = false;
                        if (_conn == c)
                        {
                            _conn = null;
                            _connAlive = false;
                        }
                        if (_running && !_userPaused && _inRate > 0)
                        {
                            _reconnecting = true;
                            scheduleRetry = true;
                        }
                    }
                }
                if (scheduleRetry)
                {
                    // Transparently recover if Windows Mobile reset the audio TCP socket while locked/sleeping.
                    var ignore = Task.Run(async () =>
                    {
                        await Task.Delay(500).ConfigureAwait(false);
                        if (IsGenActive(gen))
                        {
                            await ConnectAndLoopAsync(gen, false).ConfigureAwait(false);
                        }
                    });
                }
            }
        }

        private async Task CreateAndStartGraphAsync(int gen)
        {
            AudioGraph graph = null;
            AudioFrameInputNode node = null;
            try
            {
                if (!IsGenActive(gen)) return;

                var settings = new AudioGraphSettings(AudioRenderCategory.Media);
                settings.QuantumSizeSelectionMode = QuantumSizeSelectionMode.LowestLatency;
                CreateAudioGraphResult gr = await AudioGraph.CreateAsync(settings).AsTask().ConfigureAwait(false);
                if (gr.Status != AudioGraphCreationStatus.Success) return;
                graph = gr.Graph;

                if (!IsGenActive(gen))
                {
                    graph.Dispose();
                    graph = null;
                    return;
                }

                CreateAudioDeviceOutputNodeResult outRes = await graph.CreateDeviceOutputNodeAsync().AsTask().ConfigureAwait(false);
                if (outRes.Status != AudioDeviceNodeCreationStatus.Success)
                {
                    graph.Dispose();
                    graph = null;
                    return;
                }

                if (!IsGenActive(gen))
                {
                    graph.Dispose();
                    graph = null;
                    return;
                }

                _outRate = (int)graph.EncodingProperties.SampleRate;
                _outCh = (int)graph.EncodingProperties.ChannelCount;

                node = graph.CreateFrameInputNode(graph.EncodingProperties);
                node.AddOutgoingConnection(outRes.DeviceOutputNode);
                node.QuantumStarted += OnQuantum;
                graph.UnrecoverableErrorOccurred += OnGraphError;

                AudioGraph oldGraph = null;
                AudioFrameInputNode oldNode = null;
                bool abort = false;
                lock (_stateLock)
                {
                    if (!_running || _sessionGen != gen)
                    {
                        abort = true;
                    }
                    else
                    {
                        oldGraph = _graph;
                        oldNode = _node;
                        _graph = graph;
                        _node = node;
                    }
                }
                if (abort)
                {
                    DisposeGraph(graph, node);
                    graph = null;
                    node = null;
                    return;
                }
                DisposeGraph(oldGraph, oldNode);

                ResetRingBuffer();
                node.Start();
                graph.Start();
                graph = null;
                node = null;
            }
            catch (Exception)
            {
                DisposeGraph(graph, node);
            }
            finally
            {
                lock (_stateLock)
                {
                    if (_sessionGen == gen) _graphBuilding = false;
                }
            }
        }

        private void OnGraphError(AudioGraph sender, AudioGraphUnrecoverableErrorOccurredEventArgs args)
        {
            AudioGraph oldGraph = null;
            AudioFrameInputNode oldNode = null;
            int gen;
            bool shouldRebuild;
            lock (_stateLock)
            {
                if (_graph == sender)
                {
                    oldGraph = _graph;
                    oldNode = _node;
                    _graph = null;
                    _node = null;
                }
                gen = _sessionGen;
                shouldRebuild = _running && !_userPaused && _connAlive && !_graphBuilding;
                if (shouldRebuild) _graphBuilding = true;
            }
            DisposeGraph(oldGraph ?? sender, oldNode);
            if (shouldRebuild)
            {
                Task.Run(() => CreateAndStartGraphAsync(gen));
            }
        }

        private bool IsGenActive(int gen)
        {
            lock (_stateLock)
            {
                return _running && _sessionGen == gen;
            }
        }

        private void Push(byte[] d)
        {
            if (_userPaused) return;
            lock (_ringLock)
            {
                if (_ring == null || _frameBytes <= 0) return;
                int cap = _ring.Length;
                int offset = 0, len = d.Length;
                if (len > cap)
                {
                    offset = len - cap;
                    len = cap;
                }
                int over = _count + len - cap;
                if (over > 0)
                {
                    over = (over + _frameBytes - 1) / _frameBytes * _frameBytes;
                    _head = (_head + over) % cap;
                    _count -= over;
                }
                int tail = (_head + _count) % cap;
                int first = Math.Min(len, cap - tail);
                Buffer.BlockCopy(d, offset, _ring, tail, first);
                if (len > first) Buffer.BlockCopy(d, offset + first, _ring, 0, len - first);
                _count += len;
            }
        }

        #endregion

        #region Rendering

        private void OnQuantum(AudioFrameInputNode sender, FrameInputNodeQuantumStartedEventArgs args)
        {
            if (!_running) return;
            int need = args.RequiredSamples;
            if (need <= 0 || _outCh <= 0) return;
            try
            {
                sender.AddFrame(Render((uint)need));
            }
            catch (Exception) { }
        }

        private unsafe AudioFrame Render(uint samples)
        {
            uint bufferSize = samples * sizeof(float) * (uint)_outCh;
            var frame = new AudioFrame(bufferSize);
            using (AudioBuffer buffer = frame.LockBuffer(AudioBufferAccessMode.Write))
            using (IMemoryBufferReference reference = buffer.CreateReference())
            {
                byte* bytes;
                uint capacity;
                ((IMemoryBufferByteAccess)reference).GetBuffer(out bytes, out capacity);
                Fill((float*)bytes, (int)samples);
            }
            return frame;
        }

        private bool NextFrame(out float l, out float r)
        {
            l = 0;
            r = 0;
            if (_count < _frameBytes) return false;
            int cap = _ring.Length;
            short a = (short)(_ring[_head] | (_ring[(_head + 1) % cap] << 8));
            l = a / 32768f;
            if (_inCh >= 2)
            {
                short b = (short)(_ring[(_head + 2) % cap] | (_ring[(_head + 3) % cap] << 8));
                r = b / 32768f;
            }
            else
            {
                r = l;
            }
            _head = (_head + _frameBytes) % cap;
            _count -= _frameBytes;
            return true;
        }

        private unsafe void Fill(float* dst, int n)
        {
            int outCh = _outCh;
            lock (_ringLock)
            {
                int produced = 0;
                if (!_userPaused && _ring != null && _frameBytes > 0 && _outRate > 0)
                {
                    int avail = _count / _frameBytes;
                    if (avail > _maxFillFrames)
                    {
                        int drop = avail - _trimFrames;
                        _head = (_head + drop * _frameBytes) % _ring.Length;
                        _count -= drop * _frameBytes;
                        avail = _trimFrames;
                        Interlocked.Increment(ref _trims);
                    }
                    if (!_playing && avail >= _prebufferFrames) _playing = true;

                    if (_playing)
                    {
                        double step = (double)_inRate / _outRate;
                        while (produced < n)
                        {
                            bool starved = false;
                            while (_pos >= 1.0)
                            {
                                float l, r;
                                if (!NextFrame(out l, out r)) { starved = true; break; }
                                _prevL = _nextL;
                                _prevR = _nextR;
                                _nextL = l;
                                _nextR = r;
                                _pos -= 1.0;
                            }
                            if (starved)
                            {
                                _playing = false;
                                Interlocked.Increment(ref _underruns);
                                break;
                            }
                            float outL = _prevL + (_nextL - _prevL) * (float)_pos;
                            float outR = _prevR + (_nextR - _prevR) * (float)_pos;
                            float* o = dst + produced * outCh;
                            if (outCh == 1)
                            {
                                o[0] = (outL + outR) * 0.5f;
                            }
                            else
                            {
                                o[0] = outL;
                                o[1] = outR;
                                for (int c = 2; c < outCh; c++) o[c] = 0f;
                            }
                            _pos += step;
                            produced++;
                        }
                    }
                }
                for (int i = produced * outCh; i < n * outCh; i++) dst[i] = 0f;
            }
        }

        #endregion
    }
}
