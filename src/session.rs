//! Session file: a tab-separated text file under %APPDATA%\explite.
//! Windows paths cannot hold tabs or newlines, and tab names are stripped of them.

use crate::groups::{self, Group};
use std::path::PathBuf;

#[derive(Clone, Debug, PartialEq)]
pub struct TabS {
    pub path: String,
    pub name: Option<String>,
    pub group: Option<u32>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PaneS {
    pub cur: usize,
    pub tabs: Vec<TabS>,
    pub groups: Vec<Group>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Session {
    /// Normal (restored) window rect and whether it was maximized.
    pub window: Option<(i32, i32, i32, i32, bool)>,
    pub n: usize,
    pub cols: Vec<f32>,
    pub row: f32,
    /// 2 when panes sit in two rows; 0 means the usual rows for `n`
    pub rows: usize,
    pub tree: (bool, i32),
    pub search: (bool, i32),
    pub active: usize,
    pub theme: String,
    /// screen language code (i18n::LANGS); empty means the Windows language
    pub lang: String,
    /// Index the registered network and cloud folders, listed in `net_dirs`.
    pub net: bool,
    pub net_dirs: Vec<String>,
    /// Search filter: folders, checked filter keys, extensions the user added.
    pub filter: (bool, Vec<String>, Vec<String>),
    /// The first-run tour was finished or skipped.
    pub intro: bool,
    /// play the window's motions (Windows' own animation setting can still turn them off)
    pub motion: bool,
    /// tabs and group labels with round corners
    pub round: bool,
    /// closing the window keeps explite in the tray
    pub tray: bool,
    /// the note that the closed window stays in the tray was shown
    pub tray_told: bool,
    /// search box toggles: match case, whole word, regex, only under the pane's folder
    pub opts: [bool; 4],
    /// every action's keys: (action code, key, key), see keys::save
    pub keys: Vec<(String, u32, u32)>,
    pub panes: Vec<PaneS>,
}

pub fn clean_name(s: &str) -> String {
    s.replace(['\t', '\r', '\n'], " ").trim().to_string()
}

impl Session {
    pub fn to_text(&self) -> String {
        let mut out = String::from("explite\t1\n");
        if let Some((x, y, w, h, max)) = self.window {
            out += &format!("window\t{x}\t{y}\t{w}\t{h}\t{}\n", max as u8);
        }
        let cols: Vec<String> = self.cols.iter().map(|c| format!("{c:.4}")).collect();
        out += &format!("layout\t{}\t{:.4}\t{}\t{}\n", self.n, self.row, cols.join(","), self.rows);
        out += &format!("tree\t{}\t{}\n", self.tree.0 as u8, self.tree.1);
        out += &format!("search\t{}\t{}\n", self.search.0 as u8, self.search.1);
        out += &format!("active\t{}\n", self.active);
        out += &format!("theme\t{}\n", clean_name(&self.theme));
        out += &format!("lang\t{}\n", clean_name(&self.lang));
        out += &format!("net\t{}\n", self.net as u8);
        for d in &self.net_dirs {
            out += &format!("netdir\t{}\n", clean_name(d));
        }
        let (folder, on, custom) = &self.filter;
        let list = |v: &Vec<String>| v.iter().map(|x| clean_name(x).replace(',', "")).collect::<Vec<_>>().join(",");
        out += &format!("filter\t{}\t{}\t{}\n", *folder as u8, list(on), list(custom));
        out += &format!("intro\t{}\n", self.intro as u8);
        out += &format!("motion\t{}\n", self.motion as u8);
        out += &format!("round\t{}\n", self.round as u8);
        out += &format!("tray\t{}\t{}\n", self.tray as u8, self.tray_told as u8);
        out += &format!("searchopt\t{}\n", self.opts.map(|b| if b { '1' } else { '0' }).iter().collect::<String>());
        for (code, a, b) in &self.keys {
            out += &format!("key\t{}\t{a}\t{b}\n", clean_name(code));
        }
        for p in &self.panes {
            out += &format!("pane\t{}\n", p.cur);
            for g in &p.groups {
                out += &format!("group\t{}\t#{:06X}\t{}\t{}\n", g.id, g.color, g.folded as u8, clean_name(&g.name));
            }
            for t in &p.tabs {
                let name = t.name.as_deref().map(clean_name).unwrap_or_default();
                let g = t.group.map(|g| g.to_string()).unwrap_or_default();
                out += &format!("tab\t{}\t{}\t{g}\n", t.path, name);
            }
        }
        out
    }

    /// Returns None for a missing header; unknown or malformed lines are skipped.
    pub fn from_text(text: &str) -> Option<Self> {
        let mut lines = text.lines();
        if !lines.next()?.starts_with("explite\t1") {
            return None;
        }
        let mut s = Session {
            window: None,
            n: 2,
            cols: vec![],
            row: 0.5,
            rows: 0,
            tree: (true, 240),
            search: (false, 320),
            active: 0,
            theme: String::new(),
            lang: String::new(),
            net: true,
            net_dirs: vec![],
            filter: (false, vec![], vec![]),
            intro: false,
            motion: true,
            round: true,
            tray: true,
            tray_told: false,
            opts: [false; 4],
            keys: vec![],
            panes: vec![],
        };
        let flag = |v: Option<&str>| v == Some("1");
        let num = |v: Option<&str>, d: i32| v.and_then(|x| x.parse().ok()).unwrap_or(d);
        for line in lines {
            let mut f = line.split('\t');
            match f.next() {
                Some("window") => {
                    let v: Vec<i32> = f.by_ref().take(4).filter_map(|x| x.parse().ok()).collect();
                    if let [x, y, w, h] = v[..] {
                        s.window = Some((x, y, w, h, flag(f.next())));
                    }
                }
                Some("layout") => {
                    s.n = num(f.next(), 2).clamp(1, 4) as usize;
                    s.row = f.next().and_then(|x| x.parse().ok()).unwrap_or(0.5);
                    s.cols = f
                        .next()
                        .unwrap_or("")
                        .split(',')
                        .filter_map(|x| x.parse().ok())
                        .collect();
                    s.rows = num(f.next(), 0).max(0) as usize;
                }
                Some("tree") => s.tree = (flag(f.next()), num(f.next(), 240)),
                Some("search") => s.search = (flag(f.next()), num(f.next(), 320)),
                Some("active") => s.active = num(f.next(), 0).max(0) as usize,
                Some("theme") => s.theme = f.next().unwrap_or("").to_string(),
                Some("lang") => s.lang = f.next().unwrap_or("").to_string(),
                Some("net") => s.net = flag(f.next()),
                Some("netdir") => s.net_dirs.extend(f.next().filter(|d| !d.is_empty()).map(String::from)),
                Some("filter") => {
                    let folder = flag(f.next());
                    let mut list = || f.next().unwrap_or("").split(',').filter(|x| !x.is_empty()).map(String::from).collect();
                    let (on, custom) = (list(), list());
                    s.filter = (folder, on, custom);
                }
                Some("intro") => s.intro = flag(f.next()),
                Some("motion") => s.motion = flag(f.next()),
                Some("round") => s.round = flag(f.next()),
                Some("tray") => (s.tray, s.tray_told) = (flag(f.next()), flag(f.next())),
                Some("searchopt") => {
                    let v: Vec<bool> = f.next().unwrap_or("").chars().map(|c| c == '1').collect();
                    for (o, b) in s.opts.iter_mut().zip(v) {
                        *o = b;
                    }
                }
                Some("key") => {
                    let code = f.next().unwrap_or("").to_string();
                    let mut k = || f.next().and_then(|x| x.parse().ok()).unwrap_or(0u32);
                    let (a, b) = (k(), k());
                    s.keys.push((code, a, b));
                }
                Some("pane") => s.panes.push(PaneS { cur: num(f.next(), 0).max(0) as usize, tabs: vec![], groups: vec![] }),
                Some("group") => {
                    let (Some(id), Some(p)) = (f.next().and_then(|x| x.parse().ok()), s.panes.last_mut()) else { continue };
                    // "#RRGGBB"; older files hold an index into COLORS
                    let color = match f.next() {
                        Some(x) if x.starts_with('#') => u32::from_str_radix(&x[1..], 16).unwrap_or(0) & 0xFF_FFFF,
                        x => groups::COLORS[num(x, 0).max(0) as usize % groups::COLORS.len()],
                    };
                    let folded = flag(f.next());
                    p.groups.push(Group { id, name: f.next().unwrap_or("").to_string(), color, folded });
                }
                Some("tab") => {
                    let (Some(path), Some(p)) = (f.next(), s.panes.last_mut()) else { continue };
                    let name = f.next().filter(|n| !n.is_empty()).map(str::to_string);
                    let group = f.next().and_then(|x| x.parse().ok());
                    if !path.is_empty() {
                        p.tabs.push(TabS { path: path.into(), name, group });
                    }
                }
                _ => {}
            }
        }
        s.panes.retain(|p| !p.tabs.is_empty());
        for p in &mut s.panes {
            p.cur = p.cur.min(p.tabs.len() - 1);
            // a group's tabs stay together, and the open tab is never folded away
            let mut of: Vec<Option<u32>> = p.tabs.iter().map(|t| t.group.filter(|g| p.groups.iter().any(|x| x.id == *g))).collect();
            groups::fix(&mut of);
            for (t, g) in p.tabs.iter_mut().zip(of) {
                t.group = g;
            }
            p.groups.retain(|g| p.tabs.iter().any(|t| t.group == Some(g.id)));
            let open = p.tabs[p.cur].group;
            for g in &mut p.groups {
                g.folded &= Some(g.id) != open;
            }
        }
        (!s.panes.is_empty()).then_some(s)
    }
}

pub fn file() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("APPDATA")?).join("explite").join("session.txt"))
}

pub fn load() -> Option<Session> {
    Session::from_text(&std::fs::read_to_string(file()?).ok()?)
}

/// Writes to a temp file first so a crash mid-write cannot leave a half-written session.
pub fn save(s: &Session) -> std::io::Result<()> {
    let path = file().ok_or_else(|| std::io::Error::other("APPDATA not set"))?;
    std::fs::create_dir_all(path.parent().unwrap())?;
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, s.to_text())?;
    std::fs::rename(tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Session {
        Session {
            window: Some((10, 20, 1400, 850, true)),
            n: 3,
            cols: vec![0.3333, 0.6667],
            row: 0.5,
            rows: 2,
            tree: (true, 260),
            search: (false, 320),
            active: 1,
            theme: "Dark Modern".into(),
            lang: "ja".into(),
            net: false,
            net_dirs: vec!["Z:\\과제".into(), "\\\\srv\\share".into()],
            filter: (true, vec!["pdf".into(), "dwg".into()], vec!["dwg".into()]),
            intro: true,
            motion: false,
            round: false,
            tray: false,
            tray_told: true,
            opts: [true, false, true, false],
            keys: vec![("closetab".into(), 0x20057, 0)],
            panes: vec![
                PaneS {
                    cur: 1,
                    tabs: vec![
                        TabS { path: "C:\\Users".into(), name: None, group: None },
                        TabS { path: "\\\\wsl.localhost\\Ubuntu-24.04\\home".into(), name: Some("리눅스 홈".into()), group: Some(4) },
                        TabS { path: "C:\\".into(), name: None, group: Some(4) },
                    ],
                    groups: vec![Group { id: 4, name: "과제 A".into(), color: 0x123456, folded: false }],
                },
                PaneS {
                    cur: 0,
                    tabs: vec![
                        TabS { path: "::{20D04FE0-3AEA-1069-A2D8-08002B30309D}".into(), name: None, group: None },
                        TabS { path: "D:\\".into(), name: None, group: Some(5) },
                    ],
                    groups: vec![Group { id: 5, name: String::new(), color: groups::COLORS[0], folded: true }],
                },
            ],
        }
    }

    #[test]
    fn round_trip() {
        let s = sample();
        assert_eq!(Session::from_text(&s.to_text()), Some(s));
    }

    #[test]
    fn tab_in_name_cannot_break_the_format() {
        let mut s = sample();
        s.panes[0].tabs[0].name = Some("a\tb\nc".into());
        let back = Session::from_text(&s.to_text()).unwrap();
        assert_eq!(back.panes[0].tabs[0].name.as_deref(), Some("a b c"));
        assert_eq!(back.panes[0].tabs.len(), 3);
    }

    #[test]
    fn garbage_is_rejected_or_tolerated() {
        assert!(Session::from_text("").is_none());
        assert!(Session::from_text("hello\nworld").is_none());
        let s = Session::from_text("explite\t1\npane\t9\ntab\tC:\\\t\nlayout\tx\n").unwrap();
        assert_eq!(s.panes[0].cur, 0);
        assert_eq!(s.n, 2);
        assert!(s.tray, "a session from before the tray keeps the default");
        let s = Session::from_text("explite\t1\ntray\t1\npane\t0\ntab\tC:\\\n").unwrap();
        assert!(s.tray && !s.tray_told, "a session from before the note shows it once");
    }

    #[test]
    fn groups_come_back_whole() {
        // tab 3 is cut off from group 1, tab 2 names a group that was never written, and the open tab's group is folded
        let s = Session::from_text("explite\t1\npane\t0\ngroup\t1\t3\t1\tA\ngroup\t8\t0\t0\t\ntab\tC:\\a\t\t1\ntab\tC:\\b\t\t9\ntab\tC:\\c\t\t1\n").unwrap();
        let p = &s.panes[0];
        assert_eq!(p.tabs.iter().map(|t| t.group).collect::<Vec<_>>(), [Some(1), None, None]);
        assert_eq!(p.groups, vec![Group { id: 1, name: "A".into(), color: groups::COLORS[3], folded: false }]);
        let s = Session::from_text("explite\t1\npane\t0\ngroup\t1\t#00ff80\t0\t\ntab\tC:\\a\t\t1\n").unwrap();
        assert_eq!(s.panes[0].groups[0].color, 0x00FF80);
    }
}
