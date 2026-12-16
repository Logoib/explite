//! Everything (voidtools) IPC: the WM_COPYDATA query protocol from everything_ipc.h.
//! Works with a running Everything 1.4/1.5 without bundling the SDK DLL.

/// Instance name for the Everything copy explite starts itself (everything\everything.exe).
pub const INSTANCE: &str = "explite";
/// An installed Everything first, then the bundled instance.
pub const WINDOW_CLASSES: [&str; 3] = [
    "EVERYTHING_TASKBAR_NOTIFICATION",
    "EVERYTHING_TASKBAR_NOTIFICATION_(1.5a)",
    "EVERYTHING_TASKBAR_NOTIFICATION_(explite)",
];
/// IPC window of the bundled instance.
pub const BUNDLED_CLASS: &str = "EVERYTHING_TASKBAR_NOTIFICATION_(explite)";
/// A second bundled instance that indexes only network and cloud drives, so their slow
/// scan never holds up the search of this PC's own drives.
pub const NET_INSTANCE: &str = "explite-net";
pub const NET_CLASS: &str = "EVERYTHING_TASKBAR_NOTIFICATION_(explite-net)";
pub const COPYDATA_QUERY2W: usize = 18;
const REQUEST_NAME: u32 = 0x1;
const REQUEST_PATH: u32 = 0x2;
const SORT_NAME_ASC: u32 = 1;
const ITEM_FOLDER: u32 = 0x1;
const ITEM_DRIVE: u32 = 0x2;

#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub name: String,
    pub path: String,
    pub folder: bool,
}

impl Item {
    pub fn full(&self) -> String {
        if self.path.is_empty() {
            // drives come back as name "C:" with no path
            if self.folder { format!("{}\\", self.name) } else { self.name.clone() }
        } else {
            format!("{}\\{}", self.path.trim_end_matches('\\'), self.name)
        }
    }
}

/// EVERYTHING_IPC_QUERY2 followed by the UTF-16 search string.
pub fn build_query(reply_hwnd: u32, reply_msg: u32, query: &str, max: u32) -> Vec<u8> {
    let head = [reply_hwnd, reply_msg, 0, 0, max, REQUEST_NAME | REQUEST_PATH, SORT_NAME_ASC];
    let mut buf: Vec<u8> = head.iter().flat_map(|v| v.to_le_bytes()).collect();
    buf.extend(query.encode_utf16().chain(Some(0)).flat_map(|c| c.to_le_bytes()));
    buf
}

fn u32_at(b: &[u8], off: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(off..off.checked_add(4)?)?.try_into().ok()?))
}

/// Length-prefixed, NUL-terminated UTF-16 field; returns the text and the offset after it.
fn text_at(b: &[u8], off: usize) -> Option<(String, usize)> {
    let len = u32_at(b, off)? as usize;
    let start = off + 4;
    let end = start.checked_add(len.checked_mul(2)?)?;
    let units: Vec<u16> =
        b.get(start..end)?.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
    Some((String::from_utf16_lossy(&units), end + 2))
}

/// Parses EVERYTHING_IPC_LIST2. The buffer comes from another process, so every read is bounds-checked.
pub fn parse_reply(b: &[u8]) -> Option<Vec<Item>> {
    let num = u32_at(b, 4)? as usize;
    let flags = u32_at(b, 12)?;
    if flags & (REQUEST_NAME | REQUEST_PATH) != (REQUEST_NAME | REQUEST_PATH) || num > 100_000 {
        return None;
    }
    (0..num)
        .map(|i| {
            let item = 20 + i * 8;
            let item_flags = u32_at(b, item)?;
            let (name, next) = text_at(b, u32_at(b, item + 4)? as usize)?;
            let (path, _) = text_at(b, next)?;
            Some(Item { name, path, folder: item_flags & (ITEM_FOLDER | ITEM_DRIVE) != 0 })
        })
        .collect()
}

/// Everything.ini keys of the folder index list; the per-folder keys must match `folders` in length.
const FOLDER_KEYS: [&str; 9] = [
    "folders",
    "folder_monitor_changes",
    "folder_buffer_size_list",
    "folder_rescan_if_full_list",
    "folder_update_types",
    "folder_update_days",
    "folder_update_ats",
    "folder_update_intervals",
    "folder_update_interval_types",
];

/// Replaces the folder index list of an Everything.ini text. Only `folders` is written:
/// Everything fills the per-folder settings with its defaults (monitor changes, daily rescan).
pub fn set_folders(ini: &str, folders: &[String]) -> String {
    let list: Vec<String> = folders.iter().map(|f| format!("\"{}\"", f.replace('\\', "\\\\"))).collect();
    let mut out: Vec<&str> =
        ini.lines().filter(|l| !FOLDER_KEYS.contains(&l.split('=').next().unwrap_or("").trim())).collect();
    if out.is_empty() {
        out.push("[Everything]");
    }
    let line = format!("folders={}", list.join(","));
    out.push(&line);
    out.join("\r\n") + "\r\n"
}

/// Office checkboxes: the label and the extensions it matches (the older format included).
pub const OFFICE: [(&str, &str); 7] = [
    ("pdf", "pdf"),
    ("docx", "docx;doc"),
    ("hwpx", "hwpx;hwp"),
    ("xlsx", "xlsx;xls;xlsm"),
    ("pptx", "pptx;ppt"),
    ("txt", "txt"),
    ("zip", "zip"),
];

/// Extensions of the developer filter popup.
pub const DEV: [&str; 32] = [
    "js", "ts", "jsx", "tsx", "vue", "svelte", "html", "css", "scss", "json", "md", "py", "ipynb", "rs", "go", "java",
    "kt", "c", "cpp", "h", "cs", "php", "rb", "sh", "ps1", "bat", "sql", "yaml", "yml", "xml", "toml", "lock",
];

/// Suggestions for the "add extension" box, besides OFFICE and DEV.
pub const MORE: [&str; 70] = [
    "dwg", "dxf", "dgn", "step", "stp", "igs", "iges", "stl", "prt", "sldprt", "sldasm", "catpart", "catproduct",
    "x_t", "jt", "nwd", "rvt", "ifc", "csv", "tsv", "msg", "eml", "png", "jpg", "jpeg", "gif", "bmp", "tif", "tiff",
    "svg", "webp", "heic", "mp4", "avi", "mov", "mkv", "wmv", "mp3", "wav", "m4a", "7z", "rar", "tar", "gz", "iso",
    "exe", "msi", "dll", "log", "ini", "cfg", "rtf", "odt", "ods", "odp", "xps", "hwp", "cell", "show", "epub", "psd",
    "ai", "fig", "dat", "bak", "lnk", "url", "one", "vsdx", "mpp",
];

/// Adds a type filter to an Everything search: folders and/or extensions, either one matching.
pub fn filtered(q: &str, folders: bool, exts: &[String]) -> String {
    let mut parts: Vec<String> = Vec::new();
    if folders {
        parts.push("folder:".into());
    }
    if !exts.is_empty() {
        parts.push(format!("ext:{}", exts.join(";")));
    }
    let f = if parts.len() > 1 { format!("<{}>", parts.join("|")) } else { parts.concat() };
    [q.trim(), f.as_str()].iter().filter(|x| !x.is_empty()).copied().collect::<Vec<_>>().join(" ")
}

/// Search box options, as in VS Code: match case, whole word, regular expression, and only
/// under the current pane's folder. Then the modified date, which has no toggle there.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Opts {
    pub case: bool,
    pub word: bool,
    pub regex: bool,
    pub here: bool,
    pub when: Option<crate::when::When>,
}

/// shortcut: Everything 1.4 has no escape for `"` inside a quoted term, so it is dropped; add one if 1.5 is bundled.
fn quoted(s: &str) -> String {
    format!("\"{}\"", s.replace('"', ""))
}

fn mods(o: Opts) -> String {
    [(o.case, "case:"), (o.word, "ww:"), (o.regex, "regex:")].iter().filter(|m| m.0).map(|m| m.1).collect()
}

/// The whole query: the folder `scope` (only with `here`), the name words or one regex, then the type and date filters.
/// Case and whole word go before one `<group>`: before each word they miss the second half of `a|b` and break
/// a quoted phrase.
/// Names only, never file contents, so it stays an index lookup. Empty when there is nothing to look for.
pub fn compose(text: &str, o: Opts, scope: Option<&str>, folders: bool, exts: &[String]) -> String {
    let t = text.trim();
    // a phrase still being typed would swallow what follows it
    let close = if t.matches('"').count() % 2 == 1 { "\"" } else { "" };
    let term = if t.is_empty() {
        String::new()
    } else if o.regex {
        format!("{}{}", mods(o), quoted(t))
    } else if o.case || o.word {
        format!("{}<{t}{close}>", mods(o))
    } else {
        format!("{t}{close}")
    };
    let mut rest = filtered(&term, folders, exts);
    if let Some(w) = o.when {
        rest = format!("{rest} {}", w.query()).trim_start().into();
    }
    match scope.filter(|_| o.here && !rest.is_empty()) {
        Some(dir) => format!("{} {rest}", quoted(&format!("{}\\", dir.trim_end_matches('\\')))),
        None => rest,
    }
}

const AUTO_VOLUMES: [&str; 4] = [
    "auto_include_fixed_volumes",
    "auto_include_removable_volumes",
    "auto_include_fixed_refs_volumes",
    "auto_include_removable_refs_volumes",
];

/// Everything.ini text for the network instance: the given folders and no local volumes.
pub fn net_ini(ini: &str, folders: &[String]) -> String {
    let kept: String = ini
        .lines()
        .filter(|l| !AUTO_VOLUMES.contains(&l.split('=').next().unwrap_or("").trim()))
        .map(|l| format!("{l}\r\n"))
        .collect();
    let mut out = set_folders(&kept, folders);
    for k in AUTO_VOLUMES {
        out += &format!("{k}=0\r\n");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn field(s: &str) -> Vec<u8> {
        let units: Vec<u16> = s.encode_utf16().collect();
        let mut v = (units.len() as u32).to_le_bytes().to_vec();
        v.extend(units.iter().chain(Some(&0)).flat_map(|c| c.to_le_bytes()));
        v
    }

    fn reply(items: &[(&str, &str, u32)]) -> Vec<u8> {
        let n = items.len() as u32;
        let mut head: Vec<u8> = [n, n, 0, REQUEST_NAME | REQUEST_PATH, SORT_NAME_ASC]
            .iter()
            .flat_map(|v| v.to_le_bytes())
            .collect();
        let mut data = Vec::new();
        let base = 20 + items.len() * 8;
        for (name, path, flags) in items {
            head.extend(flags.to_le_bytes());
            head.extend(((base + data.len()) as u32).to_le_bytes());
            data.extend(field(name));
            data.extend(field(path));
        }
        head.extend(data);
        head
    }

    #[test]
    fn parses_names_paths_and_folders() {
        let b = reply(&[("보고서.docx", "D:\\work", 0), ("Ubuntu", "\\\\wsl.localhost", ITEM_FOLDER)]);
        let items = parse_reply(&b).unwrap();
        assert_eq!(items[0].full(), "D:\\work\\보고서.docx");
        assert!(!items[0].folder);
        assert_eq!(items[1].full(), "\\\\wsl.localhost\\Ubuntu");
        assert!(items[1].folder);
    }

    #[test]
    fn drive_item_gets_trailing_backslash() {
        let b = reply(&[("C:", "", ITEM_DRIVE)]);
        assert_eq!(parse_reply(&b).unwrap()[0].full(), "C:\\");
    }

    #[test]
    fn truncated_reply_is_rejected() {
        let b = reply(&[("a.txt", "C:\\x", 0)]);
        assert!(parse_reply(&b[..b.len() - 3]).is_none());
        assert!(parse_reply(&[0u8; 8]).is_none());
    }

    #[test]
    fn query_layout() {
        let q = build_query(0x1234, 7, "ab", 300);
        assert_eq!(q.len(), 7 * 4 + 3 * 2);
        assert_eq!(u32_at(&q, 0), Some(0x1234));
        assert_eq!(u32_at(&q, 16), Some(300));
        assert_eq!(&q[28..34], &[b'a', 0, b'b', 0, 0, 0]);
    }

    #[test]
    fn folder_list_is_replaced() {
        let ini = "[Everything]\r\nshow_tray_icon=0\r\nfolders=\"C:\\\\old\"\r\nfolder_update_types=2\r\n";
        let out = set_folders(ini, &["Z:\\".into(), "\\\\srv\\share".into()]);
        assert_eq!(out, "[Everything]\r\nshow_tray_icon=0\r\nfolders=\"Z:\\\\\",\"\\\\\\\\srv\\\\share\"\r\n");
        assert_eq!(set_folders("", &[]), "[Everything]\r\nfolders=\r\n");
    }

    #[test]
    fn net_instance_skips_local_volumes() {
        let out = net_ini("[Everything]\r\nauto_include_fixed_volumes=1\r\n", &["Z:\\".into()]);
        assert_eq!(out.matches("auto_include_fixed_volumes=").count(), 1);
        assert!(out.contains("auto_include_fixed_volumes=0\r\n"));
        assert!(out.contains("folders=\"Z:\\\\\"\r\n"));
    }

    #[test]
    fn search_options_become_modifiers() {
        let o = |case, word, regex, here| Opts { case, word, regex, here, when: None };
        let none: &[String] = &[];
        assert_eq!(compose(" foo bar ", Opts::default(), Some("C:\\x"), false, none), "foo bar");
        assert_eq!(compose("foo bar", o(true, true, false, false), None, false, none), "case:ww:<foo bar>");
        assert_eq!(compose("Foo|Bar !\"b c\"", o(true, false, false, false), None, false, none), "case:<Foo|Bar !\"b c\">");
        assert_eq!(compose("\"foo ba", o(false, true, false, false), None, true, none), "ww:<\"foo ba\"> folder:");
        assert_eq!(compose("a !b", Opts::default(), None, false, none), "a !b");
        assert_eq!(compose("^a(b|c)$", o(false, false, true, false), None, false, &["rs".into()]), "regex:\"^a(b|c)$\" ext:rs");
        // only under the pane's folder; a drive root is fine, it is still a name lookup
        assert_eq!(compose("*.rs", o(false, false, false, true), Some("D:\\src\\"), false, none), "\"D:\\src\\\" *.rs");
        assert_eq!(compose("", o(false, false, false, true), Some("C:\\"), false, &["pdf".into()]), "\"C:\\\" ext:pdf");
        assert_eq!(compose("a\"b", o(true, false, true, true), None, false, none), "case:regex:\"ab\"");
        assert_eq!(compose(" ", o(false, false, false, true), Some("C:\\"), false, none), "");
        // a date alone is something to look for
        let when = Some(crate::when::When::Range(0, 61));
        let dated = |here| Opts { here, when, ..Default::default() };
        assert_eq!(compose("a", dated(false), None, false, &["rs".into()]), "a ext:rs dm:1601-01-01T00:00..1601-01-01T01:01");
        assert_eq!(compose("", dated(true), Some("C:\\x"), false, none), "\"C:\\x\\\" dm:1601-01-01T00:00..1601-01-01T01:01");
    }

    #[test]
    fn type_filter_syntax() {
        let exts = vec!["pdf".to_string(), "docx".to_string()];
        assert_eq!(filtered(" 보고서 ", false, &[]), "보고서");
        assert_eq!(filtered("보고서", true, &[]), "보고서 folder:");
        assert_eq!(filtered("보고서", false, &exts), "보고서 ext:pdf;docx");
        assert_eq!(filtered("", true, &exts), "<folder:|ext:pdf;docx>");
    }
}
