//! Let a program ask for files in every way there is, on a desktop nobody sees, and answer it from outside.
//! `cargo run -p rancor-platform --example dialogs`. Ends with 1 when an answer did not arrive.
use rancor_core::ask::{Ask, Wants};
use rancor_platform::dialogs::{self, Outcome};
use rancor_platform::util::{id, take};
use std::path::PathBuf;
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::StationsAndDesktops::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// The other program: ask, and write down what came.
fn ask(kind: &str, dir: &str, out: &str) -> Result<()> {
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        let save = kind.starts_with("save");
        let d: IFileDialog = CoCreateInstance(if save { &FileSaveDialog } else { &FileOpenDialog }, None, CLSCTX_ALL)?;
        let mut o = d.GetOptions()?;
        if kind.contains("many") {
            o |= FOS_ALLOWMULTISELECT;
        }
        if kind.contains("folder") {
            o |= FOS_PICKFOLDERS;
        } else {
            let t = |n, s| COMDLG_FILTERSPEC { pszName: n, pszSpec: s };
            d.SetFileTypes(&[t(w!("Text files"), w!("*.txt")), t(w!("Pictures (*.png;*.jpg)"), w!("*.png;*.jpg")), t(w!("All files"), w!("*.*"))])?;
        }
        d.SetOptions(o)?;
        let at: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(dir), None)?;
        d.SetFolder(&at)?;
        if save {
            d.SetFileName(w!("draft.txt"))?;
            d.SetDefaultExtension(w!("txt"))?;
        }
        if kind.contains("extra") {
            d.cast::<IFileDialogCustomize>()?.AddCheckButton(7, w!("Read it aloud"), true)?;
        }
        if kind.contains("title") {
            d.SetTitle(w!("Attach it"))?;
            d.SetOkButtonLabel(w!("&Attach"))?;
        }
        let path = |i: IShellItem| -> Result<String> { Ok(take(i.GetDisplayName(SIGDN_FILESYSPATH)?)) };
        let said = match d.Show(None) {
            Err(e) => format!("nothing {:x}", e.code().0),
            Ok(()) if save => path(d.GetResult()?)?,
            Ok(()) => {
                let v = d.cast::<IFileOpenDialog>()?.GetResults()?;
                (0..v.GetCount()?).map(|i| path(v.GetItemAt(i)?)).collect::<Result<Vec<_>>>()?.join("|")
            }
        };
        std::fs::write(out, format!("{said} #{}", if kind.contains("folder") { 0 } else { d.GetFileTypeIndex()? }))?;
        Ok(())
    }
}

fn find(pid: u32, desk: HDESK) -> Option<isize> {
    unsafe extern "system" fn each(h: HWND, l: LPARAM) -> BOOL {
        unsafe {
            let (want, found) = &mut *(l.0 as *mut (u32, isize));
            let mut p = 0;
            GetWindowThreadProcessId(h, Some(&mut p));
            if p == *want && IsWindowVisible(h).as_bool() && dialogs::may_be(id(h)) && GetWindow(h, GW_OWNER).is_err() {
                *found = id(h);
            }
            TRUE
        }
    }
    let mut v = (pid, 0isize);
    unsafe {
        let _ = EnumDesktopWindows(Some(desk), Some(each), LPARAM(&mut v as *mut _ as isize));
    }
    (v.1 != 0).then_some(v.1)
}

/// Let our own window ask, and press the keys somebody would.
fn through(exe: &str, a: &Ask, kind: &str, desk: HDESK) -> String {
    unsafe extern "system" fn each(h: HWND, l: LPARAM) -> BOOL {
        let mut c = [0u16; 32];
        unsafe {
            let n = GetClassNameW(h, &mut c) as usize;
            if String::from_utf16_lossy(&c[..n]) == "RancorWindow" && IsWindowVisible(h).as_bool() {
                *(l.0 as *mut isize) = id(h);
            }
        }
        TRUE
    }
    let json = json(a);
    std::env::set_var("RANCOR_ASK", &json);
    let t = Instant::now();
    let mut name: Vec<u16> = format!("rancor-dialogs-{}\0", std::process::id()).encode_utf16().collect();
    let mut line: Vec<u16> = format!("\"{exe}\" --ask").encode_utf16().chain([0]).collect();
    let si = STARTUPINFOW { cb: size_of::<STARTUPINFOW>() as u32, lpDesktop: PWSTR(name.as_mut_ptr()), ..Default::default() };
    let mut pi = PROCESS_INFORMATION::default();
    if unsafe { CreateProcessW(None, Some(PWSTR(line.as_mut_ptr())), None, None, false, CREATE_NO_WINDOW, None, None, &si, &mut pi) }.is_err() {
        return "did not start".into();
    }
    let window = || {
        let mut h = 0isize;
        unsafe {
            let _ = EnumDesktopWindows(Some(desk), Some(each), LPARAM(&mut h as *mut _ as isize));
        }
        h
    };
    while window() == 0 && t.elapsed() < Duration::from_secs(8) {
        std::thread::sleep(Duration::from_millis(2));
    }
    let (h, up) = (window(), t.elapsed());
    if h == 0 {
        return "no window of ours".into();
    }
    std::thread::sleep(Duration::from_millis(500));
    let post = |m: u32, w: usize| unsafe {
        let _ = PostMessageW(Some(HWND(h as _)), m, WPARAM(w), LPARAM(0));
    };
    let write = |s: &str| s.encode_utf16().for_each(|c| post(WM_CHAR, c as usize));
    match kind {
        "save" | "save-type" => write("new"),
        "save-over" => write("one pic"),
        "open-folder" => write("in"),
        "open-title" | "open" | "open-many" => write("one"),
        _ => {}
    }
    std::thread::sleep(Duration::from_millis(60));
    post(WM_KEYDOWN, if kind == "open-none" { 0x1b } else { 0x0d });
    let t = Instant::now();
    while dialogs::there(a.window) && t.elapsed() < Duration::from_secs(5) {
        std::thread::sleep(Duration::from_millis(5));
        // “Replace it?” is asked by Windows, on top of where ours was. Yes.
        if let Some(q) = dialogs::question(a.window) {
            unsafe {
                let _ = PostMessageW(Some(HWND(q as _)), WM_USER + 102, WPARAM(6), LPARAM(0));
            }
        }
    }
    let done = t.elapsed();
    let left = unsafe { WaitForSingleObject(pi.hProcess, 3000) == WAIT_OBJECT_0 };
    if !left {
        unsafe {
            let _ = TerminateProcess(pi.hProcess, 0);
        }
    }
    format!("ours up after {up:?}, answered in {done:?}, ended by itself: {left}")
}
fn photo(kind: &str, to: &str, dir: &str, desk: HDESK) -> Result<()> {
    let exe = std::env::current_exe()?;
    let mut line: Vec<u16> = format!("\"{}\" {kind} \"{dir}\" \"{to}.txt\"", exe.display()).encode_utf16().chain([0]).collect();
    let mut name: Vec<u16> = format!("rancor-dialogs-{}\0", std::process::id()).encode_utf16().collect();
    let si = STARTUPINFOW { cb: size_of::<STARTUPINFOW>() as u32, lpDesktop: PWSTR(name.as_mut_ptr()), ..Default::default() };
    let mut pi = PROCESS_INFORMATION::default();
    unsafe { CreateProcessW(None, Some(PWSTR(line.as_mut_ptr())), None, None, false, CREATE_NO_WINDOW, None, None, &si, &mut pi)? };
    let t = Instant::now();
    let h = loop {
        match find(pi.dwProcessId, desk) {
            Some(h) => break h,
            None if t.elapsed() > Duration::from_secs(8) => return Ok(()),
            None => std::thread::sleep(Duration::from_millis(10)),
        }
    };
    let Some(a) = dialogs::read(h) else { return Ok(()) };
    std::env::set_var("RANCOR_ASK", json(&a));
    std::env::set_var("RANCOR_TEST", "1");
    let mut ours = std::process::Command::new(std::env::var("RANCOR_EXE").unwrap_or_default()).arg("--ask").spawn()?;
    std::thread::sleep(Duration::from_millis(1600));
    let (pid, to) = (ours.id(), to.to_string());
    // A new thread is on the desktop of the process again.
    let _ = std::thread::spawn(move || unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        unsafe extern "system" fn each(h: HWND, l: LPARAM) -> BOOL {
            let (want, found) = unsafe { &mut *(l.0 as *mut (u32, isize)) };
            let mut p = 0;
            unsafe { GetWindowThreadProcessId(h, Some(&mut p)) };
            if p == *want && unsafe { IsWindowVisible(h) }.as_bool() {
                *found = id(h);
            }
            TRUE
        }
        let mut v = (pid, 0isize);
        let _ = EnumWindows(Some(each), LPARAM(&mut v as *mut _ as isize));
        match rancor_platform::snap::window(v.1) {
            Some((p, _)) => println!("{}x{} {:?}", p.w, p.h, rancor_platform::image::save_png(std::path::Path::new(&to), &p)),
            None => println!("no picture"),
        }
    })
    .join();
    dialogs::cancel(h);
    std::thread::sleep(Duration::from_millis(500));
    let _ = ours.kill();
    let _ = std::fs::remove_file(format!("{}.txt", "x"));
    Ok(())
}
fn json(a: &Ask) -> String {
    let s = |t: &str| format!("\"{}\"", t.replace('\\', "\\\\"));
    let types: Vec<String> = a.types.iter().map(|t| format!("{{\"label\":{},\"masks\":[{}]}}", s(&t.label), t.masks.iter().map(|m| s(m)).collect::<Vec<_>>().join(","))).collect();
    format!(
        "{{\"window\":{},\"wants\":\"{:?}\",\"many\":{},\"title\":{},\"button\":{},\"name\":{},\"folder\":{},\"types\":[{}],\"at\":{}}}",
        a.window,
        a.wants,
        a.many,
        s(&a.title),
        s(&a.button),
        s(&a.name),
        s(&a.folder),
        types.join(","),
        a.at
    )
}

fn main() -> Result<()> {
    let _ = unsafe { windows::Win32::UI::HiDpi::SetProcessDpiAwarenessContext(windows::Win32::UI::HiDpi::DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    let args: Vec<String> = std::env::args().skip(1).collect();
    let only = if args.len() == 1 { args[0].clone() } else { String::new() };
    if let ([k, dir, out], true) = (&args[..], args.first().is_some_and(|a| a != "look")) {
        return ask(k, dir, out);
    }
    let dir: PathBuf = std::env::temp_dir().join(format!("rancor-dialogs-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("in here"))?;
    for n in ["one pic.txt", "two pic.txt", "photo.png"] {
        std::fs::write(dir.join(n), n)?;
    }
    let p = |n: &str| dir.join(n).to_string_lossy().into_owned();
    let desk = unsafe { CreateDesktopW(&HSTRING::from(format!("rancor-dialogs-{}", std::process::id())), None, None, Default::default(), GENERIC_ALL.0, None)? };
    unsafe { SetThreadDesktop(desk)? };
    // `look save picture.png [folder]`: only what our window looks like, behind everything on the real desktop.
    if let [look, kind, to, ..] = &args[..] {
        if look == "look" {
            return photo(kind, to, args.get(3).map_or(&dir.to_string_lossy(), |d| d), desk);
        }
    }
    let mut bad = 0;
    // With `RANCOR_EXE` our own window gives the answers, pressed key by key.
    let ours = std::env::var("RANCOR_EXE").ok();
    std::env::set_var("RANCOR_HOME", dir.join("home"));
    // What is asked, the answer, which type, and what the program should have got. `!` cancels, `-` is left to Windows.
    let all: Vec<(&str, Vec<String>, usize, String)> = vec![
        ("open", vec![p("one pic.txt")], 0, format!("{} #1", p("one pic.txt"))),
        ("open-title", vec![p("photo.png")], 1, format!("{} #2", p("photo.png"))),
        ("open-many", vec![p("one pic.txt"), p("two pic.txt")], 0, format!("{}|{} #1", p("one pic.txt"), p("two pic.txt"))),
        ("open-folder", vec![p("in here")], 0, format!("{} #0", p("in here"))),
        ("save", vec![p("new")], 0, format!("{} #1", p("new.txt"))),
        ("save-type", vec![p("new")], 1, format!("{} #2", p("new.png"))),
        ("save-over", vec![p("one pic.txt")], 0, format!("{} #1", p("one pic.txt"))),
        ("save-extra", vec!["-".into()], 0, String::new()),
        ("open-none", vec!["!".into()], 0, "nothing 800704c7 #".into()),
    ];
    let all = all.into_iter().map(|(k, v, at, want)| match k {
        // Only one kind of files is looked at here, and one of them chosen by its first letters.
        "save-type" if ours.is_some() => (k, v, at, format!("{} #1", p("new.txt"))),
        "open-title" | "open-many" if ours.is_some() => (k, v, at, format!("{} #1", p("one pic.txt"))),
        _ => (k, v, at, want),
    });
    for (kind, paths, at, want) in all.filter(|a| a.0.contains(&only)) {
        let out = p("out");
        let _ = std::fs::remove_file(&out);
        let exe = std::env::current_exe()?;
        let mut line: Vec<u16> = format!("\"{}\" {kind} \"{}\" \"{out}\"", exe.display(), dir.display()).encode_utf16().chain([0]).collect();
        let mut name: Vec<u16> = format!("rancor-dialogs-{}\0", std::process::id()).encode_utf16().collect();
        let si = STARTUPINFOW { cb: size_of::<STARTUPINFOW>() as u32, lpDesktop: PWSTR(name.as_mut_ptr()), ..Default::default() };
        let mut pi = PROCESS_INFORMATION::default();
        unsafe { CreateProcessW(None, Some(PWSTR(line.as_mut_ptr())), None, None, false, CREATE_NO_WINDOW, None, None, &si, &mut pi)? };
        let since = Instant::now();
        let h = loop {
            if let Some(h) = find(pi.dwProcessId, desk) {
                break Some(h);
            }
            if since.elapsed() > Duration::from_secs(12) {
                break None;
            }
            std::thread::sleep(Duration::from_millis(5));
        };
        let Some(h) = h else {
            println!("{kind}: no window");
            bad += 1;
            continue;
        };
        let t = Instant::now();
        let mut is = false;
        while t.elapsed() < Duration::from_millis(900) && !is {
            is = dialogs::is(h);
        }
        let known = t.elapsed();
        let asked: Option<Ask> = dialogs::read(h);
        let took = t.elapsed();
        let mut got = String::new();
        match asked {
            None => got = if paths[0] == "-" { String::new() } else { "not understood".into() },
            Some(_) if paths[0] == "-" => got = "understood, though it asks for more".into(),
            Some(mut a) => {
                let right = a.folder.eq_ignore_ascii_case(&dir.to_string_lossy()) && (a.wants == Wants::Folder || a.types.len() == 3 && a.types[1].masks.len() == 2);
                let right = right && (a.wants != Wants::Save || a.name == "draft.txt") && (!kind.contains("title") || a.button == "Attach");
                if !right {
                    println!("  read wrong: {a:?}");
                    bad += 1;
                }
                a.many = a.wants == Wants::Open && dialogs::several(h);
                if a.many != kind.contains("many") {
                    println!("  several: {}", a.many);
                    bad += 1;
                }
                let veiled = dialogs::veil(h, true);
                a.at = at;
                if let Some(exe) = &ours {
                    a.at = 0;
                    let r = through(exe, &a, kind, desk);
                    println!("  {r}");
                } else if paths[0] == "!" {
                    dialogs::cancel(h);
                } else {
                    let r = dialogs::answer(&a, &paths, |q| unsafe {
                        // “Replace it?” Yes.
                        println!("  a question came up");
                        let _ = PostMessageW(Some(HWND(q as _)), WM_USER + 102, WPARAM(6), LPARAM(0));
                    });
                    if r != Outcome::Taken || !veiled {
                        println!("  {r:?}, veiled {veiled}");
                    }
                }
                let t = Instant::now();
                while t.elapsed() < Duration::from_secs(4) && got.is_empty() {
                    std::thread::sleep(Duration::from_millis(20));
                    got = std::fs::read_to_string(&out).unwrap_or_default();
                }
            }
        }
        let fine = if paths[0] == "!" { got.starts_with(&want) } else { got == want };
        bad += !fine as i32;
        println!("{} {kind}: known after {known:?}, read after {took:?}{}", if fine { "ok " } else { "BAD" }, if fine { String::new() } else { format!("\n  got    {got}\n  wanted {want}") });
        unsafe {
            let _ = TerminateProcess(pi.hProcess, 0);
            let _ = CloseHandle(pi.hProcess);
            let _ = CloseHandle(pi.hThread);
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
    std::process::exit((bad > 0) as i32);
}
