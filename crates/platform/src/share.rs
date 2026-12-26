//! The small server behind the page for the phone: files and texts both ways, over the net at home. It answers only
//! those who know the secret in its address, and only from the same net. Nobody asking means nothing to do.
use crate::{util::thread, Post};
use rancor_core::share::{again, heading, list, name, page, read, Ask, Offer};
use std::fs::File;
use std::io::{Error, Read, Result, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, TcpStream, UdpSocket};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};
use windows::Win32::Networking::NetworkListManager::{INetwork, INetworkListManager, NetworkListManager, NLM_ENUM_NETWORK_CONNECTED, NLM_NETWORK_CATEGORY_PUBLIC};
use windows::Win32::Security::Cryptography::{BCryptGenRandom, BCRYPT_USE_SYSTEM_PREFERRED_RNG};
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_ALL};

const PORT: u16 = 47811;
const HEAD: usize = 16 << 10;
const TEXT: u64 = 1 << 20;
/// So many are answered at the same time.
const MOST: usize = 12;
/// For how long a page waits for news before it asks again.
const WAIT: Duration = Duration::from_secs(25);

#[derive(Clone, Debug)]
pub enum Event {
    /// What the phone has to open, and whether Windows takes this net for a public one.
    Place(Option<String>, bool),
    /// The page is open on a phone right now.
    Seen,
    /// A file has arrived and is here.
    Came(String),
    Text(String),
    /// This one was fetched.
    Fetched(u32),
}
#[derive(Default)]
struct Things {
    version: u64,
    next: u32,
    offers: Vec<Offer>,
    text: Option<String>,
}
struct Inner {
    key: String,
    computer: String,
    dir: PathBuf,
    icon: &'static [u8],
    things: Mutex<Things>,
    news: Condvar,
    stop: AtomicBool,
    busy: AtomicUsize,
    post: Post<Event>,
}
/// It answers for as long as this lives.
pub struct Share {
    inner: Arc<Inner>,
    port: u16,
}

/// A secret nobody guesses.
pub fn secret() -> String {
    let mut b = [0u8; 18];
    let ok = unsafe { BCryptGenRandom(None, &mut b, BCRYPT_USE_SYSTEM_PREFERRED_RNG) }.is_ok();
    assert!(ok, "no randomness");
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    b.chunks(3).flat_map(|c| (0..4).map(move |i| LETTERS[(u32::from_be_bytes([0, c[0], c[1], c[2]]) >> (18 - 6 * i) & 63) as usize] as char)).collect()
}
/// This computer in the net at home. Nothing is sent to find that out.
fn here() -> Option<Ipv4Addr> {
    let s = UdpSocket::bind("0.0.0.0:0").ok()?;
    s.connect("192.0.2.1:9").ok()?;
    match s.local_addr().ok()?.ip() {
        IpAddr::V4(a) if near(a) && !a.is_loopback() => Some(a),
        _ => None,
    }
}
/// Is the net we are in one that Windows does not trust? Its firewall lets nobody in then.
fn public() -> bool {
    unsafe {
        let Ok(m) = CoCreateInstance::<_, INetworkListManager>(&NetworkListManager, None, CLSCTX_ALL) else { return false };
        let Ok(all) = m.GetNetworks(NLM_ENUM_NETWORK_CONNECTED) else { return false };
        let mut any = false;
        loop {
            let (mut one, mut n) = ([None], 0);
            if all.Next(&mut one, Some(&mut n)).is_err() || n == 0 {
                return any;
            }
            // With one at home among them, the phone gets in there.
            match one[0].take().and_then(|n: INetwork| n.GetCategory().ok()) {
                Some(NLM_NETWORK_CATEGORY_PUBLIC) => any = true,
                Some(_) => return false,
                None => {}
            }
        }
    }
}
fn near(a: Ipv4Addr) -> bool {
    a.is_private() || a.is_loopback() || a.is_link_local()
}

impl Share {
    /// `dir`: where files go. `icon`: a picture for the home screen of the phone. Not `open`, only
    /// this computer gets to it, and the firewall has nothing to ask.
    pub fn start(key: &str, computer: &str, dir: &Path, icon: &'static [u8], open: bool, post: Post<Event>) -> Result<Share> {
        let all = if open { Ipv4Addr::UNSPECIFIED } else { Ipv4Addr::LOCALHOST };
        let any = |port| TcpListener::bind((all, port));
        // The same place every time, so that a page on the home screen still finds it.
        let l = any(PORT).or_else(|_| any(PORT + 1)).or_else(|_| any(0))?;
        let port = l.local_addr()?.port();
        let inner = Arc::new(Inner {
            key: key.into(),
            computer: computer.into(),
            dir: dir.into(),
            icon,
            things: Default::default(),
            news: Condvar::new(),
            stop: AtomicBool::new(false),
            busy: AtomicUsize::new(0),
            post,
        });
        let i = inner.clone();
        thread("share", move || {
            for s in l.incoming() {
                if i.stop.load(SeqCst) {
                    break;
                }
                let Ok(s) = s else {
                    std::thread::sleep(Duration::from_millis(50));
                    continue;
                };
                let known = s.peer_addr().is_ok_and(|a| matches!(a, SocketAddr::V4(a) if near(*a.ip())));
                if !known || i.busy.fetch_add(1, SeqCst) >= MOST {
                    if known {
                        i.busy.fetch_sub(1, SeqCst);
                    }
                    continue;
                }
                let i = i.clone();
                thread("share page", move || {
                    let _ = i.answer(s);
                    i.busy.fetch_sub(1, SeqCst);
                });
            }
        });
        Ok(Share { inner, port })
    }
    /// What the phone has to open, if this computer is in a net.
    pub fn address(&self) -> Option<String> {
        self.inner.address(self.port)
    }
    /// Find out where it is by now; the answer comes as an event.
    pub fn look(&self) {
        let (i, port) = (self.inner.clone(), self.port);
        thread("share place", move || {
            (i.post)(Event::Place(i.address(port), public()));
        });
    }
    fn change(&self, f: impl FnOnce(&mut Things)) {
        let mut t = self.inner.things.lock().unwrap();
        f(&mut t);
        t.version += 1;
        drop(t);
        self.inner.news.notify_all();
    }
    /// Lay files out for the phone. Folders are left out. Returns what is there now.
    pub fn offer(&self, files: &[String]) -> Vec<Offer> {
        self.change(|t| {
            for f in files {
                let Some(size) = std::fs::metadata(f).ok().filter(|m| m.is_file()).map(|m| m.len()) else { continue };
                t.offers.retain(|o| o.path != *f);
                t.next += 1;
                t.offers.insert(0, Offer { id: t.next, path: f.clone(), size });
            }
        });
        self.offers()
    }
    pub fn offers(&self) -> Vec<Offer> {
        self.inner.things.lock().unwrap().offers.clone()
    }
    pub fn take_back(&self, id: Option<u32>) {
        self.change(|t| t.offers.retain(|o| id.is_some_and(|i| o.id != i)));
    }
    pub fn text(&self, s: Option<String>) {
        self.change(|t| t.text = s);
    }
}
impl Drop for Share {
    fn drop(&mut self) {
        self.inner.stop.store(true, SeqCst);
        self.inner.news.notify_all();
        // The one who waits for visitors gets a last one.
        let _ = TcpStream::connect_timeout(&(Ipv4Addr::LOCALHOST, self.port).into(), Duration::from_secs(1));
    }
}

const SAFE: &str = "Cache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\nConnection: close\r\n";
fn say(s: &mut TcpStream, code: &str, more: &str, body: &[u8]) -> Result<()> {
    write!(s, "HTTP/1.1 {code}\r\n{SAFE}{more}Content-Length: {}\r\n\r\n", body.len())?;
    s.write_all(body)
}
fn closed() -> Error {
    Error::from(std::io::ErrorKind::UnexpectedEof)
}
/// The head of the request, and what of the rest came with it.
fn head(s: &mut TcpStream) -> Result<(String, Vec<u8>)> {
    let end = Instant::now() + Duration::from_secs(10);
    let mut b: Vec<u8> = vec![];
    loop {
        let mut part = [0u8; 4096];
        let n = s.read(&mut part)?;
        if n == 0 || b.len() + n > HEAD || Instant::now() > end {
            return Err(closed());
        }
        let from = b.len().saturating_sub(3);
        b.extend_from_slice(&part[..n]);
        if let Some(at) = b[from..].windows(4).position(|w| w == b"\r\n\r\n") {
            let rest = b.split_off(from + at + 4);
            b.truncate(from + at);
            return Ok((String::from_utf8_lossy(&b).into_owned(), rest));
        }
    }
}

impl Inner {
    fn address(&self, port: u16) -> Option<String> {
        here().map(|a| format!("http://{a}:{port}/{}/", self.key))
    }
    fn answer(&self, mut s: TcpStream) -> Result<()> {
        s.set_read_timeout(Some(Duration::from_secs(20)))?;
        s.set_write_timeout(Some(Duration::from_secs(20)))?;
        let (h, rest) = head(&mut s)?;
        let Some(a) = read(&h, &self.key) else { return say(&mut s, "404 Not Found", "", b"") };
        let id = || a.what.strip_prefix("file/").and_then(|i| i.parse::<u32>().ok());
        match (a.how.as_str(), a.what.as_str()) {
            ("GET", "") => {
                let how = "Content-Type: text/html; charset=utf-8\r\nContent-Security-Policy: default-src 'self'; style-src 'unsafe-inline'; script-src 'unsafe-inline'; frame-ancestors 'none'\r\n";
                say(&mut s, "200 OK", how, page(&self.computer).as_bytes())
            }
            ("GET", "icon.png") => say(&mut s, "200 OK", "Content-Type: image/png\r\n", self.icon),
            ("GET", "state") => {
                (self.post)(Event::Seen);
                let known = a.get("v").parse().unwrap_or(0);
                let t = self.things.lock().unwrap();
                let (t, _) = self.news.wait_timeout_while(t, WAIT, |t| t.version == known && known != 0 && !self.stop.load(SeqCst)).unwrap();
                let j = list(t.version.max(1), &t.offers, t.text.is_some());
                drop(t);
                say(&mut s, "200 OK", "Content-Type: application/json\r\n", j.as_bytes())
            }
            ("GET", "text") => {
                let t = self.things.lock().unwrap().text.clone().unwrap_or_default();
                say(&mut s, "200 OK", "Content-Type: text/plain; charset=utf-8\r\n", t.as_bytes())
            }
            ("GET", _) if id().is_some() => {
                let Some(o) = self.things.lock().unwrap().offers.iter().find(|o| Some(o.id) == id()).cloned() else { return say(&mut s, "404 Not Found", "", b"") };
                let Ok(f) = File::open(&o.path) else { return say(&mut s, "404 Not Found", "", b"") };
                let o = Offer { size: f.metadata()?.len(), ..o };
                write!(s, "HTTP/1.1 200 OK\r\n{SAFE}{}\r\n\r\n", heading(&o))?;
                if copy(&mut f.take(o.size), &mut s, &self.stop)? == o.size {
                    (self.post)(Event::Fetched(o.id));
                }
                Ok(())
            }
            ("POST", "text") => {
                let Some(n) = a.length.filter(|n| *n <= TEXT) else { return say(&mut s, "413 Too Large", "", b"") };
                let mut b = vec![];
                self.rest(&mut s, &a, rest, n, &mut b)?;
                (self.post)(Event::Text(String::from_utf8_lossy(&b).into_owned()));
                say(&mut s, "200 OK", "", b"")
            }
            ("PUT", "up") => {
                let Some(n) = a.length else { return say(&mut s, "411 Length Required", "", b"") };
                let name = name(a.get("name"));
                let (part, mut f) = self.free(&name, ".partial")?;
                let got = self.rest(&mut s, &a, rest, n, &mut f).and_then(|_| f.sync_all());
                drop(f);
                // Windows treats it as what comes from elsewhere, like a browser would.
                let _ = std::fs::write(format!("{}:Zone.Identifier", part.display()), "[ZoneTransfer]\r\nZoneId=3\r\n");
                // Its name is taken by an empty file first, so that nothing gets replaced.
                match got.and_then(|_| self.free(&name, "")).and_then(|(path, _)| std::fs::rename(&part, &path).map(|_| path)) {
                    Ok(path) => {
                        (self.post)(Event::Came(path.to_string_lossy().into_owned()));
                        say(&mut s, "200 OK", "", b"")
                    }
                    Err(e) => {
                        let _ = std::fs::remove_file(&part);
                        say(&mut s, "500 Failed", "", b"")?;
                        Err(e)
                    }
                }
            }
            _ => say(&mut s, "404 Not Found", "", b""),
        }
    }
    /// The body of a request: all of it, or an error.
    fn rest(&self, s: &mut TcpStream, a: &Ask, first: Vec<u8>, n: u64, to: &mut impl Write) -> Result<()> {
        if a.waits {
            s.write_all(b"HTTP/1.1 100 Continue\r\n\r\n")?;
        }
        let mut from = (&first[..]).chain(s).take(n);
        if copy(&mut from, to, &self.stop)? == n {
            Ok(())
        } else {
            Err(closed())
        }
    }
    /// A new file under a name that is still free.
    fn free(&self, name: &str, end: &str) -> Result<(PathBuf, File)> {
        std::fs::create_dir_all(&self.dir)?;
        for i in 1..1000 {
            let path = self.dir.join(if i == 1 { name.to_string() } else { again(name, i) } + end);
            match File::create_new(&path) {
                Ok(f) => return Ok((path, f)),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(e),
            }
        }
        Err(Error::other("no free name"))
    }
}
fn copy(from: &mut impl Read, to: &mut impl Write, stop: &AtomicBool) -> Result<u64> {
    let mut b = vec![0u8; 256 << 10];
    let mut all = 0;
    loop {
        if stop.load(SeqCst) {
            return Err(closed());
        }
        let n = match from.read(&mut b) {
            Ok(0) => return Ok(all),
            Ok(n) => n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        };
        to.write_all(&b[..n])?;
        all += n as u64;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::channel;

    fn ask(port: u16, what: &str) -> (String, Vec<u8>) {
        let mut s = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap();
        s.write_all(what.as_bytes()).unwrap();
        let mut b = vec![];
        let _ = s.read_to_end(&mut b);
        let at = b.windows(4).position(|w| w == b"\r\n\r\n").unwrap_or(b.len());
        (String::from_utf8_lossy(&b[..at]).into_owned(), b.get(at + 4..).unwrap_or_default().to_vec())
    }
    #[test]
    fn there_and_back() {
        let dir = std::env::temp_dir().join(format!("rancor-share-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let (tx, rx) = channel();
        let tx = Mutex::new(tx);
        let key = secret();
        assert!(key.len() == 24 && key != secret());
        let s = Share::start(&key, "PC", &dir, b"icon", false, Arc::new(move |e| tx.lock().unwrap().send(e).unwrap())).unwrap();
        let get = |p: &str| ask(s.port, &format!("GET /{key}/{p} HTTP/1.1\r\nHost: x\r\n\r\n"));

        assert!(get("").0.starts_with("HTTP/1.1 200") && String::from_utf8(get("").1).unwrap().contains("<h1>PC</h1>"));
        assert!(ask(s.port, "GET /wrong/ HTTP/1.1\r\n\r\n").0.starts_with("HTTP/1.1 404"));
        assert!(get("file/1").0.contains("404") && get("../x").0.contains("404"));

        // To the computer, twice under the same name.
        let put = |name: &str, body: &str, len: usize| ask(s.port, &format!("PUT /{key}/up?name={name} HTTP/1.1\r\nContent-Length: {len}\r\n\r\n{body}"));
        for want in ["a b.txt", "a b (2).txt"] {
            assert!(put("..%5Ca%20b.txt", "hello", 5).0.contains("200"));
            let Ok(Event::Came(p)) = rx.recv() else { panic!() };
            assert_eq!((Path::new(&p), std::fs::read_to_string(&p).unwrap().as_str()), (dir.join(want).as_path(), "hello"));
        }
        // One that breaks off leaves nothing behind.
        {
            let mut c = TcpStream::connect((Ipv4Addr::LOCALHOST, s.port)).unwrap();
            write!(c, "PUT /{key}/up?name=cut.txt HTTP/1.1\r\nContent-Length: 50\r\n\r\nhalf").unwrap();
            c.shutdown(std::net::Shutdown::Write).unwrap();
            let _ = c.read_to_end(&mut vec![]);
        }
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 2);

        // To the phone.
        let file = dir.join("a b.txt").to_string_lossy().into_owned();
        let all = s.offer(&[file, dir.to_string_lossy().into_owned(), "Z:\\nothing".into()]);
        assert_eq!((all.len(), all[0].name(), all[0].size), (1, "a b.txt", 5));
        let state = String::from_utf8(get("state?v=0").1).unwrap();
        assert!(state.contains("a b.txt"), "{state}");
        assert!(matches!(rx.recv(), Ok(Event::Seen)));
        let (h, b) = get(&format!("file/{}", all[0].id));
        assert!(h.contains("a b.txt") && b == b"hello");
        assert!(matches!(rx.recv(), Ok(Event::Fetched(1))));

        // A page that waits hears about news at once.
        let (port, k) = (s.port, key.clone());
        let v: u64 = state.split("\"v\":").nth(1).unwrap().split([',', '}']).next().unwrap().parse().unwrap();
        let t = std::thread::spawn(move || ask(port, &format!("GET /{k}/state?v={v} HTTP/1.1\r\n\r\n")));
        assert!(matches!(rx.recv(), Ok(Event::Seen)));
        let before = Instant::now();
        s.text(Some("żółw".into()));
        assert!(String::from_utf8(t.join().unwrap().1).unwrap().contains("\"text\":true") && before.elapsed() < Duration::from_secs(2));
        assert_eq!(get("text").1, "żółw".as_bytes());
        ask(s.port, &format!("POST /{key}/text HTTP/1.1\r\nContent-Length: 2\r\n\r\nhi"));
        assert!(matches!(rx.recv(), Ok(Event::Text(t)) if t == "hi"));

        let port = s.port;
        drop(s);
        std::thread::sleep(Duration::from_millis(200));
        assert!(TcpStream::connect_timeout(&(Ipv4Addr::LOCALHOST, port).into(), Duration::from_millis(500)).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }
    #[test]
    fn only_from_the_same_net() {
        for (a, yes) in [([192, 168, 1, 4], true), ([10, 0, 0, 2], true), ([172, 20, 0, 1], true), ([8, 8, 8, 8], false), ([172, 40, 0, 1], false)] {
            assert_eq!(near(Ipv4Addr::from(a)), yes);
        }
    }
}
