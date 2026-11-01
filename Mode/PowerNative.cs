using Microsoft.Win32;
using System.Runtime.InteropServices;

namespace GHelper.Mode
{
    internal static class PowerNative
    {
        [DllImport("powrprof.dll")]
        private static extern uint PowerGetEffectiveOverlayScheme(out Guid effectiveOverlayGuid);

        [DllImport("powrprof.dll")]
        private static extern uint PowerSetActiveOverlayScheme(Guid overlaySchemeGuid);

        private const string POWER_SILENT = "961cc777-2547-4f9d-8174-7d86181b8a7a";
        private const string POWER_BALANCED = "00000000-0000-0000-0000-000000000000";
        private const string POWER_TURBO = "ded574b5-45a0-4f42-8737-46345c09c238";

        public static void SetPowerMode(int mode)
        {
            string scheme = mode switch
            {
                1 => POWER_TURBO,
                2 => POWER_SILENT,
                _ => POWER_BALANCED
            };

            if (GetBatterySaverStatus()) return;

            Guid target = new(scheme);
            if (PowerGetEffectiveOverlayScheme(out Guid active) != 0 || active != target)
                PowerSetActiveOverlayScheme(target);
        }

        private static bool GetBatterySaverStatus()
        {
            try
            {
                var status = Registry.GetValue(
                    @"HKEY_LOCAL_MACHINE\System\CurrentControlSet\Control\Power",
                    "EnergySaverState",
                    null);

                if (status is null)
                {
                    var systemStatus = new SystemPowerStatus();
                    GetSystemPowerStatus(systemStatus);
                    return systemStatus.SystemStatusFlag > 0;
                }

                return Convert.ToInt32(status) == 1;
            }
            catch
            {
                return false;
            }
        }

        [DllImport("kernel32.dll")]
        private static extern bool GetSystemPowerStatus(SystemPowerStatus systemPowerStatus);

        [StructLayout(LayoutKind.Sequential)]
        private sealed class SystemPowerStatus
        {
            public byte ACLineStatus;
            public byte BatteryFlag;
            public byte BatteryLifePercent;
            public byte SystemStatusFlag;
            public int BatteryLifeTime;
            public int BatteryFullLifeTime;
        }
    }
}
