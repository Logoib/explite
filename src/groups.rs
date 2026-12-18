//! Tab groups: runs of neighbouring tabs in one pane under a coloured label, as in Chrome.
//! Each tab holds the id of its group; a group's tabs always sit next to each other.

use std::ops::Range;

#[derive(Clone, Debug, PartialEq)]
pub struct Group {
    pub id: u32,
    pub name: String,
    /// 0xRRGGBB, one of COLORS unless the user picked another
    pub color: u32,
    /// only the label shows; its tabs are hidden
    pub folded: bool,
}

/// Chrome's group colours: grey, blue, red, yellow, green, pink, purple, cyan, orange (0xRRGGBB).
pub const COLORS: [u32; 9] = [0x5F6368, 0x1A73E8, 0xD93025, 0xF9AB00, 0x1E8E3E, 0xD01884, 0xA142F4, 0x007B83, 0xFA903E];

/// One entry of the tab strip, left to right.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Item {
    /// a group's label, just before its tabs
    Chip(u32),
    Tab(usize),
}

/// The strip for tabs whose groups are `of`: each group's label, then its tabs unless it is folded.
pub fn items(of: &[Option<u32>], folded: impl Fn(u32) -> bool) -> Vec<Item> {
    let mut v = vec![];
    for (i, g) in of.iter().enumerate() {
        if let Some(g) = *g {
            if i == 0 || of[i - 1] != Some(g) {
                v.push(Item::Chip(g));
            }
            if folded(g) {
                continue;
            }
        }
        v.push(Item::Tab(i));
    }
    v
}

/// The tabs of group `g`; empty when it has none.
pub fn span(of: &[Option<u32>], g: u32) -> Range<usize> {
    let start = of.iter().position(|x| *x == Some(g)).unwrap_or(0);
    let end = of.iter().rposition(|x| *x == Some(g)).map_or(0, |e| e + 1);
    start..end.max(start)
}

/// Keeps each group in one run: a tab cut off from the first run of its group leaves the group.
pub fn fix(of: &mut [Option<u32>]) {
    let mut seen = vec![];
    for i in 0..of.len() {
        let Some(g) = of[i] else { continue };
        if i > 0 && of[i - 1] == Some(g) {
            continue;
        }
        if seen.contains(&g) {
            of[i] = None;
        } else {
            seen.push(g);
        }
    }
}

/// The group a new tab at place `at` falls into: the one on both sides of it, if any.
pub fn inside(of: &[Option<u32>], at: usize) -> Option<u32> {
    let g = *of.get(at)?;
    (at > 0 && of[at - 1] == g).then_some(g).flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strip_shows_labels_and_hides_folded_tabs() {
        let of = [None, Some(7), Some(7), Some(3), None];
        let v = items(&of, |g| g == 3);
        assert_eq!(v, vec![Item::Tab(0), Item::Chip(7), Item::Tab(1), Item::Tab(2), Item::Chip(3), Item::Tab(4)]);
    }

    #[test]
    fn span_and_inside() {
        let of = [None, Some(7), Some(7), Some(7), None];
        assert_eq!(span(&of, 7), 1..4);
        assert!(span(&of, 9).is_empty());
        assert_eq!(inside(&of, 2), Some(7));
        assert_eq!(inside(&of, 1), None, "before the first tab is outside");
        assert_eq!(inside(&of, 4), None, "after the last tab is outside");
    }

    #[test]
    fn a_broken_run_is_mended() {
        let mut of = [Some(1), None, Some(1), Some(2), Some(2)];
        fix(&mut of);
        assert_eq!(of, [Some(1), None, None, Some(2), Some(2)]);
    }
}
