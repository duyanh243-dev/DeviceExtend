using System;
using System.Collections.Generic;
using System.Threading;
using System.Threading.Tasks;

namespace DeviceExtend
{
    internal class LineClient
    {
        private readonly object _lock = new object();
        private readonly List<string> _events = new List<string>();
        private readonly SemaphoreSlim _signal = new SemaphoreSlim(0);
        private volatile bool _running = true;
        private volatile bool _ready;
        private TcpConn _conn;
        private Action _fail;

        public void Start(string host, int port, Action failBlock)
        {
            _fail = failBlock;
            Task.Run(() => RunAsync(host, port));
        }

        private async Task RunAsync(string host, int port)
        {
            TcpConn c = await TcpConn.ConnectAsync(host, port, 3000).ConfigureAwait(false);
            if (c == null)
            {
                if (_running && _fail != null) _fail();
                return;
            }
            lock (_lock) { _conn = c; }
            if (!_running)
            {
                c.Dispose();
                return;
            }
            _ready = true;
            try
            {
                while (_running)
                {
                    await _signal.WaitAsync().ConfigureAwait(false);
                    if (!_running) break;
                    string batch;
                    lock (_lock)
                    {
                        batch = string.Concat(_events);
                        _events.Clear();
                    }
                    if (batch.Length == 0) continue;
                    if (!await c.WriteAsync(batch).ConfigureAwait(false))
                    {
                        if (_running && _fail != null) _fail();
                        break;
                    }
                }
            }
            finally
            {
                _ready = false;
                c.Dispose();
            }
        }

        protected void PostLine(string line, string coalescePrefix)
        {
            if (!_ready) return;
            bool wake = false;
            lock (_lock)
            {
                int last = _events.Count - 1;
                if (coalescePrefix != null && last >= 0 && _events[last].StartsWith(coalescePrefix, StringComparison.Ordinal))
                {
                    _events[last] = line;
                }
                else
                {
                    wake = _events.Count == 0;
                    _events.Add(line);
                }
            }
            if (wake) _signal.Release();
        }

        public void Close()
        {
            _running = false;
            _signal.Release();
            lock (_lock)
            {
                if (_conn != null) _conn.Dispose();
            }
        }
    }
}
