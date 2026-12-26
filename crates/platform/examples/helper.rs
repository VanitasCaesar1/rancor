//! Checks the helper for administrators without one: `RANCOR_TEST=1` starts it as the same user.
use rancor_platform::helper::{ask, serve, Job};
use std::time::Instant;
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    if a.first().is_some_and(|x| x == "--helper") {
        return serve(&a[1], a[2].parse().unwrap(), &a[3]);
    }
    assert!(std::env::var_os("RANCOR_TEST").is_some(), "set RANCOR_TEST=1");
    for _ in 0..2 {
        let mut c = std::process::Command::new("ping").args(["-n", "60", "127.0.0.1"]).stdout(std::process::Stdio::null()).spawn().unwrap();
        let t = Instant::now();
        println!("ended: {} in {:?}, {:?}", ask(&[Job::End(c.id())]), t.elapsed(), c.wait().unwrap());
    }
    println!("windows itself: {}", ask(&[Job::End(4)]));
}
