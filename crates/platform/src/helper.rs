//! The few things only an administrator may do. Windows asks once; the helper that starts then stays for a few minutes
//! and does the next ones without asking again. It listens to nobody but the program that started it, knows only the
//! jobs below, and ends with that program. Nothing of it is installed, so nothing is left for others to use.
use crate::tidy::{self, Raw};
use crate::util::{hwnd, process_path, thread};
use std::fs::File;
use std::io::{BufRead, BufReader, Write};
use std::os::windows::io::{AsRawHandle, FromRawHandle};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Security::Authorization::ConvertSidToStringSidW;
use windows::Win32::Security::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Pipes::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::SW_HIDE;

#[derive(Clone, Debug, PartialEq)]
pub enum Job {
    /// End a program.
    End(u32),
    /// Something that starts for everybody: its list, its name, on or off.
    Startup(String, String, bool),
    /// One value of `tidy`: which, which of its values, and what it is to be.
    Tidy(usize, usize, Raw),
}
impl Job {
    fn line(&self) -> String {
        match self {
            Job::End(p) => format!("end {p}"),
            Job::Startup(list, key, on) => format!("start {list} {} {}", *on as u8, key.replace(['\r', '\n'], " ")),
            Job::Tidy(j, n, to) => format!("tidy {j} {n} {}", tidy::say(to)),
        }
    }
    fn of(l: &str) -> Option<Job> {
        let (what, rest) = l.split_once(' ')?;
        let mut w = rest.splitn(3, ' ');
        Some(match what {
            "end" => Job::End(rest.parse().ok()?),
            "start" => {
                let (list, on, key) = (w.next()?, w.next()?, w.next()?);
                Job::Startup(["Run", "Run32", "StartupFolder"].into_iter().find(|x| *x == list)?.into(), key.into(), on == "1")
            }
            "tidy" => Job::Tidy(w.next()?.parse().ok()?, w.next()?.parse().ok()?, tidy::hear(w.next()?)?),
            _ => return None,
        })
    }
    fn run(&self, sid: &str) -> bool {
        match self {
            Job::End(p) => end(*p) == End::Done,
            Job::Startup(list, key, on) => crate::system::approve_at(windows::Win32::System::Registry::HKEY_LOCAL_MACHINE, list, key, *on),
            Job::Tidy(j, n, to) => tidy::write_for(sid, *j, *n, to),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    Done,
    /// It belongs to an administrator.
    Denied,
    /// Windows would stop with it.
    Vital,
}
/// End a program at once.
pub fn end(pid: u32) -> End {
    unsafe {
        if pid <= 4 {
            return End::Vital;
        }
        let Ok(p) = OpenProcess(PROCESS_TERMINATE | PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            // Gone already is as good.
            return if GetLastError() == ERROR_INVALID_PARAMETER { End::Done } else { End::Denied };
        };
        let mut vital = BOOL(0);
        let _ = IsProcessCritical(p, &mut vital);
        let r = if vital.as_bool() {
            End::Vital
        } else if TerminateProcess(p, 1).is_ok() {
            End::Done
        } else {
            End::Denied
        };
        let _ = CloseHandle(p);
        r
    }
}

static LINE: Mutex<Option<(BufReader<File>, File)>> = Mutex::new(None);

/// Have these done. Blocks while Windows asks the user. `false` when they refused or something did not work.
pub fn ask(jobs: &[Job]) -> bool {
    let mut line = LINE.lock().unwrap_or_else(|e| e.into_inner());
    for fresh in [false, true] {
        if fresh || line.is_none() {
            *line = connect();
        }
        let Some((r, w)) = line.as_mut() else { return false };
        // The one from before may have gone; then none of this has been done.
        match talk(r, w, jobs) {
            Some(ok) => return ok,
            None => *line = None,
        }
    }
    false
}
fn talk(r: &mut BufReader<File>, w: &mut File, jobs: &[Job]) -> Option<bool> {
    let mut ok = true;
    for j in jobs {
        writeln!(w, "{}", j.line()).ok()?;
        let mut a = String::new();
        if r.read_line(&mut a).ok()? == 0 {
            return None;
        }
        ok &= a.trim() == "1";
    }
    Some(ok)
}

fn me() -> String {
    unsafe {
        let mut t = HANDLE::default();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut t).is_err() {
            return String::new();
        }
        let (mut b, mut n) = ([0u64; 32], 0);
        let ok = GetTokenInformation(t, TokenUser, Some(b.as_mut_ptr() as _), 256, &mut n).is_ok();
        let _ = CloseHandle(t);
        let mut s = PWSTR::null();
        if !ok || ConvertSidToStringSidW((*(b.as_ptr() as *const TOKEN_USER)).User.Sid, &mut s).is_err() {
            return String::new();
        }
        let out = s.to_string().unwrap_or_default();
        let _ = LocalFree(Some(HLOCAL(s.0 as _)));
        out
    }
}

fn connect() -> Option<(BufReader<File>, File)> {
    static TURN: AtomicU64 = AtomicU64::new(0);
    let exe = std::env::current_exe().ok()?;
    let name = format!(r"\\.\pipe\rancor-{}-{}-{}", std::process::id(), crate::util::now(), TURN.fetch_add(1, Relaxed));
    unsafe {
        let how = PIPE_ACCESS_DUPLEX | FILE_FLAG_FIRST_PIPE_INSTANCE;
        let p = CreateNamedPipeW(&HSTRING::from(&name), how, PIPE_NOWAIT | PIPE_REJECT_REMOTE_CLIENTS, 1, 4096, 4096, 0, None);
        if p.is_invalid() {
            return None;
        }
        // Closed again on every way out from here.
        let file = File::from_raw_handle(p.0);
        let (file_name, args) = (HSTRING::from(exe.as_os_str()), HSTRING::from(format!("--helper {name} {} {}", std::process::id(), me())));
        // The checks have nobody who could answer the question.
        let verb = if std::env::var_os("RANCOR_TEST").is_some() { w!("open") } else { w!("runas") };
        let mut i = SHELLEXECUTEINFOW {
            cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
            hwnd: hwnd(crate::wins::foreground()),
            lpVerb: verb,
            lpFile: PCWSTR(file_name.as_ptr()),
            lpParameters: PCWSTR(args.as_ptr()),
            nShow: SW_HIDE.0,
            ..Default::default()
        };
        ShellExecuteExW(&mut i).ok()?;
        let child = GetProcessId(i.hProcess);
        let since = Instant::now();
        let there = loop {
            if ConnectNamedPipe(p, None).is_err_and(|e| e.code() == ERROR_PIPE_CONNECTED.to_hresult()) {
                break true;
            }
            if since.elapsed() > Duration::from_secs(15) || WaitForSingleObject(i.hProcess, 30) == WAIT_OBJECT_0 {
                break false;
            }
        };
        let _ = CloseHandle(i.hProcess);
        let mut who = 0;
        // Nobody else gets in between.
        if !there || GetNamedPipeClientProcessId(p, &mut who).is_err() || who != child {
            return None;
        }
        SetNamedPipeHandleState(p, Some(&PIPE_WAIT), None, None).ok()?;
        Some((BufReader::new(file.try_clone().ok()?), file))
    }
}

/// The helper itself. `pid` is who started it.
pub fn serve(name: &str, pid: u32, sid: &str) {
    if !name.starts_with(r"\\.\pipe\rancor-") {
        return;
    }
    let Ok(f) = std::fs::OpenOptions::new().read(true).write(true).open(name) else { return };
    let mut who = 0;
    let known = unsafe { GetNamedPipeServerProcessId(HANDLE(f.as_raw_handle()), &mut who) }.is_ok() && who == pid;
    // It has to be this very program.
    if !known || process_path(pid) != process_path(std::process::id()) {
        return;
    }
    static LAST: AtomicU64 = AtomicU64::new(0);
    let since = Instant::now();
    let now = move || since.elapsed().as_secs();
    thread("idle", move || loop {
        std::thread::sleep(Duration::from_secs(10));
        if now() - LAST.load(Relaxed) > 300 {
            std::process::exit(0);
        }
    });
    let Ok(mut out) = f.try_clone() else { return };
    for l in BufReader::new(f).lines() {
        let Ok(l) = l else { break };
        LAST.store(now(), Relaxed);
        let ok = Job::of(&l).is_some_and(|j| j.run(sid));
        if writeln!(out, "{}", ok as u8).is_err() {
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn jobs_arrive_as_they_were_sent() {
        for j in [
            Job::End(77),
            Job::Startup("Run32".into(), "Some App (x86)".into(), false),
            Job::Startup("StartupFolder".into(), "a.lnk".into(), true),
            Job::Tidy(3, 1, None),
            Job::Tidy(3, 1, Some((4, vec![1, 0, 0, 0]))),
        ] {
            assert_eq!(Job::of(&j.line()), Some(j));
        }
        for bad in ["", "end", "end x", "start Other 1 a", r"start ..\x 1 a", "tidy 1", "format c:"] {
            assert_eq!(Job::of(bad), None, "{bad}");
        }
    }
    #[test]
    fn windows_itself_is_not_ended() {
        assert_eq!(end(0), End::Vital);
        assert_eq!(end(4), End::Vital);
    }
}
