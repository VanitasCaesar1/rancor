//! What the dock wants to know about programs and asks them to do.
use crate::util::process_path;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Diagnostics::ToolHelp::*;
use windows::Win32::System::Ole::*;
use windows::Win32::System::RemoteDesktop::ProcessIdToSessionId;
use windows::Win32::System::SystemServices::MK_LBUTTON;
use windows::Win32::System::Threading::GetCurrentProcessId;
use windows::Win32::UI::Shell::*;

/// The programs that run for this user, with or without a window. Takes some milliseconds.
pub fn running() -> Vec<(u32, String)> {
    let mut out = vec![];
    unsafe {
        let session = |pid| {
            let mut s = 0;
            ProcessIdToSessionId(pid, &mut s).is_ok().then_some(s)
        };
        let ours = session(GetCurrentProcessId());
        let Ok(s) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return out };
        let mut e = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut more = Process32FirstW(s, &mut e).is_ok();
        while more {
            let pid = e.th32ProcessID;
            if pid != 0 && session(pid) == ours {
                out.extend(process_path(pid).map(|p| (pid, p)));
            }
            more = Process32NextW(s, &mut e).is_ok();
        }
        let _ = CloseHandle(s);
    }
    out
}

/// Have an app open files, the way it does when they are dropped on its icon. Runs on a thread of its own.
pub fn give(app: String, target: String, files: Vec<String>) {
    let _ = std::thread::Builder::new().name("give".into()).spawn(move || unsafe {
        let ole = OleInitialize(None);
        if !matches!(dropped(&app, &files), Ok(true)) {
            let exe = if target.is_empty() && app.contains(":\\") { &app } else { &target };
            if !exe.is_empty() {
                let args: Vec<String> = files.iter().map(|f| format!("\"{f}\"")).collect();
                crate::util::run(exe, &args.join(" "), false);
            }
        }
        if ole.is_ok() {
            OleUninitialize();
        }
    });
}
fn dropped(app: &str, files: &[String]) -> Result<bool> {
    unsafe {
        let path = if app.contains(":\\") { app.to_string() } else { format!("shell:AppsFolder\\{app}") };
        let item: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(path), None)?;
        let on: IDropTarget = item.BindToHandler(None, &BHID_SFUIObject)?;
        let data: IDataObject = crate::folder::data(files)?;
        let all = DROPEFFECT_COPY | DROPEFFECT_LINK | DROPEFFECT_MOVE;
        let mut does = all;
        on.DragEnter(&data, MK_LBUTTON, POINTL::default(), &mut does)?;
        if does == DROPEFFECT_NONE {
            let _ = on.DragLeave();
            return Ok(false);
        }
        does = all;
        on.Drop(&data, MK_LBUTTON, POINTL::default(), &mut does)?;
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn this_program_is_one_of_those_that_run() {
        let me = std::env::current_exe().unwrap().to_string_lossy().to_lowercase();
        assert!(super::running().iter().any(|p| p.0 == std::process::id() && p.1.to_lowercase() == me));
    }
}
