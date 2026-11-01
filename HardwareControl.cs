using GHelperAcer;

public static class HardwareControl
{
    private static float? cpuTemp;
    private static float? gpuTemp;

    private static long lastCpuUpdate;

    public static float? GetCPUTemp()
    {
        var last = DateTimeOffset.Now.ToUnixTimeSeconds();
        if (Math.Abs(last - lastCpuUpdate) < 2) return cpuTemp;
        lastCpuUpdate = last;

        cpuTemp = ReadAcerSensor(AcerSensorIds.CpuTemp);
        return cpuTemp;
    }

    public static float? GetGPUTemp()
    {
        gpuTemp = ReadAcerSensor(AcerSensorIds.GpuTemp);
        return gpuTemp;
    }

    /// <summary>
    /// Read a sensor value from AcerWmi GetGamingSysInfo.
    /// </summary>
    private static float? ReadAcerSensor(uint sensorId)
    {
        if (AcerWmi.Instance?.IsConnected() != true) return null;
        try
        {
            uint command = AcerSysInfoCommands.GetSensorReading | (sensorId << 8);
            ulong result = AcerWmi.Instance.GetGamingSysInfo(command);
            int raw = (int)((result & AcerSysInfoMasks.SensorReadingMask) >> 8);
            if (raw > 0 && raw < 125) return raw;
        }
        catch { }
        return null;
    }

}
