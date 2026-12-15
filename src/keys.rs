//! Keyboard shortcuts the user can change. A key is a virtual-key code with modifier bits;
//! each action holds up to two keys. Defaults follow Windows Terminal (PowerShell 7) where it fits.

pub const CTRL: u32 = 1 << 16;
pub const SHIFT: u32 = 1 << 17;
pub const ALT: u32 = 1 << 18;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Act {
    NewTab,
    ReopenTab,
    CloseTab,
    NextTab,
    PrevTab,
    /// Ctrl+1..9: the key's digit picks the tab
    TabN,
    SplitV,
    SplitH,
    PaneLeft,
    PaneRight,
    PaneUp,
    PaneDown,
    Back,
    Forward,
    Up,
    /// the key's digit picks the 1..4 pane layout
    LayoutN,
    Tree,
    Search,
    /// the search box over any program; its keys are registered with Windows
    Spotlight,
    Address,
}

/// (action, session code, default keys), in settings order.
pub const ACTS: [(Act, &str, [u32; 2]); 20] = [
    (Act::NewTab, "newtab", [CTRL | 0x54, CTRL | SHIFT | 0x44]), // T, Shift+D
    (Act::ReopenTab, "reopentab", [CTRL | SHIFT | 0x54, 0]),
    (Act::CloseTab, "closetab", [CTRL | SHIFT | 0x57, CTRL | 0x57]), // W
    (Act::NextTab, "nexttab", [CTRL | 0x09, 0]),
    (Act::PrevTab, "prevtab", [CTRL | SHIFT | 0x09, 0]),
    (Act::TabN, "tabn", [CTRL | 0x31, 0]),
    (Act::SplitV, "splitv", [ALT | SHIFT | 0xBB, ALT | SHIFT | 0x6B]), // OEM_PLUS, numpad +
    (Act::SplitH, "splith", [ALT | SHIFT | 0xBD, ALT | SHIFT | 0x6D]), // OEM_MINUS, numpad -
    (Act::PaneLeft, "paneleft", [ALT | 0x25, 0]),
    (Act::PaneRight, "paneright", [ALT | 0x27, 0]),
    (Act::PaneUp, "paneup", [ALT | 0x26, 0]),
    (Act::PaneDown, "panedown", [ALT | 0x28, 0]),
    (Act::Back, "back", [0x08, ALT | SHIFT | 0x25]), // Backspace
    (Act::Forward, "forward", [ALT | SHIFT | 0x27, SHIFT | 0x08]),
    (Act::Up, "up", [ALT | SHIFT | 0x26, 0]),
    (Act::LayoutN, "layoutn", [ALT | 0x31, 0]),
    (Act::Tree, "tree", [CTRL | 0x42, 0]),           // B
    (Act::Search, "search", [CTRL | SHIFT | 0x46, 0]), // F
    (Act::Spotlight, "spotlight", [CTRL | ALT | 0x20, 0]), // Space
    (Act::Address, "address", [CTRL | 0x4C, ALT | 0x44]), // L, D
];

const MODS: u32 = CTRL | SHIFT | ALT;

/// The last digit of the 1.. row an action's key stands for; 0 for a plain key.
pub fn digits(a: Act) -> u32 {
    match a {
        Act::TabN => 9,
        Act::LayoutN => 4,
        _ => 0,
    }
}

fn in_row(vk: u32, last: u32) -> bool {
    (0x31..=0x30 + last).contains(&vk)
}

/// Keys that only say which modifiers are held.
pub fn modifier_only(vk: u32) -> bool {
    matches!(vk, 0x10 | 0x11 | 0x12 | 0x5B | 0x5C | 0xA0..=0xA5 | 0x14 | 0x90)
}

/// Whether `k` may be taken from every program: only together with Ctrl or Alt.
pub fn global_ok(k: u32) -> bool {
    k & 0xFFFF != 0 && k & (CTRL | ALT) != 0
}

/// The action `pressed` triggers, and for a digit action the digit (1..9).
pub fn find(map: &[[u32; 2]], pressed: u32) -> Option<(Act, usize)> {
    let vk = pressed & 0xFFFF;
    ACTS.iter().zip(map).find_map(|((a, _, _), keys)| {
        keys.iter().filter(|k| **k != 0).find_map(|k| {
            if digits(*a) > 0 {
                (k & MODS == pressed & MODS && in_row(vk, digits(*a))).then(|| (*a, (vk - 0x30) as usize))
            } else {
                (*k == pressed).then_some((*a, 0))
            }
        })
    })
}

/// Puts `key` in slot `slot` of action `i`, taking it away from any other place it was.
pub fn assign(map: &mut [[u32; 2]], i: usize, slot: usize, key: u32) {
    let row = digits(ACTS[i].0);
    let key = if row > 0 { key & MODS | 0x31 } else { key };
    for (j, keys) in map.iter_mut().enumerate() {
        let other = digits(ACTS[j].0);
        for k in keys.iter_mut() {
            // a digit action holds a whole row, so it clashes with single digit keys and rows of the same modifiers
            let same = *k & MODS == key & MODS;
            let clash = *k == key
                || (same && other > 0 && in_row(key & 0xFFFF, other.max(row)))
                || (same && row > 0 && in_row(*k & 0xFFFF, row.max(other)));
            if clash {
                *k = 0;
            }
        }
    }
    map[i][slot] = key;
}

pub fn defaults() -> Vec<[u32; 2]> {
    ACTS.iter().map(|a| a.2).collect()
}

/// Display text, e.g. "Ctrl+Shift+T"; a digit action shows its row up to `row`, "Ctrl+1…9".
pub fn name(k: u32, row: u32) -> String {
    if k == 0 {
        return String::new();
    }
    let mut s = String::new();
    for (bit, n) in [(CTRL, "Ctrl+"), (ALT, "Alt+"), (SHIFT, "Shift+")] {
        if k & bit != 0 {
            s += n;
        }
    }
    let vk = k & 0xFFFF;
    if row > 0 {
        return s + &format!("1…{row}");
    }
    let key = match vk {
        0x30..=0x39 | 0x41..=0x5A => char::from(vk as u8).to_string(),
        0x70..=0x87 => format!("F{}", vk - 0x6F),
        0x60..=0x69 => format!("Num {}", vk - 0x60),
        0x08 => "Backspace".into(),
        0x09 => "Tab".into(),
        0x0D => "Enter".into(),
        0x1B => "Esc".into(),
        0x20 => "Space".into(),
        0x21 => "PgUp".into(),
        0x22 => "PgDn".into(),
        0x23 => "End".into(),
        0x24 => "Home".into(),
        0x25 => "←".into(),
        0x26 => "↑".into(),
        0x27 => "→".into(),
        0x28 => "↓".into(),
        0x2D => "Insert".into(),
        0x2E => "Delete".into(),
        0x6A => "Num *".into(),
        0x6B => "Num +".into(),
        0x6D => "Num -".into(),
        0x6E => "Num .".into(),
        0x6F => "Num /".into(),
        // US layout names; other layouts print other symbols on these keys
        0xBA => ";".into(),
        0xBB => "Plus".into(),
        0xBC => ",".into(),
        0xBD => "Minus".into(),
        0xBE => ".".into(),
        0xBF => "/".into(),
        0xC0 => "`".into(),
        0xDB => "[".into(),
        0xDC => "\\".into(),
        0xDD => "]".into(),
        0xDE => "'".into(),
        _ => format!("#{vk:02X}"),
    };
    s + &key
}

/// Both keys of an action, "Ctrl+W, Ctrl+Shift+W"; empty when it has none.
pub fn names(map: &[[u32; 2]], a: Act) -> String {
    let Some(i) = ACTS.iter().position(|x| x.0 == a) else { return String::new() };
    map[i].iter().filter(|k| **k != 0).map(|k| name(*k, digits(a))).collect::<Vec<_>>().join(", ")
}

/// Session lines' values: (code, key, key) for every action.
pub fn save(map: &[[u32; 2]]) -> Vec<(String, u32, u32)> {
    ACTS.iter().zip(map).map(|(a, k)| (a.1.to_string(), k[0], k[1])).collect()
}

/// Saved keys over the defaults; unknown codes are skipped, missing actions keep their defaults.
pub fn load(saved: &[(String, u32, u32)]) -> Vec<[u32; 2]> {
    let mut map = defaults();
    for (code, a, b) in saved {
        if let Some(i) = ACTS.iter().position(|x| x.1 == code) {
            map[i] = [*a, *b];
        }
    }
    map
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_do_not_clash() {
        let map = defaults();
        let all: Vec<u32> = map.iter().flatten().copied().filter(|k| *k != 0).collect();
        for (i, k) in all.iter().enumerate() {
            assert!(!all[i + 1..].contains(k), "{} used twice", name(*k, 0));
        }
        assert_eq!(find(&map, CTRL | SHIFT | 0x54), Some((Act::ReopenTab, 0)));
        assert_eq!(find(&map, CTRL | 0x33), Some((Act::TabN, 3)));
        assert_eq!(find(&map, ALT | 0x32), Some((Act::LayoutN, 2)));
        assert_eq!(find(&map, ALT | SHIFT | 0xBD), Some((Act::SplitH, 0)));
        assert_eq!(find(&map, CTRL | 0x30), None);
        assert_eq!(find(&map, CTRL | ALT | 0x20), Some((Act::Spotlight, 0)));
        assert_eq!(find(&map, ALT | 0x35), None, "layouts stop at 4");
    }

    #[test]
    fn global_key_needs_ctrl_or_alt() {
        assert!(global_ok(CTRL | ALT | 0x20) && global_ok(ALT | 0x20));
        assert!(!global_ok(0x08) && !global_ok(SHIFT | 0x41) && !global_ok(0));
        // a session saved before the action existed keeps its default key
        assert_eq!(names(&load(&[("tree".into(), 0, 0)]), Act::Spotlight), "Ctrl+Alt+Space");
    }

    #[test]
    fn assign_moves_a_key_and_round_trips() {
        let mut map = defaults();
        let tree = ACTS.iter().position(|a| a.0 == Act::Tree).unwrap();
        assign(&mut map, tree, 1, CTRL | 0x54); // Ctrl+T leaves "new tab"
        assert_eq!(find(&map, CTRL | 0x54), Some((Act::Tree, 0)));
        assert_eq!(map[0][0], 0);
        // a single Ctrl+digit pushes the whole Ctrl+1..9 row out
        assign(&mut map, tree, 0, CTRL | 0x35);
        assert_eq!(names(&map, Act::TabN), "");
        let back = load(&save(&map));
        assert_eq!(back, map);
        assert_eq!(load(&[("nope".into(), 1, 2)]), defaults());
        assert_eq!(name(CTRL | SHIFT | 0x09, 0), "Ctrl+Shift+Tab");
        assert_eq!(names(&defaults(), Act::TabN), "Ctrl+1…9");
        assert_eq!(names(&defaults(), Act::LayoutN), "Alt+1…4");
    }
}
