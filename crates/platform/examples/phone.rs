//! What an iPhone tells, without showing what is in it. `phone [seconds] [meet]`
use rancor_platform::phone::*;
use std::sync::Arc;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let t = std::time::Instant::now();
    let seen = Arc::new(std::sync::Mutex::new((0, 0)));
    let post = Arc::new(move |e: Event| {
        let mut s = seen.lock().unwrap();
        let what = match e {
            Event::Place(p, _) => format!("{p:?}"),
            Event::Note(n) => {
                s.0 += 1;
                format!("notification {}: {} {:?} old={} title {} body {} yes={} no={}", s.0, n.app, n.kind, n.old, n.title.len(), n.body.len(), n.yes.is_some(), n.no.is_some())
            }
            Event::Player(p) => format!("player {:?}", p.map(|p| (p.app, p.playing, p.title.len(), p.duration))),
            Event::Near(n) => format!("{} phones near", n.len()),
            Event::Pin(..) => "asks to compare numbers".into(),
            Event::Paired(r) => format!("paired: {:?}", r.map(|_| ())),
            Event::Messages(r) => format!("messages {:?}", r.map(|m| (m.len(), m.iter().filter(|m| m.mine).count()))),
            Event::Contacts(r) => format!("contacts {:?}", r.map(|c| c.len())),
            Event::Text(_, t) => format!("text of {}", t.len()),
            e => format!("{e:?}"),
        };
        println!("{:7.2} {what}", t.elapsed().as_secs_f32());
    });
    let p = Phone::start("", post);
    if a.iter().any(|a| a == "meet") {
        p.send(Cmd::Meet(true));
    }
    if a.iter().any(|a| a == "car") {
        p.send(Cmd::Messages);
        p.send(Cmd::Contacts);
    }
    std::thread::sleep(std::time::Duration::from_secs(a.first().and_then(|a| a.parse().ok()).unwrap_or(30)));
}
