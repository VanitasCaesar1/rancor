//! `share <folder> [seconds] [file…]`: the page for a phone, by itself and for this computer only.
fn main() {
    let mut a = std::env::args().skip(1);
    let dir = a.next().expect("a folder");
    let secs = a.next().and_then(|s| s.parse().ok()).unwrap_or(60);
    let files: Vec<String> = a.collect();
    let post = std::sync::Arc::new(|e| println!("{e:?}"));
    let s = rancor_platform::share::Share::start(&rancor_platform::share::secret(), "PC", dir.as_ref(), &[], false, post).expect("a port");
    s.offer(&files);
    s.text(Some("Hello from the computer".into()));
    s.look();
    std::thread::sleep(std::time::Duration::from_millis(500));
    println!("{}", s.address().unwrap_or_default().split('/').enumerate().map(|(i, p)| if i == 2 { "127.0.0.1:47811" } else { p }).collect::<Vec<_>>().join("/"));
    std::thread::sleep(std::time::Duration::from_secs(secs));
}
