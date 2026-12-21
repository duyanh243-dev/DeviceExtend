using System;
using System.Text;
using Windows.Graphics.Display;
using Windows.Security.ExchangeActiveSyncProvisioning;

namespace DeviceExtend
{
    internal static class DeviceInfo
    {
        public static void GetStreamSize(bool portrait, out int width, out int height)
        {
            DisplayInformation di = DisplayInformation.GetForCurrentView();
            int w = (int)di.ScreenWidthInRawPixels;
            int h = (int)di.ScreenHeightInRawPixels;
            int longSide = Math.Max(w, h);
            int shortSide = Math.Min(w, h);
            int limit = AppSettings.MaxLongEdge;
            if (limit > 0 && longSide > limit)
            {
                double s = (double)limit / longSide;
                longSide = limit;
                shortSide = (int)Math.Round(shortSide * s);
            }
            longSide &= ~1;
            shortSide &= ~1;
            width = portrait ? shortSide : longSide;
            height = portrait ? longSide : shortSide;
        }

        public static string DeviceName()
        {
            string raw = "";
            try { raw = new EasClientDeviceInformation().FriendlyName; }
            catch (Exception) { }
            var sb = new StringBuilder();
            foreach (char c in raw)
            {
                if (c >= 0x20 && c < 0x7F && c != ',') sb.Append(c);
            }
            string name = sb.ToString().Trim();
            if (name.Length > 40) name = name.Substring(0, 40);
            return name.Length > 0 ? name : "Windows device";
        }
    }
}
