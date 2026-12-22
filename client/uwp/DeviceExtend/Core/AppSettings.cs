using System;
using Windows.Storage;

namespace DeviceExtend
{
    internal static class AppSettings
    {
        private static ApplicationDataContainer Store { get { return ApplicationData.Current.LocalSettings; } }

        private static T Get<T>(string key, T def)
        {
            try
            {
                object o = Store.Values[key];
                if (o is T) return (T)o;
            }
            catch (Exception) { }
            return def;
        }

        private static void Set(string key, object value)
        {
            try
            {
                if (value == null) Store.Values.Remove(key);
                else Store.Values[key] = value;
            }
            catch (Exception) { }
        }

        public static bool UseH264 { get { return Get("use_h264_b2", false); } set { Set("use_h264_b2", value); } }
        public static bool TouchMode { get { return Get("use_touch_b2", true); } set { Set("use_touch_b2", value); } }
        public static bool Audio { get { return Get("audio_on", true); } set { Set("audio_on", value); } }
        public static bool AutoRes { get { return Get("auto_res", true); } set { Set("auto_res", value); } }
        public static bool AutoRotate { get { return Get("auto_rotate", false); } set { Set("auto_rotate", value); } }
        public static bool DevMode { get { return Get("dev_mode", false); } set { Set("dev_mode", value); } }
        public static bool KeepVideoScreenOff { get { return Get("keep_video_screen_off", false); } set { Set("keep_video_screen_off", value); } }
        public static int MaxLongEdge { get { return Get("max_long_edge", 0); } set { Set("max_long_edge", value); } }
        public static string LastIp { get { return Get("last_ip", ""); } set { Set("last_ip", value); } }

        public static string DeviceId
        {
            get
            {
                string id = Get("device_id", "");
                if (id.Length < 16)
                {
                    id = Guid.NewGuid().ToString("N");
                    Set("device_id", id);
                }
                return id;
            }
        }

        public static string GetPin(string host) { return Get("pin_" + host, ""); }
        public static void SetPin(string host, string pin) { Set("pin_" + host, string.IsNullOrEmpty(pin) ? null : pin); }
    }
}
