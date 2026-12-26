//! Switches off what needs no administrator and puts it back; the same for folders. Set RANCOR_HOME to an empty folder.
//! `undo off|back|folders|folders-back`
use rancor_platform::{defaults, tidy};
fn main() {
    assert!(std::env::var_os("RANCOR_HOME").is_some());
    let all: Vec<_> = tidy::Junk::ALL.into_iter().filter(|j| !j.admin()).collect();
    match std::env::args().nth(1).unwrap_or_default().as_str() {
        "off" => println!("{} {:?}", tidy::set(&all, tidy::To::Off), all.iter().map(|j| tidy::on(*j)).collect::<Vec<_>>()),
        "back" => println!("{} {:?} changed {}", tidy::set(&all, tidy::To::Back), all.iter().map(|j| tidy::on(*j)).collect::<Vec<_>>(), tidy::changed()),
        "folders" => println!("{:?}", defaults::folders(std::path::Path::new(&std::env::args().nth(2).unwrap()), "Open in Files")),
        "folders-back" => defaults::folders_back(),
        "register" => println!("{:?} {:?}", defaults::register(std::path::Path::new(&std::env::args().nth(2).unwrap()), "test"), defaults::look()),
        "forget" => defaults::forget(),
        _ => println!("{:?}", defaults::look()),
    }
}
