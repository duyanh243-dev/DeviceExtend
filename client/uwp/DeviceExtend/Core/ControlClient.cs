using System;
using System.Security.Cryptography;
using System.Text;
using System.Threading;
using System.Threading.Tasks;

namespace DeviceExtend
{
    internal enum ControlStatus
    {
        OK,
        Unreachable,
        NeedPin,
        WrongPin,
        Locked,
        Denied,
        Timeout,
        NoUI,
        Failed,
        Cancelled,
        Legacy
    }

    internal sealed class ControlResult
    {
        public ControlStatus Status;
        public TcpConn Conn;
    }

    internal static class ControlClient
    {
        private const int ChallengeMs = 5000;
        private const int ReplyMs = 10000;
        private const int ApproveMs = 330000;

        public static async Task<ControlResult> ConnectAsync(string host, int width, int height, string pin,
                                                             CancellationToken ct, Action onWait)
        {
            TcpConn conn = await TcpConn.ConnectAsync(host, Config.ControlPort, 2000).ConfigureAwait(false);
            if (conn == null) return new ControlResult { Status = ControlStatus.Unreachable };

            TcpConn current = conn;
            ControlStatus st;
            using (ct.Register(() => { TcpConn c = current; if (c != null) c.Dispose(); }))
            {
                st = await HandshakeAsync(current, pin, ct, onWait).ConfigureAwait(false);
                if (st == ControlStatus.Legacy)
                {
                    current.Dispose();
                    current = await TcpConn.ConnectAsync(host, Config.ControlPort, 2000).ConfigureAwait(false);
                    if (current == null) return new ControlResult { Status = ControlStatus.Failed };
                    st = ControlStatus.OK;
                }
                if (st == ControlStatus.OK)
                {
                    bool ok = await RequestAsync(current, width, height, 15000).ConfigureAwait(false);
                    if (!ok) st = ct.IsCancellationRequested ? ControlStatus.Cancelled : ControlStatus.Failed;
                }
            }
            if (st != ControlStatus.OK)
            {
                current.Dispose();
                return new ControlResult { Status = st };
            }
            return new ControlResult { Status = ControlStatus.OK, Conn = current };
        }

        public static async Task<bool> RequestAsync(TcpConn conn, int width, int height, int timeoutMs)
        {
            try
            {
                if (!await conn.WriteAsync("RES," + width + "," + height + "\n").ConfigureAwait(false)) return false;
                string line = await conn.ReadLineAsync(timeoutMs).ConfigureAwait(false);
                return line != null && line.StartsWith("OK", StringComparison.Ordinal);
            }
            catch (Exception)
            {
                return false;
            }
        }

        private static ControlStatus DenyStatus(string reason)
        {
            switch (reason)
            {
                case "PIN": return ControlStatus.WrongPin;
                case "LOCKED": return ControlStatus.Locked;
                case "USER": return ControlStatus.Denied;
                case "TIMEOUT": return ControlStatus.Timeout;
                case "NO_UI": return ControlStatus.NoUI;
                default: return ControlStatus.Failed;
            }
        }

        private static string HmacHex(string pin, string message)
        {
            using (var h = new HMACSHA256(Encoding.UTF8.GetBytes(pin)))
            {
                byte[] mac = h.ComputeHash(Encoding.UTF8.GetBytes(message));
                var sb = new StringBuilder(mac.Length * 2);
                foreach (byte b in mac) sb.Append(b.ToString("x2"));
                return sb.ToString();
            }
        }

        private static async Task<ControlStatus> HandshakeAsync(TcpConn c, string pin, CancellationToken ct, Action onWait)
        {
            string deviceId = AppSettings.DeviceId;
            try
            {
                if (!await c.WriteAsync("HELLO," + deviceId + "," + DeviceInfo.DeviceName() + "\n").ConfigureAwait(false))
                    return ControlStatus.Failed;

                string line = await c.ReadLineAsync(ChallengeMs).ConfigureAwait(false);
                if (line == null) return ControlStatus.Legacy;
                if (line.StartsWith("DENY,", StringComparison.Ordinal)) return DenyStatus(line.Substring(5));
                if (!line.StartsWith("CHALLENGE,", StringComparison.Ordinal)) return ControlStatus.Failed;

                string[] parts = line.Substring(10).Split(',');
                if (parts.Length < 2) return ControlStatus.Failed;
                string nonce = parts[0];
                bool pinRequired = parts[1] == "1";

                string reply;
                if (pinRequired)
                {
                    if (string.IsNullOrEmpty(pin)) return ControlStatus.NeedPin;
                    reply = "AUTH," + HmacHex(pin, nonce + ":" + deviceId) + "\n";
                }
                else
                {
                    reply = "AUTH,\n";
                }
                if (!await c.WriteAsync(reply).ConfigureAwait(false)) return ControlStatus.Failed;

                int timeout = ReplyMs;
                bool waiting = false;
                while (true)
                {
                    line = await c.ReadLineAsync(timeout).ConfigureAwait(false);
                    if (line == null) return ControlStatus.Failed;
                    if (line == "ALLOW") return ControlStatus.OK;
                    if (line == "WAIT")
                    {
                        if (!waiting)
                        {
                            waiting = true;
                            timeout = ApproveMs;
                            if (onWait != null) onWait();
                        }
                        continue;
                    }
                    if (line.StartsWith("DENY,", StringComparison.Ordinal)) return DenyStatus(line.Substring(5));
                    return ControlStatus.Failed;
                }
            }
            catch (Exception)
            {
                return ct.IsCancellationRequested ? ControlStatus.Cancelled : ControlStatus.Failed;
            }
        }
    }
}
