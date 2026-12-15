//! Staying in the background: the tray icon, the global search key and starting with Windows.

use crate::*;
use std::hash::{DefaultHasher, Hash, Hasher};
use windows::Win32::System::Registry::{
    HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ, RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW,
};

/// Messages from the tray icon; lParam is the mouse message.
pub const WM_APP_TRAY: u32 = WM_APP + 3;
// WM_COMMAND ids of the main window: the tray menu's choices, and ID_SHOW from a second explite
pub const ID_SHOW: u16 = 210;
pub const ID_PREFS: u16 = 211;
pub const ID_QUIT: u16 = 212;
/// Command-line word that starts explite in the tray with no window.
pub const ARG: &str = "--tray";

/// Window property of the one explite per profile that owns the tray icon and the global key.
const MARK: PCWSTR = w!("explite.resident");
const RUN: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
const RUN_NAME: PCWSTR = w!("explite");

thread_local! {
    /// the user's "closing the window keeps it in the tray" setting
    pub static ON_CLOSE: Cell<bool> = const { Cell::new(true) };
    /// the user was told once that the closed window stays in the tray
    pub static TOLD: Cell<bool> = const { Cell::new(false) };
    static RESIDENT: Cell<bool> = const { Cell::new(false) };
    static QUITTING: Cell<bool> = const { Cell::new(false) };
    /// how the window first appears, while explite started in the tray and was not opened yet
    static SHOW_AS: Cell<Option<SHOW_WINDOW_CMD>> = const { Cell::new(None) };
    /// which of the global action's two keys another program holds
    static TAKEN: Cell<[bool; 2]> = const { Cell::new([false; 2]) };
    /// "TaskbarCreated": Explorer restarted and lost every tray icon
    pub static TASKBAR: Cell<u32> = const { Cell::new(0) };
}

/// Value of MARK. It differs per session file, so a copy run with another profile is left alone.
fn profile() -> HANDLE {
    let mut h = DefaultHasher::new();
    session::file().hash(&mut h);
    HANDLE(((h.finish() as u32 >> 1) | 1) as usize as _)
}

fn resident() -> Option<HWND> {
    let mut h = None;
    loop {
        h = Some(unsafe { FindWindowExW(None, h, w!("ExpliteMain"), None) }.ok().filter(|w| !w.is_invalid())?);
        if unsafe { GetPropW(h?, MARK) } == profile() {
            return h;
        }
    }
}

/// True when an explite already in the tray takes over this start, so this process can end.
pub fn hand_over(background: bool, folders: bool) -> bool {
    let Some(h) = resident() else { return false };
    if background {
        return true;
    }
    unsafe {
        if folders || IsWindowVisible(h).as_bool() {
            return false;
        }
        let mut pid = 0;
        GetWindowThreadProcessId(h, Some(&mut pid));
        let _ = AllowSetForegroundWindow(pid);
        PostMessageW(Some(h), WM_COMMAND, WPARAM(ID_SHOW as usize), LPARAM(0)).is_ok()
    }
}

/// Takes the tray icon and the global key, unless another explite of this profile has them.
/// shortcut: a second window does not take over when the first one quits; do so if people run several.
pub fn start(main: HWND) {
    if resident().is_some() {
        return;
    }
    RESIDENT.set(true);
    unsafe {
        let _ = SetPropW(main, MARK, Some(profile()));
        TASKBAR.set(RegisterWindowMessageW(w!("TaskbarCreated")));
    }
    icon(main, NIM_ADD);
    register_keys();
    if let Some(text) = taken_text() {
        notify(main, NIIF_WARNING, &text);
    }
}

/// Shows a notification from the tray icon.
fn notify(main: HWND, kind: NOTIFY_ICON_INFOTIP_FLAGS, text: &str) {
    let mut d = NOTIFYICONDATAW { uFlags: NIF_INFO, dwInfoFlags: kind, ..data(main) };
    put(&mut d.szInfoTitle, "explite");
    put(&mut d.szInfo, text);
    unsafe {
        let _ = Shell_NotifyIconW(NIM_MODIFY, &d);
    }
}

pub fn end(main: HWND) {
    if RESIDENT.get() {
        icon(main, NIM_DELETE);
        unsafe {
            // a start from now on must not be handed to this window
            let _ = RemovePropW(main, MARK);
        }
    }
}

fn data(main: HWND) -> NOTIFYICONDATAW {
    NOTIFYICONDATAW { cbSize: size_of::<NOTIFYICONDATAW>() as u32, hWnd: main, uID: 1, ..Default::default() }
}

/// Copies `s` into a fixed, zeroed text field, cut to fit with its ending NUL.
fn put(field: &mut [u16], s: &str) {
    let last = field.len() - 1;
    for (to, c) in field[..last].iter_mut().zip(s.encode_utf16()) {
        *to = c;
    }
}

/// Adds, updates or removes the tray icon; it wears the window's small icon, so it follows the theme.
pub fn icon(main: HWND, op: NOTIFY_ICON_MESSAGE) {
    if !RESIDENT.get() {
        return;
    }
    let mut d = NOTIFYICONDATAW {
        uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
        uCallbackMessage: WM_APP_TRAY,
        hIcon: HICON(send(main, WM_GETICON, ICON_SMALL as usize, 0) as _),
        ..data(main)
    };
    put(&mut d.szTip, &with_keys("explite", keys::Act::Spotlight, " (", ")"));
    unsafe {
        let _ = Shell_NotifyIconW(op, &d);
    }
}

/// Registers the global action's keys with Windows again, after a start or a change in the settings.
pub fn register_keys() {
    let Some(main) = app(|a| a.main).filter(|_| RESIDENT.get()) else { return };
    let set = KEYS.with_borrow(|m| m[act_index(keys::Act::Spotlight)]);
    let mut taken = [false; 2];
    unsafe {
        // both go first, so a key can move from one slot to the other
        for i in 0..2 {
            let _ = UnregisterHotKey(Some(main), i);
        }
        for (i, k) in set.into_iter().enumerate().filter(|(_, k)| keys::global_ok(*k)) {
            let mods = [(keys::CTRL, MOD_CONTROL), (keys::ALT, MOD_ALT), (keys::SHIFT, MOD_SHIFT)]
                .into_iter()
                .filter(|(bit, _)| k & bit != 0)
                .fold(MOD_NOREPEAT, |m, (_, f)| m | f);
            taken[i] = RegisterHotKey(Some(main), i as i32, mods, k & 0xFFFF).is_err();
        }
    }
    TAKEN.set(taken);
}

/// Whether the global action's key in `slot` could not be registered.
pub fn is_taken(slot: usize) -> bool {
    TAKEN.get()[slot]
}

/// What to tell the user when another program holds the global key.
pub fn taken_text() -> Option<String> {
    let slot = (0..2).find(|s| is_taken(*s))?;
    let k = KEYS.with_borrow(|m| m[act_index(keys::Act::Spotlight)][slot]);
    Some(tr(T::KeyTaken).replace("{name}", &keys::name(k, 0)))
}

/// The global key was pressed (WM_HOTKEY).
pub fn hotkey(lp: LPARAM) {
    let (set, capture) = SET.with_borrow(|s| (s.hwnd, s.capture));
    if capture.is_some() && unsafe { GetFocus() } == set {
        // Windows keeps the key from the settings' shortcut box, so it is handed on
        let (mods, vk) = (HOT_KEY_MODIFIERS(lp.0 as u32 & 0xFFFF), (lp.0 >> 16) as u32 & 0xFFFF);
        let pressed = [(keys::CTRL, MOD_CONTROL), (keys::ALT, MOD_ALT), (keys::SHIFT, MOD_SHIFT)]
            .into_iter()
            .filter(|(_, f)| mods.contains(*f))
            .fold(vk, |k, (bit, _)| k | bit);
        take_key(set, VIRTUAL_KEY(vk as u16), pressed);
        return;
    }
    spot::toggle();
}

/// Whether closing the window should only hide it. Closing it while hidden means quit.
pub fn stays(main: HWND) -> bool {
    RESIDENT.get() && ON_CLOSE.get() && !QUITTING.get() && unsafe { IsWindowVisible(main) }.as_bool()
}

/// Says once, ever, that the window the user is closing stays in the tray. Before the session is saved,
/// so the saved one knows.
pub fn tell_once(main: HWND) {
    if stays(main) && !TOLD.replace(true) {
        notify(main, NIIF_INFO, tr(T::TrayFirst));
    }
}

pub fn hide(main: HWND) {
    close_pop();
    close_intro();
    let set = SET.with_borrow(|s| s.hwnd);
    unsafe {
        if !set.is_invalid() {
            let _ = DestroyWindow(set);
        }
        let _ = ShowWindow(main, SW_HIDE);
    }
}

/// Leaves the window hidden at start; `cmd` is how it would have been shown.
pub fn start_hidden(cmd: SHOW_WINDOW_CMD) {
    SHOW_AS.set(Some(if cmd == SW_SHOWMAXIMIZED { cmd } else { SW_SHOWNORMAL }));
}

/// The window was last maximized but has not been shown since explite started in the tray.
pub fn waits_maximized() -> bool {
    SHOW_AS.get() == Some(SW_SHOWMAXIMIZED)
}

pub fn show_main() {
    let Some(main) = app(|a| a.main) else { return };
    unsafe {
        let cmd = SHOW_AS.take().unwrap_or(if IsIconic(main).as_bool() { SW_RESTORE } else { SW_SHOW });
        let _ = ShowWindow(main, cmd);
        let _ = SetForegroundWindow(main);
    }
}

/// The user clicked the tray icon.
pub fn clicked(main: HWND, mouse: u32) {
    if mouse == WM_LBUTTONUP {
        show_main();
    } else if mouse == WM_RBUTTONUP {
        // the menu closes on a click elsewhere only if its owner is the foreground window;
        // the hidden search box owns it, so the main window is not pulled to the front
        let owner = spot::window();
        let mut pt = POINT::default();
        unsafe {
            let _ = GetCursorPos(&mut pt);
            let _ = SetForegroundWindow(owner);
        }
        let items = [
            item(ID_SHOW as usize, tr(T::TrayOpen)),
            item(ID_PREFS as usize, tr(T::TrayPrefs)),
            item(0, ""),
            item(ID_QUIT as usize, tr(T::TrayQuit)),
        ];
        send(main, WM_COMMAND, popup_on(owner, &items, pt), 0);
    }
}

/// A choice from the tray menu.
pub fn command(main: HWND, id: u16) {
    match id {
        ID_SHOW => show_main(),
        ID_PREFS => {
            show_main();
            if SET.with_borrow(|s| s.hwnd.is_invalid()) {
                open_settings();
            }
        }
        ID_QUIT => {
            QUITTING.set(true);
            send(main, WM_CLOSE, 0, 0);
        }
        _ => {}
    }
}

fn run_line() -> Option<String> {
    Some(format!("\"{}\" {ARG}", std::env::current_exe().ok()?.display()))
}

/// Whether Windows starts this exe at sign-in. The registry is the only record of it.
pub fn autostart() -> bool {
    let mut buf = [0u16; 1024];
    let mut n = size_of_val(&buf) as u32;
    let r = unsafe {
        RegGetValueW(HKEY_CURRENT_USER, RUN, RUN_NAME, RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr() as _), Some(&mut n))
    };
    r == NO_ERROR && run_line().is_some_and(|l| l.eq_ignore_ascii_case(&wstr(&buf)))
}

pub fn set_autostart(on: bool) {
    let Some(line) = run_line() else { return };
    let line = wide(&line);
    let r = unsafe {
        if on {
            RegSetKeyValueW(HKEY_CURRENT_USER, RUN, RUN_NAME, REG_SZ.0, Some(line.as_ptr() as _), line.len() as u32 * 2)
        } else {
            RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, RUN_NAME)
        }
    };
    if r != NO_ERROR {
        unsafe {
            MessageBeep(MB_ICONWARNING).ok();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_text_is_cut_and_stays_terminated() {
        let mut f = [0u16; 4];
        put(&mut f, "한글abc");
        assert_eq!(wstr(&f), "한글a");
        assert_eq!(f[3], 0);
        let mut f = [0u16; 8];
        put(&mut f, "ab");
        assert_eq!(wstr(&f), "ab");
    }
}
