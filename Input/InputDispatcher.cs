using GHelper.Display;
using GHelper.Helpers;
using GHelper.Mode;
using GHelper.USB;

namespace GHelper.Input
{

    public class InputDispatcher
    {
        System.Timers.Timer timer = new System.Timers.Timer(AppConfig.Get("keyboard_timeout_refresh", 1000));
        public static bool backlightActivity = true;

        public static Keys keyProfile = (Keys)AppConfig.Get("keybind_profile", (int)Keys.F5);
        public static Keys keyApp = (Keys)AppConfig.Get("keybind_app", (int)Keys.F12);

        public static Keys keyProfile0 = (Keys)AppConfig.Get("keybind_profile_0", (int)Keys.F17);
        public static Keys keyProfile1 = (Keys)AppConfig.Get("keybind_profile_1", (int)Keys.F18);
        public static Keys keyProfile2 = (Keys)AppConfig.Get("keybind_profile_2", (int)Keys.F16);
        public static Keys keyProfile3 = (Keys)AppConfig.Get("keybind_profile_3", (int)Keys.F19);
        public static Keys keyProfile4 = (Keys)AppConfig.Get("keybind_profile_4", (int)Keys.F20);

        public static ModifierKeys keyModifier = GetModifierKeys("modifier_keybind", ModifierKeys.Shift | ModifierKeys.Control);
        public static ModifierKeys keyModifierAlt = GetModifierKeys("modifier_keybind_alt", ModifierKeys.Shift | ModifierKeys.Control | ModifierKeys.Alt);

        static ModeControl modeControl = Program.modeControl;

        KeyboardHook hook = new KeyboardHook();

        public InputDispatcher()
        {
            hook.KeyPressed += KeyPressed;
            RegisterKeys();
            timer.Elapsed += Timer_Elapsed;
        }

        private void Timer_Elapsed(object? sender, System.Timers.ElapsedEventArgs e)
        {
            if (GetBacklight() == 0) return;

            TimeSpan iddle = NativeMethods.GetIdleTime();
            int kb_timeout;

            if (SystemInformation.PowerStatus.PowerLineStatus == PowerLineStatus.Online)
                kb_timeout = AppConfig.Get("keyboard_ac_timeout", 0);
            else
                kb_timeout = AppConfig.Get("keyboard_timeout", 60);

            if (kb_timeout == 0) return;

            if (backlightActivity && iddle.TotalSeconds > kb_timeout)
            {
                backlightActivity = false;
                Aura.ApplyBrightness(0);
            }

            if (!backlightActivity && iddle.TotalSeconds < kb_timeout)
            {
                backlightActivity = true;
                SetBacklightAuto();
            }
        }

        public void Init()
        {
            InitBacklightTimer();
        }

        public void InitBacklightTimer()
        {
            timer.Enabled = AppConfig.Get("keyboard_timeout") > 0 && SystemInformation.PowerStatus.PowerLineStatus != PowerLineStatus.Online ||
                            AppConfig.Get("keyboard_ac_timeout") > 0 && SystemInformation.PowerStatus.PowerLineStatus == PowerLineStatus.Online;
        }

        private static ModifierKeys GetModifierKeys(string configKey, ModifierKeys defaultModifiers)
        {
            string? configValue = AppConfig.GetString(configKey);

            if (string.IsNullOrWhiteSpace(configValue))
                return defaultModifiers;

            ModifierKeys modifiers = ModifierKeys.None;
            HashSet<string> keys = new HashSet<string>(configValue.Split('-'), StringComparer.OrdinalIgnoreCase);

            if (keys.Contains("win")) modifiers |= ModifierKeys.Win;
            if (keys.Contains("shift")) modifiers |= ModifierKeys.Shift;
            if (keys.Contains("control")) modifiers |= ModifierKeys.Control;
            if (keys.Contains("alt")) modifiers |= ModifierKeys.Alt;

            return modifiers;
        }

        public void RegisterKeys()
        {
            hook.UnregisterAll();

            if (keyProfile != Keys.None)
            {
                hook.RegisterHotKey(keyModifier, keyProfile);
                hook.RegisterHotKey(keyModifierAlt, keyProfile);
            }

            if (keyApp != Keys.None) hook.RegisterHotKey(keyModifier, keyApp);

            if (!AppConfig.Is("skip_hotkeys"))
            {
                hook.RegisterHotKey(keyModifierAlt, Keys.F13);

                hook.RegisterHotKey(keyModifierAlt, keyProfile0);
                hook.RegisterHotKey(keyModifierAlt, keyProfile1);
                hook.RegisterHotKey(keyModifierAlt, keyProfile2);
                hook.RegisterHotKey(keyModifierAlt, keyProfile3);
                hook.RegisterHotKey(keyModifierAlt, keyProfile4);

                hook.RegisterHotKey(ModifierKeys.Control, Keys.VolumeDown);
                hook.RegisterHotKey(ModifierKeys.Control, Keys.VolumeUp);
                hook.RegisterHotKey(ModifierKeys.Shift, Keys.VolumeDown);
                hook.RegisterHotKey(ModifierKeys.Shift, Keys.VolumeUp);
            }
        }

        static void SetBrightness(bool up)
        {
            int step = AppConfig.Get("brightness_step", 10);
            string toastText = ScreenBrightness.Adjust(up ? step : -step) + "%";
            Program.toast.RunToast(toastText, up ? ToastIcon.BrightnessUp : ToastIcon.BrightnessDown);
        }

        public void KeyPressed(object? sender, KeyPressedEventArgs e)
        {
            if (e.Modifier == keyModifier)
            {
                if (e.Key == keyProfile) modeControl.CyclePerformanceMode();
                if (e.Key == keyApp) Program.SettingsToggle();
            }

            if (e.Modifier == keyModifierAlt)
            {
                if (e.Key == keyProfile) modeControl.CyclePerformanceMode(true);

                if (e.Key == keyProfile0) modeControl.SetPerformanceMode(0, true);
                if (e.Key == keyProfile1) modeControl.SetPerformanceMode(1, true);
                if (e.Key == keyProfile2) modeControl.SetPerformanceMode(2, true);
                if (e.Key == keyProfile3) modeControl.SetPerformanceMode(3, true);
                if (e.Key == keyProfile4) modeControl.SetPerformanceMode(4, true);

                if (e.Key == Keys.F13) ToggleScreenRate();
            }

            if (e.Modifier == (ModifierKeys.Control))
            {
                switch (e.Key)
                {
                    case Keys.VolumeDown:
                        // Screen brightness down on CTRL+VolDown
                        SetBrightness(false);
                        break;
                    case Keys.VolumeUp:
                        // Screen brightness up on CTRL+VolUp
                        SetBrightness(true);
                        break;
                }
            }

            if (e.Modifier == (ModifierKeys.Shift))
            {
                switch (e.Key)
                {
                    case Keys.VolumeDown:
                        // Keyboard backlight down on SHIFT+VolDown
                        SetBacklight(-1);
                        break;
                    case Keys.VolumeUp:
                        // Keyboard backlight up on SHIFT+VolUp
                        SetBacklight(1);
                        break;
                }
            }
        }

        public static int GetBacklight()
        {
            int backlight_power = AppConfig.Get("keyboard_brightness", 1);
            int backlight_battery = AppConfig.Get("keyboard_brightness_ac", 1);
            bool onBattery = SystemInformation.PowerStatus.PowerLineStatus != PowerLineStatus.Online;

            int backlight = onBattery ? backlight_battery : backlight_power;

            return Math.Max(Math.Min(3, backlight), 0);
        }

        public static void AutoKeyboard()
        {
            if (!AppConfig.Is("skip_aura"))
            {
                Aura.Init();
                // Writes the saved color and brightness to the four zones once
                Aura.ApplyAura();
                backlightActivity = true;
            }
        }


        public static void SetBacklightAuto()
        {
            Aura.ApplyBrightness(GetBacklight());
            backlightActivity = true;
        }

        public static void SetBacklight(int delta)
        {
            int backlight = Math.Clamp(GetBacklight() + delta, 0, Aura.KB_BRIGHTNESS_MAX);

            StoreBacklightLevel(backlight);
            Aura.ApplyBrightnessAsync(backlight);

            Program.settingsForm?.VisualiseAura();

            Program.toast.RunToast(GetBacklightName(backlight), delta > 0 ? ToastIcon.BacklightUp : ToastIcon.BacklightDown);
        }

        /// <summary>
        /// Stores the backlight level (0-3) for the current power source and applies it; 0 turns the backlight off.
        /// </summary>
        public static void SetBacklightLevel(int level)
        {
            level = Math.Clamp(level, 0, Aura.KB_BRIGHTNESS_MAX);
            StoreBacklightLevel(level);
            Aura.ApplyBrightnessAsync(level);
        }

        /// <summary>
        /// Saves the level for the current power source; level 0 is off.
        /// </summary>
        public static void StoreBacklightLevel(int level)
        {
            bool onBattery = SystemInformation.PowerStatus.PowerLineStatus != PowerLineStatus.Online;

            if (onBattery)
                AppConfig.Set("keyboard_brightness_ac", level);
            else
                AppConfig.Set("keyboard_brightness", level);
        }

        public static string GetBacklightName(int level)
        {
            string[] backlightNames = new string[] { Properties.Strings.BacklightOff, Properties.Strings.BacklightLow, Properties.Strings.BacklightMid, Properties.Strings.BacklightMax };
            return backlightNames[Math.Clamp(level, 0, backlightNames.Length - 1)];
        }

        public static void ToggleScreenRate()
        {
            AppConfig.Set("screen_auto", 0);
            ScreenControl.ToggleScreenRate();
        }
    }
}
