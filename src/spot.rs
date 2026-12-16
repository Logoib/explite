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
    /// "add extension" box after the filter chips
    ext: HWND,
    list: HWND,
    /// filter chip the keyboard is on (Tab), toggled with Space; typing still goes to the text
    at: Option<Chip>,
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

pub fn input_h() -> i32 {
    s(56)
}
/// Height of the input line, the filter chips and the line of search tips, in a box `w` wide.
fn head_h(w: i32) -> i32 {
    chip_layout(Ui::Spot, w).2 + s(30)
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
        let ext = child(w!("EDIT"), "", WINDOW_STYLE(ES_AUTOHSCROLL as u32), hwnd, 0);
        let _ = autocomplete(ext); // the edit control keeps it
        let list = result_list(hwnd);
        get(|s| (s.hwnd, s.edit, s.ext, s.list) = (hwnd, edit, ext, list));
    }
    Ok(())
}

pub fn toggle() {
    if unsafe { IsWindowVisible(window()) }.as_bool() { hide(true) } else { open() }
}

/// Shows the empty box on the screen the mouse is on, in the current theme, language and fonts.
/// shortcut: sized for the main window's screen scale; use the target screen's when scales are mixed.
fn open() {
    let (hwnd, edit, ext, list) = get(|s| (s.hwnd, s.edit, s.ext, s.list));
    unsafe {
        get(|s| {
            s.before = GetForegroundWindow();
            s.synced = false;
            s.at = None;
        });
        dwm_theme(hwnd);
        let round = 2u32; // DWMWCP_ROUND, Windows 11
        let _ = DwmSetWindowAttribute(hwnd, DWMWINDOWATTRIBUTE(33), &round as *const _ as _, 4);
        style_list(list);
        set_text(hwnd, tr(T::ActSpotlight));
        send(edit, WM_SETFONT, BIG.get().0 as usize, 1);
        send(list, WM_SETFONT, FONT.get().0 as usize, 1);
        send(ext, WM_SETFONT, FONT.get().0 as usize, 1);
        send(edit, EM_SETCUEBANNER, 1, wide(tr(T::CueSearch)).as_ptr() as isize);
        send(ext, EM_SETCUEBANNER, 1, wide(tr(T::CueExt)).as_ptr() as isize);

        let mut pt = POINT::default();
        let _ = GetCursorPos(&mut pt);
        let mut m = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST), &mut m);
        let a = m.rcWork;
        let w = s(680).min(a.right - a.left);
        let (x, y) = ((a.left + a.right - w) / 2, a.top + (a.bottom - a.top) / 5);
        let _ = SetWindowPos(hwnd, None, x, y, w, head_h(w), SWP_NOZORDER | SWP_NOACTIVATE);
        set_text(edit, "");
        set_text(ext, "");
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
    if pop_ui() == Ui::Spot {
        close_pop();
    }
    unsafe {
        if back && GetForegroundWindow() == hwnd {
            let _ = SetForegroundWindow(before);
        }
        let _ = KillTimer(Some(hwnd), TIMER_TYPE);
        let _ = ShowWindow(hwnd, SW_HIDE);
    }
}

/// The text or the filter changed: what is on screen is no longer its result.
fn changed() {
    get(|s| {
        s.seq = s.seq.wrapping_add(1) & 0x7FFF_FFFF;
        s.enter = None;
        s.waited = 0;
    });
}

/// Searches again at once with the new filter; typing goes on in the text.
pub fn filter_changed() {
    let (hwnd, edit) = get(|s| (s.hwnd, s.edit));
    unsafe {
        let _ = KillTimer(Some(hwnd), TIMER_TYPE);
        let _ = SetFocus(Some(edit));
    }
    changed();
    query();
    // the chips may have moved to other rows
    let mut rc = RECT::default();
    unsafe {
        let _ = GetClientRect(hwnd, &mut rc);
    }
    arrange(rc.right, rc.bottom);
    invalidate(hwnd);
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
    // the whole PC, with this box's own filter; a filter alone lists nothing, so the box opens small
    let text = get_text(edit);
    let q = match text.trim() {
        "" => String::new(),
        _ => SPOT_FILTER.with_borrow(|f| everything::compose(&text, f.opts, None, f.folder, &f.exts())),
    };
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

/// The next stop of Tab: the text, each toggle and chip, then the "add extension" box (None).
fn next_stop(chips: &[Chip], now: Option<Option<Chip>>, back: bool) -> Option<Option<Chip>> {
    let mut stops = vec![Some(None)];
    let (opts, rest): (Vec<Chip>, Vec<Chip>) = chips.iter().partition(|c| matches!(c, Chip::Opt(_)));
    stops.extend(opts.into_iter().chain(rest).map(|c| Some(Some(c))));
    stops.push(None);
    let i = stops.iter().position(|x| *x == now).unwrap_or(0);
    stops[(i + if back { stops.len() - 1 } else { 1 }) % stops.len()]
}

/// Moves the keyboard to the next filter, or back to the one before.
fn tab(back: bool) {
    let (hwnd, edit, ext, at) = get(|s| (s.hwnd, s.edit, s.ext, s.at));
    let mut rc = RECT::default();
    unsafe {
        let _ = GetClientRect(hwnd, &mut rc);
        let chips: Vec<Chip> = chip_layout(Ui::Spot, rc.right).0.into_iter().map(|c| c.0).collect();
        let to = next_stop(&chips, if GetFocus() == ext { None } else { Some(at) }, back);
        get(|s| s.at = to.flatten());
        let _ = SetFocus(Some(if to.is_none() { ext } else { edit }));
    }
    invalidate(hwnd);
}

/// Keys of the open filter popup: arrows move, Space presses, Esc closes.
fn pop_key(vk: VIRTUAL_KEY) -> bool {
    let arrow = [(VK_LEFT, -1, 0), (VK_RIGHT, 1, 0), (VK_UP, 0, -1), (VK_DOWN, 0, 1)].into_iter().find(|a| a.0 == vk);
    if let (true, Some((_, dx, dy))) = (POP_DATE.get(), arrow) {
        POP_HOVER.set(Some(POP_HOVER.get().map_or(0, |i| when::neighbour(i, dx, dy))));
        invalidate(POP.get());
        return true;
    }
    let (n, cols) = (everything::DEV.len() as i32, POP_COLS as i32);
    let step = match vk {
        VK_LEFT => -1,
        VK_RIGHT => 1,
        VK_UP => -cols,
        VK_DOWN => cols,
        VK_SPACE => {
            if let Some(i) = POP_HOVER.get() {
                pop_click(i);
            }
            return true;
        }
        _ => {
            close_pop();
            return vk == VK_ESCAPE;
        }
    };
    let now = POP_HOVER.get().filter(|i| *i < n as usize).map(|i| i as i32);
    let to = now.map_or(0, |i| if (0..n).contains(&(i + step)) { i + step } else { i });
    POP_HOVER.set(Some(to as usize));
    invalidate(POP.get());
    true
}

/// A key pressed in the box. True when it was used.
pub fn key(at: HWND, vk: VIRTUAL_KEY, ctrl: bool, shift: bool) -> bool {
    let (hwnd, edit, ext) = get(|s| (s.hwnd, s.edit, s.ext));
    if at != hwnd && !unsafe { IsChild(hwnd, at) }.as_bool() {
        return false;
    }
    if pop_ui() == Ui::Spot && pop_key(vk) {
        return true;
    }
    if at == ext && vk != VK_TAB {
        // the other keys belong to the suggestions
        if !matches!(vk, VK_RETURN | VK_ESCAPE) {
            return false;
        }
        if vk == VK_RETURN {
            add_exts(Ui::Spot, &get_text(ext));
            relayout(); // the search panel offers the added ones too
        }
        set_text(ext, "");
        filter_changed();
        return true;
    }
    match vk {
        VK_TAB if !ctrl => tab(shift),
        VK_SPACE if at == edit && get(|s| s.at.is_some()) => {
            let mut rc = RECT::default();
            unsafe {
                let _ = GetClientRect(hwnd, &mut rc);
            }
            if let Some(c) = get(|s| s.at) {
                click_chip(Ui::Spot, c, hwnd, rc.right);
            }
            if pop_ui() == Ui::Spot {
                POP_HOVER.set(Some(0));
            }
        }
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

/// The box is just the input line and the filter until something is typed.
fn resize(full: bool) {
    let hwnd = window();
    let mut r = RECT::default();
    unsafe {
        let _ = GetWindowRect(hwnd, &mut r);
        let w = r.right - r.left;
        let h = head_h(w) + if full { s(374) } else { 0 };
        let _ = SetWindowPos(hwnd, None, 0, 0, w, h, SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE);
    }
}

fn arrange(w: i32, h: i32) {
    let (edit, ext, list) = get(|s| (s.edit, s.ext, s.list));
    place(edit, s(52), (input_h() - s(26)) / 2, opt_rects(Ui::Spot, w)[0].left - s(60), s(26));
    let add = chip_layout(Ui::Spot, w).1;
    place(ext, add.left + s(8), (add.top + add.bottom - s(18)) / 2, add.right - add.left - s(12), s(18));
    let lw = w - 2 * s(8);
    place(list, s(8), head_h(w) + s(6), lw, h - head_h(w) - s(6) - foot_h());
    let name = lw * 9 / 20;
    send(list, LVM_SETCOLUMNWIDTH, 0, name as isize);
    send(list, LVM_SETCOLUMNWIDTH, 1, (lw - name - s(20)) as isize);
}

fn paint(dc: HDC, rc: RECT) {
    let t = theme();
    let line = RECT { bottom: input_h(), ..rc };
    fill(dc, rc, t.side);
    fill(dc, line, t.input);
    fill(dc, RECT { top: line.bottom, bottom: line.bottom + 1, ..rc }, t.border());
    glyph(dc, RECT { left: s(8), right: s(48), ..line }, G_SEARCH, t.dim(), ICON.get());
    paint_chips(dc, Ui::Spot, rc.right);
    let at = get(|s| s.at);
    if let Some((_, r)) = chip_layout(Ui::Spot, rc.right).0.into_iter().find(|(c, _)| Some(*c) == at) {
        frame(dc, grow(r, s(2)), t.fg, s(1).max(1));
    }
    let head = head_h(rc.right);
    // how words combine; a regular expression has its own way
    if !SPOT_FILTER.with_borrow(|f| f.opts.regex) {
        let tip = RECT { left: s(18), top: head - s(26), right: rc.right - s(16), bottom: head - s(6) };
        text(dc, tip, tr(T::SpotTip), t.dim(), FONT.get(), DT_LEFT | DT_END_ELLIPSIS);
    }
    if rc.bottom > head {
        fill(dc, RECT { top: head, bottom: head + 1, ..rc }, t.border());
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
            WM_MOUSEMOVE | WM_MOUSELEAVE => chip_mouse(Ui::Spot, hwnd, msg, lp),
            WM_LBUTTONUP => {
                get(|s| s.at = None);
                chip_mouse(Ui::Spot, hwnd, msg, lp);
                let _ = SetFocus(Some(get(|s| s.edit)));
                invalidate(hwnd);
            }
            WM_COMMAND if (wp.0 >> 16) as u32 == EN_CHANGE && lp.0 == get(|s| s.edit).0 as isize => {
                if get(|s| s.at.take()).is_some() {
                    invalidate(hwnd);
                }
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
    fn tab_goes_round_every_filter() {
        // as laid out: chips first, the toggles in the input line last
        let chips = [Chip::Folder, Chip::Dev, Chip::Opt(0)];
        let (mut now, mut seen) = (Some(None), Vec::new());
        for _ in 0..5 {
            now = next_stop(&chips, now, false);
            seen.push(now);
        }
        let c = |c| Some(Some(c));
        assert!(seen == [c(Chip::Opt(0)), c(Chip::Folder), c(Chip::Dev), None, Some(None)]);
        assert!(next_stop(&chips, Some(None), true).is_none());
        // the chip it was on is gone
        assert!(next_stop(&chips, c(Chip::Custom(3)), false) == c(Chip::Opt(0)));
    }

    #[test]
    fn answers_to_older_text_are_told_apart() {
        assert_ne!(ticket(7, 0), ticket(8, 0));
        assert_ne!(ticket(7, 1), ticket(8, 0));
        assert_eq!(ticket(0x7FFF_FFFF, 1) >> 1, 0x7FFF_FFFF);
    }
}
