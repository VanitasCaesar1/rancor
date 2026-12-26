//! Prints what programs offer for a file, or for a folder with `--in`. Nothing is chosen.
use rancor_platform::offers::{ask, Offer};
fn show(v: &[Offer], n: usize) {
    for o in v {
        println!("{}{}{} [{}]{}", "    ".repeat(n), if o.on { "" } else { "- " }, o.label, o.id, o.icon.as_ref().map_or(String::new(), |i| format!(" {}×{}", i.w, i.h)));
        show(&o.sub, n + 1);
    }
}
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let t = std::time::Instant::now();
    let (tx, rx) = std::sync::mpsc::channel();
    let told = move |v| drop(tx.send(v));
    let _keep = if a[0] == "--in" { ask(0, &[], Some(&a[1]), told) } else { ask(0, &a, None, told) };
    match rx.recv_timeout(std::time::Duration::from_secs(20)) {
        Ok(v) => show(&v, 0),
        Err(e) => println!("nothing: {e}"),
    }
    println!("{:?}", t.elapsed());
}
