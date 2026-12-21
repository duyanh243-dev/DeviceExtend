using System;
using Windows.Devices.Power;
using Windows.System.Power;

namespace DeviceExtend
{
    internal static class BatteryInfo
    {
        public static string BuildLine()
        {
            int percent = -1;
            string charging = "";
            try
            {
                BatteryReport r = Battery.AggregateBattery.GetReport();
                int? full = r.FullChargeCapacityInMilliwattHours;
                int? now = r.RemainingCapacityInMilliwattHours;
                if (full.HasValue && now.HasValue && full.Value > 0)
                    percent = (int)Math.Round(100.0 * now.Value / full.Value);
                switch (r.Status)
                {
                    case BatteryStatus.Charging:
                    case BatteryStatus.Idle:
                        charging = "1";
                        break;
                    case BatteryStatus.Discharging:
                        charging = "0";
                        break;
                }
            }
            catch (Exception) { }
            return "BATTERY," + percent + "," + charging + "\n";
        }
    }
}
