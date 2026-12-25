//! Notifications that other apps show.
use crate::sqlite::Db;
use crate::Post;
use rancor_core::toast::{face, Face};
use std::collections::HashSet;
use std::path::Path;
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::time::Duration;
use windows::core::*;
use windows::UI::Notifications::Management::*;
use windows::UI::Notifications::*;

#[derive(Clone, Debug, PartialEq)]
pub struct Note {
    pub id: u32,
    pub app: String,
    pub aumid: String,
    pub title: String,
    pub body: String,
    /// Seconds since 1970, UTC.
    pub at: i64,
    pub face: Option<Face>,
}
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// Windows does not let us read them.
    Denied,
    /// Everything there is, and which of it is new.
    All(Vec<Note>, Vec<u32>),
}
#[derive(Clone, Copy, Debug)]
pub enum Cmd {
    Look,
    Remove(u32),
    Clear,
}

fn read(n: &UserNotification) -> Result<Note> {
    // Windows does not say who sent it when the program was not installed as a package.
    let info = n.AppInfo().ok();
    let mut lines = vec![];
    for b in n.Notification()?.Visual()?.Bindings()? {
        for t in b.GetTextElements()? {
            let t = t.Text()?.to_string();
            if !t.trim().is_empty() {
                lines.push(t.trim().to_string());
            }
        }
    }
    let title = if lines.is_empty() { String::new() } else { lines.remove(0) };
    Ok(Note {
        id: n.Id()?,
        app: info.as_ref().and_then(|i| i.DisplayInfo().ok()?.DisplayName().ok()).map(|s| s.to_string()).unwrap_or_default(),
        aumid: info.and_then(|i| i.AppUserModelId().ok()).map(|s| s.to_string()).unwrap_or_default(),
        title,
        body: lines.join("\n"),
        at: n.CreationTime()?.UniversalTime / 10_000_000 - 11_644_473_600,
        face: None,
    })
}

/// The original text of these notifications, from the list Windows itself keeps. The official way in
/// leaves out their pictures, so those are looked up here; if that ever stops working, there are icons instead.
fn texts(ids: &[u32]) -> Vec<(u32, String)> {
    let Some(dir) = std::env::var_os("LOCALAPPDATA") else { return vec![] };
    let Some(db) = Db::open(&Path::new(&dir).join(r"Microsoft\Windows\Notifications\wpndatabase.db")) else { return vec![] };
    let one = |id: u32| db.rows(c"SELECT Payload FROM Notification WHERE Id = ?1 ORDER BY ArrivalTime DESC LIMIT 1", id as i64)?.pop()?.pop();
    ids.iter().filter_map(|id| Some((*id, one(*id).filter(|t| !t.is_empty())?))).collect()
}

/// When Windows' list was last written, and how long it is. Looking at that costs next to nothing; asking for the list wakes
/// up two other programs.
fn written() -> Option<[(std::time::SystemTime, u64); 2]> {
    let dir = Path::new(&std::env::var_os("LOCALAPPDATA")?).join(r"Microsoft\Windows\Notifications");
    let one = |n: &str| std::fs::File::open(dir.join(n)).and_then(|f| f.metadata()).and_then(|m| Ok((m.modified()?, m.len()))).ok();
    Some([one("wpndatabase.db")?, one("wpndatabase.db-wal")?])
}

pub fn start(post: Post<Event>) -> Sender<Cmd> {
    let (tx, rx) = channel();
    crate::util::thread("notifications", move || {
        let Ok(l) = UserNotificationListener::Current() else { return post(Event::Denied) };
        let allowed = |s: Result<UserNotificationListenerAccessStatus>| s.is_ok_and(|s| s == UserNotificationListenerAccessStatus::Allowed);
        if !allowed(l.GetAccessStatus()) && !allowed(l.RequestAccessAsync().and_then(|a| a.join())) {
            post(Event::Denied);
        }
        let mut last: Vec<Note> = vec![];
        let mut seen: Option<HashSet<u32>> = None;
        let (mut stamp, mut idle) = (None, 0);
        loop {
            // The change event only works for packaged apps, so look every now and then.
            // One look costs well under a millisecond when nothing changed.
            match rx.recv_timeout(Duration::from_millis(1500)) {
                Ok(Cmd::Remove(id)) => {
                    let _ = l.RemoveNotification(id);
                }
                Ok(Cmd::Clear) => {
                    let _ = l.ClearNotifications();
                }
                Ok(Cmd::Look) => {}
                Err(RecvTimeoutError::Timeout) => {
                    let now = written();
                    idle += 1;
                    // Now and then all the same, in case it is ever kept in another place.
                    if now.is_some() && now == stamp && idle < 20 {
                        continue;
                    }
                    (stamp, idle) = (now, 0);
                }
                Err(_) => break,
            }
            if !allowed(l.GetAccessStatus()) {
                continue;
            }
            let Ok(list) = l.GetNotificationsAsync(NotificationKinds::Toast).and_then(|a| a.join()) else { continue };
            let ids: Vec<u32> = (&list).into_iter().filter_map(|n| n.Id().ok()).collect();
            if seen.is_some() && ids.len() == last.len() && ids.iter().all(|i| last.iter().any(|n| n.id == *i)) {
                continue;
            }
            let mut now: Vec<Note> = list.into_iter().filter_map(|n| read(&n).ok()).filter(|n| !n.title.is_empty() || !n.body.is_empty()).collect();
            now.sort_by_key(|n| std::cmp::Reverse(n.at));
            // Only the new ones: a picture does not change afterwards.
            let mut fresh = vec![];
            for n in &mut now {
                match last.iter().find(|o| o.id == n.id) {
                    Some(old) => n.face = old.face.clone(),
                    None => fresh.push(n.id),
                }
            }
            if !fresh.is_empty() {
                for (id, xml) in texts(&fresh) {
                    if let Some(n) = now.iter_mut().find(|n| n.id == id) {
                        n.face = face(&xml);
                    }
                }
            }
            let ids: HashSet<u32> = now.iter().map(|n| n.id).collect();
            // What was there before we started is not news.
            let new = seen.as_ref().map_or(vec![], |s| ids.difference(s).copied().collect());
            seen = Some(ids);
            if now != last {
                last = now.clone();
                post(Event::All(now, new));
            }
        }
    });
    tx
}
