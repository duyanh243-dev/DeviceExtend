using Windows.ApplicationModel.Resources;

namespace DeviceExtend
{
    internal static class Res
    {
        private static ResourceLoader _loader;

        public static string Get(string key)
        {
            if (_loader == null) _loader = ResourceLoader.GetForViewIndependentUse();
            string s = _loader.GetString(key);
            return string.IsNullOrEmpty(s) ? key : s;
        }
    }
}
