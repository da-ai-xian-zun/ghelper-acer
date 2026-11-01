/// <summary>
/// Records unhandled exceptions in %APPDATA%\GHelperAcer\crash.log. The app keeps no other log.
/// </summary>
public static class CrashLog
{
    static readonly string logFile = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData), "GHelperAcer", "crash.log");
    static readonly object _lock = new();

    public static void Write(string message)
    {
        lock (_lock)
        {
            try
            {
                Directory.CreateDirectory(Path.GetDirectoryName(logFile)!);

                // A repeating error would otherwise grow the file without limit
                if (File.Exists(logFile) && new FileInfo(logFile).Length > 1024 * 1024) File.Delete(logFile);

                File.AppendAllText(logFile, $"{DateTime.Now}: {message}{Environment.NewLine}");
            }
            catch { }
        }
    }
}
