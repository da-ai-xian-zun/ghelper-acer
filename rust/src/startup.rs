//! The "GHelper" logon task that starts the app elevated without a UAC prompt, through the Task Scheduler COM API.
//! Runs on the hardware thread (COM is initialized there).

use windows::core::{Result, BSTR};
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};
use windows::Win32::System::TaskScheduler::{ITaskFolder, ITaskService, TaskScheduler, TASK_CREATE_OR_UPDATE, TASK_LOGON_INTERACTIVE_TOKEN};
use windows::Win32::System::Variant::VARIANT;

const TASK_NAME: &str = "GHelper";
// Created by earlier builds to re-apply a charge limit this model ignores
const LEGACY_CHARGE_TASK: &str = "GHelperCharge";

fn root() -> Result<ITaskFolder> {
    unsafe {
        let service: ITaskService = CoCreateInstance(&TaskScheduler, None, CLSCTX_INPROC_SERVER)?;
        let empty = VARIANT::default();
        service.Connect(&empty, &empty, &empty, &empty)?;
        service.GetFolder(&BSTR::from("\\"))
    }
}

fn task_command(folder: &ITaskFolder, name: &str) -> Option<String> {
    let xml = unsafe { folder.GetTask(&BSTR::from(name)).and_then(|t| t.Xml()).ok()? }.to_string();
    let start = xml.find("<Command>")? + "<Command>".len();
    let end = start + xml[start..].find("</Command>")?;
    Some(unescape(xml[start..end].trim()))
}

pub fn is_scheduled() -> bool {
    root().map(|f| unsafe { f.GetTask(&BSTR::from(TASK_NAME)).is_ok() }).unwrap_or(false)
}

/// Points an existing task at this exe when it starts another one (a C# build or a moved copy),
/// and deletes the legacy charge task.
pub fn check() {
    let Ok(folder) = root() else { return };
    let exe = crate::util::exe_path().to_string_lossy().to_string();
    if unsafe { folder.GetTask(&BSTR::from(TASK_NAME)).is_ok() } {
        let current = task_command(&folder, TASK_NAME).unwrap_or_default();
        let current = current.trim_matches('"');
        if !current.eq_ignore_ascii_case(&exe) {
            let _ = register(&folder, &exe);
        }
    }
    unsafe {
        if folder.GetTask(&BSTR::from(LEGACY_CHARGE_TASK)).is_ok() {
            let _ = folder.DeleteTask(&BSTR::from(LEGACY_CHARGE_TASK), 0);
        }
    }
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&apos;")
}

fn unescape(s: &str) -> String {
    s.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&amp;", "&")
}

/// At logon (1 second delay), highest privileges in the user's session, on battery too and without a time limit.
fn register(folder: &ITaskFolder, exe: &str) -> Result<()> {
    let xml = format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo>
    <Description>G-Helper Acer Auto Start</Description>
  </RegistrationInfo>
  <Triggers>
    <LogonTrigger>
      <Delay>PT1S</Delay>
    </LogonTrigger>
  </Triggers>
  <Principals>
    <Principal id="Author">
      <LogonType>InteractiveToken</LogonType>
      <RunLevel>HighestAvailable</RunLevel>
    </Principal>
  </Principals>
  <Settings>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
  </Settings>
  <Actions Context="Author">
    <Exec>
      <Command>{}</Command>
    </Exec>
  </Actions>
</Task>"#,
        escape(exe)
    );
    let empty = VARIANT::default();
    unsafe {
        folder.RegisterTask(&BSTR::from(TASK_NAME), &BSTR::from(xml), TASK_CREATE_OR_UPDATE.0, &empty, &empty, TASK_LOGON_INTERACTIVE_TOKEN, &empty)?;
    }
    Ok(())
}

pub fn schedule() {
    let exe = crate::util::exe_path().to_string_lossy().to_string();
    if root().and_then(|f| register(&f, &exe)).is_err() {
        crate::util::message_box(None, "无法创建开机自启任务。可以打开“任务计划程序”，手动删除已有的 GHelper 任务后再试。", "开机自启");
    }
}

pub fn unschedule() {
    if root().and_then(|f| unsafe { f.DeleteTask(&BSTR::from(TASK_NAME), 0) }).is_err() {
        crate::util::message_box(None, "无法删除开机自启任务。可以打开“任务计划程序”，手动删除 GHelper 任务。", "开机自启");
    }
}
