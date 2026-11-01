using GHelper.Input;
using GHelperAcer;

namespace GHelper.USB
{
    /// <summary>
    /// Keyboard lighting through the Acer WMI protocol: one static color on all four zones,
    /// off, and three brightness levels applied by scaling the color.
    /// </summary>
    public static class Aura
    {
        private static readonly object applyLock = new();

        public static Color Color1 = Color.White;

        public static void SetColor(int colorCode) => Color1 = Color.FromArgb(colorCode);

        /// <summary>
        /// Initialize Acer keyboard backlight.
        /// </summary>
        public static void Init()
        {
            if (AcerWmi.Instance?.IsConnected() == true)
                AcerWmi.Instance.EnableKeyboardZones();
        }

        public static void SleepBrightness()
        {
            ApplyBrightness(0);
        }

        /// <summary>
        /// Set keyboard backlight brightness by scaling the static zone colors.
        /// </summary>
        public static void ApplyBrightness(int brightness)
        {
            brightness = Math.Clamp(brightness, 0, KB_BRIGHTNESS_MAX);
            WriteBrightness(brightness, Interlocked.Increment(ref brightnessRequest));
        }

        /// <summary>
        /// Same as ApplyBrightness, but writes on a worker thread so UI handlers (slider, hotkey)
        /// don't block on the WMI calls. Only the most recent request is written.
        /// </summary>
        public static void ApplyBrightnessAsync(int brightness)
        {
            brightness = Math.Clamp(brightness, 0, KB_BRIGHTNESS_MAX);
            int request = Interlocked.Increment(ref brightnessRequest);
            Task.Run(() => WriteBrightness(brightness, request));
        }

        private static int brightnessRequest;

        private static void WriteBrightness(int brightness, int request)
        {
            lock (applyLock)
            {
                // A newer brightness request was made while this one waited
                if (request != Volatile.Read(ref brightnessRequest)) return;
                if (AcerWmi.Instance?.IsConnected() != true) return;

                ApplyStaticZoneColors(ScaleColor(Color1, brightness));
            }
        }

        private static void ApplyStaticZoneColors(Color color)
        {
            foreach (byte zone in new byte[] { 1, 2, 4, 8 })
            {
                ulong value = zone
                    | ((ulong)color.R << 8)
                    | ((ulong)color.G << 16)
                    | ((ulong)color.B << 24);
                AcerWmi.Instance?.SetGamingRgbKb(value);
            }
        }

        private static Color ScaleColor(Color color, int brightness)
        {
            if (brightness <= 0) return Color.Black;

            double scale = Math.Min(brightness, KB_BRIGHTNESS_MAX) / (double)KB_BRIGHTNESS_MAX;
            return Color.FromArgb(
                (int)Math.Round(color.R * scale),
                (int)Math.Round(color.G * scale),
                (int)Math.Round(color.B * scale));
        }

        public const int KB_BRIGHTNESS_MAX = 3;

        /// <summary>
        /// Apply the saved keyboard color and brightness via AcerWmi.
        /// </summary>
        public static void ApplyAura()
        {
            SetColor(AppConfig.Get("aura_color"));
            ApplyBrightness(InputDispatcher.GetBacklight());
        }
    }
}
