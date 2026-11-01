using GHelper.Mode;
using System.Management;
using System.Text.Json;

public enum FanDevice
{
    CPU = 0,
    GPU = 1
}

public static class AppConfig
{

    private static readonly string configFile;

    private static Dictionary<string, object> config = new();
    private static readonly System.Timers.Timer timer = new(2000) { AutoReset = false };
    private static readonly object configLock = new();
    private static readonly object writeLock = new();

    private static readonly JsonSerializerOptions LenientOptions = new()
    {
        AllowTrailingCommas = true,
        ReadCommentHandling = JsonCommentHandling.Skip
    };

    private static readonly JsonSerializerOptions WriteOptions = new() { WriteIndented = true };

    static AppConfig()
    {
        string appPath = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData), "GHelperAcer");
        configFile = Path.Combine(appPath, "config.json");

        try
        {
            Directory.CreateDirectory(appPath);
        }
        catch
        {
            // Keep defaults in memory if the profile directory is temporarily unavailable.
        }

        if (!TryLoadConfig(configFile)) Init();

        timer.Elapsed += Timer_Elapsed;
    }

    private static bool TryLoadConfig(string path)
    {
        if (!File.Exists(path)) return false;
        try
        {
            var loaded = JsonSerializer.Deserialize<Dictionary<string, object>>(File.ReadAllText(path), LenientOptions);
            if (loaded is null) return false;

            config = loaded;
            return true;
        }
        catch
        {
            return false;
        }
    }

    private static void Timer_Elapsed(object? sender, System.Timers.ElapsedEventArgs e)
    {
        timer.Stop();
        Save();
    }

    private static void Save()
    {
        string jsonString;
        lock (configLock) jsonString = JsonSerializer.Serialize(config, WriteOptions);
        lock (writeLock)
        {
            try
            {
                WriteAtomic(configFile, jsonString);
            }
            catch { }
        }
    }

    /// <summary>
    /// Writes pending changes immediately instead of waiting for the debounce timer (used on exit).
    /// </summary>
    public static void Flush()
    {
        if (!timer.Enabled) return;
        timer.Stop();
        Save();
    }

    private static void WriteAtomic(string path, string content)
    {
        string tmp = path + ".tmp";
        File.WriteAllText(tmp, content);
        using (var fs = new FileStream(tmp, FileMode.Open, FileAccess.Write))
            fs.Flush(flushToDisk: true);
        if (File.Exists(path))
            File.Replace(tmp, path, null);
        else
            File.Move(tmp, path);
    }

    // Model Detection Routine

    private static readonly Lazy<string> _model =
        new Lazy<string>(LoadModel, LazyThreadSafetyMode.ExecutionAndPublication);

    private static string LoadModel()
    {
        try
        {
            using var searcher = new ManagementObjectSearcher("Select * from Win32_ComputerSystem");
            foreach (var obj in searcher.Get())
            {
                using (obj) return obj["Model"]?.ToString() ?? string.Empty;
            }
        }
        catch { }
        return string.Empty;
    }

    public static string GetModel() => _model.Value;

    public static string GetModelShort()
    {
        string model = GetModel();
        int trim = model.LastIndexOf('_');
        return trim > 0 ? model[..trim] : model;
    }

    private static void Init()
    {
        config = new Dictionary<string, object>();
        config["performance_mode"] = 0;
        string jsonString = JsonSerializer.Serialize(config);
        try
        {
            WriteAtomic(configFile, jsonString);
        }
        catch
        {
            // The app can still run with defaults if the profile directory is unavailable.
        }
    }

    public static bool Exists(string name)
    {
        lock (configLock) return config.ContainsKey(name);
    }

    public static int Get(string name, int empty = -1)
    {
        lock (configLock)
            return config.TryGetValue(name, out var val) && int.TryParse(val?.ToString(), out int result)
            ? result : empty;
    }

    public static bool Is(string name)
    {
        return Get(name) == 1;
    }

    public static string? GetString(string name, string? empty = null)
    {
        lock (configLock)
            return config.TryGetValue(name, out var val) ? val?.ToString() : empty;
    }

    private static void Write()
    {
        timer.Stop();
        timer.Start();
    }

    public static void Set(string name, int value) => SetValue(name, value);

    public static void Set(string name, string value) => SetValue(name, value);

    // A value that did not change does not rewrite the file; values loaded from disk are JsonElements,
    // whose text matches the ToString() of the int or string that was saved
    private static void SetValue(string name, object value)
    {
        lock (configLock)
        {
            if (config.TryGetValue(name, out var old) && old?.ToString() == value.ToString()) return;
            config[name] = value;
        }
        Write();
    }

    public static void Remove(string name)
    {
        lock (configLock)
            if (!config.Remove(name)) return;
        Write();
    }

    private static string GetFanConfigName(FanDevice device, string paramName = "fan_profile")
    {
        int mode = Modes.GetCurrent();
        string name;

        switch (device)
        {
            case FanDevice.GPU:
                name = "gpu";
                break;
            default:
                name = "cpu";
                break;
        }

        return paramName + "_" + name + "_" + mode;
    }

    public static byte[] GetFanConfig(FanDevice device)
    {
        string? curveString = GetString(GetFanConfigName(device));
        byte[] curve = { };

        if (curveString is not null)
            curve = StringToBytes(curveString);

        return curve;
    }

    public static void SetFanConfig(FanDevice device, byte[] curve)
    {
        string bitCurve = BitConverter.ToString(curve);
        Set(GetFanConfigName(device), bitCurve);
    }

    public static byte[] StringToBytes(string str)
    {
        String[] arr = str.Split('-');
        byte[] array = new byte[arr.Length];
        for (int i = 0; i < arr.Length; i++) array[i] = Convert.ToByte(arr[i], 16);
        return array;
    }

    public static byte[] GetDefaultCurve(FanDevice device)
    {
        switch (Modes.GetCurrent())
        {
            case 1: // 极速
                switch (device)
                {
                    case FanDevice.GPU:
                        return StringToBytes("1E-3F-44-48-4C-50-54-62-16-1F-26-2D-39-47-55-5F");
                    default:
                        return StringToBytes("1E-3F-44-48-4C-50-54-62-11-1A-22-29-34-43-51-5A");
                }
            case 2: // 安静
                switch (device)
                {
                    case FanDevice.GPU:
                        return StringToBytes("1E-31-3B-42-47-50-5A-64-00-00-04-11-1B-23-28-2D");
                    default:
                        return StringToBytes("1E-31-3B-42-47-50-5A-64-00-00-03-0C-14-1C-22-29");
                }
            default:
                switch (device)
                {
                    case FanDevice.GPU:
                        return StringToBytes("3A-3D-40-44-48-4D-51-62-0C-16-1D-1F-26-2D-34-4A");
                    default:
                        return StringToBytes("3A-3D-40-44-48-4D-51-62-08-11-16-1A-22-29-30-45");
                }
        }
    }

    public static bool IsMode(string name)
    {
        return Get(name + "_" + Modes.GetCurrent()) == 1;
    }

    public static void SetMode(string name, int value)
    {
        Set(name + "_" + Modes.GetCurrent(), value);
    }

    public static bool IsApplyFans() => IsMode("auto_apply");


}
