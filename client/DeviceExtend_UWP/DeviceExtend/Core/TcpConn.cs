using System;
using System.Text;
using System.Threading;
using System.Threading.Tasks;
using Windows.Networking;
using Windows.Networking.Sockets;
using Windows.Storage.Streams;

namespace DeviceExtend
{
    internal sealed class TcpConn : IDisposable
    {
        private readonly StreamSocket _socket;
        private readonly DataReader _reader;
        private readonly DataWriter _writer;
        private readonly SemaphoreSlim _writeLock = new SemaphoreSlim(1, 1);
        private int _closed;

        private TcpConn(StreamSocket socket)
        {
            _socket = socket;
            _reader = new DataReader(socket.InputStream);
            _reader.InputStreamOptions = InputStreamOptions.Partial;
            _writer = new DataWriter(socket.OutputStream);
        }

        public bool IsClosed { get { return Volatile.Read(ref _closed) != 0; } }

        public static async Task<TcpConn> ConnectAsync(string host, int port, int timeoutMs)
        {
            var socket = new StreamSocket();
            try
            {
                socket.Control.NoDelay = true;
                HostName name = new HostName(host);
                using (var cts = new CancellationTokenSource(timeoutMs))
                {
                    await socket.ConnectAsync(name, port.ToString()).AsTask(cts.Token).ConfigureAwait(false);
                }
                return new TcpConn(socket);
            }
            catch (Exception)
            {
                socket.Dispose();
                return null;
            }
        }

        public void Dispose()
        {
            if (Interlocked.Exchange(ref _closed, 1) != 0) return;
            try { _socket.Dispose(); } catch (Exception) { }
        }

        #region Reading

        private async Task<bool> FillAsync(uint need)
        {
            while (_reader.UnconsumedBufferLength < need)
            {
                uint got = await _reader.LoadAsync(need - _reader.UnconsumedBufferLength).AsTask().ConfigureAwait(false);
                if (got == 0) return false;
            }
            return true;
        }

        public async Task<byte[]> ReadExactAsync(int count)
        {
            if (!await FillAsync((uint)count).ConfigureAwait(false)) return null;
            byte[] buf = new byte[count];
            _reader.ReadBytes(buf);
            return buf;
        }

        public async Task<byte[]> ReadSomeAsync(int max)
        {
            if (_reader.UnconsumedBufferLength == 0)
            {
                uint got = await _reader.LoadAsync((uint)max).AsTask().ConfigureAwait(false);
                if (got == 0) return null;
            }
            int n = (int)Math.Min(_reader.UnconsumedBufferLength, (uint)max);
            byte[] buf = new byte[n];
            _reader.ReadBytes(buf);
            return buf;
        }

        private async Task<string> ReadLineCoreAsync()
        {
            var sb = new StringBuilder();
            while (true)
            {
                if (!await FillAsync(1).ConfigureAwait(false)) return null;
                char c = (char)_reader.ReadByte();
                if (c == '\n') return sb.ToString();
                if (c != '\r' && sb.Length < 512) sb.Append(c);
            }
        }

        // Returns null when the peer closed the connection; throws TimeoutException (and closes) on timeout.
        public async Task<string> ReadLineAsync(int timeoutMs)
        {
            Task<string> task = ReadLineCoreAsync();
            if (timeoutMs > 0)
            {
                Task done = await Task.WhenAny(task, Task.Delay(timeoutMs)).ConfigureAwait(false);
                if (done != task)
                {
                    Dispose();
                    var observed = task.ContinueWith(t => { var ignore = t.Exception; }, TaskContinuationOptions.OnlyOnFaulted);
                    throw new TimeoutException();
                }
            }
            return await task.ConfigureAwait(false);
        }

        #endregion

        #region Writing

        public async Task<bool> WriteAsync(byte[] data)
        {
            await _writeLock.WaitAsync().ConfigureAwait(false);
            try
            {
                if (IsClosed) return false;
                _writer.WriteBytes(data);
                await _writer.StoreAsync().AsTask().ConfigureAwait(false);
                return true;
            }
            catch (Exception)
            {
                return false;
            }
            finally
            {
                _writeLock.Release();
            }
        }

        public Task<bool> WriteAsync(string text)
        {
            return WriteAsync(Encoding.UTF8.GetBytes(text));
        }

        #endregion
    }
}
