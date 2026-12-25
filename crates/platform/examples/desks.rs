//! What this copy of Windows tells about its virtual desktops. `cargo run --example desks [try]`:
//! with `try` a desktop is added, visited and removed again.
use rancor_platform::desks::{self, Cmd};
use std::sync::{mpsc::channel, Arc};
use std::time::Duration;

fn main() {
    let (tx, rx) = channel();
    let to = desks::start(Arc::new(move |d| drop(tx.send(d))));
    let ask = |c: Cmd| {
        let _ = to.send(c.clone());
        let d = rx.recv_timeout(Duration::from_secs(5)).expect("no answer");
        println!("{c:?}\n  -> {d:?}");
        d
    };
    let was = ask(Cmd::Look);
    if std::env::args().any(|a| a == "try") {
        let more = ask(Cmd::Add);
        let new = more.all.last().unwrap().id;
        if more.all.len() == was.all.len() + 1 {
            ask(Cmd::Go(new));
            std::thread::sleep(Duration::from_millis(600));
            ask(Cmd::Go(was.all[was.at].id));
            ask(Cmd::Remove(new));
        }
    }
}
