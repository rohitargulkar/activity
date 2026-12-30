//! What fills the disk, and cleaning it up.
//!
//! Only what programs make again by themselves can be deleted here: caches, build files, old
//! temporary files. What is yours is only shown. Links to other folders are never followed, and
//! every folder is checked again right before something in it is deleted.

use std::collections::HashMap;
use std::fs::Metadata;
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
use windows::Win32::UI::Shell::{SHEmptyRecycleBinW, SHERB_NOCONFIRMATION, SHERB_NOPROGRESSUI, SHERB_NOSOUND, SHQUERYRBINFO, SHQueryRecycleBinW};
use windows::core::HSTRING;

use crate::kinds::Safe;
use crate::sample;

const LINK: u32 = 0x400;
const MB: u64 = 1 << 20;
/// Temporary files are left alone for so long after their last change.
const REST: Duration = Duration::from_secs(48 * 3600);
/// Never cleaned, whatever else is asked.
const YOURS: [&str; 6] = ["backups", "my files", "onedrive", "documents", "desktop", "pictures"];

/// What can be done about a place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum How {
    /// Delete what is in it.
    Empty,
    /// Delete what nobody has changed for two days.
    Old,
    /// Delete what a Rust build leaves, but not the finished programs.
    Build,
    /// Empty the Recycle Bin.
    Bin,
    /// Only open it in Explorer.
    Show,
    /// Open the list of apps in Settings.
    Apps,
    Nothing,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    pub id: String,
    pub name: String,
    pub about: String,
    pub what: String,
    pub why: String,
    pub safe: Safe,
    pub how: How,
    pub roots: Vec<PathBuf>,
    /// Programs that must not run while it is cleaned, and what to say if one does.
    pub busy: (&'static [&'static str], &'static str),
    pub bytes: u64,
    pub files: u64,
    pub cleaning: bool,
}

impl Place {
    pub fn cleans(&self) -> bool {
        matches!(self.how, How::Empty | How::Old | How::Build | How::Bin)
    }
}

/// Everything the window shows about the disk.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Store {
    pub total: u64,
    pub free: u64,
    pub places: Vec<Place>,
    pub looking: bool,
    /// What came of the last cleaning.
    pub said: String,
}

impl Store {
    /// What can go without a second thought.
    pub fn easy(&self) -> impl Iterator<Item = &Place> {
        self.places.iter().filter(|p| p.safe == Safe::Yes && p.cleans() && p.bytes > 0)
    }
}

pub enum Job {
    Look,
    Clean(Vec<String>),
}

/// Where things are. A test has a made-up user folder, so it can never reach the real one.
pub struct Home {
    user: PathBuf,
    local: PathBuf,
    temp: PathBuf,
    real: bool,
}

impl Home {
    pub fn new() -> Option<Home> {
        if let Some(test) = std::env::var_os("ACTIVITY_HOME") {
            return Some(Home::at(PathBuf::from(test).join("pc")));
        }
        let get = |name: &str| std::env::var_os(name).map(PathBuf::from);
        let local = get("LOCALAPPDATA")?;
        Some(Home { user: get("USERPROFILE")?, temp: local.join("Temp"), local, real: true })
    }

    fn at(user: PathBuf) -> Home {
        let local = user.join(r"AppData\Local");
        Home { temp: local.join("Temp"), local, user, real: false }
    }

    /// Whether something in this folder may be deleted at all.
    fn allows(&self, root: &Path) -> bool {
        let Ok(inside) = root.strip_prefix(&self.user) else { return false };
        let parts: Vec<String> = inside.components().map(|p| p.as_os_str().to_string_lossy().to_lowercase()).collect();
        // Nothing with ".." in it, no folder right under the user's, and nothing of the user's own.
        parts.len() >= 2 && !parts.iter().any(|p| p == "..") && !YOURS.contains(&parts[0].as_str()) && std::fs::symlink_metadata(root).is_ok_and(|m| m.is_dir() && !is_link(&m))
    }
}

fn is_link(m: &Metadata) -> bool {
    m.file_attributes() & LINK != 0
}

/// Goes through all files under a folder, without following links.
fn walk(root: &Path, each: &mut dyn FnMut(&Path, &Metadata)) {
    let mut open = vec![root.to_path_buf()];
    while let Some(folder) = open.pop() {
        for entry in std::fs::read_dir(&folder).into_iter().flatten().flatten() {
            let Ok(m) = entry.metadata() else { continue };
            if is_link(&m) {
                continue;
            }
            if m.is_dir() { open.push(entry.path()) } else { each(&entry.path(), &m) }
        }
    }
}

/// Not one of the parts that Cargo keeps to itself. A finished program lies beside those, and so
/// does what it needs to run: something may start it later.
fn is_finished(file: &Path) -> bool {
    let mut inside = file.ancestors().skip(1).take_while(|p| !p.join("CACHEDIR.TAG").is_file()).filter_map(Path::file_name);
    !inside.any(|p| ["deps", "build", "incremental", ".fingerprint", "examples"].iter().any(|n| p.eq_ignore_ascii_case(n)))
}

/// What is in the temporary folder that nobody has changed for a while. A folder counts as a whole:
/// if anything in it is new, all of it stays.
fn old_ones(temp: &Path, now: SystemTime) -> Vec<PathBuf> {
    let is_old = |m: &Metadata| [m.modified(), m.created()].into_iter().all(|t| t.is_ok_and(|t| now.duration_since(t).is_ok_and(|d| d > REST)));
    let mut found = Vec::new();
    for entry in std::fs::read_dir(temp).into_iter().flatten().flatten() {
        let Ok(m) = entry.metadata() else { continue };
        if is_link(&m) || !is_old(&m) {
            continue;
        }
        let mut old = true;
        if m.is_dir() {
            walk(&entry.path(), &mut |_, m| old &= is_old(m));
        }
        if old {
            found.push(entry.path());
        }
    }
    found
}

fn measure(p: &mut Place) {
    (p.bytes, p.files) = (0, 0);
    match p.how {
        How::Bin => (p.bytes, p.files) = bin(),
        How::Nothing => {}
        how => {
            let mut add = |file: &Path, m: &Metadata| {
                if how != How::Build || !is_finished(file) {
                    p.bytes += m.len();
                    p.files += 1;
                }
            };
            for root in &p.roots {
                if how != How::Old {
                    walk(root, &mut add);
                    continue;
                }
                for old in old_ones(root, SystemTime::now()) {
                    match std::fs::symlink_metadata(&old) {
                        Ok(m) if m.is_dir() => walk(&old, &mut add),
                        Ok(m) => add(&old, &m),
                        Err(_) => {}
                    }
                }
            }
        }
    }
}

fn bin() -> (u64, u64) {
    let mut info = SHQUERYRBINFO { cbSize: size_of::<SHQUERYRBINFO>() as u32, ..Default::default() };
    match unsafe { SHQueryRecycleBinW(None, &mut info) } {
        Ok(()) => (info.i64Size.max(0) as u64, info.i64NumItems.max(0) as u64),
        Err(_) => (0, 0),
    }
}

/// Deletes what is in a folder, and the folders that are empty then. What is in use stays.
fn empty(folder: &Path, stays: &dyn Fn(&Path) -> bool) -> u64 {
    let mut freed = 0;
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let (path, Ok(m)) = (entry.path(), entry.metadata()) else { continue };
        if is_link(&m) {
            continue;
        }
        if m.is_dir() {
            freed += empty(&path, stays);
            // Only works if nothing is left in it.
            let _ = std::fs::remove_dir(&path);
        } else if !stays(&path) && std::fs::remove_file(&path).is_ok() {
            freed += m.len();
        }
    }
    freed
}

fn runs(names: &[&str]) -> bool {
    !names.is_empty() && sample::processes(&mut Vec::new()).iter().any(|p| names.iter().any(|n| p.exe.eq_ignore_ascii_case(n)))
}

/// Cleans one place. Gives back how much that freed, or why it didn't do it.
fn clean(home: &Home, p: &Place) -> Result<u64, String> {
    if !p.cleans() || p.safe == Safe::Never {
        return Err(format!("{} can\u{2019}t be cleaned.", p.name));
    }
    if runs(p.busy.0) {
        return Err(p.busy.1.to_string());
    }
    if p.how == How::Bin {
        if !home.real {
            return Err("A test never empties the real Recycle Bin.".into());
        }
        let before = bin().0;
        return unsafe { SHEmptyRecycleBinW(None, None, SHERB_NOCONFIRMATION | SHERB_NOPROGRESSUI | SHERB_NOSOUND) }.map(|()| before.saturating_sub(bin().0)).map_err(|_| "Windows couldn\u{2019}t empty the Recycle Bin.".into());
    }
    let mut freed = 0;
    for root in p.roots.iter().filter(|r| home.allows(r)) {
        freed += match p.how {
            How::Old => old_ones(root, SystemTime::now())
                .iter()
                .map(|old| match std::fs::symlink_metadata(old) {
                    Ok(m) if m.is_dir() => {
                        let freed = empty(old, &|_| false);
                        let _ = std::fs::remove_dir(old);
                        freed
                    }
                    Ok(m) if std::fs::remove_file(old).is_ok() => m.len(),
                    _ => 0,
                })
                .sum(),
            How::Build => empty(root, &is_finished),
            _ => empty(root, &|_| false),
        };
    }
    Ok(freed)
}

const NONE: (&[&str], &str) = (&[], "");
const RUST: (&[&str], &str) = (&["cargo.exe", "rustc.exe"], "A Rust build is running. Try again when it is done.");

/// The places worth looking at, not measured yet.
fn places(home: &Home) -> Vec<Place> {
    let mut all = Vec::new();
    let mut add = |id: &str, name: &str, about: &str, safe, how, roots: Vec<PathBuf>, busy, what: &str, why: &str| {
        let roots: Vec<PathBuf> = roots.into_iter().filter(|r| r.is_dir()).collect();
        if !roots.is_empty() || how == How::Bin && home.real {
            all.push(Place { id: id.into(), name: name.into(), about: about.into(), what: what.into(), why: why.into(), safe, how, roots, busy, bytes: 0, files: 0, cleaning: false });
        }
    };
    let (user, local) = (&home.user, &home.local);
    let projects = user.join("Projects");
    let (builds, modules) = left_by_tools(&projects);
    for root in &builds {
        let name = root.strip_prefix(&projects).ok().and_then(|p| p.components().next()).map_or("a project".into(), |p| p.as_os_str().to_string_lossy().to_string());
        add(&format!("build:{}", root.display()), &format!("Build files of {name}"), "Left by Rust", Safe::Yes, How::Build, vec![root.clone()], RUST, "What Rust keeps so that the next build is quicker. Your code isn\u{2019}t in it.", "The next build takes longer once. Finished programs stay.");
    }
    for root in &modules {
        let name = root.parent().and_then(Path::file_name).map_or("a project".into(), |p| p.to_string_lossy().to_string());
        add(&format!("node:{}", root.display()), &format!("Packages of {name}"), "Downloaded by npm", Safe::Careful, How::Empty, vec![root.clone()], NONE, "Code of others that this project uses. Your own code isn\u{2019}t in it.", "The project doesn\u{2019}t run until you type \u{201C}npm install\u{201D} in it.");
    }
    add("temp", "Old temporary files", "Unchanged for two days or more", Safe::Yes, How::Old, vec![home.temp.clone()], NONE, "What programs put aside and forgot. Everything that changed in the last two days stays.", "Programs make new ones when they need them.");
    for (id, name, folder, exe, first) in [("chrome", "Chrome", r"Google\Chrome\User Data", &["chrome.exe"] as &'static [&'static str], "Close Chrome first. It is using these files."), ("edge", "Edge", r"Microsoft\Edge\User Data", &["msedge.exe"], "Close Edge first. It is using these files.")] {
        let profiles = std::fs::read_dir(local.join(folder)).into_iter().flatten().flatten().map(|e| e.path());
        let caches = profiles.flat_map(|p| ["Cache", "Code Cache", "GPUCache"].map(|c| p.join(c))).collect();
        add(&format!("web:{id}"), &format!("{name}\u{2019}s web cache"), "Copies of web pages", Safe::Yes, How::Empty, caches, (exe, first), "Pictures and pages kept so that they open quicker. Passwords, history and tabs aren\u{2019}t in it.", "Pages load a little slower the first time.");
    }
    add("npm", "npm downloads", "Kept by npm", Safe::Yes, How::Empty, vec![local.join(r"npm-cache\_cacache")], NONE, "Packages that npm downloaded once and keeps.", "npm downloads them again when a project needs them.");
    add("cargo", "Rust downloads", "Kept by Cargo", Safe::Yes, How::Empty, vec![user.join(r".cargo\registry\cache"), user.join(r".cargo\registry\src")], RUST, "Packages that Rust downloaded once and keeps.", "Rust downloads them again at the next build. That needs the internet.");
    add("crash", "Crash reports", "Of programs that crashed", Safe::Yes, How::Empty, vec![local.join("CrashDumps"), local.join(r"Microsoft\Windows\WER\ReportArchive")], NONE, "What Windows writes down when a program crashes.", "Only someone who repairs that program would need them.");
    add("bin", "Recycle Bin", "What you deleted", Safe::Careful, How::Bin, Vec::new(), NONE, "What you deleted before. It still takes up space until the bin is emptied.", "You can\u{2019}t get these files back afterwards.");
    add("downloads", "Downloads", "Yours", Safe::Careful, How::Show, vec![user.join("Downloads")], NONE, "What you downloaded. Installers in it can usually go.", "Activity doesn\u{2019}t know what you still need, so it only shows you the folder.");
    add("projects", "Projects", "Yours, without the build files", Safe::Never, How::Show, vec![projects.clone()], NONE, "Your code and what belongs to it.", "It is your work. Activity only shows it.");
    add("files", "My Files", "Yours", Safe::Never, How::Show, vec![user.join("My Files")], NONE, "Your personal files.", "They are yours. Activity only shows them.");
    add("backups", "Backups", "Yours", Safe::Never, How::Show, vec![user.join("Backups")], NONE, "Copies you keep in case something is lost.", "It is your safety net. Activity never changes it.");
    add("claude", "Claude\u{2019}s chats", "Chats, memory and settings", Safe::Never, How::Show, vec![user.join(".claude")], NONE, "What was said in your chats, and what Claude remembers.", "Old chats would be gone.");
    let mut apps = vec![local.join("Programs"), local.join("Packages")];
    if home.real {
        apps.extend(["ProgramFiles", "ProgramFiles(x86)"].iter().filter_map(|n| std::env::var_os(n).map(PathBuf::from)));
    }
    add("apps", "Apps", "Everything that is installed", Safe::Never, How::Apps, apps, NONE, "The programs on this PC.", "Remove apps in Settings, not by deleting their files.");
    all
}

/// The folders that Rust and npm leave in projects.
fn left_by_tools(projects: &Path) -> (Vec<PathBuf>, Vec<PathBuf>) {
    let (mut builds, mut modules) = (Vec::new(), Vec::new());
    let mut open = vec![(projects.to_path_buf(), 0)];
    while let Some((folder, deep)) = open.pop() {
        for entry in std::fs::read_dir(&folder).into_iter().flatten().flatten() {
            let (path, Ok(m)) = (entry.path(), entry.metadata()) else { continue };
            if !m.is_dir() || is_link(&m) {
                continue;
            }
            let name = entry.file_name().to_string_lossy().to_lowercase();
            // Cargo marks its folder, and what it builds lies beside it.
            if name == "target" && path.join("CACHEDIR.TAG").is_file() && folder.join("Cargo.toml").is_file() {
                builds.push(path);
            } else if name == "node_modules" && folder.join("package.json").is_file() {
                modules.push(path);
            } else if deep < 4 && !name.starts_with('.') && name != "target" && name != "node_modules" {
                open.push((path, deep + 1));
            }
        }
    }
    (builds, modules)
}

fn disk(home: &Home) -> (u64, u64) {
    let (mut free, mut total) = (0, 0);
    let _ = unsafe { GetDiskFreeSpaceExW(&HSTRING::from(home.user.as_path()), Some(&mut free), Some(&mut total), None) };
    (total, free)
}

/// Does the jobs one after the other, and tells how it stands after every step.
pub fn work(home: &Home, jobs: std::sync::mpsc::Receiver<Job>, tell: impl Fn(Store)) {
    let mut store = Store::default();
    let mut known: HashMap<String, (u64, u64)> = HashMap::new();
    while let Ok(job) = jobs.recv() {
        match job {
            Job::Look => {
                store.looking = true;
                (store.total, store.free) = disk(home);
                let all = places(home);
                // What was measured before stays in sight until it is measured again.
                store.places.retain(|p| p.id == "rest" || all.iter().any(|n| n.id == p.id));
                tell(store.clone());
                for mut p in all {
                    measure(&mut p);
                    known.insert(p.id.clone(), (p.bytes, p.files));
                    if p.id == "projects" {
                        // They are counted on their own.
                        for (_, (bytes, files)) in known.iter().filter(|(id, _)| id.starts_with("build:") || id.starts_with("node:")) {
                            (p.bytes, p.files) = (p.bytes.saturating_sub(*bytes), p.files.saturating_sub(*files));
                        }
                    }
                    store.places.retain(|o| o.id != p.id);
                    if p.bytes >= MB {
                        store.places.push(p);
                    }
                    sort(&mut store);
                    tell(store.clone());
                }
                store.looking = false;
                rest(&mut store);
                tell(store.clone());
            }
            Job::Clean(ids) => {
                let (mut freed, mut why) = (0, Vec::new());
                store.said.clear();
                store.places.iter_mut().filter(|p| ids.contains(&p.id)).for_each(|p| p.cleaning = true);
                tell(store.clone());
                for id in ids {
                    let Some(i) = store.places.iter().position(|p| p.id == id) else { continue };
                    match clean(home, &store.places[i]) {
                        Ok(n) => freed += n,
                        Err(e) if why.contains(&e) => {}
                        Err(e) => why.push(e),
                    }
                    measure(&mut store.places[i]);
                    store.places[i].cleaning = false;
                    if store.places[i].bytes < MB {
                        store.places.remove(i);
                    }
                    (store.total, store.free) = disk(home);
                    tell(store.clone());
                }
                let mut said = vec![if freed > 0 { format!("Freed {}.", crate::words::memory(freed)) } else if why.is_empty() { "Nothing could be deleted. It is all in use.".into() } else { String::new() }];
                said.extend(why);
                store.said = said.join(" ").trim().to_string();
                rest(&mut store);
                tell(store.clone());
            }
        }
    }
}

/// Safe ones first, then by size.
fn sort(store: &mut Store) {
    store.places.sort_by_key(|p| (p.id == "rest", p.safe as u8, std::cmp::Reverse(p.bytes)));
}

/// What is left when all the others are counted: Windows, and what programs keep.
fn rest(store: &mut Store) {
    store.places.retain(|p| p.id != "rest");
    let counted: u64 = store.places.iter().map(|p| p.bytes).sum();
    let bytes = store.total.saturating_sub(store.free).saturating_sub(counted);
    store.places.push(Place { id: "rest".into(), name: "Windows and the rest".into(), about: "Windows, and what programs keep".into(), what: "Windows itself, its updates, and the data of programs.".into(), why: "Windows needs it. It cleans up its own files in Settings, under Storage.".into(), safe: Safe::Never, how: How::Nothing, roots: Vec::new(), busy: NONE, bytes, files: 0, cleaning: false });
    sort(store);
}

/// Writes what was found, for tests and for asking from a terminal.
pub fn list() {
    let Some(home) = Home::new() else { return };
    let (ask, asked) = std::sync::mpsc::channel();
    let _ = ask.send(Job::Look);
    drop(ask);
    let start = std::time::Instant::now();
    work(&home, asked, |s| {
        if !s.looking {
            println!("{} free of {}. Looking took {:.1} s.", crate::words::memory(s.free), crate::words::memory(s.total), start.elapsed().as_secs_f64());
            for p in &s.places {
                println!("{:>9} {:>7} files  {:?} {:?}  {} | {}", crate::words::memory(p.bytes), p.files, p.safe, p.how, p.name, p.roots.iter().map(|r| r.display().to_string()).collect::<Vec<_>>().join(" ; "));
            }
        }
    });
}

/// A made-up disk, to draw and test with.
pub fn demo() -> Store {
    const GB: u64 = 1 << 30;
    let place = |id: &str, name: &str, about: &str, safe, how, tenths: u64, files, why: &str| Place { id: id.into(), name: name.into(), about: about.into(), what: "What Rust keeps so that the next build is quicker. Your code isn\u{2019}t in it.".into(), why: why.into(), safe, how, roots: vec![PathBuf::from(r"C:\Users\you\Projects\my-website\target")], busy: NONE, bytes: tenths * GB / 10, files, cleaning: false };
    let mut store = Store { total: 952 * GB, free: 799 * GB, looking: false, said: String::new(), places: vec![
        place("build:a", "Build files of my-website", "Left by Rust", Safe::Yes, How::Build, 71, 8790, "The next build takes longer once. Finished programs stay."),
        place("build:b", "Build files of garden", "Left by Rust", Safe::Yes, How::Build, 23, 3111, "The next build takes longer once. Finished programs stay."),
        place("temp", "Old temporary files", "Unchanged for two days or more", Safe::Yes, How::Old, 14, 9120, "Programs make new ones when they need them."),
        place("npm", "npm downloads", "Kept by npm", Safe::Yes, How::Empty, 7, 27987, "npm downloads them again when a project needs them."),
        place("web:chrome", "Chrome\u{2019}s web cache", "Copies of web pages", Safe::Yes, How::Empty, 4, 3243, "Pages load a little slower the first time."),
        place("bin", "Recycle Bin", "What you deleted", Safe::Careful, How::Bin, 21, 340, "You can\u{2019}t get these files back afterwards."),
        place("node:c", "Packages of photo-app", "Downloaded by npm", Safe::Careful, How::Empty, 4, 565, "The project doesn\u{2019}t run until you type \u{201C}npm install\u{201D} in it."),
        place("apps", "Apps", "Everything that is installed", Safe::Never, How::Apps, 228, 96000, "Remove apps in Settings, not by deleting their files."),
        place("backups", "Backups", "Yours", Safe::Never, How::Show, 135, 80323, "It is your safety net. Activity never changes it."),
        place("files", "My Files", "Yours", Safe::Never, How::Show, 16, 10151, "They are yours. Activity only shows them."),
    ] };
    rest(&mut store);
    store
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::channel;

    /// A made-up user folder in the temporary folder.
    fn pc(name: &str) -> Home {
        let at = std::env::temp_dir().join(format!("activity-pc-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&at);
        std::fs::create_dir_all(&at).unwrap();
        Home::at(at)
    }

    fn put(home: &Home, file: &str, size: usize) -> PathBuf {
        let path = home.user.join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, vec![1u8; size]).unwrap();
        path
    }

    fn age(path: &Path, days: u64) {
        let then = SystemTime::now() - Duration::from_secs(days * 86400);
        let f = {
            use std::os::windows::fs::OpenOptionsExt;
            std::fs::OpenOptions::new().access_mode(0x100).custom_flags(0x0200_0000).open(path).unwrap()
        };
        use std::os::windows::fs::FileTimesExt;
        f.set_times(std::fs::FileTimes::new().set_modified(then).set_created(then)).unwrap();
    }

    fn after(home: &Home, jobs: Vec<Job>) -> Store {
        let (ask, asked) = channel();
        jobs.into_iter().for_each(|j| ask.send(j).unwrap());
        drop(ask);
        let last = std::cell::RefCell::new(Store::default());
        work(home, asked, |s| *last.borrow_mut() = s);
        last.into_inner()
    }

    const BIG: usize = 2 << 20;

    #[test]
    fn only_what_can_be_made_again_is_deleted() {
        let home = pc("all");
        let code = put(&home, r"Projects\site\src\main.rs", BIG);
        put(&home, r"Projects\site\Cargo.toml", 10);
        put(&home, r"Projects\site\target\CACHEDIR.TAG", 10);
        let left = put(&home, r"Projects\site\target\debug\deps\a.rlib", BIG);
        let program = put(&home, r"Projects\site\target\release\site.exe", BIG);
        let beside = put(&home, r"Projects\site\target\release\data\words.txt", BIG);
        // A folder with that name that Cargo didn't make.
        let named = put(&home, r"Projects\other\target\photo.jpg", BIG);
        let backup = put(&home, r"Backups\old\a.bin", BIG);
        let mine = put(&home, r"My Files\a.bin", BIG);
        let npm = put(&home, r"AppData\Local\npm-cache\_cacache\x\y", BIG);
        let running = put(&home, r"AppData\Local\npm-cache\_npx\x\y", BIG);
        let seen = after(&home, vec![Job::Look]);
        let easy: Vec<&str> = seen.easy().map(|p| p.name.as_str()).collect();
        assert!(easy.contains(&"Build files of site") && easy.contains(&"npm downloads") && easy.len() == 2, "{easy:?}");
        let mine_shown = seen.places.iter().find(|p| p.id == "projects").unwrap();
        assert!(mine_shown.bytes >= 3 * BIG as u64 - 100 && !mine_shown.cleans());
        // Everything at once, also what must be refused. Without the check for builds: others may build now.
        for p in places(&home) {
            let _ = clean(&home, &Place { busy: NONE, ..p });
        }
        for stays in [&code, &program, &beside, &named, &backup, &mine, &running] {
            assert!(stays.exists(), "{} is gone", stays.display());
        }
        assert!(!left.exists() && !npm.exists());
        let _ = std::fs::remove_dir_all(&home.user);
    }

    #[test]
    fn new_temporary_files_stay() {
        let home = pc("temp");
        let old = put(&home, r"AppData\Local\Temp\old\deep\a", BIG);
        let new = put(&home, r"AppData\Local\Temp\mixed\new", BIG);
        let beside = put(&home, r"AppData\Local\Temp\mixed\old", BIG);
        let single = put(&home, r"AppData\Local\Temp\single", BIG);
        for p in [&old, old.parent().unwrap(), old.parent().unwrap().parent().unwrap(), &beside, beside.parent().unwrap(), &single] {
            age(p, 3);
        }
        let seen = after(&home, vec![Job::Look, Job::Clean(vec!["temp".into()])]);
        assert_eq!(seen.said, format!("Freed {}.", crate::words::memory(2 * BIG as u64)));
        assert!(!old.exists() && !single.exists() && new.exists() && beside.exists(), "a folder with something new stays whole");
        assert!(!home.temp.join("old").exists() && home.temp.exists());
        assert!(!seen.places.iter().any(|p| p.id == "temp"), "nothing is left to clean");
        let _ = std::fs::remove_dir_all(&home.user);
    }

    /// A link in a cache can lead to your files. They must not be deleted through it.
    #[test]
    fn links_are_not_followed() {
        let home = pc("links");
        let mine = put(&home, r"My Files\a.bin", BIG);
        put(&home, r"AppData\Local\CrashDumps\x.dmp", BIG);
        let link = home.local.join(r"CrashDumps\link");
        let made = std::process::Command::new("cmd").args(["/c", "mklink", "/J"]).arg(&link).arg(home.user.join("My Files")).output().unwrap();
        assert!(made.status.success());
        let seen = after(&home, vec![Job::Look, Job::Clean(vec!["crash".into()])]);
        assert_eq!(seen.said, format!("Freed {}.", crate::words::memory(BIG as u64)));
        assert!(mine.exists(), "it was deleted through the link");
        let _ = std::fs::remove_dir(&link);
        let _ = std::fs::remove_dir_all(&home.user);
    }

    #[test]
    fn some_folders_are_never_allowed() {
        let home = pc("never");
        for (folder, may) in [(r"Backups\x", false), (r"My Files\x", false), (r"OneDrive\x", false), (r"Desktop\x", false), ("Projects", false), (r"Projects\a\target", true), (r"AppData\Local\Temp", true), (r"Projects\..\Backups", false)] {
            std::fs::create_dir_all(home.user.join(folder)).unwrap();
            assert_eq!(home.allows(&home.user.join(folder)), may, "{folder}");
        }
        assert!(!home.allows(&home.user) && !home.allows(Path::new(r"C:\Windows\Temp")) && !home.allows(Path::new(r"C:\")));
        let _ = std::fs::remove_dir_all(&home.user);
    }

    #[test]
    fn what_a_running_program_uses_is_refused() {
        let home = pc("busy");
        let file = put(&home, r"AppData\Local\CrashDumps\x.dmp", BIG);
        let mut p = places(&home).into_iter().find(|p| p.id == "crash").unwrap();
        p.busy = (&["explorer.exe", "svchost.exe"], "Not now.");
        assert_eq!(clean(&home, &p), Err("Not now.".into()));
        p.busy = NONE;
        p.safe = Safe::Never;
        assert!(clean(&home, &p).is_err() && file.exists());
        let _ = std::fs::remove_dir_all(&home.user);
    }
}
