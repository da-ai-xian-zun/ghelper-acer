using GHelperAcer;

namespace GHelper.Fan
{
    /// <summary>
    /// Software closed-loop fan curve controller for Acer WMI hardware.
    /// Periodically reads system temperatures, interpolates target fan speeds
    /// from user-defined curves, and writes them via AcerWmi.SetCustomFanSpeed.
    /// </summary>
    public class FanCurveController
    {
        private System.Timers.Timer? _timer;
        private byte[] _cpuCurve = new byte[16];
        private byte[] _gpuCurve = new byte[16];
        private int _lastCpuPercent = -1;
        private int _lastGpuPercent = -1;
        private bool _running;
        private readonly object _lock = new();

        // Serializes fan writes with Stop() so a tick cannot re-apply custom speeds after auto mode is restored.
        private readonly object _writeLock = new();
        private int _generation;
        private int _tickBusy;
        private int _cpuInvalidTicks;
        private int _gpuInvalidTicks;

        /// <summary>
        /// Debounce threshold (percentage points). Skip WMI write if the
        /// change from last written value is below this threshold.
        /// </summary>
        private const int DEBOUNCE_THRESHOLD = 3;

        /// <summary>
        /// Timer interval in milliseconds. Matches sensor read cadence.
        /// </summary>
        private const int TIMER_INTERVAL_MS = 2000;

        /// <summary>
        /// Consecutive failed sensor reads before that fan is handed back to EC control.
        /// </summary>
        private const int SENSOR_LOSS_TICKS = 3;

        /// <summary>
        /// Start or restart the closed-loop control with new curve data.
        /// </summary>
        public void Start(byte[] cpuCurve, byte[] gpuCurve)
        {
            lock (_writeLock)
            {
                lock (_lock)
                {
                    _cpuCurve = cpuCurve ?? new byte[16];
                    _gpuCurve = gpuCurve ?? new byte[16];
                    _lastCpuPercent = -1;
                    _lastGpuPercent = -1;
                    _cpuInvalidTicks = 0;
                    _gpuInvalidTicks = 0;
                    _generation++;

                    if (_timer is null)
                    {
                        _timer = new System.Timers.Timer(TIMER_INTERVAL_MS);
                        _timer.Elapsed += TimerElapsed;
                        _timer.AutoReset = true;
                    }

                    if (!_timer.Enabled)
                    {
                        _timer.Start();
                        _running = true;
                    }
                }
            }
        }

        /// <summary>
        /// Stop the closed-loop control and restore automatic fan mode.
        /// </summary>
        public void Stop()
        {
            lock (_writeLock)
            {
                lock (_lock)
                {
                    if (_timer is not null)
                    {
                        _timer.Stop();
                        _timer.Elapsed -= TimerElapsed;
                        _timer.Dispose();
                        _timer = null;
                    }

                    _running = false;
                    _generation++;
                    _lastCpuPercent = -1;
                    _lastGpuPercent = -1;
                    _cpuInvalidTicks = 0;
                    _gpuInvalidTicks = 0;
                }

                // Restore automatic fan mode
                try
                {
                    if (AcerWmi.Instance?.IsConnected() == true)
                        AcerWmi.Instance.SetAutoFanMode();
                }
                catch { }
            }
        }

        private void TimerElapsed(object? sender, System.Timers.ElapsedEventArgs e)
        {
            // Skip this tick if the previous one is still waiting on WMI
            if (Interlocked.Exchange(ref _tickBusy, 1) == 1) return;

            try
            {
                byte[] cpuCurve, gpuCurve;
                int lastCpu, lastGpu, generation;

                lock (_lock)
                {
                    if (!_running) return;
                    cpuCurve = _cpuCurve;
                    gpuCurve = _gpuCurve;
                    lastCpu = _lastCpuPercent;
                    lastGpu = _lastGpuPercent;
                    generation = _generation;
                }

                // 1. Read temperatures
                float? cpuTemp = HardwareControl.GetCPUTemp();
                float? gpuTemp = HardwareControl.GetGPUTemp();

                bool cpuValid = cpuTemp is > 0;
                bool gpuValid = gpuTemp is > 0;

                // 2. Linear interpolation; hold the last value through a short sensor dropout,
                // then use 0, which hands that fan back to EC automatic control
                int targetCpu, targetGpu;
                lock (_lock)
                {
                    if (!_running || generation != _generation) return;

                    _cpuInvalidTicks = cpuValid ? 0 : _cpuInvalidTicks + 1;
                    _gpuInvalidTicks = gpuValid ? 0 : _gpuInvalidTicks + 1;

                    targetCpu = cpuValid
                        ? InterpolateSpeed(cpuCurve, cpuTemp!.Value)
                        : (lastCpu >= 0 && _cpuInvalidTicks < SENSOR_LOSS_TICKS ? lastCpu : 0);
                    targetGpu = gpuValid
                        ? InterpolateSpeed(gpuCurve, gpuTemp!.Value)
                        : (lastGpu >= 0 && _gpuInvalidTicks < SENSOR_LOSS_TICKS ? lastGpu : 0);
                }

                // Clamp to valid range [0, 100]
                targetCpu = Math.Clamp(targetCpu, 0, 100);
                targetGpu = Math.Clamp(targetGpu, 0, 100);

                // 3. Debounce: skip if change is less than threshold
                if (lastCpu >= 0 && lastGpu >= 0 &&
                    Math.Abs(targetCpu - lastCpu) < DEBOUNCE_THRESHOLD &&
                    Math.Abs(targetGpu - lastGpu) < DEBOUNCE_THRESHOLD)
                {
                    return;
                }

                lock (_writeLock)
                {
                    // Stop() or a restart happened while temperatures were being read
                    lock (_lock)
                    {
                        if (!_running || generation != _generation) return;
                    }

                    // 4. Write via WMI
                    if (AcerWmi.Instance?.IsConnected() == true)
                        AcerWmi.Instance.SetCustomFanSpeed(targetCpu, targetGpu);

                    // 5. Record last written values, unless new curves arrived meanwhile
                    lock (_lock)
                    {
                        if (generation == _generation)
                        {
                            _lastCpuPercent = targetCpu;
                            _lastGpuPercent = targetGpu;
                        }
                    }
                }
            }
            catch { }
            finally
            {
                Volatile.Write(ref _tickBusy, 0);
            }
        }

        /// <summary>
        /// Linear interpolation of fan speed from the 8-point fan curve.
        /// </summary>
        /// <param name="curve">16-byte curve: [0..7] = temps, [8..15] = speeds</param>
        /// <param name="temp">Current temperature in °C</param>
        /// <returns>Target fan speed percentage [0..100]</returns>
        private static int InterpolateSpeed(byte[] curve, float temp)
        {
            if (curve is null || curve.Length < 16) return 0;

            // Below lowest curve point -> use lowest speed
            if (temp <= curve[0]) return curve[8];

            // Above highest curve point -> use highest speed
            if (temp >= curve[7]) return curve[15];

            // Find the segment containing current temperature and interpolate
            for (int i = 0; i < 7; i++)
            {
                if (temp >= curve[i] && temp < curve[i + 1])
                {
                    float range = curve[i + 1] - curve[i];
                    if (range <= 0) continue; // Guard against zero or negative range

                    float t = (temp - curve[i]) / range;
                    return (int)Math.Round(curve[i + 8] + t * (curve[i + 9] - curve[i + 8]));
                }
            }

            return curve[15];
        }
    }
}
