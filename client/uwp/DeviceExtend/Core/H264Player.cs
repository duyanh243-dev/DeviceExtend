using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Runtime.InteropServices.WindowsRuntime;
using System.Threading;
using Windows.Foundation;
using Windows.Media.Core;
using Windows.Media.MediaProperties;

namespace DeviceExtend
{
    // Accepts AVCC access units (4-byte NAL lengths) and feeds them to a MediaStreamSource as Annex B samples.
    internal sealed class H264Player : IDisposable
    {
        private const int MaxQueue = 8;
        private const int PlayoutDelayMs = 80;
        private static readonly byte[] StartCode = { 0, 0, 0, 1 };

        #region Session

        private sealed class Session
        {
            private static readonly Guid CleanPoint = new Guid("9cdf01d8-a0f0-43ba-b077-eaa06cbd728a");

            private readonly object _lock = new object();
            private readonly Queue<MediaStreamSample> _queue = new Queue<MediaStreamSample>();
            private readonly Stopwatch _clock = Stopwatch.StartNew();
            private MediaStreamSourceSampleRequest _request;
            private MediaStreamSourceSampleRequestDeferral _deferral;
            private TimeSpan _last = TimeSpan.Zero;
            private TimeSpan _base = TimeSpan.MinValue;
            private bool _closed;
            private double _offsetMs = PlayoutDelayMs;

            public volatile int Mode;
            public int OffsetMs { get { return (int)_offsetMs; } }

            public readonly MediaStreamSource Source;
            public readonly int Width;
            public readonly int Height;

            public Session(int width, int height)
            {
                Width = width;
                Height = height;
                VideoEncodingProperties props = VideoEncodingProperties.CreateH264();
                props.Width = (uint)width;
                props.Height = (uint)height;
                props.FrameRate.Numerator = 60;
                props.FrameRate.Denominator = 1;
                props.PixelAspectRatio.Numerator = 1;
                props.PixelAspectRatio.Denominator = 1;
                Source = new MediaStreamSource(new VideoStreamDescriptor(props));
                Source.BufferTime = TimeSpan.Zero;
                Source.CanSeek = false;
                Source.Starting += OnStarting;
                Source.SampleRequested += OnSampleRequested;
                Source.Closed += OnClosed;
            }

            private void OnStarting(MediaStreamSource sender, MediaStreamSourceStartingEventArgs args)
            {
                args.Request.SetActualStartPosition(TimeSpan.Zero);
            }

            private void OnSampleRequested(MediaStreamSource sender, MediaStreamSourceSampleRequestedEventArgs args)
            {
                lock (_lock)
                {
                    if (_closed) return;
                    if (_queue.Count > 0)
                    {
                        args.Request.Sample = _queue.Dequeue();
                        return;
                    }
                    _request = args.Request;
                    _deferral = args.Request.GetDeferral();
                }
            }

            private void OnClosed(MediaStreamSource sender, MediaStreamSourceClosedEventArgs args)
            {
                Close();
            }

            public void Enqueue(byte[] annexB, bool key)
            {
                MediaStreamSourceSampleRequestDeferral toComplete = null;
                lock (_lock)
                {
                    if (_closed) return;
                    TimeSpan now = _clock.Elapsed;
                    if (_base == TimeSpan.MinValue) _base = now;
                    if (Mode < 0) { if (_offsetMs > 20) _offsetMs -= 0.5; }
                    else if (Mode > 0) { if (_offsetMs < PlayoutDelayMs) _offsetMs += 0.5; }
                    TimeSpan ts = now - _base + TimeSpan.FromMilliseconds(_offsetMs);
                    if (ts <= _last) ts = _last + TimeSpan.FromTicks(1000);
                    _last = ts;
                    MediaStreamSample sample = MediaStreamSample.CreateFromBuffer(annexB.AsBuffer(), ts);
                    sample.Duration = TimeSpan.FromTicks(166667);
                    if (key)
                    {
                        try { sample.ExtendedProperties[CleanPoint] = 1u; }
                        catch (Exception) { }
                    }
                    if (key) _queue.Clear();
                    if (_deferral != null)
                    {
                        _request.Sample = sample;
                        toComplete = _deferral;
                        _deferral = null;
                        _request = null;
                    }
                    else
                    {
                        _queue.Enqueue(sample);
                    }
                }
                if (toComplete != null) toComplete.Complete();
            }

            public TimeSpan Last
            {
                get { lock (_lock) { return _last; } }
            }

            public int Pending
            {
                get { lock (_lock) { return _queue.Count; } }
            }

            public void ClearQueue()
            {
                lock (_lock) { _queue.Clear(); }
            }

            public void Close()
            {
                MediaStreamSourceSampleRequestDeferral d = null;
                lock (_lock)
                {
                    _closed = true;
                    _queue.Clear();
                    d = _deferral;
                    _deferral = null;
                    _request = null;
                }
                if (d != null)
                {
                    try { d.Complete(); } catch (Exception) { }
                }
            }
        }

        #endregion

        private readonly object _lock = new object();
        private Session _session;
        private byte[] _sps;
        private byte[] _pps;
        private bool _needKey = true;
        private int _dropped;
        private int _overflows;
        private int _maxPending;
        private bool _disposed;

        public event Action<MediaStreamSource, int, int> SourceReady;

        public int TakeDroppedCount()
        {
            return Interlocked.Exchange(ref _dropped, 0);
        }

        public void TakeQueueStats(out int maxPending, out int overflows)
        {
            maxPending = Interlocked.Exchange(ref _maxPending, 0);
            overflows = Interlocked.Exchange(ref _overflows, 0);
        }

        public void Submit(byte[] au)
        {
            bool isKey = false;
            bool paramsChanged = false;
            var slices = new List<int>(4);
            int pos = 0;
            while (pos + 4 <= au.Length)
            {
                int n = (au[pos] << 24) | (au[pos + 1] << 16) | (au[pos + 2] << 8) | au[pos + 3];
                pos += 4;
                if (n <= 0 || pos + n > au.Length) break;
                int type = au[pos] & 0x1F;
                if (type == 7)
                {
                    byte[] nal = Slice(au, pos, n);
                    if (!Same(nal, _sps)) { _sps = nal; paramsChanged = true; }
                }
                else if (type == 8)
                {
                    byte[] nal = Slice(au, pos, n);
                    if (!Same(nal, _pps)) { _pps = nal; paramsChanged = true; }
                }
                else if (type == 1 || type == 5)
                {
                    if (type == 5) isKey = true;
                    slices.Add(pos);
                    slices.Add(n);
                }
                pos += n;
            }

            Session session;
            lock (_lock)
            {
                if (_disposed) return;
                if (paramsChanged) RebuildSession(false);
                session = _session;
            }
            if (session == null || slices.Count == 0) return;

            if (_needKey && !isKey)
            {
                Interlocked.Increment(ref _dropped);
                return;
            }
            if (isKey && (_sps == null || _pps == null)) return;
            int pending = session.Pending;
            if (pending > _maxPending) _maxPending = pending;
            if (!isKey && pending >= MaxQueue)
            {
                Interlocked.Increment(ref _overflows);
                session.ClearQueue();
                _needKey = true;
                Interlocked.Increment(ref _dropped);
                return;
            }

            int total = 0;
            for (int i = 0; i < slices.Count; i += 2) total += 4 + slices[i + 1];
            if (isKey) total += 8 + _sps.Length + _pps.Length;
            var ms = new MemoryStream(total);
            if (isKey)
            {
                ms.Write(StartCode, 0, 4);
                ms.Write(_sps, 0, _sps.Length);
                ms.Write(StartCode, 0, 4);
                ms.Write(_pps, 0, _pps.Length);
            }
            for (int i = 0; i < slices.Count; i += 2)
            {
                ms.Write(StartCode, 0, 4);
                ms.Write(au, slices[i], slices[i + 1]);
            }
            if (isKey) _needKey = false;
            session.Enqueue(ms.ToArray(), isKey);
        }

        public TimeSpan NewestTimestamp
        {
            get
            {
                Session s = _session;
                return s == null ? TimeSpan.Zero : s.Last;
            }
        }

        public int OffsetMs
        {
            get
            {
                Session s = _session;
                return s == null ? 0 : s.OffsetMs;
            }
        }

        public void SetLagMode(int mode)
        {
            Session s = _session;
            if (s != null) s.Mode = mode;
        }

        public void Resync()
        {
            lock (_lock)
            {
                if (!_disposed) RebuildSession(true);
            }
        }

        private void RebuildSession(bool force)
        {
            if (_sps == null) return;
            int w, h;
            if (!SpsParser.TryGetSize(_sps, out w, out h)) return;
            _needKey = true;
            if (!force && _session != null && _session.Width == w && _session.Height == h) return;
            Session old = _session;
            _session = new Session(w, h);
            if (old != null) old.Close();
            Action<MediaStreamSource, int, int> handler = SourceReady;
            if (handler != null) handler(_session.Source, w, h);
        }

        private static byte[] Slice(byte[] src, int offset, int count)
        {
            byte[] r = new byte[count];
            Buffer.BlockCopy(src, offset, r, 0, count);
            return r;
        }

        private static bool Same(byte[] a, byte[] b)
        {
            if (a == null || b == null || a.Length != b.Length) return false;
            for (int i = 0; i < a.Length; i++) if (a[i] != b[i]) return false;
            return true;
        }

        public void Dispose()
        {
            lock (_lock)
            {
                _disposed = true;
                if (_session != null) _session.Close();
                _session = null;
            }
        }
    }
}
