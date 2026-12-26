//! Tries what changes the lock screen, the pointers and the sounds, and puts everything back.
//! `dress saver|pointers|sounds on|back`
use rancor_platform::{dress, saver};
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let a: Vec<&str> = a.iter().map(String::as_str).collect();
    match a[..] {
        ["saver", "on"] => println!("{}", saver::start(std::path::Path::new(r"C:\Windows\System32\scrnsave.scr"), 60)),
        ["saver", "back"] => saver::restore(),
        ["pointers", n] => println!("{}", dress::set_pointers(n)),
        ["sounds", n] => println!("{}", dress::set_sounds(n)),
        ["picture"] => println!("{}", saver::picture::now()),
        _ => println!("{:?}\n{:?}", dress::pointers(), dress::sounds()),
    }
}
