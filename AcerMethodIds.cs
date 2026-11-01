namespace GHelperAcer
{
    /// <summary>
    /// Sensor reading through GetGamingSysInfo: gmInput = GetSensorReading | (sensorId << 8).
    /// Based on the acer-wmi Linux driver (facer.c / linuwu_sense.c).
    /// </summary>
    public static class AcerSysInfoCommands
    {
        public const uint GetSensorReading = 0x0001;
    }

    public static class AcerSensorIds
    {
        public const uint CpuTemp = 0x01;
        public const uint GpuTemp = 0x0A;
    }

    public static class AcerSysInfoMasks
    {
        /// <summary>Sensor reading value (bits 8-23)</summary>
        public const ulong SensorReadingMask = 0xFFFF00;
    }

    /// <summary>
    /// Thermal profile values for SetGamingMiscSetting (SetGamingProfile path).
    /// These are the full WMI input values expected by the WMI interface.
    /// Source: Linux facer.c enum acer_predator_v4_thermal_profile_wmi
    /// NOT derived from EC values - these are independent WMI-specific values.
    /// </summary>
    public static class AcerThermalProfiles
    {
        public const uint Quiet = 0x000B;
        public const uint Balanced = 0x010B;
        public const uint Performance = 0x040B;
        public const uint Turbo = 0x050B;
        public const uint Eco = 0x060B;
    }

    /// <summary>
    /// EC values for the SetGamingProfile fallback (Predator V4 EC offset 0x54).
    /// </summary>
    public static class AcerThermalProfilesEc
    {
        public const byte Balanced = 0x00;
        public const byte Quiet = 0x01;
        public const byte Performance = 0x02;
        public const byte Turbo = 0x03;
        public const byte Eco = 0x04;
    }

    /// <summary>
    /// Special values for fan control via AcerGamingFunction methods.
    /// Based on Linux linuwu_sense.c driver analysis and WMI tests.
    /// 
    /// SetGamingFanBehavior encoding:
    ///   - suffix 0x09 = "apply mode" (the behavior value activates mode)
    ///   - suffix 0x08 = "prepare for custom speed" (used before SetGamingFanSpeed)
    ///   - 0xNN0009: ALL 256 values 0x00-0xFF with 0x09 suffix return ret=0
    ///     but only specific values have distinct behavior:
    ///     0x41 = Auto mode, 0x82 = Max mode, 0xC3 = Custom Mixed mode
    ///   
    /// SetGamingFanSpeed encoding (from Linux driver):
    ///   fan_val_calc(pct, idx) = ((pct * 25600) / 100) & 0xFF00 + idx
    ///   CPU fan index = 1, GPU fan index = 4
    ///   All percentage values 0-100 work correctly for both CPU and GPU.
    /// </summary>
    public static class AcerFanValues
    {
        /// <summary>Max fan mode (turbo) - both fans at 100%</summary>
        public const ulong MaxFanMode = 0x820009;

        /// <summary>Auto fan mode - EC manages fans</summary>
        public const ulong AutoFanMode = 0x410009;

        /// <summary>Custom mixed fan mode - set individual CPU+GPU speeds</summary>
        public const ulong CustomMixedFanMode = 0xC30009;

        /// <summary>Custom CPU fan mode step 1</summary>
        public const ulong CustomCpuFanMode = 0x400008;

        /// <summary>Custom CPU fan mode step 2</summary>
        public const ulong CustomCpuFanStep2 = 0x30001;

        /// <summary>Custom GPU fan mode step 1</summary>
        public const ulong CustomGpuFanMode = 0x10001;

        /// <summary>Custom GPU fan mode step 2</summary>
        public const ulong CustomGpuFanStep2 = 0xC00008;

        /// <summary>CPU fan index for fan speed setting</summary>
        public const int CpuFanIndex = 1;

        /// <summary>GPU fan index for fan speed setting</summary>
        public const int GpuFanIndex = 4;

        /// <summary>Calculate fan speed ulong value from percentage (0-100) and fan index</summary>
        public static ulong CalcFanSpeed(int percentage, int fanIndex)
        {
            return ((((ulong)percentage * 25600) / 100) & 0xFF00) + (ulong)fanIndex;
        }
    }

    /// <summary>
    /// App modes: 0=Balanced, 1=Turbo, 2=Quiet, 3=Performance, 4=Eco
    /// </summary>
    public static class AcerProfileMapping
    {

        public static uint AppModeToWmiProfile(int appMode)
        {
            return appMode switch
            {
                0 => AcerThermalProfiles.Balanced,
                1 => AcerThermalProfiles.Turbo,
                2 => AcerThermalProfiles.Quiet,
                3 => AcerThermalProfiles.Performance,
                4 => AcerThermalProfiles.Eco,
                _ => AcerThermalProfiles.Balanced
            };
        }
    }
}
