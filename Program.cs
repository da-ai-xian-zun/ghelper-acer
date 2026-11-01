using GHelper.Display;
using GHelper.Helpers;
using GHelper.Fan;
using GHelper.Input;
using GHelper.Mode;
using GHelperAcer;
using Microsoft.Win32;
using System.Globalization;
using static NativeMethods;

namespace GHelper
{

    static class Program
    {
        public static NotifyIcon trayIcon = null!;

        public static SettingsForm settingsForm = null!;

        public static ModeControl modeControl = null!;
        public static FanCurveController fanCurveController = new FanCurveController();

        public static ToastForm toast = null!;

        public static IntPtr unRegPowerNotify;
        public static int WM_TASKBARCREATED = 0;

        private static long lastAuto;
        private static long lastTheme;

        public static InputDispatcher inputDispatcher = null!;

        private static int cleanedUp;

        // The main entry point for the application
        [STAThread]
        public static void Main(string[] args)
        {
            AppDomain.CurrentDomain.UnhandledException += (sender, e) => CrashLog.Write("CRASH: " + e.ExceptionObject);
            Application.ThreadException += (sender, e) => CrashLog.Write("UI THREAD EXCEPTION: " + e.Exception);
            Application.SetUnhandledExceptionMode(UnhandledExceptionMode.CatchException);

            // Visual styles and the DPI mode from ApplicationHighDpiMode in GHelper.csproj; must run before any window exists
            ApplicationConfiguration.Initialize();

            // Boot task registered by earlier builds; it only applied a charge limit that this model ignores.
            // Startup.StartupCheck() deletes the task, so the next boot no longer starts a second instance.
            if (args.Length > 0 && args[0] == "charge") return;

            string? language = AppConfig.GetString("language");
            try
            {
                if (!string.IsNullOrEmpty(language))
                    Thread.CurrentThread.CurrentUICulture = CultureInfo.GetCultureInfo(language);
            } catch { }

            // Close any previous instance before this one starts writing fan and profile settings
            if (!ProcessHelper.CheckAlreadyRunning()) return;

            settingsForm = new SettingsForm();
            modeControl = new ModeControl();
            toast = new ToastForm();

            // Sets AcerWmi.Instance, which every hardware call goes through
            new AcerWmi();

            ProcessHelper.SetPriority();

            Task.Run(CleanupOldBuilds);

            trayIcon = new NotifyIcon
            {
                Text = "G-Helper Acer",
                // The frame drawn at tray size; the exe's associated icon is the larger one, scaled down by the shell
                Icon = Icon.ExtractIcon(Application.ExecutablePath, 0, SystemInformation.SmallIconSize.Width)
                    ?? Icon.ExtractAssociatedIcon(Application.ExecutablePath)
            };
            trayIcon.Visible = true;

            var trayRetry = new System.Windows.Forms.Timer { Interval = 5000 };
            trayRetry.Tick += (_, _) => { trayRetry.Dispose(); trayIcon.Visible = false; trayIcon.Visible = true; };
            trayRetry.Start();

            WM_TASKBARCREATED = RegisterWindowMessage("TaskbarCreated");

            trayIcon.MouseClick += TrayIcon_MouseClick;


            inputDispatcher = new InputDispatcher();

            settingsForm.InitAura();

            SetAutoModes();

            powerSettleTimer.Elapsed += OnPowerSettled;

            // Subscribing for system power change events
            SystemEvents.PowerModeChanged += SystemEvents_PowerModeChanged;
            SystemEvents.UserPreferenceChanged += SystemEvents_UserPreferenceChanged;

            SystemEvents.SessionSwitch += SystemEvents_SessionSwitch;
            SystemEvents.SessionEnded += (_, _) => Cleanup();
            Application.ApplicationExit += (_, _) => Cleanup();

            SystemEvents.DisplaySettingsChanged += SystemEvents_DisplaySettingsChanged;

            // Subscribing for monitor power on events
            unRegPowerNotify = NativeMethods.RegisterPowerSettingNotification(settingsForm.Handle, PowerSettingGuid.ConsoleDisplayState, NativeMethods.DEVICE_NOTIFY_WINDOW_HANDLE);

            // Launched by hand rather than by the startup task
            if (Environment.CurrentDirectory.Trim('\\') == Application.StartupPath.Trim('\\'))
            {
                SettingsToggle(false);
            }

            Task.Run(Startup.StartupCheck);

            ProcessHelper.EnableExitHandling();
            Application.Run();
        }


        private static void SystemEvents_SessionSwitch(object sender, SessionSwitchEventArgs e)
        {
            if (e.Reason == SessionSwitchReason.SessionLogon || e.Reason == SessionSwitchReason.SessionUnlock)
            {
                ScreenControl.AutoScreen();
            }
        }

        static void SystemEvents_DisplaySettingsChanged(object? sender, EventArgs e)
        {
            if (AppConfig.Is("screen_force"))
                ScreenControl.AutoScreen();
            else if (settingsForm.Visible)
                ScreenControl.InitScreen();
        }

        static void SystemEvents_UserPreferenceChanged(object sender, UserPreferenceChangedEventArgs e)
        {

            if (Math.Abs(DateTimeOffset.Now.ToUnixTimeMilliseconds() - lastTheme) < 2000) return;

            switch (e.Category)
            {
                case UserPreferenceCategory.General:
                    bool changed = settingsForm.InitTheme();

                    if (changed)
                    {
                        lastTheme = DateTimeOffset.Now.ToUnixTimeMilliseconds();
                    }

                    if (settingsForm.fansForm is not null && settingsForm.fansForm.Text != "")
                        settingsForm.fansForm.InitTheme();

                    break;
            }
        }

        public static bool SetAutoModes(bool powerChanged = false, bool wakeup = false)
        {
            int skipDelay = wakeup ? 10000 : 3000;

            // Plug and unplug are already debounced by powerSettleTimer, so they are never skipped
            if (!powerChanged && Math.Abs(DateTimeOffset.Now.ToUnixTimeMilliseconds() - lastAuto) < skipDelay) return false;
            lastAuto = DateTimeOffset.Now.ToUnixTimeMilliseconds();

            bool evaluate;
            lock (powerLock)
            {
                PowerLineStatus status = SystemInformation.PowerStatus.PowerLineStatus;
                evaluate = powerChanged || sourcePending || status != lastLineStatus;
                lastLineStatus = status;
                sourcePending = false;
                if (evaluate) currentSource = ReadPowerSource();
            }


            inputDispatcher.Init();

            // The mode follows the power source only at startup and on plug or unplug;
            // otherwise the current mode, which may be a manual choice, is applied again
            if (evaluate)
                modeControl.AutoPerformance(powerChanged);
            else
                modeControl.SetPerformanceMode();

            InputDispatcher.AutoKeyboard();

            ScreenControl.AutoScreen();

            return true;
        }

        /// <summary>
        /// Adequate is a full-power charger (the DC barrel); Slow is a charger Windows reports as
        /// inadequate, such as a 100 W USB-C PD adapter.
        /// </summary>
        public enum PowerSource { Battery, Slow, Adequate }

        // Source the performance mode was last chosen for
        public static PowerSource currentSource = PowerSource.Battery;

        private static readonly object powerLock = new();
        private static PowerLineStatus lastLineStatus = SystemInformation.PowerStatus.PowerLineStatus;
        // Set by plug and unplug events (and initially, for startup) until the source is evaluated
        private static bool sourcePending = true;
        private static bool resumed;
        private static readonly System.Timers.Timer powerSettleTimer = new() { AutoReset = false };

        public static PowerSource ReadPowerSource()
        {
            PowerLineStatus line = SystemInformation.PowerStatus.PowerLineStatus;
            int status = PowerSupply.GetStatus();

            PowerSource source = status switch
            {
                PowerSupply.Adequate => PowerSource.Adequate,
                PowerSupply.Inadequate => PowerSource.Slow,
                PowerSupply.NotPresent => PowerSource.Battery,
                // Status unavailable: any charger counts as adequate
                _ => line == PowerLineStatus.Online ? PowerSource.Adequate : PowerSource.Battery
            };

            return source;
        }

        public static void SchedulePowerCheck()
        {
            if (AppConfig.Is("disable_power_event")) return;
            powerSettleTimer.Interval = Math.Max(AppConfig.Get("charger_delay"), 2000);
            powerSettleTimer.Stop();
            powerSettleTimer.Start();
        }

        private static void OnPowerSettled(object? sender, System.Timers.ElapsedEventArgs e)
        {
            lock (powerLock)
            {
                bool plugged = sourcePending || SystemInformation.PowerStatus.PowerLineStatus != lastLineStatus;
                bool wokeUp = resumed;
                resumed = false;

                // Swapping chargers during sleep leaves the line status unchanged, so compare the source after a resume
                if (!plugged && !(wokeUp && ReadPowerSource() != currentSource)) return;
            }

            SetAutoModes(powerChanged: true);
        }

        private static void SystemEvents_PowerModeChanged(object sender, PowerModeChangedEventArgs e)
        {
            if (e.Mode == PowerModes.Suspend)
            {
                return;
            }

            lock (powerLock)
            {
                if (e.Mode == PowerModes.Resume) resumed = true;

                PowerLineStatus status = SystemInformation.PowerStatus.PowerLineStatus;
                if (status != lastLineStatus)
                {
                    lastLineStatus = status;
                    sourcePending = true;
                }
            }

            SchedulePowerCheck();
        }

        public static void SettingsToggle(bool checkForFocus = true, bool trayClick = false)
        {
            if (settingsForm.Visible)
            {
                // If helper window is not on top, this just focuses on the app again
                // Pressing the ghelper button again will hide the app
                if (checkForFocus && !settingsForm.HasAnyFocus(trayClick) && !AppConfig.Is("topmost"))
                {
                    settingsForm.ShowAll();
                }
                else
                {
                    settingsForm.HideAll();
                }
            }
            else
            {
                var screen = Screen.PrimaryScreen;
                if (screen is null) screen = Screen.FromControl(settingsForm);

                settingsForm.Location = screen.WorkingArea.Location;
                settingsForm.Left = screen.WorkingArea.Width - 10 - settingsForm.Width;
                settingsForm.Top = screen.WorkingArea.Height - 10 - settingsForm.Height;

                settingsForm.Show();
                settingsForm.ShowAll();

                settingsForm.Left = screen.WorkingArea.Width - 10 - settingsForm.Width;

                settingsForm.Top = screen.WorkingArea.Height - 10 - settingsForm.Height;

                settingsForm.FitToScreen();
            }
        }

        // There is no context menu; both buttons show or hide the window, which has the Quit button
        static void TrayIcon_MouseClick(object? sender, MouseEventArgs e)
        {
            if (e.Button == MouseButtons.Left || e.Button == MouseButtons.Right)
                SettingsToggle(trayClick: true);
        }

        /// <summary>
        /// Runs once on any orderly exit (Quit, Application.Exit, session end) so custom
        /// fan speeds are not left applied after the controller that manages them is gone.
        /// </summary>
        static void Cleanup()
        {
            if (Interlocked.Exchange(ref cleanedUp, 1) == 1) return;

            try
            {
                fanCurveController?.Stop();
            }
            catch { }

            try
            {
                AppConfig.Flush();
            }
            catch { }

            try
            {
                if (trayIcon is not null)
                {
                    trayIcon.Visible = false;
                    trayIcon.Dispose();
                }

                NativeMethods.UnregisterPowerSettingNotification(unRegPowerNotify);
            }
            catch { }
        }

        /// <summary>
        /// Each single-file build unpacks itself to %TEMP%\.net\GHelperAcer\&lt;build id&gt;\ on its first launch
        /// and never removes it. Deletes the folders left by other builds; runs after any previous instance has exited.
        /// </summary>
        static void CleanupOldBuilds()
        {
            try
            {
                var current = new DirectoryInfo(AppContext.BaseDirectory.TrimEnd(Path.DirectorySeparatorChar));
                var appFolder = current.Parent;

                // Only when running unpacked from the default location, not from a build or publish folder
                if (Path.GetDirectoryName(Environment.ProcessPath) is not string exeDir ||
                    exeDir.TrimEnd(Path.DirectorySeparatorChar).Equals(current.FullName, StringComparison.OrdinalIgnoreCase) ||
                    appFolder is null || appFolder.Name != "GHelperAcer" || appFolder.Parent?.Name != ".net")
                    return;

                foreach (var folder in appFolder.EnumerateDirectories())
                {
                    if (folder.FullName.Equals(current.FullName, StringComparison.OrdinalIgnoreCase)) continue;
                    try { folder.Delete(true); } catch { }
                }
            }
            catch { }
        }

    }
}
