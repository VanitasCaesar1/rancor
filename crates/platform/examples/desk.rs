//! Can the desktop that runs for this RANCOR_HOME be seen?
fn main() {
    match rancor_platform::desk::ours() {
        Some(h) => println!("{h}: free {:.2}, seen {}", rancor_platform::desk::free(h), rancor_platform::desk::seen(h)),
        None => println!("no desktop"),
    }
}
