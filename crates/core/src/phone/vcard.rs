//! Contacts, as the phone writes them down.
use super::obex::{params, Client};
use std::io::{Read, Result, Write};

pub const TARGET: [u8; 16] = [0x79, 0x61, 0x35, 0xf0, 0xf0, 0xc5, 0x11, 0xd8, 0x09, 0x66, 0x08, 0x00, 0x20, 0x0c, 0x9a, 0x66];

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Contact {
    pub name: String,
    /// Numbers and mail addresses.
    pub ways: Vec<String>,
}

const PAGE: u16 = 250;

/// Everybody in the phone book.
pub fn all<S: Read + Write>(c: &mut Client<S>) -> Result<Vec<Contact>> {
    let mut out = vec![];
    // Only names, numbers and addresses: version, FN, N, TEL, EMAIL.
    let what = (1u64 | 1 << 1 | 1 << 2 | 1 << 7 | 1 << 8).to_be_bytes();
    for page in 0..40u16 {
        let set = params(&[(6, &what), (7, &[1]), (4, &PAGE.to_be_bytes()), (5, &(page * PAGE).to_be_bytes())]);
        let (_, b) = c.get("x-bt/phonebook", "telecom/pb.vcf", &set)?;
        let text = String::from_utf8_lossy(&b);
        out.extend(read(&text));
        if text.matches("BEGIN:VCARD").count() < PAGE as usize {
            break;
        }
    }
    Ok(out)
}

pub fn read(s: &str) -> Vec<Contact> {
    // A long line goes on in the next one, after a space.
    let s = s.replace("\r\n", "\n").replace("\n ", "").replace("\n\t", "");
    let mut out = vec![];
    let mut now = Contact::default();
    let mut parts = String::new();
    for l in s.lines() {
        let Some((key, value)) = l.split_once(':') else { continue };
        let name = key.split(';').next().unwrap_or(key);
        // `item1.TEL` belongs to a label.
        let name = name.rsplit('.').next().unwrap_or(name).to_uppercase();
        match name.as_str() {
            "BEGIN" => (now, parts) = Default::default(),
            "FN" => now.name = plain(value),
            "N" => {
                let v: Vec<String> = value.split(';').map(plain).collect();
                let get = |i: usize| v.get(i).map_or("", |s| s.as_str());
                parts = format!("{} {} {}", get(1), get(2), get(0)).split_whitespace().collect::<Vec<_>>().join(" ");
            }
            "TEL" | "EMAIL" if !value.trim().is_empty() => now.ways.push(plain(value)),
            "END" => {
                if now.name.is_empty() {
                    now.name = std::mem::take(&mut parts);
                }
                if !now.name.is_empty() && !now.ways.is_empty() {
                    out.push(std::mem::take(&mut now));
                }
            }
            _ => {}
        }
    }
    out
}
fn plain(s: &str) -> String {
    s.replace("\\,", ",").replace("\\;", ";").replace("\\n", " ").replace("\\\\", "\\").trim().to_string()
}

/// The name that goes with a number or an address.
pub fn name_of<'a>(all: &'a [Contact], who: &str) -> Option<&'a str> {
    let number = super::is_number(who).then(|| super::digits(who));
    let same = |w: &String| match &number {
        Some(d) => super::is_number(w) && super::digits(w) == *d,
        None => w.eq_ignore_ascii_case(who),
    };
    all.iter().find(|c| c.ways.iter().any(same)).map(|c| c.name.as_str())
}

#[cfg(test)]
mod tests {
    use super::super::obex::tests::{part, Fake};
    use super::*;
    const CARDS: &str = "BEGIN:VCARD\r\nVERSION:3.0\r\nN:Nowak;Zoë;;;\r\nFN:Zoë Nowak\r\nTEL;TYPE=CELL:+48 601 234 567\r\nitem1.EMAIL;type=INTERNET:zoe@exam\r\n ple.com\r\nEND:VCARD\r\nBEGIN:VCARD\r\nN:Bank\\, the;;;;\r\nFN:\r\nTEL:22 100\r\nEND:VCARD\r\nBEGIN:VCARD\r\nFN:Nobody\r\nEND:VCARD\r\n";
    #[test]
    fn a_phone_book() {
        let mut f = Fake::default();
        f.welcome(4096);
        f.say(0xa0, &part(0x49, CARDS.as_bytes()));
        let v = all(&mut Client::connect(&mut f, &TARGET).unwrap()).unwrap();
        assert_eq!(v.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["Zoë Nowak", "Bank, the"]);
        assert_eq!(v[0].ways, ["+48 601 234 567", "zoe@example.com"]);
        assert_eq!((name_of(&v, "601234567"), name_of(&v, "ZOE@example.com"), name_of(&v, "999")), (Some("Zoë Nowak"), Some("Zoë Nowak"), None));
        assert!(read("").is_empty() && read("END:VCARD\nTEL").is_empty());
    }
}
