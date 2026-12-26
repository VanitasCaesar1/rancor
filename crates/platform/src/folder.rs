//! Folders: what is in them, what changes in them, and everything that can be done with files.
//! Copying, moving and deleting is left to the shell, which knows about the bin, about rights,
//! about names that are taken, and shows its own progress when something takes long.
use crate::util::{hwnd, thread, to_local};
use rancor_core::listing::{Item, Kind};
use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Ole::*;
use windows::Win32::System::SystemServices::{SFGAO_FOLDER, SFGAO_STREAM};
use windows::Win32::System::Threading::*;
use windows::Win32::System::IO::*;
use windows::Win32::UI::Shell::Common::ITEMIDLIST;

use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

fn secs(f: FILETIME) -> i64 {
    let t = (f.dwHighDateTime as i64) << 32 | f.dwLowDateTime as i64;
    if t == 0 {
        0
    } else {
        to_local(t / 10_000_000 - 11_644_473_600)
    }
}
fn join(dir: &str, name: &str) -> String {
    format!("{}\\{name}", dir.trim_end_matches('\\'))
}
/// Paths longer than Windows was made for need to say so.
fn long(p: &str) -> HSTRING {
    match p.strip_prefix(r"\\") {
        _ if p.len() < 240 || p.starts_with(r"\\?\") => p.into(),
        Some(share) => format!(r"\\?\UNC\{share}").into(),
        None => format!(r"\\?\{p}").into(),
    }
}

/// Everything in a folder, in no order. Nothing of the files themselves is read.
pub fn list(dir: &str) -> Result<Vec<Item>> {
    unsafe {
        let mut d = WIN32_FIND_DATAW::default();
        let h = match FindFirstFileExW(&long(&join(dir, "*")), FindExInfoBasic, &mut d as *mut _ as _, FindExSearchNameMatch, None, FIND_FIRST_EX_LARGE_FETCH) {
            Ok(h) => h,
            // The root of an empty disk has not even the two dots.
            Err(e) if e.code() == ERROR_FILE_NOT_FOUND.to_hresult() => return Ok(vec![]),
            Err(e) => return Err(e),
        };
        let mut out = vec![];
        loop {
            let name = crate::util::text(&d.cFileName);
            if name != "." && name != ".." {
                let has = |a: FILE_FLAGS_AND_ATTRIBUTES| d.dwFileAttributes & a.0 != 0;
                let folder = has(FILE_ATTRIBUTE_DIRECTORY);
                // Links to other places that old programs expect; nobody may look into them.
                let junk = has(FILE_ATTRIBUTE_SYSTEM) && has(FILE_ATTRIBUTE_HIDDEN);
                if !junk {
                    out.push(Item {
                        path: join(dir, &name),
                        kind: Kind::of(&name, folder),
                        size: if folder { 0 } else { (d.nFileSizeHigh as u64) << 32 | d.nFileSizeLow as u64 },
                        modified: secs(d.ftLastWriteTime),
                        added: secs(d.ftCreationTime),
                        hidden: has(FILE_ATTRIBUTE_HIDDEN) || name.starts_with('.'),
                        from: None,
                        name,
                    });
                }
            }
            if FindNextFileW(h, &mut d).is_err() {
                break;
            }
        }
        let _ = FindClose(h);
        Ok(out)
    }
}
/// One file or folder.
pub fn one(path: &str) -> Option<Item> {
    let m = std::fs::metadata(path).ok()?;
    let name = Path::new(path).file_name().map_or(path.to_string(), |n| n.to_string_lossy().into_owned());
    let secs = |t: std::io::Result<std::time::SystemTime>| t.ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| to_local(d.as_secs() as i64));
    let (modified, added) = (secs(m.modified()), secs(m.created()));
    Some(Item { kind: Kind::of(&name, m.is_dir()), size: if m.is_dir() { 0 } else { m.len() }, modified, added, hidden: false, from: None, path: path.into(), name })
}

const RECYCLE: GUID = GUID::from_u128(0x9b174b33_40ff_11d2_a27e_00c04fc30871);
/// What is in the bin, under the names it had.
pub fn bin() -> Result<Vec<Item>> {
    let mut out = vec![];
    in_bin(|i, path| unsafe {
        let two: IShellItem2 = i.cast()?;
        let name = binned(i, path)?;
        let folder = i.GetAttributes(SFGAO_FOLDER | SFGAO_STREAM).is_ok_and(|a| a.0 & (SFGAO_FOLDER | SFGAO_STREAM).0 == SFGAO_FOLDER.0);
        let from = two.GetString(&PROPERTYKEY { fmtid: RECYCLE, pid: 2 }).map(crate::util::take).ok();
        let when = two.GetFileTime(&PROPERTYKEY { fmtid: RECYCLE, pid: 3 }).map_or(0, secs);
        let size = two.GetUInt64(&windows::Win32::Storage::EnhancedStorage::PKEY_Size).unwrap_or(0);
        out.push(Item { kind: Kind::of(&name, folder), name, path: path.into(), size, modified: when, added: when, hidden: false, from });
        Ok(())
    })?;
    Ok(out)
}
/// The name something in the bin had. The shell leaves the extension out when Windows is told to hide those, so ask
/// the note that lies next to every deleted file first.
fn binned(i: &IShellItem, path: &str) -> Result<String> {
    let (dir, file) = split(path);
    let note = file.strip_prefix("$R").and_then(|rest| std::fs::read(join(&dir, &format!("$I{rest}"))).ok());
    match note.and_then(|n| noted(&n)) {
        Some(was) => Ok(split(&was).1),
        None => unsafe { i.GetDisplayName(SIGDN_PARENTRELATIVEEDITING).map(crate::util::take) },
    }
}
/// The path in such a note: a version, a size and a time of eight bytes each, then the text; since Windows 10 with its length before it.
fn noted(b: &[u8]) -> Option<String> {
    let text = match b.first_chunk().map(|v| u64::from_le_bytes(*v))? {
        1 => b.get(24..)?,
        2 => b.get(28..)?,
        _ => return None,
    };
    let wide: Vec<u16> = text.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|c| *c != 0).collect();
    String::from_utf16(&wide).ok().filter(|p| !split(p).1.is_empty())
}
fn in_bin(mut f: impl FnMut(&IShellItem, &str) -> Result<()>) -> Result<()> {
    unsafe {
        let bin: IShellItem = SHGetKnownFolderItem(&FOLDERID_RecycleBinFolder, KF_FLAG_DEFAULT, None)?;
        let all: IEnumShellItems = bin.BindToHandler(None, &BHID_EnumItems)?;
        loop {
            let mut one = [None];
            let mut n = 0;
            if all.Next(&mut one, Some(&mut n)).is_err() || n == 0 {
                return Ok(());
            }
            let Some(i) = one[0].take() else { return Ok(()) };
            let path = i.GetDisplayName(SIGDN_DESKTOPABSOLUTEPARSING).map(crate::util::take).unwrap_or_default();
            // Something odd in the bin is no reason to show nothing.
            let _ = f(&i, &path);
        }
    }
}

/// The folders every user has, wherever they were moved to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Known {
    Home,
    Desktop,
    Documents,
    Downloads,
    Pictures,
    Music,
    Videos,
    Screenshots,
}
pub fn known(k: Known) -> Option<String> {
    let id = match k {
        Known::Home => FOLDERID_Profile,
        Known::Desktop => FOLDERID_Desktop,
        Known::Documents => FOLDERID_Documents,
        Known::Downloads => FOLDERID_Downloads,
        Known::Pictures => FOLDERID_Pictures,
        Known::Music => FOLDERID_Music,
        Known::Videos => FOLDERID_Videos,
        Known::Screenshots => FOLDERID_Screenshots,
    };
    unsafe { SHGetKnownFolderPath(&id, KF_FLAG_DONT_VERIFY, None) }.ok().map(crate::util::take).filter(|p| !p.is_empty())
}
/// The number Windows gives a file, and that of its disk. It stays when the file is moved there or renamed.
pub fn identity(path: &str) -> Option<(u64, u64)> {
    unsafe {
        let share = FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE;
        let h = CreateFileW(&HSTRING::from(path), FILE_READ_ATTRIBUTES.0, share, None, OPEN_EXISTING, FILE_FLAG_BACKUP_SEMANTICS, None).ok()?;
        let mut i = BY_HANDLE_FILE_INFORMATION::default();
        let ok = GetFileInformationByHandle(h, &mut i).is_ok();
        let _ = CloseHandle(h);
        ok.then_some((i.dwVolumeSerialNumber as u64, (i.nFileIndexHigh as u64) << 32 | i.nFileIndexLow as u64))
    }
}
/// Where the file with this number is now. `near`: some path on the same disk.
pub fn whereabouts(id: (u64, u64), near: &str) -> Option<String> {
    unsafe {
        let root = near.get(..3).filter(|r| r.ends_with(":\\"))?;
        if identity(root)?.0 != id.0 {
            return None;
        }
        let share = FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE;
        let disk = CreateFileW(&HSTRING::from(root), FILE_READ_ATTRIBUTES.0, share, None, OPEN_EXISTING, FILE_FLAG_BACKUP_SEMANTICS, None).ok()?;
        let d = FILE_ID_DESCRIPTOR { dwSize: size_of::<FILE_ID_DESCRIPTOR>() as u32, Type: FileIdType, Anonymous: FILE_ID_DESCRIPTOR_0 { FileId: id.1 as i64 } };
        let h = OpenFileById(disk, &d, FILE_READ_ATTRIBUTES.0, share, None, FILE_FLAG_BACKUP_SEMANTICS);
        let _ = CloseHandle(disk);
        let h = h.ok()?;
        let mut b = [0u16; 1024];
        let n = GetFinalPathNameByHandleW(h, &mut b, FILE_NAME_NORMALIZED) as usize;
        let _ = CloseHandle(h);
        let p = String::from_utf16_lossy(b.get(..n).filter(|p| !p.is_empty())?);
        Some(p.strip_prefix(r"\\?\").unwrap_or(&p).to_string())
    }
}
/// Free space where a folder is.
pub fn free(dir: &str) -> Option<u64> {
    let mut n = 0;
    unsafe { GetDiskFreeSpaceExW(&HSTRING::from(dir), Some(&mut n), None, None) }.ok().map(|_| n)
}
/// How much there is in folders, and how many files. `go_on` is asked now and then.
pub fn weigh(paths: &[String], go_on: impl Fn(u64, u64) -> bool) -> Option<(u64, u64)> {
    let mut todo: Vec<String> = paths.to_vec();
    let (mut size, mut n) = (0, 0);
    while let Some(d) = todo.pop() {
        for i in list(&d).unwrap_or_default() {
            if i.folder() {
                // A link to a folder is not in this one.
                let a = unsafe { GetFileAttributesW(&long(&i.path)) };
                if a & FILE_ATTRIBUTE_REPARSE_POINT.0 == 0 {
                    todo.push(i.path);
                }
            } else {
                size += i.size;
                n += 1;
            }
        }
        if !go_on(size, n) {
            return None;
        }
    }
    Some((size, n))
}

/// Tells when something changes in a folder, until it is dropped.
pub struct Watch(Arc<Stop>);
struct Stop(HANDLE);
unsafe impl Send for Stop {}
unsafe impl Sync for Stop {}
impl Drop for Stop {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}
impl Drop for Watch {
    fn drop(&mut self) {
        unsafe {
            let _ = SetEvent(self.0 .0);
        }
    }
}
pub fn watch(dir: &str, changed: impl Fn() + Send + 'static) -> Option<Watch> {
    unsafe {
        let stop = Arc::new(Stop(CreateEventW(None, true, false, None).ok()?));
        let theirs = stop.clone();
        let dir = long(dir);
        thread("folder", move || {
            const LIST: u32 = 1;
            let share = FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE;
            let Ok(d) = CreateFileW(&dir, LIST, share, None, OPEN_EXISTING, FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OVERLAPPED, None) else { return };
            let Ok(ready) = CreateEventW(None, true, false, None) else {
                let _ = CloseHandle(d);
                return;
            };
            let mut buf = [0u32; 1024];
            let what = FILE_NOTIFY_CHANGE_FILE_NAME | FILE_NOTIFY_CHANGE_DIR_NAME | FILE_NOTIFY_CHANGE_SIZE | FILE_NOTIFY_CHANGE_LAST_WRITE;
            loop {
                let mut o = OVERLAPPED { hEvent: ready, ..Default::default() };
                let _ = ResetEvent(ready);
                if ReadDirectoryChangesW(d, buf.as_mut_ptr() as _, 4096, false, what, None, Some(&mut o), None).is_err() {
                    break;
                }
                let woke = WaitForMultipleObjects(&[theirs.0, ready], false, INFINITE);
                let mut n = 0;
                if woke != WAIT_EVENT(1) {
                    let _ = CancelIoEx(d, Some(&o));
                    let _ = GetOverlappedResult(d, &o, &mut n, true);
                    break;
                }
                if GetOverlappedResult(d, &o, &mut n, false).is_err() {
                    break;
                }
                changed();
                // A program that writes a file tells about it many times; one look is enough.
                if WaitForSingleObject(theirs.0, 160) == WAIT_OBJECT_0 {
                    break;
                }
            }
            let _ = CloseHandle(ready);
            let _ = CloseHandle(d);
        });
        Some(Watch(stop))
    }
}

/// Something to do with files.
#[derive(Clone, Debug, PartialEq)]
pub enum Job {
    /// Into a folder. Things that are there already get another name when they are copied beside themselves.
    Copy(Vec<String>, String),
    Move(Vec<String>, String),
    /// From where to where, whole paths.
    Put(Vec<(String, String)>),
    Rename(String, String),
    NewFolder(String, String),
    Bin(Vec<String>),
    /// For good; the shell asks first.
    Erase(Vec<String>),
    /// Back from the bin to where they were.
    Restore(Vec<String>),
    /// Into an archive with this path.
    Pack(Vec<String>, String),
    /// Out of an archive, into a new folder with this path.
    Unpack(String, String),
}
/// What came of it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Done {
    /// The things that are new here, to be chosen in the view.
    pub made: Vec<String>,
    /// What would put everything back.
    pub undo: Option<Job>,
    pub failed: bool,
}

#[derive(Default)]
struct Log {
    /// From where to where.
    pairs: Vec<(String, String)>,
    failed: bool,
}
#[implement(IFileOperationProgressSink)]
struct Sink(Rc<RefCell<Log>>);
fn path(i: Ref<IShellItem>) -> Option<String> {
    unsafe { i.as_ref()?.GetDisplayName(SIGDN_DESKTOPABSOLUTEPARSING).ok().map(crate::util::take) }
}
impl Sink_Impl {
    fn note(&self, from: Option<String>, r: HRESULT, new: Ref<IShellItem>) -> Result<()> {
        let mut l = self.0.borrow_mut();
        if r.is_err() {
            l.failed = true;
        } else if let Some(to) = path(new) {
            l.pairs.push((from.unwrap_or_default(), to));
        }
        Ok(())
    }
}
impl IFileOperationProgressSink_Impl for Sink_Impl {
    fn StartOperations(&self) -> Result<()> {
        Ok(())
    }
    fn FinishOperations(&self, _: HRESULT) -> Result<()> {
        Ok(())
    }
    fn PreRenameItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn PostRenameItem(&self, _: u32, i: Ref<IShellItem>, _: &PCWSTR, r: HRESULT, new: Ref<IShellItem>) -> Result<()> {
        self.note(path(i), r, new)
    }
    fn PreMoveItem(&self, _: u32, _: Ref<IShellItem>, _: Ref<IShellItem>, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn PostMoveItem(&self, _: u32, i: Ref<IShellItem>, _: Ref<IShellItem>, _: &PCWSTR, r: HRESULT, new: Ref<IShellItem>) -> Result<()> {
        self.note(path(i), r, new)
    }
    fn PreCopyItem(&self, _: u32, _: Ref<IShellItem>, _: Ref<IShellItem>, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn PostCopyItem(&self, _: u32, i: Ref<IShellItem>, _: Ref<IShellItem>, _: &PCWSTR, r: HRESULT, new: Ref<IShellItem>) -> Result<()> {
        self.note(path(i), r, new)
    }
    fn PreDeleteItem(&self, _: u32, _: Ref<IShellItem>) -> Result<()> {
        Ok(())
    }
    fn PostDeleteItem(&self, _: u32, i: Ref<IShellItem>, r: HRESULT, new: Ref<IShellItem>) -> Result<()> {
        self.note(path(i), r, new)
    }
    fn PreNewItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn PostNewItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR, _: &PCWSTR, _: u32, r: HRESULT, new: Ref<IShellItem>) -> Result<()> {
        self.note(None, r, new)
    }
    fn UpdateProgress(&self, _: u32, _: u32) -> Result<()> {
        Ok(())
    }
    fn ResetTimer(&self) -> Result<()> {
        Ok(())
    }
    fn PauseTimer(&self) -> Result<()> {
        Ok(())
    }
    fn ResumeTimer(&self) -> Result<()> {
        Ok(())
    }
}

fn item(p: &str) -> Result<IShellItem> {
    unsafe { SHCreateItemFromParsingName(&HSTRING::from(p), None) }
}
fn split(p: &str) -> (String, String) {
    let p = Path::new(p);
    (p.parent().map(|d| d.to_string_lossy().into_owned()).unwrap_or_default(), p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default())
}

/// Do it on a thread of its own and tell what came of it. Questions of the shell belong to `win`.
pub fn work(win: isize, job: Job, done: impl FnOnce(Done) + Send + 'static) {
    let run = move || unsafe {
        let ole = OleInitialize(None);
        let d = perform(win, &job).unwrap_or(Done { failed: true, ..Default::default() });
        done(d);
        if ole.is_ok() {
            OleUninitialize();
        }
    };
    let _ = std::thread::Builder::new().name("files".into()).spawn(run);
}
/// The calling thread needs to be a single-threaded apartment.
pub fn perform(win: isize, job: &Job) -> Result<Done> {
    unsafe {
        match job {
            Job::Pack(from, to) => return Ok(pack(from, to)),
            Job::Unpack(from, to) => return Ok(unpack(from, to)),
            Job::Restore(p) => return restore(win, p),
            _ => {}
        }
        let op: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL)?;
        let log = Rc::new(RefCell::new(Log::default()));
        op.Advise(&IFileOperationProgressSink::from(Sink(log.clone())))?;
        if win != 0 {
            op.SetOwnerWindow(hwnd(win))?;
        }
        // Creating a folder on the way or moving something to the bin is nothing to ask about.
        let mut flags = FOF_ALLOWUNDO | FOF_NOCONFIRMMKDIR;
        match job {
            Job::Copy(from, to) => {
                if from.iter().any(|f| split(f).0.eq_ignore_ascii_case(to.trim_end_matches('\\'))) {
                    flags |= FOF_RENAMEONCOLLISION;
                }
                let dir = item(to)?;
                for f in from {
                    op.CopyItem(&item(f)?, &dir, None, None)?;
                }
            }
            Job::Move(from, to) => {
                let dir = item(to)?;
                for f in from.iter().filter(|f| !split(f).0.eq_ignore_ascii_case(to.trim_end_matches('\\'))) {
                    op.MoveItem(&item(f)?, &dir, None, None)?;
                }
            }
            Job::Put(v) => {
                for (from, to) in v {
                    let (dir, name) = split(to);
                    op.MoveItem(&item(from)?, &item(&dir)?, &HSTRING::from(name), None)?;
                }
            }
            Job::Rename(p, name) => op.RenameItem(&item(p)?, &HSTRING::from(name), None)?,
            Job::NewFolder(dir, name) => op.NewItem(&item(dir)?, FILE_ATTRIBUTE_DIRECTORY.0, &HSTRING::from(name), None, None)?,
            Job::Bin(p) | Job::Erase(p) => {
                if matches!(job, Job::Erase(_)) {
                    flags &= !FOF_ALLOWUNDO;
                } else {
                    flags |= FOF_NOCONFIRMATION | FILEOPERATION_FLAGS(FOFX_RECYCLEONDELETE.0) | FOF_WANTNUKEWARNING;
                }
                for f in p {
                    op.DeleteItem(&item(f)?, None)?;
                }
            }
            Job::Pack(..) | Job::Unpack(..) | Job::Restore(_) => unreachable!(),
        }
        op.SetOperationFlags(flags)?;
        let r = op.PerformOperations();
        let gone = op.GetAnyOperationsAborted().is_ok_and(|b| b.as_bool());
        drop(op);
        let l = std::mem::take(&mut *log.borrow_mut());
        let all = |i: fn((String, String)) -> String| l.pairs.iter().cloned().map(i).collect::<Vec<_>>();
        let made = if matches!(job, Job::Bin(_) | Job::Erase(_)) { vec![] } else { all(|p| p.1) };
        let undo = match job {
            _ if l.pairs.is_empty() => None,
            Job::Copy(..) | Job::NewFolder(..) => Some(Job::Bin(all(|p| p.1))),
            Job::Move(..) | Job::Put(_) => Some(Job::Put(l.pairs.iter().map(|(a, b)| (b.clone(), a.clone())).collect())),
            Job::Rename(from, _) => Some(Job::Rename(l.pairs[0].1.clone(), split(from).1)),
            Job::Bin(_) => Some(Job::Restore(all(|p| p.1))),
            _ => None,
        };
        // Whoever pressed "Cancel" knows that nothing came of it.
        Ok(Done { made, undo, failed: (r.is_err() || l.failed) && !gone })
    }
}
fn restore(win: isize, want: &[String]) -> Result<Done> {
    let mut back = vec![];
    let mut ids: Vec<*mut ITEMIDLIST> = vec![];
    unsafe {
        in_bin(|i, p| {
            if want.iter().any(|w| w.eq_ignore_ascii_case(p)) {
                let two: IShellItem2 = i.cast()?;
                let dir = two.GetString(&PROPERTYKEY { fmtid: RECYCLE, pid: 2 }).map(crate::util::take)?;
                back.push(join(&dir, &binned(i, p)?));
                ids.push(SHGetIDListFromObject(i)?);
            }
            Ok(())
        })?;
        let r = with_ids(&ids, |a| {
            let m: IContextMenu = a.BindToHandler(None, &BHID_SFUIObject)?;
            verb_of(win, &m, "undelete")
        });
        ids.iter().for_each(|p| ILFree(Some(*p)));
        r?;
    }
    Ok(Done { failed: back.is_empty(), undo: (!back.is_empty()).then(|| Job::Bin(back.clone())), made: back })
}
/// Windows has had a program for archives for years; it knows more kinds than the shell.
fn tar(args: &[&str], names: &[String]) -> bool {
    use std::os::windows::process::CommandExt;
    let exe = std::env::var("SystemRoot").unwrap_or(r"C:\Windows".into()) + r"\System32\tar.exe";
    std::process::Command::new(exe).args(args).args(names).creation_flags(CREATE_NO_WINDOW.0).status().is_ok_and(|s| s.success())
}
fn pack(from: &[String], to: &str) -> Done {
    let Some(dir) = from.first().map(|f| split(f).0) else { return Done::default() };
    // A name that begins with `@` or `-` would mean something else.
    let names: Vec<String> = from.iter().map(|f| format!("./{}", split(f).1)).collect();
    let ok = !Path::new(to).exists() && tar(&["-a", "-c", "-f", to, "-C", &dir], &names);
    if !ok {
        let _ = std::fs::remove_file(to);
        return Done { failed: true, ..Default::default() };
    }
    Done { made: vec![to.into()], undo: Some(Job::Bin(vec![to.into()])), failed: false }
}
fn unpack(from: &str, to: &str) -> Done {
    // The folder is new, so nothing that is there can be written over, and nothing gets out of it:
    // without `-P` the program refuses names that lead elsewhere.
    let ok = std::fs::create_dir(to).is_ok() && tar(&["-x", "-f", from, "-C", to], &[]);
    let empty = std::fs::read_dir(to).map_or(true, |mut d| d.next().is_none());
    if !ok && empty {
        let _ = std::fs::remove_dir(to);
        return Done { failed: true, ..Default::default() };
    }
    Done { made: vec![to.into()], undo: Some(Job::Bin(vec![to.into()])), failed: !ok }
}

unsafe fn with_ids<T>(ids: &[*mut ITEMIDLIST], f: impl FnOnce(&IShellItemArray) -> Result<T>) -> Result<T> {
    unsafe {
        let v: Vec<_> = ids.iter().map(|p| *p as *const ITEMIDLIST).collect();
        if v.is_empty() {
            return Err(E_FAIL.into());
        }
        f(&SHCreateShellItemArrayFromIDLists(&v)?)
    }
}
unsafe fn with<T>(paths: &[String], f: impl FnOnce(&IShellItemArray) -> Result<T>) -> Result<T> {
    unsafe {
        let ids: Vec<_> = paths.iter().map(|p| ILCreateFromPathW(&HSTRING::from(p.as_str()))).filter(|p| !p.is_null()).collect();
        let r = with_ids(&ids, f);
        ids.iter().for_each(|p| ILFree(Some(*p)));
        r
    }
}
/// The menu Windows would show for these.
pub(crate) fn with_menu(paths: &[String]) -> Result<IContextMenu> {
    unsafe { with(paths, |a| a.BindToHandler(None, &BHID_SFUIObject)) }
}
/// The same object Explorer would drag, so that every program knows what to do with it.
pub fn data(paths: &[String]) -> Result<IDataObject> {
    unsafe { with(paths, |a| a.BindToHandler(None, &BHID_DataObject)) }
}

unsafe fn verb_of(win: isize, m: &IContextMenu, verb: &str) -> Result<()> {
    unsafe {
        let menu = CreatePopupMenu()?;
        let r = m.QueryContextMenu(menu, 0, 1, 0x7fff, CMF_NORMAL).ok().and_then(|_| {
            let name = std::ffi::CString::new(verb).unwrap_or_default();
            let i = CMINVOKECOMMANDINFO {
                cbSize: size_of::<CMINVOKECOMMANDINFO>() as u32,
                fMask: SEE_MASK_NOASYNC,
                hwnd: hwnd(win),
                lpVerb: PCSTR(name.as_ptr() as _),
                nShow: SW_SHOWNORMAL.0,
                ..Default::default()
            };
            m.InvokeCommand(&i)
        });
        let _ = DestroyMenu(menu);
        r
    }
}
/// What the shell calls `properties`, `openas` and so on. The calling thread has to go on reading its messages.
pub fn verb(win: isize, paths: &[String], verb: &str) -> bool {
    unsafe { with(paths, |a| verb_of(win, &a.BindToHandler(None, &BHID_SFUIObject)?, verb)) }.is_ok()
}

thread_local! {
    /// The menu that is open; some of its entries draw themselves.
    static OPEN: RefCell<Option<IContextMenu3>> = const { RefCell::new(None) };
}
/// Windows' own menu for some files, at a point of the screen. Comes back when it is closed.
pub fn menu(win: isize, paths: &[String], x: i32, y: i32) -> bool {
    unsafe {
        with(paths, |a| {
            let m: IContextMenu = a.BindToHandler(None, &BHID_SFUIObject)?;
            let menu = CreatePopupMenu()?;
            m.QueryContextMenu(menu, 0, 1, 0x7fff, CMF_NORMAL | CMF_EXPLORE).ok()?;
            OPEN.replace(m.cast().ok());
            let id = TrackPopupMenuEx(menu, (TPM_RETURNCMD | TPM_RIGHTBUTTON).0, x, y, hwnd(win), None);
            OPEN.replace(None);
            let r = if id.0 > 0 {
                let i = CMINVOKECOMMANDINFO { cbSize: size_of::<CMINVOKECOMMANDINFO>() as u32, hwnd: hwnd(win), lpVerb: PCSTR((id.0 - 1) as usize as _), nShow: SW_SHOWNORMAL.0, ..Default::default() };
                m.InvokeCommand(&i)
            } else {
                Ok(())
            };
            let _ = DestroyMenu(menu);
            r
        })
    }
    .is_ok()
}
/// Give a message of the window to the menu that is open.
pub fn menu_message(m: u32, w: WPARAM, l: LPARAM) -> Option<LRESULT> {
    if !matches!(m, WM_INITMENUPOPUP | WM_DRAWITEM | WM_MEASUREITEM | WM_MENUCHAR) {
        return None;
    }
    let menu = OPEN.with_borrow(|o| o.clone())?;
    let mut r = LRESULT(0);
    unsafe { menu.HandleMenuMsg2(m, w, l, Some(&mut r)) }.ok().map(|_| r)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn place() -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("rancor-folder-{}-{:?}", std::process::id(), std::thread::current().id()).replace(['(', ')'], ""));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        // By its full name: the temporary folder may be given by a short one, and Windows answers with the full.
        std::fs::canonicalize(&d).unwrap().to_string_lossy().trim_start_matches(r"\\?\").into()
    }
    fn names(d: &Path) -> Vec<String> {
        let mut v: Vec<_> = list(&d.to_string_lossy()).unwrap().into_iter().map(|i| i.name).collect();
        v.sort();
        v
    }
    #[test]
    fn notes_of_the_bin_keep_the_whole_name() {
        let wide = |s: &str| s.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect::<Vec<u8>>();
        let new = [&2u64.to_le_bytes()[..], &[7; 16], &11u32.to_le_bytes(), &wide(r"C:\x\ą.txt")].concat();
        assert_eq!(noted(&new).as_deref(), Some(r"C:\x\ą.txt"));
        let old = [&1u64.to_le_bytes()[..], &[7; 16], &wide(r"C:\a.txt.txt"), &[0; 90]].concat();
        assert_eq!(noted(&old).as_deref(), Some(r"C:\a.txt.txt"));
        for rubbish in [&[][..], &new[..20], &new[..28], &[9; 60]] {
            assert_eq!(noted(rubbish), None);
        }
    }
    #[test]
    fn there_and_back_again() {
        unsafe { OleInitialize(None).unwrap() };
        let d = place();
        let s = |n: &str| d.join(n).to_string_lossy().into_owned();
        std::fs::write(d.join("a.txt"), "one").unwrap();
        std::fs::write(d.join("@odd.txt"), "two").unwrap();
        let root = d.to_string_lossy().into_owned();
        let run = |j: Job| {
            let r = perform(0, &j).unwrap();
            assert!(!r.failed, "{j:?} {r:?}");
            r
        };

        let new = run(Job::NewFolder(root.clone(), "sub".into()));
        assert_eq!(new.made, [s("sub")]);
        let copy = run(Job::Copy(vec![s("a.txt")], s("sub")));
        assert_eq!(copy.made, [s(r"sub\a.txt")]);
        assert_eq!(copy.undo, Some(Job::Bin(vec![s(r"sub\a.txt")])));
        // A copy beside itself gets a name of its own.
        let twin = run(Job::Copy(vec![s("a.txt")], root.clone()));
        assert_eq!(names(&d).len(), 4, "{twin:?}");
        std::fs::remove_file(&twin.made[0]).unwrap();

        let named = run(Job::Rename(s("a.txt"), "ą.txt".into()));
        assert_eq!(named.made, [s("ą.txt")]);
        run(named.undo.unwrap());
        assert_eq!(names(&d), ["@odd.txt", "a.txt", "sub"]);

        let moved = run(Job::Move(vec![s("@odd.txt")], s("sub")));
        assert_eq!(names(&d.join("sub")), ["@odd.txt", "a.txt"]);
        run(moved.undo.unwrap());
        assert_eq!(names(&d), ["@odd.txt", "a.txt", "sub"]);

        let zip = run(Job::Pack(vec![s("@odd.txt"), s("sub")], s("x.zip")));
        assert_eq!(zip.made, [s("x.zip")]);
        run(Job::Unpack(s("x.zip"), s("out")));
        assert_eq!(names(&d.join("out")), ["@odd.txt", "sub"]);
        assert_eq!(weigh(&[s("out")], |_, _| true), Some((6, 2)));
        assert!(perform(0, &Job::Pack(vec![s("a.txt")], s("x.zip"))).unwrap().failed);

        // Only what this test has made goes to the bin, and it comes out again.
        let gone = run(Job::Bin(vec![s("a.txt")]));
        assert!(!names(&d).contains(&"a.txt".into()));
        let there = bin().unwrap();
        let Some(Job::Restore(at)) = &gone.undo else { panic!("{gone:?}") };
        let i = there.iter().find(|i| i.path.eq_ignore_ascii_case(&at[0])).expect("in the bin");
        assert_eq!((i.name.as_str(), i.from.as_deref()), ("a.txt", Some(root.as_str())));
        assert_eq!(run(gone.undo.unwrap()).made, [s("a.txt")]);
        assert_eq!(std::fs::read_to_string(d.join("a.txt")).unwrap(), "one");
        std::fs::remove_dir_all(&d).unwrap();
    }
    #[test]
    fn found_again_by_its_number() {
        let d = place();
        let (a, b) = (d.join("one ü.txt"), d.join("two.txt"));
        std::fs::write(&a, "x").unwrap();
        let id = identity(&a.to_string_lossy()).unwrap();
        std::fs::rename(&a, &b).unwrap();
        let there = whereabouts(id, &a.to_string_lossy()).unwrap();
        assert!(there.to_lowercase().ends_with(r"\two.txt"), "{there}");
        assert_eq!(identity(&there), Some(id));
        std::fs::remove_dir_all(&d).unwrap();
        assert_eq!(whereabouts(id, &a.to_string_lossy()), None);
    }
    #[test]
    fn changes_are_noticed() {
        let d = place();
        let (tx, rx) = std::sync::mpsc::channel();
        let w = watch(&d.to_string_lossy(), move || {
            let _ = tx.send(());
        })
        .unwrap();
        std::thread::sleep(std::time::Duration::from_millis(200));
        std::fs::write(d.join("new"), "").unwrap();
        rx.recv_timeout(std::time::Duration::from_secs(5)).unwrap();
        drop(w);
        // The thread lets go of the folder and of the channel.
        while rx.recv_timeout(std::time::Duration::from_secs(5)).is_ok() {}
        std::fs::remove_dir_all(&d).unwrap();
        assert!(list(&d.to_string_lossy()).is_err());
    }
}
