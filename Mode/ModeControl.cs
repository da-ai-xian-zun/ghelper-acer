using GHelper.Helpers;
using GHelperAcer;

namespace GHelper.Mode
{
    public class ModeControl
    {

        static SettingsForm settings = Program.settingsForm;

        private static bool customFans = false;

        static System.Timers.Timer modeToggleTimer = default!;
        static CancellationTokenSource _modeCts = new();

        /// <summary>
        /// Applies the mode for Program.currentSource: 性能 on an adequate charger, 节能 on a slow charger or battery.
        /// </summary>
        public void AutoPerformance(bool notify = false)
        {
            int mode = Program.currentSource == Program.PowerSource.Adequate ? 3 : 4;
            SetPerformanceMode(mode, notify);
        }


        public void ResetPerformanceMode()
        {
            // Use AcerWmi directly for profile reset
            if (AcerWmi.Instance?.IsConnected() == true)
            {
                uint acerProfile = AcerProfileMapping.AppModeToWmiProfile(Modes.GetCurrent());
                AcerWmi.Instance.SetGamingProfile(acerProfile);
            }

            // Default power mode
            PowerNative.SetPowerMode(Modes.GetCurrent());
        }

        public void Toast()
        {
            Program.toast.RunToast(Modes.GetCurrentName(), SystemInformation.PowerStatus.PowerLineStatus == PowerLineStatus.Online ? ToastIcon.Charger : ToastIcon.Battery);
        }

        public void SetPerformanceMode(int mode = -1, bool notify = false)
        {

            int oldMode = Modes.GetCurrent();
            if (mode < 0) mode = oldMode;

            if (!Modes.Exists(mode)) mode = 0;

            settings.ShowMode(mode);

            Modes.SetCurrent(mode);

            _modeCts.Cancel();
            _modeCts = new CancellationTokenSource();
            var ct = _modeCts.Token;

            Task.Run(async () =>
            {
                try
                {
                    customFans = false;

                    SetModeLabel();

                    ct.ThrowIfCancellationRequested();

                    // Acer: Set gaming profile via direct AcerWmi call
                    if (AcerWmi.Instance?.IsConnected() == true)
                    {
                        uint acerProfile = AcerProfileMapping.AppModeToWmiProfile(mode);
                        uint result = AcerWmi.Instance.SetGamingProfile(acerProfile);

                        // Fallback if profile fails (e.g. Turbo/Eco unsupported on battery)
                        if (result != 0)
                        {
                            uint fallbackProfile = acerProfile switch
                            {
                                AcerThermalProfiles.Turbo => AcerThermalProfiles.Performance,
                                AcerThermalProfiles.Eco => AcerThermalProfiles.Balanced,
                                _ => acerProfile
                            };

                            if (fallbackProfile != acerProfile)
                                AcerWmi.Instance.SetGamingProfile(fallbackProfile);
                        }
                    }

                    await Task.Delay(TimeSpan.FromMilliseconds(100), ct);
                    ct.ThrowIfCancellationRequested();
                    AutoFans();
                }
                catch (OperationCanceledException) { }
            }, ct);

            if (notify) Toast();

            PowerNative.SetPowerMode(mode);

            settings.FansInit();
        }


        private void ModeToggleTimer_Elapsed(object? sender, System.Timers.ElapsedEventArgs e)
        {
            modeToggleTimer.Stop();
            SetPerformanceMode();

        }

        public void CyclePerformanceMode(bool back = false)
        {
            int delay = AppConfig.Get("mode_delay", 1000);

            if (modeToggleTimer is null)
            {
                modeToggleTimer = new System.Timers.Timer(delay);
                modeToggleTimer.Elapsed += ModeToggleTimer_Elapsed;
            }

            modeToggleTimer.Stop();
            modeToggleTimer.Start();
            Modes.SetCurrent(Modes.GetNext(back));
            Toast();
        }

        public void AutoFans()
        {
            customFans = false;

            if (AppConfig.IsApplyFans())
            {
                // Try AcerWmi fan control first (software closed-loop)
                if (AcerWmi.Instance?.IsConnected() == true)
                {
                    // Start/update the fan curve closed-loop controller
                    var cpuCurve = AppConfig.GetFanConfig(FanDevice.CPU);
                    var gpuCurve = AppConfig.GetFanConfig(FanDevice.GPU);

                    if (cpuCurve.Length >= 16 && gpuCurve.Length >= 16)
                    {
                        Program.fanCurveController?.Start(cpuCurve, gpuCurve);
                        settings.LabelFansResult("");
                        customFans = true;
                    }
                    else
                    {
                        settings.LabelFansResult("Custom fan curves not configured");
                    }
                }
                else
                {
                    // Custom curves are driven through Acer WMI only
                    settings.LabelFansResult("Custom fan curves not supported on this model");
                }
            }
            else
            {
                // Applying fans was toggled off - stop the controller
                Program.fanCurveController?.Stop();
            }

            SetModeLabel();
        }

        public void SetModeLabel()
        {
            settings.SetModeLabel(Properties.Strings.PerformanceMode + ": " + Modes.GetCurrentName() + (customFans ? "+" : ""));
        }

    }
}
