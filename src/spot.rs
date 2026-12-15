//! The search box the global key brings up over any program: type, pick with the arrows, open.

use crate::everything::Item;
use crate::*;

/// waits a moment after typing, and again while the search engine starts
const TIMER_TYPE: usize = 1;
/// opens the selected result; wParam 1 = its folder
const WM_APP_RUN: u32 = WM_APP + 4;

#[derive(Default)]
struct Spot {
    hwnd: HWND,
    edit: HWND,
    list: HWND,
    /// results from this PC's Everything and from the network instance
    parts: [Vec<Item>; 2],
    items: Vec<Item>,
    status: String,
    /// window that had the focus before the box
    before: HWND,
    /// counts text changes; a query carries it, so late answers to older text are dropped
    seq: u32,
    /// the change whose results are on screen
    shown: u32,
    /// Enter (with Ctrl or not) pressed before the results for the text came
    enter: Option<bool>,
    /// tries so far while the search engine starts
    waited: u32,
    /// the network instance was brought up to date since the box opened
    synced: bool,
}

thread_local! {
    static SPOT: RefCell<Spot> = RefCell::new(Spot::default());
}

fn get<R>(f: impl FnOnce(&mut Spot) -> R) -> R {
    SPOT.with_borrow_mut(f)
}

pub fn window() -> HWND {
    get(|s| s.hwnd)
}

fn input_h() -> i32 {
    s(56)
}
fn foot_h() -> i32 {
    s(30)
}

/// Made once, hidden, at start, so the key shows it at once.
pub fn create() -> Result<()> {
    unsafe {
        // no owner: it must show while the main window is hidden and not pull it to the front
        let hwnd = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
            w!("ExpliteSpot"),
            None,
            WS_POPUP | WS_CLIPCHILDREN,
            0,
            0,
            100,
            100,
            None,
            None,
            Some(inst()),
            None,
        )?;
        // Everything may run elevated; let its WM_COPYDATA replies through UIPI.
        let _ = ChangeWindowMessageFilterEx(hwnd, WM_COPYDATA, MSGFLT_ALLOW, None);
        let edit = child(w!("EDIT"), "", WINDOW_STYLE(ES_AUTOHSCROLL as u32), hwnd, 0);
        let list = result_list(hwnd);
        get(|s| (s.hwnd, s.edit, s.list) = (hwnd, edit, list));
    }
    Ok(())
}

pub fn toggle() {
    if unsafe { IsWindowVisible(window()) }.as_bool() { hide(true) } else { open() }
}

/// Shows the empty box on the screen the mouse is on, in the current theme, language and fonts.
/// shortcut: sized for the main window's screen scale; use the target screen's when scales are mixed.
fn open() {
    let (hwnd, edit, list) = get(|s| (s.hwnd, s.edit, s.list));
    unsafe {
        get(|s| {
            s.before = GetForegroundWindow();
            s.synced = false;
        });
        dwm_theme(hwnd);
        let round = 2u32; // DWMWCP_ROUND, Windows 11
        let _ = DwmSetWindowAttribute(hwnd, DWMWINDOWATTRIBUTE(33), &round as *const _ as _, 4);
        style_list(list);
        set_text(hwnd, tr(T::ActSpotlight));
        send(edit, WM_SETFONT, BIG.get().0 as usize, 1);
        send(list, WM_SETFONT, FONT.get().0 as usize, 1);
        send(edit, EM_SETCUEBANNER, 1, wide(tr(T::CueSearch)).as_ptr() as isize);

        let mut pt = POINT::default();
        let _ = GetCursorPos(&mut pt);
        let mut m = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST), &mut m);
        let a = m.rcWork;
        let w = s(680).min(a.right - a.left);
        let (x, y) = ((a.left + a.right - w) / 2, a.top + (a.bottom - a.top) / 5);
        let _ = SetWindowPos(hwnd, None, x, y, w, input_h(), SWP_NOZORDER | SWP_NOACTIVATE);
        set_text(edit, "");
        changed();
        query();
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
        let _ = SetFocus(Some(edit));
        let _ = UpdateWindow(hwnd);
    }
    // the engine loads its index while the user types
    let _ = engine();
}

/// `back` gives the focus to the window that had it before.
fn hide(back: bool) {
    let (hwnd, before) = get(|s| (s.hwnd, s.before));
    unsafe {
        if back && GetForegroundWindow() == hwnd {
            let _ = SetForegroundWindow(before);
        }
        let _ = KillTimer(Some(hwnd), TIMER_TYPE);
        let _ = ShowWindow(hwnd, SW_HIDE);
    }
}

/// The text changed: what is on screen is no longer its result.
fn changed() {
    get(|s| {
        s.seq = s.seq.wrapping_add(1) & 0x7FFF_FFFF;
        s.enter = None;
        s.waited = 0;
    });
}

/// Number a query is sent with: the text change and which instance (0 this PC, 1 network) answers.
fn ticket(seq: u32, src: usize) -> u32 {
    seq << 1 | src as u32
}

fn set_status(text: &str) {
    get(|s| s.status = text.into());
    invalidate(window());
}

/// The Everything window to ask, starting the built-in copy if none runs; else what to tell the user.
fn engine() -> std::result::Result<HWND, T> {
    let ours = app(|a| a.ev_started) == Some(true);
    if let Some(h) = everything::WINDOW_CLASSES.iter().find_map(|c| find_class(c)) {
        // a copy just started answers with nothing until its index is loaded (IPC 401)
        let mut loaded = 1usize;
        if ours {
            unsafe { SendMessageTimeoutW(h, WM_USER, WPARAM(401), LPARAM(0), SMTO_ABORTIFHUNG | SMTO_BLOCK, 100, Some(&mut loaded)) };
        }
        return if loaded != 0 { Ok(h) } else { Err(T::EngineStarting) };
    }
    let ok = ours || (start_everything(Ev::Local) && app(|a| a.ev_started = true).is_some());
    Err(if ok { T::EngineStarting } else { T::EngineMissing })
}

fn query() {
    let (hwnd, edit, list, seq) = get(|s| (s.hwnd, s.edit, s.list, s.seq));
    // the whole PC, without the search panel's filters: what is typed is all that counts
    let q = everything::compose(&get_text(edit), everything::Opts::default(), None, false, &[]);
    get(|s| s.parts[1].clear());
    resize(!q.is_empty());
    if q.is_empty() {
        send(list, LVM_DELETEALLITEMS, 0, 0);
        get(|s| {
            s.parts[0].clear();
            s.items.clear();
            s.shown = seq;
        });
        set_status("");
        return;
    }
    select(0);
    if !get(|s| std::mem::replace(&mut s.synced, true)) {
        sync_net();
    }
    if let Some(net) = find_class(everything::NET_CLASS) {
        send_query(net, hwnd, ticket(seq, 1), &q);
    }
    match engine() {
        Ok(ev) => {
            if !send_query(ev, hwnd, ticket(seq, 0), &q) {
                set_status(tr(T::EngineNoRequest));
            }
        }
        Err(T::EngineStarting) if get(|s| s.waited) >= 100 => {
            // it may have been ended while explite sat in the tray; the next text starts it again
            app(|a| a.ev_started = false);
            set_status(tr(T::EngineNotStarted));
        }
        Err(why) => {
            set_status(tr(why));
            if why == T::EngineStarting {
                get(|s| s.waited += 1);
                unsafe {
                    SetTimer(Some(hwnd), TIMER_TYPE, 300, None);
                }
            }
        }
    }
}

/// An answer came; `id` is the ticket its query was sent with.
fn answer(id: u32, buf: &[u8]) {
    let (list, seq) = get(|s| (s.list, s.seq));
    let src = (id & 1) as usize;
    if id != ticket(seq, src) {
        return;
    }
    let Some(items) = everything::parse_reply(buf) else { return set_status(tr(T::ReadFail)) };
    let parts = get(|s| {
        s.parts[src] = items;
        s.parts.clone()
    });
    // network results join below, so the row the user is on stays
    let at = selected();
    let items = fill_results(list, parts);
    set_status(&tr(T::Count).replace("{n}", &items.len().to_string()));
    get(|s| s.items = items);
    select(at);
    if src == 0 {
        get(|s| s.shown = seq);
        if let Some(ctrl) = get(|s| s.enter.take()) {
            // not from here: the engine is still waiting in its SendMessage, where COM calls fail
            unsafe {
                let _ = PostMessageW(Some(window()), WM_APP_RUN, WPARAM(ctrl as usize), LPARAM(0));
            }
        }
    }
}

fn selected() -> i32 {
    send(get(|s| s.list), LVM_GETNEXTITEM, usize::MAX, LVNI_SELECTED as isize).max(0) as i32
}

/// Selects row `i`, or the nearest one there is.
fn select(i: i32) {
    let (list, n) = get(|s| (s.list, s.items.len() as i32));
    if n == 0 {
        return;
    }
    let i = i.clamp(0, n - 1) as usize;
    let on = LIST_VIEW_ITEM_STATE_FLAGS(LVIS_SELECTED.0 | LVIS_FOCUSED.0);
    let it = LVITEMW { state: on, stateMask: on, ..Default::default() };
    send(list, LVM_SETITEMSTATE, i, &it as *const _ as isize);
    send(list, LVM_ENSUREVISIBLE, i, 0);
}

/// A key pressed in the box. True when it was used.
pub fn key(at: HWND, vk: VIRTUAL_KEY, ctrl: bool) -> bool {
    let hwnd = window();
    if at != hwnd && !unsafe { IsChild(hwnd, at) }.as_bool() {
        return false;
    }
    match vk {
        VK_ESCAPE => hide(true),
        VK_DOWN => select(selected() + 1),
        VK_UP => select(selected() - 1),
        VK_NEXT => select(selected() + 10),
        VK_PRIOR => select(selected() - 10),
        // the rows may still be those of the text before
        VK_RETURN if get(|s| s.shown != s.seq) => get(|s| s.enter = Some(ctrl)),
        VK_RETURN => run(ctrl),
        _ => return false,
    }
    true
}

/// Folder a result sits in; a drive sits in This PC.
fn parent(it: &Item) -> String {
    match it.path.as_str() {
        "" => THIS_PC.into(),
        p if p.ends_with(':') => format!("{p}\\"),
        p => p.into(),
    }
}

/// Opens the selected result: a folder in a new explite tab, a file in its program.
/// With `locate`, its folder opens in a new tab with the result selected.
fn run(locate: bool) {
    let at = selected() as usize;
    let Some(it) = get(|s| s.items.get(at).cloned()) else { return };
    let (full, dir) = (it.full(), parent(&it));
    let mut ok = std::path::Path::new(&full).try_exists().unwrap_or(true);
    if ok && (it.folder || locate) {
        let Some(p) = app(|a| a.active) else { return };
        tray::show_main();
        new_tab(p, Some(if locate { dir.clone() } else { full.clone() }));
        if locate {
            app(|a| a.pending_select = Some((p, dir, full, 0)));
        }
    } else if ok {
        let (file, at) = (HSTRING::from(&full), HSTRING::from(&dir));
        ok = unsafe { ShellExecuteW(Some(window()), None, &file, None, &at, SW_SHOWNORMAL) }.0 as isize > 32;
    }
    if ok {
        hide(false);
    } else {
        unsafe {
            MessageBeep(MB_ICONWARNING).ok();
        }
        set_status(tr(T::SpotFail));
    }
}

/// The box is just the input line until something is typed.
fn resize(full: bool) {
    let hwnd = window();
    let mut r = RECT::default();
    unsafe {
        let _ = GetWindowRect(hwnd, &mut r);
        let h = if full { s(430) } else { input_h() };
        let _ = SetWindowPos(hwnd, None, 0, 0, r.right - r.left, h, SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE);
    }
}

fn arrange(w: i32, h: i32) {
    let (edit, list) = get(|s| (s.edit, s.list));
    place(edit, s(52), (input_h() - s(26)) / 2, w - s(68), s(26));
    let lw = w - 2 * s(8);
    place(list, s(8), input_h() + s(6), lw, h - input_h() - s(6) - foot_h());
    let name = lw * 9 / 20;
    send(list, LVM_SETCOLUMNWIDTH, 0, name as isize);
    send(list, LVM_SETCOLUMNWIDTH, 1, (lw - name - s(20)) as isize);
}

fn paint(dc: HDC, rc: RECT) {
    let t = theme();
    let head = RECT { bottom: input_h(), ..rc };
    fill(dc, rc, t.side);
    fill(dc, head, t.input);
    glyph(dc, RECT { left: s(8), right: s(48), ..head }, G_SEARCH, t.dim(), ICON.get());
    if rc.bottom > head.bottom {
        fill(dc, RECT { top: head.bottom, bottom: head.bottom + 1, ..rc }, t.border());
        let foot = RECT { left: s(16), top: rc.bottom - foot_h(), right: rc.right - s(16), ..rc };
        let hint = tr(T::SpotHint);
        let status = get(|s| s.status.clone());
        text(dc, RECT { right: foot.right - text_width(dc, hint) - s(12), ..foot }, &status, t.fg, FONT.get(), DT_LEFT | DT_END_ELLIPSIS);
        text(dc, foot, hint, t.dim(), FONT.get(), DT_RIGHT);
    }
}

/// The selected row in the accent color: the focus stays in the input, and dark themes barely
/// show the selection of a list without it.
fn draw_row(cd: &mut NMLVCUSTOMDRAW) -> LRESULT {
    let d = &mut cd.nmcd;
    if d.dwDrawStage == CDDS_PREPAINT {
        return LRESULT(CDRF_NOTIFYITEMDRAW as isize);
    }
    if d.dwDrawStage == CDDS_ITEMPREPAINT && d.dwItemSpec as i32 == selected() {
        let t = theme();
        let back = theme::mix(t.side, t.accent, 0.3);
        d.uItemState = NMCUSTOMDRAW_DRAW_STATE_FLAGS(d.uItemState.0 & !(CDIS_SELECTED.0 | CDIS_FOCUS.0));
        fill(d.hdc, d.rc, back);
        cd.clrTextBk = cr(back);
        return LRESULT(CDRF_NEWFONT as isize);
    }
    LRESULT(CDRF_DODEFAULT as isize)
}

pub extern "system" fn spot_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_ERASEBKGND => return LRESULT(1),
            WM_PAINT => {
                buffered(hwnd, paint);
                return LRESULT(0);
            }
            WM_SIZE => {
                let (w, h) = lparam_xy(lp);
                arrange(w, h);
                invalidate(hwnd);
            }
            WM_CTLCOLOREDIT => {
                let t = theme();
                return ctl_color(wp, t.fg, t.input, BRUSHES.get().0);
            }
            // another window was clicked or opened
            WM_ACTIVATE if wp.0 & 0xffff == WA_INACTIVE as usize => hide(false),
            WM_CLOSE => {
                hide(true);
                return LRESULT(0);
            }
            WM_COMMAND if (wp.0 >> 16) as u32 == EN_CHANGE => {
                changed();
                SetTimer(Some(hwnd), TIMER_TYPE, 50, None);
            }
            WM_TIMER if wp.0 == TIMER_TYPE => {
                let _ = KillTimer(Some(hwnd), TIMER_TYPE);
                query();
            }
            WM_APP_RUN => run(wp.0 != 0),
            WM_COPYDATA => {
                let cds = &*(lp.0 as *const COPYDATASTRUCT);
                if !cds.lpData.is_null() {
                    answer(cds.dwData as u32, std::slice::from_raw_parts(cds.lpData as *const u8, cds.cbData as usize));
                    return LRESULT(1);
                }
            }
            WM_NOTIFY => match (*(lp.0 as *const NMHDR)).code {
                NM_CUSTOMDRAW => return draw_row(&mut *(lp.0 as *mut NMLVCUSTOMDRAW)),
                LVN_ITEMACTIVATE => run(GetKeyState(VK_CONTROL.0 as i32) < 0),
                // typing goes on after a click on a row
                NM_CLICK => {
                    let _ = SetFocus(Some(get(|s| s.edit)));
                }
                _ => {}
            },
            _ => {}
        }
        DefWindowProcW(hwnd, msg, wp, lp)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parent_folder_of_a_result() {
        let it = |name: &str, path: &str| Item { name: name.into(), path: path.into(), folder: false };
        assert_eq!(parent(&it("a.txt", "D:\\work")), "D:\\work");
        assert_eq!(parent(&it("a.txt", "D:")), "D:\\");
        assert_eq!(parent(&it("C:", "")), THIS_PC);
    }

    #[test]
    fn answers_to_older_text_are_told_apart() {
        assert_ne!(ticket(7, 0), ticket(8, 0));
        assert_ne!(ticket(7, 1), ticket(8, 0));
        assert_eq!(ticket(0x7FFF_FFFF, 1) >> 1, 0x7FFF_FFFF);
    }
}
