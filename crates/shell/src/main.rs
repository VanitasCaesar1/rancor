#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod activity;
mod acts;
mod app;
mod clips;
mod drop;
mod emoji;
mod files;
mod guard;
mod icons;
mod input;
mod install;
mod intro;
mod jobs;
mod layout;
mod mission;
mod overlay;
mod phone;
mod pick;
mod render;
mod saver;
mod search;
mod share;
mod snap;
mod state;
mod surface;
mod take;
mod theme;
mod ui;
mod uia;
mod update;
mod views;
mod win;

use rancor_platform::{taskbar, util};
use std::time::{Duration, Instant};
use windows::Win32::System::Console::{AttachConsole, ATTACH_PARENT_PROCESS};
use windows::Win32::UI::HiDpi::*;

const HELP: &str = "rancor [option]
  (nothing)     start, or open the settings of the running copy
  --try         start beside the Windows taskbar: nothing is hidden, no keys are taken
  --quit        end the running copy
  --restore     bring the Windows taskbar back
  --files [folder]   the files of this computer
  --preview file     look at a file without opening it
  --draw file        draw on a picture
  --install     copy to your programs, with a shortcut
  --uninstall   remove that copy
  --version";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let arg = |i: usize| args.get(i).map_or("", |s| s.as_str());
    let first = arg(0);
    if matches!(first, "--render" | "--help" | "-h" | "/?" | "--version") {
        // A program without a console can still write to the one it was started from.
        let _ = unsafe { AttachConsole(ATTACH_PARENT_PROCESS) };
    }
    let end = |r: windows::core::Result<()>| {
        if let Err(e) = r {
            install::failed(&e);
            std::process::exit(1);
        }
    };
    let _ = unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    rancor_core::i18n::set_polish(util::system_look().polish);
    // As Windows calls a screen saver: to show itself, in a small preview, or for its settings.
    match first.to_lowercase().as_str() {
        "/s" | "-s" => {
            // Nobody could read a message there.
            if let Err(e) = saver::run() {
                eprintln!("{e}");
            }
            return;
        }
        "/p" | "-p" => return,
        s if s.starts_with("/c") => return run(false),
        _ => {}
    }
    match first {
        "" if install::is_setup() => end(install::set_up()),
        "" | "--try" => run(first == "--try"),
        "--render" => {
            if let Err(e) = render::run(&args[1..]) {
                eprintln!("{e}");
                std::process::exit(1);
            }
        }
        "--files" => end(files::start(files::What::Files, arg(1))),
        "--preview" => end(files::start(files::What::Preview, arg(1))),
        "--draw" => end(files::start(files::What::Draw, arg(1))),
        "--ask" => end(files::start(files::What::Ask, "")),
        "--desktop" => end(files::start(files::What::Desktop, "")),
        "--guard" => guard::detach(arg(1).parse().unwrap_or(0)),
        "--watch" => guard::watch(arg(1).parse().unwrap_or(0)),
        taskbar::PLACE => taskbar::place(&args[1..]),
        "--handover" => update::hand_over(arg(1).parse().unwrap_or(0), arg(2), &args[3.min(args.len())..]),
        "--helper" => rancor_platform::helper::serve(arg(1), arg(2).parse().unwrap_or(0), arg(3)),
        "--restore" => rancor_platform::restore(),
        "--quit" => {
            // Come back only when it is gone, so that whatever follows can start a new one.
            if let Some(pid) = win::call(win::Call::Quit) {
                guard::ended(pid, Duration::from_secs(10));
            }
        }
        "--install" => end(install::install()),
        "--uninstall" => end(install::uninstall()),
        "--claude-statusline" => install::claude_line(),
        "--version" => println!("{} {}", rancor_core::APP, env!("CARGO_PKG_VERSION")),
        "--help" | "-h" | "/?" => println!("{HELP}"),
        other => {
            eprintln!("unknown option: {other}\n{HELP}");
            std::process::exit(2);
        }
    }
}

fn run(trial: bool) {
    let since = Instant::now();
    while !guard::alone() {
        // The other copy may be about to end. Then this one takes its place.
        match win::call(win::Call::Show) {
            Some(pid) if !guard::ended(pid, Duration::from_millis(1500)) => return,
            _ if since.elapsed() > Duration::from_secs(5) => return,
            _ => std::thread::sleep(Duration::from_millis(50)),
        }
    }
    let var = |k: &str| std::env::var(k).ok();
    let screens = var("RANCOR_SCREEN").map_or(0, |s| s.split(',').filter_map(|n| n.trim().parse::<u32>().ok()).filter(|n| *n < 32).fold(0, |bits, n| bits | 1 << n));
    let how = app::Run { trial, hands_off: var("RANCOR_TEST").is_some(), pointer: var("RANCOR_TEST").is_some_and(|v| v == "pointer"), screens };
    if !trial {
        // A copy that did not end properly may have left the taskbar hidden.
        rancor_platform::restore();
        guard::start();
    }
    let before = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |p| {
        let text = format!("{} {}\n{p}\n{}\n", rancor_core::APP, env!("CARGO_PKG_VERSION"), std::backtrace::Backtrace::force_capture());
        let _ = std::fs::write(util::data_dir().join("crash.txt"), text);
        before(p);
    }));
    match std::panic::catch_unwind(|| app::start(how)) {
        Ok(Ok(())) => {}
        Ok(Err(e)) => {
            rancor_platform::restore();
            install::failed(&e);
            std::process::exit(1);
        }
        Err(_) => {
            rancor_platform::restore();
            std::process::exit(guard::PANIC as i32);
        }
    }
}
