//! Network folders: which ones the index covers, and the direct search of those it does not.

use crate::everything::{Item, Opts};
use std::collections::VecDeque;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use windows::Win32::Storage::FileSystem::*;
use windows::core::HSTRING;

/// What `path` adds below `base` ("" for the folder itself, else "\sub\dir"); None when it is not under it.
fn below(path: &str, base: &str) -> Option<String> {
    let parts = |s: &str| s.trim_end_matches('\\').split('\\').map(String::from).collect::<Vec<_>>();
    let (p, b) = (parts(path), parts(base));
    let same = p.len() >= b.len() && p.iter().zip(&b).all(|(x, y)| x.to_lowercase() == y.to_lowercase());
    same.then(|| p[b.len()..].iter().map(|x| format!("\\{x}")).collect())
}

/// `dir` spelled the way the registered folder that holds it is, since the index stores paths that way.
/// `unc` turns a mapped drive path into its \\server\share form, so both spellings match.
pub fn indexed_as(dir: &str, registered: &[String], unc: impl Fn(&str) -> String) -> Option<String> {
    let full = unc(dir);
    registered.iter().find_map(|r| Some(format!("{}{}", r.trim_end_matches('\\'), below(&full, &unc(r))?)))
}

/// Registers a folder: nothing when one above it is there already, and it replaces the ones below it.
pub fn register(list: &mut Vec<String>, dir: &str, unc: impl Fn(&str) -> String) {
    if indexed_as(dir, list, &unc).is_none() {
        list.retain(|r| below(&unc(r), &unc(dir)).is_none());
        list.push(dir.into());
    }
}

/// A folder the file API can list: \\server alone has no files, only \\server\share does.
pub fn is_share(path: &str) -> bool {
    path.strip_prefix("\\\\").is_some_and(|p| p.split('\\').filter(|x| !x.is_empty()).count() >= 2)
}

/// Name, type and date conditions of a direct search.
/// shortcut: `*` `?` only separate the parts of a word, and regex, `|`, `<>` and `name:` terms are not
/// understood. Port them if people search unindexed folders with them.
pub struct Want {
    /// the parts of each word, or of a "quoted phrase", and whether it was `!excluded`
    words: Vec<(bool, Vec<String>)>,
    opts: Opts,
    folders: bool,
    exts: Vec<String>,
    /// file times from and up to, see When::file_times
    time: Option<(i64, i64)>,
}

impl Want {
    pub fn new(text: &str, opts: Opts, folders: bool, exts: Vec<String>) -> Self {
        let text = if opts.case { text.to_string() } else { text.to_lowercase() };
        let (mut words, mut quoted) = (Vec::new(), false);
        for w in text.split(|c: char| {
            quoted ^= c == '"';
            c.is_whitespace() && !quoted
        }) {
            let not = w.starts_with('!');
            let parts = w[not as usize..].split(['*', '?', '"']).filter(|p| !p.is_empty()).map(String::from).collect::<Vec<_>>();
            if !parts.is_empty() {
                words.push((not, parts));
            }
        }
        Want { words, opts, folders, exts, time: opts.when.map(|w| w.file_times()) }
    }

    /// The text uses search syntax that is taken as plain words here.
    pub fn simplified(text: &str, opts: Opts) -> bool {
        opts.regex || text.contains(['|', '<', '>', ':'])
    }

    /// `time` is the file time it was last modified at.
    pub fn in_time(&self, time: i64) -> bool {
        self.time.is_none_or(|(a, b)| (a..b).contains(&time))
    }

    pub fn matches(&self, name: &str, folder: bool) -> bool {
        let ext = || name.rsplit_once('.').map_or(String::new(), |x| x.1.to_lowercase());
        let typed = (!self.folders && self.exts.is_empty())
            || if folder { self.folders } else { !self.exts.is_empty() && self.exts.contains(&ext()) };
        if !typed {
            return false;
        }
        let name = if self.opts.case { name.to_string() } else { name.to_lowercase() };
        let edge = |c: Option<char>| c.is_none_or(|c| !c.is_alphanumeric());
        let has = |w: &String| {
            name.match_indices(w.as_str()).any(|(i, _)| {
                !self.opts.word || (edge(name[..i].chars().next_back()) && edge(name[i + w.len()..].chars().next()))
            })
        };
        self.words.iter().all(|(not, parts)| parts.iter().all(has) != *not)
    }
}

/// New results since the last batch, and totals so far.
#[derive(Default)]
pub struct Batch {
    pub items: Vec<Item>,
    pub folders: usize,
    pub unread: usize,
    pub done: bool,
}

/// Lists one folder; `each` gets (name, is a folder, is a link elsewhere, modified at) and returns false to stop.
/// False when the folder could not be read.
fn list(dir: &str, mut each: impl FnMut(String, bool, bool, i64) -> bool) -> bool {
    // the \\?\ forms take paths longer than 260 characters
    let long = match dir.strip_prefix("\\\\") {
        Some(_) if dir.starts_with("\\\\?\\") => dir.to_string(),
        Some(share) => format!("\\\\?\\UNC\\{share}"),
        None => format!("\\\\?\\{dir}"),
    };
    let mut d = WIN32_FIND_DATAW::default();
    unsafe {
        let Ok(h) = FindFirstFileExW(
            &HSTRING::from(format!("{long}\\*")),
            FindExInfoBasic,
            &mut d as *mut _ as _,
            FindExSearchNameMatch,
            None,
            FIND_FIRST_EX_LARGE_FETCH,
        ) else {
            return false;
        };
        loop {
            let n = d.cFileName.iter().position(|&c| c == 0).unwrap_or(d.cFileName.len());
            let name = String::from_utf16_lossy(&d.cFileName[..n]);
            let has = |a: FILE_FLAGS_AND_ATTRIBUTES| d.dwFileAttributes & a.0 != 0;
            // junctions and symbolic links (name surrogate tags) could lead round in circles
            let link = has(FILE_ATTRIBUTE_REPARSE_POINT) && d.dwReserved0 & 0x2000_0000 != 0;
            let time = (d.ftLastWriteTime.dwHighDateTime as i64) << 32 | d.ftLastWriteTime.dwLowDateTime as i64;
            if name != "." && name != ".." && !each(name, has(FILE_ATTRIBUTE_DIRECTORY), link, time) {
                break;
            }
            if FindNextFileW(h, &mut d).is_err() {
                break;
            }
        }
        let _ = FindClose(h);
    }
    true
}

/// Folders listed at once. A share answers slowly rather than being busy: on a NAS that gave one thread
/// about 14 folders a second, eight got over 60, and one folder that hangs does not stop the rest.
const THREADS: usize = 8;

#[derive(Default)]
struct Work {
    queue: VecDeque<String>,
    /// folders being listed, which may still add to the queue
    open: usize,
    found: usize,
    b: Batch,
}

/// Searches `root` and everything under it, nearest folders first, until `max` results are found or
/// `live` turns false. `send` gets what is new about five times a second, and a last batch marked done.
pub fn walk(root: &str, want: &Want, max: usize, live: impl Fn() -> bool + Sync, mut send: impl FnMut(Batch)) {
    let work = Mutex::new(Work { queue: [root.trim_end_matches('\\').to_string()].into(), ..Default::default() });
    let work_on = || {
        while live() {
            let dir = {
                let mut w = work.lock().unwrap();
                if w.found >= max || (w.queue.is_empty() && w.open == 0) {
                    return;
                }
                let dir = w.queue.pop_front();
                w.open += dir.is_some() as usize;
                dir
            };
            let Some(dir) = dir else {
                std::thread::sleep(Duration::from_millis(10));
                continue;
            };
            // "Z:" alone means the drive's current folder
            let path = if dir.ends_with(':') { format!("{dir}\\") } else { dir.clone() };
            let ok = list(&dir, |name, folder, link, time| {
                let (deeper, hit) = (folder && !link, want.in_time(time) && want.matches(&name, folder));
                if deeper || hit {
                    let mut w = work.lock().unwrap();
                    if deeper {
                        w.queue.push_back(format!("{dir}\\{name}"));
                    }
                    if w.found >= max {
                        return false;
                    }
                    if hit {
                        w.b.items.push(Item { name, path: path.clone(), folder });
                        w.found += 1;
                    }
                }
                live()
            });
            let mut w = work.lock().unwrap();
            w.open -= 1;
            w.b.folders += 1;
            w.b.unread += !ok as usize;
        }
    };
    std::thread::scope(|sc| {
        let threads: Vec<_> = (0..THREADS).map(|_| sc.spawn(work_on)).collect();
        let (mut sent, mut at) = (0, Instant::now());
        while threads.iter().any(|t| !t.is_finished()) && live() {
            std::thread::sleep(Duration::from_millis(20));
            let mut w = work.lock().unwrap();
            if at.elapsed() >= Duration::from_millis(200) && (w.b.folders > sent || !w.b.items.is_empty()) {
                (sent, at) = (w.b.folders, Instant::now());
                let items = std::mem::take(&mut w.b.items);
                let b = Batch { items, ..w.b };
                drop(w);
                send(b);
            }
        }
    });
    if live() {
        send(Batch { done: true, ..work.into_inner().unwrap().b });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn want(text: &str, opts: Opts, folders: bool, exts: &[&str]) -> Want {
        Want::new(text, opts, folders, exts.iter().map(|x| x.to_string()).collect())
    }

    #[test]
    fn every_word_must_be_in_the_name() {
        let w = want(" 배관 REPORT ", Opts::default(), false, &[]);
        assert!(w.matches("report_배관_v2.docx", false));
        assert!(!w.matches("report_v2.docx", false));
        assert!(want("*.dwg", Opts::default(), false, &[]).matches("A.DWG", false));
        let case = want("Report", Opts { case: true, ..Default::default() }, false, &[]);
        assert!(case.matches("Report.txt", false) && !case.matches("report.txt", false));
        let word = want("배관", Opts { word: true, ..Default::default() }, false, &[]);
        assert!(word.matches("a 배관-1.txt", false) && !word.matches("배관도.txt", false));
        let not = want("report !draft !\"old copy\" !*.tmp !", Opts::default(), false, &[]);
        assert!(not.matches("Report copy old.txt", false));
        assert!(!not.matches("report DRAFT.txt", false) && !not.matches("report old copy.txt", false) && !not.matches("report.tmp", false));
        let phrase = want("\"a b", Opts::default(), false, &[]);
        assert!(phrase.matches("x a b.txt", false) && !phrase.matches("b a.txt", false));
        assert!(Want::simplified("a|b", Opts::default()) && !Want::simplified("*.dwg", Opts::default()));
    }

    #[test]
    fn type_filter_takes_folders_or_extensions() {
        let both = want("", Opts::default(), true, &["pdf"]);
        assert!(both.matches("x", true) && both.matches("x.PDF", false) && !both.matches("x.txt", false));
        let ext = want("x", Opts::default(), false, &["pdf"]);
        assert!(!ext.matches("x.pdf", true) && ext.matches("x.pdf", false));
        let dirs = want("x", Opts::default(), true, &[]);
        assert!(dirs.matches("x", true) && !dirs.matches("x", false));
    }

    #[test]
    fn registered_folders_cover_both_spellings() {
        let unc = |p: &str| p.replacen("Z:", "\\\\srv\\home", 1);
        let reg = vec!["Z:\\Proj".to_string()];
        assert_eq!(indexed_as("\\\\SRV\\home\\proj\\a b", &reg, unc).as_deref(), Some("Z:\\Proj\\a b"));
        assert_eq!(indexed_as("Z:\\Proj\\", &reg, unc).as_deref(), Some("Z:\\Proj"));
        assert_eq!(indexed_as("Z:\\Project2", &reg, unc), None);
        assert_eq!(indexed_as("Z:\\", &reg, unc), None);

        let mut list = reg.clone();
        register(&mut list, "\\\\srv\\home\\Proj\\sub", unc);
        assert_eq!(list, reg);
        register(&mut list, "\\\\srv\\other", unc);
        register(&mut list, "Z:\\", unc);
        assert_eq!(list, ["\\\\srv\\other", "Z:\\"]);
        assert!(is_share("\\\\srv\\home\\x") && !is_share("\\\\srv\\") && !is_share("C:\\x"));
    }

    #[test]
    fn walk_finds_stops_and_reports() {
        let root = std::env::temp_dir().join(format!("explite-walk-{}", std::process::id()));
        std::fs::create_dir_all(root.join("a\\b")).unwrap();
        for f in ["hit1.txt", "a\\hit2.txt", "a\\b\\hit3.txt", "a\\b\\no.txt"] {
            std::fs::write(root.join(f), "").unwrap();
        }
        let dir = root.to_str().unwrap();
        let run = |max, live: bool| {
            let mut got = Vec::new();
            walk(dir, &want("hit", Opts::default(), false, &[]), max, || live, |b| got.push(b));
            got
        };
        let all = run(500, true).pop().unwrap();
        let mut paths: Vec<_> = all.items.iter().map(|i| i.full()).collect();
        paths.sort();
        assert_eq!(paths, ["a\\b\\hit3.txt", "a\\hit2.txt", "hit1.txt"].map(|f| format!("{dir}\\{f}")));
        assert_eq!((all.folders, all.unread, all.done), (3, 0, true));
        assert_eq!(run(2, true).pop().unwrap().items.len(), 2);
        assert!(run(500, false).is_empty());

        // only the files modified today; hit2 is made old
        let old = std::time::SystemTime::now() - Duration::from_secs(3 * 86400);
        std::fs::File::options().write(true).open(root.join("a\\hit2.txt")).unwrap().set_modified(old).unwrap();
        let today = Opts { when: Some(crate::when::When::Preset(0)), ..Default::default() };
        let mut names = Vec::new();
        walk(dir, &want("hit", today, false, &[]), 500, || true, |b| names.extend(b.items.into_iter().map(|i| i.name)));
        names.sort();
        assert_eq!(names, ["hit1.txt", "hit3.txt"]);
        std::fs::remove_dir_all(&root).unwrap();
    }
}
