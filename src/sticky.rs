//! Keeps the parents of the rows in view at the top of the folder tree while it scrolls ("sticky
//! scroll"), so a deep tree still tells where its rows belong. The rows are painted by a window over
//! the tree that lets the mouse through; the tree's own window answers for them.

use crate::*;

thread_local! {
    static WIN: Cell<HWND> = Cell::new(HWND::default());
    static SHOWN: RefCell<Shown> = RefCell::new(Shown::default());
}

#[derive(Default, PartialEq)]
struct Shown {
    rows: Vec<Row>,
    row_h: i32,
    width: i32,
}

#[derive(PartialEq)]
struct Row {
    item: isize,
    name: String,
    image: i32,
    state: u32,
    left: i32,
}

/// The parents to pin, outermost first. `parents(k)` lists those of the k-th row in view; each pinned
/// row covers one more of them. When `max` is too few, the nearest parents win.
fn stack<T: Clone>(max: usize, parents: impl Fn(usize) -> Vec<T>) -> Vec<T> {
    let mut pinned = Vec::new();
    for k in 0..max {
        let up = parents(k);
        if up.len() <= k {
            pinned.truncate(k);
            return pinned;
        }
        pinned = up;
    }
    let up = parents(max);
    if up.len() > max {
        pinned = up[up.len() - max..].to_vec();
    }
    pinned.truncate(max);
    pinned
}

fn next(tv: HWND, kind: u32, item: isize) -> isize {
    send(tv, TVM_GETNEXTITEM, kind as usize, item)
}

/// Outermost first. The desktop, the last root, is left out: everything but Favorites is below it.
fn parents(tv: HWND, item: isize) -> Vec<isize> {
    let mut up: Vec<isize> = std::iter::successors(Some(item), |i| Some(next(tv, TVGN_PARENT, *i))).skip(1).take_while(|i| *i != 0).collect();
    up.reverse();
    if up.first().is_some_and(|root| next(tv, TVGN_NEXT, *root) == 0) {
        up.remove(0);
    }
    up
}

/// What to pin when `first` is the top row.
fn pins(tv: HWND, first: isize) -> Vec<isize> {
    let max = send(tv, TVM_GETVISIBLECOUNT, 0, 0) as usize * 2 / 5;
    stack(max, |k| {
        let row = (0..k).fold(first, |i, _| if i == 0 { 0 } else { next(tv, TVGN_NEXTVISIBLE, i) });
        if row == 0 { vec![] } else { parents(tv, row) }
    })
}

fn rect_of(tv: HWND, item: isize) -> Option<RECT> {
    // TVM_GETITEMRECT takes the row in the rectangle it fills
    let mut rc = RECT::default();
    unsafe { *(&mut rc as *mut _ as *mut isize) = item };
    (send(tv, TVM_GETITEMRECT, 1, &mut rc as *mut _ as isize) != 0).then_some(rc)
}

fn row(tv: HWND, item: isize) -> Row {
    let mut name = [0u16; 260];
    let mut it = TVITEMW {
        mask: TVIF_TEXT | TVIF_IMAGE | TVIF_STATE,
        hItem: HTREEITEM(item),
        stateMask: TREE_VIEW_ITEM_STATE_FLAGS(TVIS_SELECTED.0 | TVIS_OVERLAYMASK.0),
        pszText: PWSTR(name.as_mut_ptr()),
        cchTextMax: name.len() as i32,
        ..Default::default()
    };
    send(tv, TVM_GETITEMW, 0, &mut it as *mut _ as isize);
    Row {
        item,
        // the tree may point to its own text instead of filling the buffer
        name: if it.pszText.is_null() { String::new() } else { unsafe { it.pszText.to_string() }.unwrap_or_default() },
        image: it.iImage,
        state: it.state.0 & it.stateMask.0,
        left: rect_of(tv, item).map_or(0, |r| r.left),
    }
}

/// Brings the pinned rows in line with the tree; it repaints on every scroll, fold and selection.
fn follow(tv: HWND) {
    let mut rows: Vec<Row> = pins(tv, next(tv, TVGN_FIRSTVISIBLE, 0)).into_iter().map(|i| row(tv, i)).collect();
    // the tree scrolls sideways by itself when it is deep; the outermost name stays readable
    let dx = rows.first().map_or(0, |r| (s(23) - r.left).max(0));
    rows.iter_mut().for_each(|r| r.left += dx);
    let mut rc = RECT::default();
    let _ = unsafe { GetClientRect(tv, &mut rc) };
    let new = Shown { rows, row_h: send(tv, TVM_GETITEMHEIGHT, 0, 0) as i32, width: rc.right };
    if SHOWN.with_borrow(|old| *old == new) {
        return;
    }
    let (win, h) = (WIN.get(), new.rows.len() as i32 * new.row_h);
    SHOWN.set(new);
    unsafe {
        if h == 0 {
            let _ = ShowWindow(win, SW_HIDE);
            return;
        }
        let mut at = [POINT::default()];
        MapWindowPoints(Some(tv), GetParent(win).ok(), &mut at);
        let _ = SetWindowPos(win, Some(HWND_TOP), at[0].x, at[0].y, rc.right, h, SWP_NOACTIVATE | SWP_SHOWWINDOW);
    }
    invalidate(win);
}

/// Scrolls the selected row out from under the pinned ones.
pub fn uncover(tv: HWND) {
    let caret = next(tv, TVGN_CARET, 0);
    let h = send(tv, TVM_GETITEMHEIGHT, 0, 0) as i32;
    let Some(rc) = rect_of(tv, caret).filter(|r| caret != 0 && r.top >= 0 && h > 0) else { return };
    let top = next(tv, TVGN_FIRSTVISIBLE, 0);
    let (mut first, mut above) = (top, (rc.top / h) as usize);
    while above < pins(tv, first).len() {
        let up = next(tv, TVGN_PREVIOUSVISIBLE, first);
        if up == 0 {
            break;
        }
        (first, above) = (up, above + 1);
    }
    if first != top {
        send(tv, TVM_SELECTITEM, TVGN_FIRSTVISIBLE as usize, first);
    }
}

fn pinned_at(x: i32, y: i32) -> Option<isize> {
    SHOWN.with_borrow(|p| {
        if x < 0 || x >= p.width || y < 0 || p.row_h == 0 {
            return None;
        }
        p.rows.get((y / p.row_h) as usize).map(|r| r.item)
    })
}

unsafe extern "system" fn tree_proc(tv: HWND, msg: u32, wp: WPARAM, lp: LPARAM, _: usize, _: usize) -> LRESULT {
    unsafe {
        match msg {
            // the shell asks this for menus and for what is dropped here
            TVM_HITTEST => {
                let hit = &mut *(lp.0 as *mut TVHITTESTINFO);
                if let Some(item) = pinned_at(hit.pt.x, hit.pt.y) {
                    hit.hItem = HTREEITEM(item);
                    hit.flags = TVHT_ONITEMLABEL;
                    return LRESULT(item);
                }
            }
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK | WM_RBUTTONDOWN | WM_RBUTTONUP | WM_RBUTTONDBLCLK | WM_MOUSEMOVE => {
                let (x, y) = lparam_xy(lp);
                if let Some(item) = pinned_at(x, y) {
                    if msg == WM_LBUTTONDOWN {
                        let _ = SetFocus(Some(tv));
                        send(tv, TVM_SELECTITEM, TVGN_CARET as usize, item);
                        send(tv, TVM_ENSUREVISIBLE, 0, item);
                        uncover(tv);
                    } else if msg == WM_RBUTTONUP {
                        let p = screen_pt(tv, x, y);
                        send(tv, WM_CONTEXTMENU, tv.0 as usize, ((p.y << 16) | (p.x & 0xffff)) as isize);
                    } else if msg == WM_MOUSEMOVE {
                        DefSubclassProc(tv, WM_MOUSELEAVE, WPARAM(0), LPARAM(0)); // no highlight or tip for the row underneath
                    }
                    return LRESULT(0);
                }
            }
            _ => {}
        }
        // asked only for keys: the question comes through here too
        let caret = matches!(msg, WM_KEYDOWN | WM_CHAR).then(|| next(tv, TVGN_CARET, 0));
        let r = DefSubclassProc(tv, msg, wp, lp);
        if msg == WM_PAINT {
            follow(tv);
        } else if caret.is_some_and(|c| c != next(tv, TVGN_CARET, 0)) {
            uncover(tv);
        }
        r
    }
}

fn paint(dc: HDC, rc: RECT) {
    let (t, tv) = (theme(), HWND(unsafe { GetWindowLongPtrW(WIN.get(), GWLP_USERDATA) } as _));
    let font = HFONT(send(tv, WM_GETFONT, 0, 0) as _);
    let icons = HIMAGELIST(send(tv, TVM_GETIMAGELIST, TVSIL_NORMAL as usize, 0));
    let (mut iw, mut ih) = (0, 0);
    let _ = unsafe { ImageList_GetIconSize(icons, Some(&mut iw), Some(&mut ih)) };
    fill(dc, rc, t.side);
    SHOWN.with_borrow(|p| {
        for (i, row) in p.rows.iter().enumerate() {
            let top = i as i32 * p.row_h;
            let r = RECT { top, bottom: top + p.row_h, ..rc };
            if row.state & TVIS_SELECTED.0 != 0 {
                fill(dc, r, theme::mix(t.side, t.fg, 0.12));
            }
            let icon = RECT { left: row.left - s(3) - iw, right: row.left - s(3), ..r };
            if next(tv, TVGN_ROOT, 0) == row.item {
                glyph(dc, icon, G_STAR, 0xFFB900, ICON.get()); // only Favorites is a root that gets pinned
            } else {
                let style = ILD_TRANSPARENT.0 | (row.state & TVIS_OVERLAYMASK.0);
                let _ = unsafe { ImageList_Draw(icons, row.image, dc, icon.left, top + (p.row_h - ih) / 2, IMAGE_LIST_DRAW_STYLE(style)) };
            }
            text(dc, RECT { left: row.left + s(2), right: rc.right - s(2), ..r }, &row.name, t.fg, font, DT_END_ELLIPSIS);
        }
    });
    fill(dc, RECT { top: rc.bottom - 1, ..rc }, theme::mix(t.side, t.fg, 0.25));
}

pub extern "system" fn sticky_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_NCHITTEST => LRESULT(HTTRANSPARENT as isize),
        WM_ERASEBKGND => LRESULT(1),
        WM_PAINT => {
            buffered(hwnd, paint);
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
}

/// Lays the pinned rows over the tree `tv`, which sits in `ctl` in `host`.
pub fn attach(host: HWND, ctl: HWND, tv: HWND) -> Result<()> {
    unsafe {
        let win = host_window(w!("ExpliteSticky"), host)?;
        SetWindowLongPtrW(win, GWLP_USERDATA, tv.0 as isize);
        WIN.set(win);
        // the tree must not paint or scroll its pixels through the rows above it
        SetWindowLongPtrW(ctl, GWL_STYLE, GetWindowLongPtrW(ctl, GWL_STYLE) | WS_CLIPSIBLINGS.0 as isize);
        let _ = SetWindowSubclass(tv, Some(tree_proc), 2, 0);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Parents of each row of a tree given by its rows' depths, from the top row `first` on.
    fn pinned(depths: &[usize], first: usize, max: usize) -> Vec<usize> {
        stack(max, |k| {
            let mut up = Vec::new();
            let Some(mut d) = depths.get(first + k).copied() else { return up };
            for i in (0..first + k).rev() {
                if depths[i] < d {
                    d = depths[i];
                    up.insert(0, i);
                }
            }
            up
        })
    }

    #[test]
    fn hidden_parents_stack_up_and_leave_with_their_rows() {
        // 0 > 1 > 2 > (3, 4, 5, 6), then 7 beside 1 and 8 beside 0
        let t = [0, 1, 2, 3, 3, 3, 3, 1, 0];
        assert_eq!(pinned(&t, 0, 9), []); // nothing is scrolled away
        assert_eq!(pinned(&t, 1, 9), [0, 1, 2]);
        assert_eq!(pinned(&t, 3, 9), [0, 1, 2]);
        assert_eq!(pinned(&t, 6, 9), [0]); // row 7 is next, outside 1 and 2
        assert_eq!(pinned(&t, 8, 9), []);
        assert_eq!(pinned(&t, 3, 2), [1, 2]); // too little room: the nearest ones
        assert_eq!(pinned(&t, 3, 0), []);
    }
}
