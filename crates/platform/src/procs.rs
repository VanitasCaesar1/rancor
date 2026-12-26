//! What is running and what it takes, for the activity monitor. One question to Windows answers for all processes.
use std::collections::HashMap;
use std::ffi::c_void;
use std::time::Instant;

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Program {
    /// Where it is, or only its name when Windows does not tell.
    pub exe: String,
    /// What it calls itself.
    pub name: String,
    pub pids: Vec<u32>,
    /// 0–1, of the whole computer.
    pub cpu: f32,
    /// What nobody else can use meanwhile.
    pub memory: u64,
    /// Bytes read and written per second.
    pub disk: f64,
    /// It runs for the computer too, not only for the user who is signed in.
    pub shared: bool,
}

#[link(name = "ntdll")]
unsafe extern "system" {
    fn NtQuerySystemInformation(class: i32, to: *mut c_void, len: u32, needed: *mut u32) -> i32;
}

#[derive(Default)]
struct Was {
    born: i64,
    time: i64,
    moved: u64,
    path: String,
}
#[derive(Default)]
pub struct Watcher {
    was: HashMap<u32, Was>,
    at: Option<Instant>,
    buffer: Vec<u64>,
    names: HashMap<String, String>,
    disks: Vec<(String, char)>,
}

/// Where the program of a process is. Unlike opening the process, this may be asked about everybody's.
fn image(pid: u32, disks: &mut Vec<(String, char)>) -> Option<String> {
    #[repr(C)]
    struct Ask {
        pid: usize,
        len: u16,
        max: u16,
        text: *mut u16,
    }
    let mut b = vec![0u16; 1024];
    let mut a = Ask { pid: pid as usize, len: 0, max: 2048, text: b.as_mut_ptr() };
    if unsafe { NtQuerySystemInformation(88, &mut a as *mut _ as _, size_of::<Ask>() as u32, std::ptr::null_mut()) } != 0 || a.len == 0 {
        return None;
    }
    // \Device\HarddiskVolume3\Windows\…
    let p = String::from_utf16_lossy(&b[..(a.len / 2) as usize]);
    if disks.is_empty() {
        *disks = devices();
    }
    disks.iter().find_map(|(d, l)| p.strip_prefix(d.as_str()).filter(|r| r.starts_with('\\')).map(|r| format!("{l}:{r}")))
}
fn devices() -> Vec<(String, char)> {
    use windows::core::HSTRING;
    use windows::Win32::Storage::FileSystem::QueryDosDeviceW;
    let mut b = [0u16; 512];
    let mut out = vec![];
    for l in 'A'..='Z' {
        if unsafe { QueryDosDeviceW(&HSTRING::from(format!("{l}:")), Some(&mut b)) } > 0 {
            out.push((crate::util::text(&b), l));
        }
    }
    out
}

/// One process as Windows lists it.
struct Raw {
    pid: u32,
    session: u32,
    born: i64,
    time: i64,
    memory: u64,
    moved: u64,
    name: String,
}
/// Goes through the list: each entry says how far it is to the next.
fn entries(b: &[u64], bytes: usize) -> Vec<Raw> {
    let base = b.as_ptr() as *const u8;
    let end = bytes.min(b.len() * 8);
    let mut out = vec![];
    let mut at = 0;
    while at + 256 <= end {
        // SAFETY: the 256 bytes of the entry are inside the buffer.
        let (n32, n64) = unsafe {
            let p = base.add(at);
            (move |o: usize| p.add(o).cast::<u32>().read_unaligned(), move |o: usize| p.add(o).cast::<u64>().read_unaligned())
        };
        let (len, text) = ((n32(56) & 0xffff) as usize, n64(64) as usize);
        let from = base as usize;
        let name = if text >= from && text + len <= from + end {
            let v: Vec<u16> = (0..len / 2).map(|i| unsafe { ((text + i * 2) as *const u16).read_unaligned() }).collect();
            String::from_utf16_lossy(&v)
        } else {
            String::new()
        };
        out.push(Raw { pid: n64(80) as u32, session: n32(100), born: n64(32) as i64, time: n64(40) as i64 + n64(48) as i64, memory: n64(8), moved: n64(232).wrapping_add(n64(240)), name });
        match n32(0) as usize {
            0 => break,
            n => at += n,
        }
    }
    out
}

impl Program {
    /// Windows would not be the same without it: it has no file of its own, or serves the whole computer.
    pub fn vital(&self) -> bool {
        let windows = std::env::var("SystemRoot").unwrap_or("C:\\Windows".into()).to_lowercase();
        !self.exe.contains('\\') || self.shared && self.exe.to_lowercase().starts_with(&windows)
    }
}

impl Watcher {
    /// Everything that runs, processes of one program added together. The second look is the first that knows
    /// how busy they are.
    pub fn look(&mut self) -> Vec<Program> {
        let mut need = 0u32;
        if self.buffer.is_empty() {
            self.buffer = vec![0; 1 << 16];
        }
        loop {
            let len = (self.buffer.len() * 8) as u32;
            match unsafe { NtQuerySystemInformation(5, self.buffer.as_mut_ptr() as _, len, &mut need) } {
                0 => break,
                // Too small. More may start in the meantime.
                -1073741820 if self.buffer.len() < 1 << 23 => self.buffer = vec![0; (need as usize / 8).max(self.buffer.len()) + (1 << 13)],
                _ => return vec![],
            }
        }
        let all = entries(&self.buffer, need as usize);
        let now = Instant::now();
        let since = self.at.replace(now).map(|t| (now - t).as_secs_f64().max(0.05));
        let cores = std::thread::available_parallelism().map_or(1, |n| n.get()) as f64;
        let mine = all.iter().find(|r| r.pid == std::process::id()).map_or(1, |r| r.session);
        let mut was = std::mem::take(&mut self.was);
        let mut out: Vec<Program> = vec![];
        let mut place: HashMap<String, usize> = HashMap::new();
        for r in all {
            // Number 0 is the processor doing nothing.
            if r.pid == 0 {
                continue;
            }
            let old = was.remove(&r.pid).filter(|w| w.born == r.born);
            let (mut cpu, mut disk) = (0.0, 0.0);
            if let (Some(o), Some(s)) = (&old, since) {
                cpu = (r.time - o.time).max(0) as f64 / 1e7 / s / cores;
                disk = r.moved.saturating_sub(o.moved) as f64 / s;
            }
            let path = old.map_or_else(|| image(r.pid, &mut self.disks).unwrap_or(r.name), |o| o.path);
            let i = *place.entry(path.to_lowercase()).or_insert_with(|| {
                let ask = || if path.contains('\\') { crate::wins::describe(&path) } else { path.trim_end_matches(".exe").to_string() };
                let name = self.names.entry(path.clone()).or_insert_with(ask).clone();
                out.push(Program { exe: path.clone(), name, ..Default::default() });
                out.len() - 1
            });
            let p = &mut out[i];
            p.pids.push(r.pid);
            p.cpu += cpu as f32;
            p.memory += r.memory;
            p.disk += disk;
            p.shared |= r.session != mine;
            self.was.insert(r.pid, Was { born: r.born, time: r.time, moved: r.moved, path });
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn finds_this_very_process() {
        let mut w = Watcher::default();
        w.look();
        let t = Instant::now();
        let mut n = 0u64;
        while t.elapsed().as_millis() < 300 {
            n = std::hint::black_box(n + 1);
        }
        let v = w.look();
        let me = std::process::id();
        let p = v.iter().find(|p| p.pids.contains(&me)).expect("in the list");
        assert!(p.exe.to_lowercase().ends_with(".exe") && p.exe.contains('\\'), "{}", p.exe);
        assert!(p.cpu > 0.01 && p.cpu < 1.05, "{}", p.cpu);
        assert!(p.memory > 200_000 && p.memory < 1 << 32, "{}", p.memory);
        assert!(!p.shared);
        assert!(v.len() > 10);
        assert!(v.iter().map(|p| p.cpu).sum::<f32>() < 1.2);
    }
}
