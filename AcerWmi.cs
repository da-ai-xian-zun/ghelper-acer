using System.Management;

namespace GHelperAcer
{
    /// <summary>
    /// Core WMI communication layer for Acer gaming laptops:
    /// calls AcerGamingFunction WMI methods in root\wmi.
    /// </summary>
    public class AcerWmi
    {
        // Singleton
        public static AcerWmi? Instance;

        // WMI scope
        private ManagementScope? _scope;
        private bool _connected;

        // Keeps multi-call sequences (profile fallback, fan mode + speed, LED zone init)
        // from interleaving when the fan timer, mode switches and UI run concurrently
        private readonly object _sequenceLock = new();

        public AcerWmi()
        {
            try
            {
                _scope = new ManagementScope(@"\\.\root\wmi");
                _scope.Connect();
                _connected = _scope.IsConnected;
                Instance = this;
            }
            catch
            {
                _connected = false;
            }
        }

        public bool IsConnected() => _connected;

        // ============================================================
        // Core WMI Method Invocation
        // ============================================================

        // The AcerGamingFunction instance is looked up once and reused: enumerating it for every call
        // cost an extra WMI query per sensor read or write. It is looked up again after a failed call,
        // for example when the WMI provider restarts after resume.
        private const string GamingFunctionClass = "AcerGamingFunction";

        private ManagementObject? _gamingInstance;
        private readonly object _invokeLock = new();

        private ManagementObject? FindGamingInstance()
        {
            using var gamingClass = new ManagementClass(_scope, new ManagementPath(GamingFunctionClass), null);
            using var instances = gamingClass.GetInstances();
            foreach (ManagementObject instance in instances)
                return instance;
            return null;
        }

        /// <summary>
        /// Invokes an AcerGamingFunction method and returns its gmOutput value, or null on failure.
        /// A failed call is retried once with a fresh instance; all methods used here are idempotent.
        /// </summary>
        private object? InvokeGamingMethod(string methodName, object input)
        {
            if (!_connected || _scope is null) return null;

            lock (_invokeLock)
            {
                for (int attempt = 1; attempt <= 2; attempt++)
                {
                    try
                    {
                        _gamingInstance ??= FindGamingInstance();
                        if (_gamingInstance is null) return null;

                        using var inParams = _gamingInstance.GetMethodParameters(methodName);
                        inParams["gmInput"] = input;
                        using var outParams = _gamingInstance.InvokeMethod(methodName, inParams, null);
                        return outParams?["gmOutput"];
                    }
                    catch
                    {
                        _gamingInstance?.Dispose();
                        _gamingInstance = null;
                    }
                }
            }
            return null;
        }

        /// <summary>
        /// Call a method with UInt64 input, returning UInt32 output (0xFF on failure).
        /// Used for Set methods (e.g., SetGamingProfile, SetGamingMiscSetting).
        /// </summary>
        public uint CallGamingMethodU64(string methodName, ulong input)
        {
            object? output = InvokeGamingMethod(methodName, input);
            return output is null ? 0xFF : Convert.ToUInt32(output);
        }

        /// <summary>
        /// Call a method with UInt32 input, returning UInt64 output (0 on failure).
        /// Used for Get methods (e.g., GetGamingSysInfo).
        /// </summary>
        public ulong CallGamingMethodGetU64(string methodName, uint input)
        {
            object? output = InvokeGamingMethod(methodName, input);
            return output is null ? 0 : Convert.ToUInt64(output);
        }

        /// <summary>
        /// Call a method with UInt8Array input, returning UInt32 output (0xFF on failure).
        /// Used for Set methods that take byte arrays (LED zones).
        /// </summary>
        public uint CallGamingMethodU8Array(string methodName, byte[] input)
        {
            object? output = InvokeGamingMethod(methodName, input);
            return output is null ? 0xFF : Convert.ToUInt32(output);
        }

        // ============================================================
        // High-Level Convenience Methods
        // ============================================================

        // --- Gaming Profile ---

        public uint SetGamingProfile(uint profile)
        {
            lock (_sequenceLock)
            {
                // Primary method: SetGamingMiscSetting with direct WMI value
                // profile is now the full WMI input value (e.g. 0x010B for Balanced),
                // as defined in AcerThermalProfiles constants.
                // Pass directly to SetGamingMiscSetting without packing.
                if (CallGamingMethodU64("SetGamingMiscSetting", profile) == 0) return 0;

                // Fallback: SetGamingProfile (method ID 1) expects EC register values (0-4)
                // Map the WMI value back to EC value for the fallback
                uint ecValue = profile switch
                {
                    AcerThermalProfiles.Quiet => AcerThermalProfilesEc.Quiet,           // 0x000B → 1
                    AcerThermalProfiles.Balanced => AcerThermalProfilesEc.Balanced,     // 0x010B → 0
                    AcerThermalProfiles.Performance => AcerThermalProfilesEc.Performance, // 0x040B → 2
                    AcerThermalProfiles.Turbo => AcerThermalProfilesEc.Turbo,           // 0x050B → 3
                    AcerThermalProfiles.Eco => AcerThermalProfilesEc.Eco,               // 0x060B → 4
                    _ => 0
                };

                return CallGamingMethodU64("SetGamingProfile", ecValue);
            }
        }

        // --- System Info ---

        public ulong GetGamingSysInfo(uint command)
        {
            return CallGamingMethodGetU64("GetGamingSysInfo", command);
        }

        // --- Fan Control ---

        public void SetGamingFanSpeed(ulong value)
        {
            CallGamingMethodU64("SetGamingFanSpeed", value);
        }

        public void SetGamingFanBehavior(ulong value)
        {
            CallGamingMethodU64("SetGamingFanBehavior", value);
        }

        /// <summary>
        /// Set both fans to custom speeds using the full Linux driver sequence.
        /// A value of 0 hands that fan back to EC automatic control; it does not stop the fan.
        /// - If both 100%: uses MAX fan mode (SetFanBehavior 0x820009)
        /// - If both 0%: uses AUTO fan mode (SetFanBehavior 0x410009)
        /// - If both 1-99%: uses CUSTOM MIXED mode (0xC30009) then set CPU+GPU speeds
        /// - If only CPU (gpu=0): uses CUSTOM CPU mode (0x400008, 0x30001) then set CPU speed
        /// - If only GPU (cpu=0): uses CUSTOM GPU mode (0x10001, 0xC00008) then set GPU speed
        /// </summary>
        public void SetCustomFanSpeed(int cpuPercent, int gpuPercent)
        {
            cpuPercent = Math.Clamp(cpuPercent, 0, 100);
            gpuPercent = Math.Clamp(gpuPercent, 0, 100);

            lock (_sequenceLock)
            {
                if (cpuPercent == 100 && gpuPercent == 100)
                {
                    // MAX fan mode - both at 100%
                    SetGamingFanBehavior(AcerFanValues.MaxFanMode);
                }
                else if (cpuPercent == 0 && gpuPercent == 0)
                {
                    // AUTO fan mode
                    SetGamingFanBehavior(AcerFanValues.AutoFanMode);
                }
                else if (cpuPercent > 0 && gpuPercent > 0)
                {
                    // CUSTOM MIXED mode
                    SetGamingFanBehavior(AcerFanValues.CustomMixedFanMode);
                    Thread.Sleep(50);
                    SetGamingFanSpeed(AcerFanValues.CalcFanSpeed(cpuPercent, AcerFanValues.CpuFanIndex));
                    Thread.Sleep(50);
                    SetGamingFanSpeed(AcerFanValues.CalcFanSpeed(gpuPercent, AcerFanValues.GpuFanIndex));
                }
                else if (gpuPercent == 0)
                {
                    // CPU-only custom mode
                    SetGamingFanBehavior(AcerFanValues.CustomCpuFanMode);
                    Thread.Sleep(50);
                    SetGamingFanBehavior(AcerFanValues.CustomCpuFanStep2);
                    Thread.Sleep(50);
                    SetGamingFanSpeed(AcerFanValues.CalcFanSpeed(cpuPercent, AcerFanValues.CpuFanIndex));
                }
                else if (cpuPercent == 0)
                {
                    // GPU-only custom mode
                    SetGamingFanBehavior(AcerFanValues.CustomGpuFanMode);
                    Thread.Sleep(50);
                    SetGamingFanBehavior(AcerFanValues.CustomGpuFanStep2);
                    Thread.Sleep(50);
                    SetGamingFanSpeed(AcerFanValues.CalcFanSpeed(gpuPercent, AcerFanValues.GpuFanIndex));
                }
            }
        }

        /// <summary>
        /// Revert fan control to automatic mode (letting EC/BIOS manage fans).
        /// </summary>
        public void SetAutoFanMode()
        {
            lock (_sequenceLock)
            {
                SetGamingFanBehavior(AcerFanValues.AutoFanMode);
            }
        }

        // --- LED / RGB ---

        public uint SetGamingLED(byte[] data)
        {
            return CallGamingMethodU8Array("SetGamingLED", data);
        }

        /// <summary>
        /// Enable all 4 keyboard LED zones. Calls GetGamingSysInfo(0) first (required by firmware),
        /// then passes 8|(15<<40) to SetGamingLED as its WMI UInt8Array input.
        /// Reference: Linux kernel facer.c gaming_kbbl_poll_and_enable_zones()
        /// </summary>
        public void EnableKeyboardZones()
        {
            lock (_sequenceLock)
            {
                // Step 1: Query GetGamingSysInfo(0) - required to initialize LED subsystem
                GetGamingSysInfo(0);

                ulong zoneMask = 8UL | (15UL << 40);
                byte[] zoneData = new byte[12];
                BitConverter.GetBytes(zoneMask).CopyTo(zoneData, 0);
                SetGamingLED(zoneData);
            }
        }

        public uint SetGamingRgbKb(ulong value)
        {
            return CallGamingMethodU64("SetGamingRgbKb", value);
        }
    }
}
