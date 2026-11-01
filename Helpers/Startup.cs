using Microsoft.Win32.TaskScheduler;
using System.Diagnostics;
using System.Reflection;

public class Startup
{

    private const string TaskName = "GHelper";
    // Boot task created by earlier builds to re-apply the charge limit, which this model ignores
    private const string LegacyChargeTaskName = TaskName + "Charge";
    private static readonly string ExeFilePath = Application.ExecutablePath.Trim();

    public static bool IsScheduled()
    {
        try
        {
            // Look the task up by path; enumerating AllTasks walks every scheduled task on the system
            using TaskService taskService = new TaskService();
            using var task = taskService.GetTask(TaskName);
            return task is not null;
        }
        catch
        {
            return false;
        }
    }

    public static void StartupCheck()
    {
        using (TaskService taskService = new TaskService())
        {
            using var task = taskService.GetTask(TaskName);
            if (task != null)
            {
                try
                {
                    string? action = task.Definition.Actions.FirstOrDefault()?.ToString()?.Trim();
                    bool needsReschedule = string.IsNullOrWhiteSpace(action);

                    if (!needsReschedule && !ExeFilePath.Equals(action, StringComparison.OrdinalIgnoreCase))
                    {
                        if (!File.Exists(action!))
                        {
                            needsReschedule = true;
                        }
                        else
                        {
                            Version? currentVersion = Assembly.GetEntryAssembly()?.GetName().Version;
                            string? fileVersion = FileVersionInfo.GetVersionInfo(action!).FileVersion;
                            if (currentVersion is not null &&
                                Version.TryParse(fileVersion, out Version? scheduledVersion) &&
                                currentVersion > scheduledVersion)
                            {
                                needsReschedule = true;
                            }
                        }
                    }

                    if (needsReschedule)
                    {
                        UnSchedule();
                        Schedule();
                    }
                }
                catch { }
            }

            RemoveLegacyChargeTask(taskService);
        }
    }

    static void RemoveLegacyChargeTask(TaskService taskService)
    {
        try
        {
            using (var legacyTask = taskService.GetTask(LegacyChargeTaskName))
                if (legacyTask is null) return;
            taskService.RootFolder.DeleteTask(LegacyChargeTaskName);
        }
        catch { }
    }

    public static void Schedule()
    {

        using (TaskDefinition td = TaskService.Instance.NewTask())
        {

            td.RegistrationInfo.Description = "G-Helper Acer Auto Start";
            td.Triggers.Add(new LogonTrigger { Delay = TimeSpan.FromSeconds(1) });
            td.Actions.Add(ExeFilePath);

            // The app always runs elevated (app.manifest), so the task starts it without a UAC prompt
            td.Principal.LogonType = TaskLogonType.InteractiveToken;
            td.Principal.RunLevel = TaskRunLevel.Highest;

            td.Settings.StopIfGoingOnBatteries = false;
            td.Settings.DisallowStartIfOnBatteries = false;
            td.Settings.ExecutionTimeLimit = TimeSpan.Zero;

            try
            {
                TaskService.Instance.RootFolder.RegisterTaskDefinition(TaskName, td);
            }
            catch
            {
                MessageBox.Show("Can't create a start up task. Try running Task Scheduler by hand and manually deleting GHelper task if it exists there.", "Scheduler Error", MessageBoxButtons.OK);
            }

        }
    }

    public static void UnSchedule()
    {
        using (TaskService taskService = new TaskService())
        {
            try
            {
                taskService.RootFolder.DeleteTask(TaskName);
            }
            catch
            {
                MessageBox.Show("Can't remove task. Try running Task Scheduler by hand and manually deleting GHelper task if it exists there.", "Scheduler Error", MessageBoxButtons.OK);
            }
        }
    }
}
