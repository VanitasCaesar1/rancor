//! Messages, the way a car gets them. The phone shows the latest of each folder and sends what is put into `outbox`;
//! whether that goes out as an iMessage or as SMS is its decision.
use super::obex::{params, Client};
use std::io::{Read, Result, Write};

pub const TARGET: [u8; 16] = [0xbb, 0x58, 0x2b, 0x40, 0x42, 0x0c, 0x11, 0xdb, 0xb0, 0xde, 0x08, 0x00, 0x20, 0x0c, 0x9a, 0x66];

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Message {
    pub handle: String,
    /// The number or address of the other one, and the name if the phone knows it.
    pub who: String,
    pub name: String,
    pub text: String,
    pub at: i64,
    pub mine: bool,
    pub read: bool,
}

/// The latest `count` messages of a folder, without their full text.
pub fn list<S: Read + Write>(c: &mut Client<S>, folder: &str, count: u16) -> Result<Vec<Message>> {
    // 255: as much of the text as fits in a line.
    let (_, b) = c.get("x-bt/MAP-msg-listing", folder, &params(&[(1, &count.to_be_bytes()), (2, &[0, 0]), (3, &[255])]))?;
    Ok(listing(&String::from_utf8_lossy(&b), folder == "sent"))
}
pub fn text<S: Read + Write>(c: &mut Client<S>, handle: &str) -> Result<String> {
    let (_, b) = c.get("x-bt/message", handle, &params(&[(0x0a, &[0]), (0x14, &[1])]))?;
    Ok(body(&String::from_utf8_lossy(&b)))
}
pub fn send<S: Read + Write>(c: &mut Client<S>, to: &str, text: &str) -> Result<()> {
    c.put("x-bt/message", "outbox", &params(&[(0x14, &[1])]), envelope(to, text).as_bytes())
}

fn listing(xml: &str, mine: bool) -> Vec<Message> {
    let mut out = vec![];
    for tag in xml.split("<msg ").skip(1) {
        // A `>` may stand in the text of a message.
        let v = attributes(tag);
        let get = |k: &str| v.iter().find(|a| a.0 == k).map(|a| a.1.clone()).unwrap_or_default();
        let (who, name) = if mine { ("recipient_addressing", "recipient_name") } else { ("sender_addressing", "sender_name") };
        let handle = get("handle");
        if handle.is_empty() {
            continue;
        }
        out.push(Message { handle, who: get(who), name: get(name), text: get("subject"), at: super::time(&get("datetime")).unwrap_or(0), mine, read: get("read") == "yes" });
    }
    out
}
fn attributes(s: &str) -> Vec<(String, String)> {
    let mut out = vec![];
    let mut s = s.trim_start();
    while let Some((k, rest)) = s.split_once('=') {
        let k = k.trim();
        let Some(q) = rest.chars().next().filter(|q| matches!(q, '"' | '\'')) else { break };
        // The end of the tag came first.
        if k.contains(['>', '<', '/']) {
            break;
        }
        let Some((v, more)) = rest[1..].split_once(q) else { break };
        out.push((k.to_string(), plain(v)));
        s = more.trim_start();
    }
    out
}
/// Without the signs XML has for some letters.
fn plain(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let end = rest.find(';').filter(|e| *e < 12);
        let c = end.and_then(|e| match &rest[1..e] {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            n => {
                let n = n.strip_prefix('#')?;
                let v = n.strip_prefix(['x', 'X']).map_or_else(|| n.parse().ok(), |h| u32::from_str_radix(h, 16).ok());
                v.and_then(char::from_u32)
            }
        });
        match (c, end) {
            (Some(c), Some(e)) => {
                out.push(c);
                rest = &rest[e + 1..];
            }
            _ => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out + rest
}

/// The text in the envelope a message comes in.
fn body(s: &str) -> String {
    let mut out = vec![];
    let mut on = false;
    for l in s.lines() {
        match l {
            "BEGIN:MSG" if !on => on = true,
            "END:MSG" if on => break,
            l if on => out.push(l),
            _ => {}
        }
    }
    out.join("\n")
}
fn envelope(to: &str, text: &str) -> String {
    // A line that would end the message early is kept from doing so.
    let safe: Vec<String> = text.lines().map(|l| if l.starts_with("END:MSG") || l.starts_with("BEGIN:MSG") { format!(" {l}") } else { l.into() }).collect();
    let msg = format!("BEGIN:MSG\r\n{}\r\nEND:MSG\r\n", safe.join("\r\n"));
    let to: String = to.chars().filter(|c| !c.is_control() && *c != ';').collect();
    let line = if to.contains('@') { format!("EMAIL:{to}") } else { format!("TEL:{to}") };
    format!(
        "BEGIN:BMSG\r\nVERSION:1.0\r\nSTATUS:READ\r\nTYPE:SMS_GSM\r\nFOLDER:telecom/msg/outbox\r\nBEGIN:BENV\r\nBEGIN:VCARD\r\nVERSION:2.1\r\nN:\r\n{line}\r\nEND:VCARD\r\nBEGIN:BBODY\r\nCHARSET:UTF-8\r\nLENGTH:{}\r\n{msg}END:BBODY\r\nEND:BENV\r\nEND:BMSG\r\n",
        msg.len()
    )
}

/// All messages with one person, the latest last.
#[derive(Clone, Debug, PartialEq)]
pub struct Talk {
    pub who: String,
    pub name: String,
    pub all: Vec<Message>,
}
/// Which messages belong together, with who wrote last at the top.
pub fn talks(all: &[Message]) -> Vec<Talk> {
    let key = |who: &str| if super::is_number(who) { super::digits(who) } else { who.to_lowercase() };
    let mut out: Vec<(String, Talk)> = vec![];
    for m in all {
        let k = key(&m.who);
        let i = out.iter().position(|t| t.0 == k).unwrap_or_else(|| {
            out.push((k, Talk { who: m.who.clone(), name: String::new(), all: vec![] }));
            out.len() - 1
        });
        let t = &mut out[i].1;
        if t.name.is_empty() && m.name != m.who {
            t.name = m.name.clone();
        }
        t.all.push(m.clone());
    }
    let mut out: Vec<Talk> = out.into_iter().map(|t| t.1).collect();
    out.iter_mut().for_each(|t| t.all.sort_by_key(|m| m.at));
    out.sort_by_key(|t| std::cmp::Reverse(t.all.last().map(|m| m.at)));
    out
}

#[cfg(test)]
mod tests {
    use super::super::obex::tests::{packets, part, Fake};
    use super::*;
    const XML: &str = r#"<?xml version="1.0"?>
<MAP-msg-listing version="1.0">
<msg handle="0400000000000012" subject="1 &lt; 2 &amp; &quot;fine&quot; > &#x1F35C;" datetime="20261226T101500" sender_name="Zoë" sender_addressing="+48601234567" recipient_addressing="+48111" type="SMS_GSM" size="12" text="yes" read="no" sent="no"/>
<msg handle="0400000000000011" subject="" datetime="bad" sender_addressing="me@example.com" read="yes" />
<msg subject="without a handle"/>
</MAP-msg-listing>"#;

    #[test]
    fn a_list_of_messages() {
        let v = listing(XML, false);
        assert_eq!(v.len(), 2);
        assert_eq!((v[0].text.as_str(), v[0].name.as_str(), v[0].who.as_str(), v[0].read), ("1 < 2 & \"fine\" > 🍜", "Zoë", "+48601234567", false));
        assert_eq!((v[1].at, v[1].read), (0, true));
        assert!(listing("<msg handle=\"1", false).is_empty() && listing("", true).is_empty() && listing("<msg handle", false).is_empty());
        assert_eq!(plain("a & b &unknown; &#xD800; &"), "a & b &unknown; &#xD800; &");
    }
    #[test]
    fn a_message_goes_out_and_comes_back() {
        let text = "Hello\nEND:MSG\nżółw";
        let e = envelope("+48 601\r\n;x", text);
        assert!(e.contains("TEL:+48 601x\r\n") && envelope("a@b.c", "").contains("EMAIL:a@b.c"));
        assert_eq!(body(&e), "Hello\n END:MSG\nżółw");
        let (from, to) = (e.find("BEGIN:MSG").unwrap(), e.find("END:BBODY").unwrap());
        assert!(e.contains(&format!("LENGTH:{}\r\n", to - from)));

        let mut f = Fake::default();
        f.welcome(4096);
        f.say(0xa0, &[]);
        let mut c = Client::connect(&mut f, &TARGET).unwrap();
        send(&mut c, "601", "Hi").unwrap();
        let sent = String::from_utf8_lossy(&packets(&f.heard)[1].1).into_owned();
        assert!(sent.contains("x-bt/message") && sent.contains("BEGIN:MSG\r\nHi\r\nEND:MSG"));

        let mut f = Fake::default();
        f.welcome(4096);
        f.say(0xa0, &part(0x49, XML.as_bytes()));
        assert_eq!(list(&mut Client::connect(&mut f, &TARGET).unwrap(), "inbox", 50).unwrap().len(), 2);
    }
    #[test]
    fn who_wrote_what_to_whom() {
        let m = |who: &str, name: &str, at, mine| Message { who: who.into(), name: name.into(), at, mine, ..Default::default() };
        let v = talks(&[m("+48 601 234 567", "", 10, false), m("Bank", "", 30, false), m("601234567", "Zoë", 20, true), m("bank", "", 5, false)]);
        assert_eq!(v.iter().map(|t| (t.who.as_str(), t.name.as_str(), t.all.len())).collect::<Vec<_>>(), [("Bank", "", 2), ("+48 601 234 567", "Zoë", 2)]);
        assert!(v[1].all[1].mine && v[1].all[0].at < v[1].all[1].at);
    }
}
