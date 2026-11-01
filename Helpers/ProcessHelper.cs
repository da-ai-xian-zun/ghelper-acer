using System.Diagnostics;
using System.Security.AccessControl;
using System.Security.Principal;

namespace GHelper.Helpers
{
    public static class ProcessHelper
    {
        private const string ExitEventName = "Global\\GHelperApp-Exit";
        private const int ExistingInstanceExitTimeoutMs = 10000;
        private static EventWaitHandle? exitEvent;
        private static int exitRequested;
        private static int exitHandlingReady;
        private static int exitHandlingRegistered;

        /// <summary>
        /// Closes other running instances. Returns false if one could not be closed,
        /// in which case this instance should exit without touching the hardware.
        /// </summary>
        public static bool CheckAlreadyRunning()
        {
            var sec = new EventWaitHandleSecurity();
            sec.AddAccessRule(new EventWaitHandleAccessRule(
                new SecurityIdentifier(WellKnownSidType.AuthenticatedUserSid, null),
                EventWaitHandleRights.Synchronize | EventWaitHandleRights.Modify,
                AccessControlType.Allow));

            bool created = false;
            try
            {
                exitEvent = EventWaitHandleAcl.Create(false, EventResetMode.ManualReset, ExitEventName, out created, sec);
            }
            catch
            {
                try { exitEvent = EventWaitHandle.OpenExisting(ExitEventName); }
                catch { }
            }

            using Process currentProcess = Process.GetCurrentProcess();
            Process[] processes = Process.GetProcessesByName(currentProcess.ProcessName);
            try
            {
                string currentPath = Path.GetFullPath(Application.ExecutablePath);
                var otherProcesses = new List<Process>();

                foreach (Process process in processes)
                {
                    if (process.Id == currentProcess.Id) continue;

                    string? processPath;
                    try
                    {
                        processPath = process.MainModule?.FileName;
                    }
                    catch
                    {
                        ShowAlreadyRunningMessage();
                        return false;
                    }

                    if (string.IsNullOrWhiteSpace(processPath) ||
                        !string.Equals(Path.GetFullPath(processPath), currentPath, StringComparison.OrdinalIgnoreCase))
                    {
                        ShowAlreadyRunningMessage();
                        return false;
                    }

                    otherProcesses.Add(process);
                }

                if (otherProcesses.Count > 0)
                {
                    if (exitEvent is null || created)
                    {
                        ShowAlreadyRunningMessage();
                        return false;
                    }

                    try
                    {
                        exitEvent.Set();
                    }
                    catch
                    {
                        ShowAlreadyRunningMessage();
                        return false;
                    }

                    var wait = Stopwatch.StartNew();
                    foreach (Process process in otherProcesses)
                    {
                        try
                        {
                            int remaining = ExistingInstanceExitTimeoutMs - (int)wait.ElapsedMilliseconds;
                            if (remaining <= 0 || (!process.HasExited && !process.WaitForExit(remaining)))
                            {
                                exitEvent.Reset();
                                ShowAlreadyRunningMessage();
                                return false;
                            }
                        }
                        catch
                        {
                            exitEvent.Reset();
                            ShowAlreadyRunningMessage();
                            return false;
                        }
                    }

                    exitEvent.Reset();
                }
                else
                {
                    exitEvent?.Reset();
                }
            }
            finally
            {
                foreach (Process p in processes) p.Dispose();
            }

            if (exitEvent != null)
                ThreadPool.RegisterWaitForSingleObject(exitEvent, (_, _) => RequestApplicationExit(), null, Timeout.Infinite, true);

            return true;
        }

        /// <summary>
        /// Defers an exit request received during startup until the message loop can run
        /// the normal ApplicationExit cleanup path.
        /// </summary>
        public static void EnableExitHandling()
        {
            if (Interlocked.Exchange(ref exitHandlingRegistered, 1) == 1) return;
            Application.Idle += Application_Idle;
        }

        private static void Application_Idle(object? sender, EventArgs e)
        {
            Application.Idle -= Application_Idle;
            Volatile.Write(ref exitHandlingReady, 1);
            if (Volatile.Read(ref exitRequested) != 0)
                Application.Exit();
        }

        private static void RequestApplicationExit()
        {
            Volatile.Write(ref exitRequested, 1);
            if (Volatile.Read(ref exitHandlingReady) != 0)
                Application.Exit();
        }

        private static void ShowAlreadyRunningMessage()
        {
            MessageBox.Show(
                Properties.Strings.AppAlreadyRunningText,
                Properties.Strings.AppAlreadyRunning,
                MessageBoxButtons.OK);
        }

        // Task Scheduler starts the startup task below normal priority
        public static void SetPriority()
        {
            try
            {
                using (Process p = Process.GetCurrentProcess())
                    p.PriorityClass = ProcessPriorityClass.Normal;
            }
            catch { }
        }


    }
}
