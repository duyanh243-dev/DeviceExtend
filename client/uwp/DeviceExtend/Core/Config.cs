namespace DeviceExtend
{
    internal static class Config
    {
        public const int MonitorPort = 1212;
        public const int MousePort = 1213;
        public const int H264Port = 1215;
        public const int TouchPort = 1216;
        public const int AudioPort = 1217;
        public const int ControlPort = 1218;
        public const int DiscoveryPort = 1219;

        public const int RemoteW = 1920;
        public const int RemoteH = 1080;

        public const string DiscoveryProbe = "DEVICEEXTEND?";
        public const string DiscoveryReplyPrefix = "DEVICEEXTEND,";

        public const string GitHubUrl = "https://github.com/duyanh243-dev";
        public const string Version = "1.0_beta";
        public const int Build = 2;

        public const string Changelog =
            "Build 2 - MJPEG, touchscreen and native resolution are now the defaults; H.264 uses MediaPlayer (real-time) with lag overlay, " +
            "auto-resync and playout delay (still has latency on Lumia)\n" +
            "Build 1 - Windows 10 Mobile port of DeviceExtend (iOS Build 16): H.264 / MJPEG, touch and touchpad input, " +
            "audio, auto-resolution, auto-rotate sync, auto-discovery, PIN and approval, battery report";
    }
}
