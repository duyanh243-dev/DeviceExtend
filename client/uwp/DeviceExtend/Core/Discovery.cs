using System;
using System.Collections.Generic;
using System.Linq;
using System.Text;
using System.Threading.Tasks;
using Windows.Networking;
using Windows.Networking.Connectivity;
using Windows.Networking.Sockets;
using Windows.Storage.Streams;

namespace DeviceExtend
{
    internal sealed class ServerEntry
    {
        public string Name { get; set; }
        public string Ip { get; set; }
    }

    internal sealed class Discovery
    {
        private const double ProbeIntervalMs = 2000;
        private const double ExpireMs = 6500;

        private sealed class Found
        {
            public string Name;
            public DateTime Seen;
        }

        private readonly object _lock = new object();
        private readonly Dictionary<string, Found> _found = new Dictionary<string, Found>();
        private volatile bool _running;
        private int _gen;

        public event Action<List<ServerEntry>> Changed;

        public void Start()
        {
            if (_running) return;
            _running = true;
            int gen = ++_gen;
            lock (_lock) { _found.Clear(); }
            Task.Run(() => LoopAsync(gen));
        }

        public void Stop()
        {
            _running = false;
        }

        private bool Alive(int gen) { return _running && gen == _gen; }

        private async Task LoopAsync(int gen)
        {
            var socket = new DatagramSocket();
            socket.MessageReceived += OnMessage;
            try
            {
                await socket.BindServiceNameAsync("").AsTask().ConfigureAwait(false);
            }
            catch (Exception)
            {
                socket.Dispose();
                if (gen == _gen) _running = false;
                return;
            }

            DateTime lastProbe = DateTime.MinValue;
            while (Alive(gen))
            {
                if ((DateTime.UtcNow - lastProbe).TotalMilliseconds >= ProbeIntervalMs)
                {
                    await SendProbesAsync(socket).ConfigureAwait(false);
                    lastProbe = DateTime.UtcNow;
                }
                await Task.Delay(300).ConfigureAwait(false);
                if (Alive(gen) && Expire()) RaiseChanged(gen);
            }
            socket.MessageReceived -= OnMessage;
            socket.Dispose();
        }

        private void OnMessage(DatagramSocket sender, DatagramSocketMessageReceivedEventArgs args)
        {
            try
            {
                DataReader reader = args.GetDataReader();
                string s = reader.ReadString(reader.UnconsumedBufferLength);
                if (!s.StartsWith(Config.DiscoveryReplyPrefix, StringComparison.Ordinal)) return;

                string name = "";
                int comma = s.IndexOf(',', Config.DiscoveryReplyPrefix.Length);
                if (comma >= 0) name = s.Substring(comma + 1);

                string ip = args.RemoteAddress.CanonicalName;
                if (ip.StartsWith("::ffff:", StringComparison.OrdinalIgnoreCase)) ip = ip.Substring(7);

                bool changed;
                lock (_lock)
                {
                    Found old;
                    changed = !_found.TryGetValue(ip, out old) || old.Name != name;
                    _found[ip] = new Found { Name = name, Seen = DateTime.UtcNow };
                }
                if (changed) RaiseChanged(_gen);
            }
            catch (Exception) { }
        }

        private bool Expire()
        {
            bool changed = false;
            DateTime now = DateTime.UtcNow;
            lock (_lock)
            {
                foreach (string ip in _found.Keys.ToList())
                {
                    if ((now - _found[ip].Seen).TotalMilliseconds > ExpireMs)
                    {
                        _found.Remove(ip);
                        changed = true;
                    }
                }
            }
            return changed;
        }

        private void RaiseChanged(int gen)
        {
            List<ServerEntry> list;
            lock (_lock)
            {
                list = _found.Select(kv => new ServerEntry { Name = kv.Value.Name, Ip = kv.Key })
                             .OrderBy(e => e.Name, StringComparer.CurrentCultureIgnoreCase)
                             .ThenBy(e => e.Ip, StringComparer.Ordinal)
                             .ToList();
            }
            Action<List<ServerEntry>> handler = Changed;
            if (handler != null && Alive(gen)) handler(list);
        }

        private static async Task SendProbesAsync(DatagramSocket socket)
        {
            byte[] data = Encoding.ASCII.GetBytes(Config.DiscoveryProbe);
            await SendToAsync(socket, "255.255.255.255", data).ConfigureAwait(false);
            try
            {
                foreach (string b in DirectedBroadcasts())
                    await SendToAsync(socket, b, data).ConfigureAwait(false);
            }
            catch (Exception) { }
        }

        private static IEnumerable<string> DirectedBroadcasts()
        {
            var result = new List<string>();
            foreach (HostName h in NetworkInformation.GetHostNames())
            {
                if (h.Type != HostNameType.Ipv4 || h.IPInformation == null || h.IPInformation.PrefixLength == null) continue;
                int prefix = h.IPInformation.PrefixLength.Value;
                string[] p = h.CanonicalName.Split('.');
                if (p.Length != 4 || prefix <= 0 || prefix >= 32) continue;
                uint ip = 0;
                bool ok = true;
                foreach (string part in p)
                {
                    byte octet;
                    if (!byte.TryParse(part, out octet)) { ok = false; break; }
                    ip = (ip << 8) | octet;
                }
                if (!ok || (ip >> 24) == 127) continue;
                uint mask = uint.MaxValue << (32 - prefix);
                uint bc = ip | ~mask;
                result.Add(((bc >> 24) & 255) + "." + ((bc >> 16) & 255) + "." + ((bc >> 8) & 255) + "." + (bc & 255));
            }
            return result.Distinct();
        }

        private static async Task SendToAsync(DatagramSocket socket, string host, byte[] data)
        {
            try
            {
                using (IOutputStream os = await socket.GetOutputStreamAsync(new HostName(host), Config.DiscoveryPort.ToString()).AsTask().ConfigureAwait(false))
                {
                    var writer = new DataWriter(os);
                    writer.WriteBytes(data);
                    await writer.StoreAsync().AsTask().ConfigureAwait(false);
                    writer.DetachStream();
                }
            }
            catch (Exception) { }
        }
    }
}
