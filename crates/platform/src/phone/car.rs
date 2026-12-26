//! The connection a car would have: messages and contacts. Only while something is wanted from it.
use super::{Event, Shut};
use crate::Post;
use rancor_core::phone::{map, obex, vcard};
use std::io::{Error, Result};
use std::net::TcpStream;
use std::os::windows::io::{FromRawSocket, RawSocket};
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::time::Duration;
use windows::core::GUID;
use windows::Win32::Devices::Bluetooth::{AF_BTH, BTHPROTO_RFCOMM, SOCKADDR_BTH, SOL_RFCOMM, SO_BTH_ENCRYPT};
use windows::Win32::Networking::WinSock::*;

pub enum Job {
    Messages,
    Text(String),
    Send { to: String, text: String },
    Contacts,
}
impl Job {
    pub fn fail(&self, post: &Post<Event>, s: Shut) {
        match self {
            Job::Messages => post(Event::Messages(Err(s))),
            Job::Send { .. } => post(Event::Sent(Err(s))),
            Job::Contacts => post(Event::Contacts(Err(s))),
            Job::Text(_) => {}
        }
    }
}

type Client = obex::Client<TcpStream>;
const fn short(id: u32) -> GUID {
    GUID::from_u128(((id as u128) << 96) | 0x0000_1000_8000_0080_5f9b_34fb)
}
/// Where its messages are, and its contacts.
const MESSAGES: GUID = short(0x1132);
const CONTACTS: GUID = short(0x112f);
const REST: Duration = Duration::from_secs(60);

pub struct Car(Sender<Job>);
impl Car {
    pub fn start(address: u64, post: Post<Event>) -> Self {
        let (tx, rx) = channel();
        crate::util::thread("phone car", move || {
            let mut open: Option<Client> = None;
            loop {
                let job = if open.is_some() { rx.recv_timeout(REST) } else { rx.recv().map_err(|_| RecvTimeoutError::Disconnected) };
                let job = match job {
                    Ok(j) => j,
                    Err(RecvTimeoutError::Timeout) => {
                        open.take().unwrap().close();
                        continue;
                    }
                    Err(_) => break,
                };
                let was = open.is_some();
                let mut r = run(address, &job, &mut open);
                // The phone may have closed it since the last time. A message is never sent twice.
                if was && !matches!(job, Job::Send { .. }) && r.as_ref().is_err_and(|e| !obex::refused(e)) {
                    open = None;
                    r = run(address, &job, &mut open);
                }
                match r {
                    Ok(e) => post(e),
                    Err(e) => {
                        open = None;
                        job.fail(&post, why(&e));
                    }
                }
            }
            if let Some(c) = open {
                c.close();
            }
        });
        Car(tx)
    }
    pub fn send(&self, j: Job) {
        let _ = self.0.send(j);
    }
}
fn why(e: &Error) -> Shut {
    // Not there: the net, the host, or no answer from it.
    match e.raw_os_error() {
        Some(10050 | 10051 | 10053 | 10054 | 10060 | 10064 | 10065) => Shut::Away,
        _ => Shut::Closed,
    }
}
fn run(address: u64, job: &Job, open: &mut Option<Client>) -> Result<Event> {
    if let Job::Contacts = job {
        let mut c = Client::connect(dial(address, CONTACTS)?, &vcard::TARGET)?;
        let all = vcard::all(&mut c);
        c.close();
        return Ok(Event::Contacts(Ok(all?)));
    }
    if open.is_none() {
        let mut c = Client::connect(dial(address, MESSAGES)?, &map::TARGET)?;
        c.go(&["telecom", "msg"])?;
        *open = Some(c);
    }
    let c = open.as_mut().unwrap();
    Ok(match job {
        Job::Messages => {
            let mut all = map::list(c, "inbox", 100)?;
            // Not every phone shows what was sent.
            match map::list(c, "sent", 100) {
                Ok(s) => all.extend(s),
                Err(e) if obex::refused(&e) => {}
                Err(e) => return Err(e),
            }
            Event::Messages(Ok(all))
        }
        Job::Text(h) => Event::Text(h.clone(), map::text(c, h)?),
        Job::Send { to, text } => {
            map::send(c, to, text)?;
            Event::Sent(Ok(()))
        }
        Job::Contacts => unreachable!(),
    })
}
/// Windows asks the phone where the service is.
fn dial(address: u64, service: GUID) -> Result<TcpStream> {
    unsafe {
        // Once is enough; std does the same for itself, but only when it opens something.
        static START: std::sync::Once = std::sync::Once::new();
        START.call_once(|| {
            WSAStartup(0x0202, &mut WSADATA::default());
        });
        let s = socket(AF_BTH as i32, SOCK_STREAM, BTHPROTO_RFCOMM as i32).map_err(|e| Error::from_raw_os_error(e.code().0 & 0xffff))?;
        // From here on it closes itself. For reading, writing and waiting it is a stream like any other.
        let io = TcpStream::from_raw_socket(s.0 as RawSocket);
        setsockopt(s, SOL_RFCOMM as i32, SO_BTH_ENCRYPT as i32, Some(&1u32.to_ne_bytes()));
        let to = SOCKADDR_BTH { addressFamily: AF_BTH, btAddr: address, serviceClassId: service, port: 0 };
        if connect(s, (&raw const to).cast(), size_of::<SOCKADDR_BTH>() as i32) != 0 {
            return Err(Error::last_os_error());
        }
        io.set_read_timeout(Some(Duration::from_secs(15)))?;
        io.set_write_timeout(Some(Duration::from_secs(15)))?;
        Ok(io)
    }
}
