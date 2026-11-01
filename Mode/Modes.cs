namespace GHelper.Mode
{
    /// <summary>
    /// The five Acer performance modes: 0 平衡, 1 极速, 2 安静, 3 性能, 4 节能.
    /// Mode-specific settings, such as fan curves, are stored with the mode number as a suffix.
    /// </summary>
    internal static class Modes
    {
        // Order of the mode hotkey cycle, the same as the main window buttons
        static readonly int[] cycle = { 2, 4, 0, 3, 1 };

        public static bool Exists(int mode) => mode >= 0 && mode <= 4;

        public static int GetCurrent()
        {
            int mode = AppConfig.Get("performance_mode");
            return Exists(mode) ? mode : 0;
        }

        public static void SetCurrent(int mode)
        {
            AppConfig.Set("performance_mode", mode);
        }

        public static string GetCurrentName()
        {
            return GetName(GetCurrent());
        }

        public static string GetName(int mode) => mode switch
        {
            1 => "极速",
            2 => "安静",
            3 => "性能",
            4 => "节能",
            _ => "平衡",
        };

        public static int GetNext(bool back = false)
        {
            int index = Array.IndexOf(cycle, GetCurrent()) + (back ? -1 : 1);
            return cycle[(index + cycle.Length) % cycle.Length];
        }
    }
}
