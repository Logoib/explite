#![windows_subsystem = "windows"]
//! explite: light multi-pane file explorer. Each tab hosts the Windows shell view
//! (IExplorerBrowser), so overlays, context menus, WSL and UNC paths come from the shell.
//! The title bar, toolbar and tab strips are drawn here so they follow the color theme.

mod anim;
mod comp;
mod everything;
mod groups;
mod i18n;
mod keys;
mod layout;
mod maildrop;
mod net;
mod session;
mod spot;
mod sticky;
mod theme;
mod tray;
mod when;

use groups::{Group, Item};
use i18n::T;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ops::Range;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Globalization::GetUserDefaultUILanguage;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::NetworkManagement::WNet::WNetGetConnectionW;
use windows::Win32::Storage::EnhancedStorage::PKEY_Home_IsPinned;
use windows::Win32::Storage::FileSystem::{
    FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_NORMAL, FILE_NOTIFY_CHANGE_FILE_NAME, FILE_NOTIFY_CHANGE_LAST_WRITE,
    FindFirstChangeNotificationW, FindNextChangeNotification, GetDriveTypeW, GetLogicalDrives, GetVolumeInformationW,
};
use windows::Win32::System::Com::*;
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::System::Diagnostics::Debug::MessageBeep;
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress, LoadLibraryW};
use windows::Win32::System::Ole::{IOleWindow, OleInitialize};
use windows::Win32::System::Threading::{
    GetProcessIoCounters, GetStartupInfoW, INFINITE, IO_COUNTERS, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    PROCESS_SYNCHRONIZE, PROCESS_TERMINATE, STARTF_USESHOWWINDOW, STARTUPINFOW, TerminateProcess, WaitForSingleObject,
};
use windows::Win32::UI::Controls::*;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::*;

use layout::{Hit, Layout};
use session::{PaneS, Session, TabS};

const MAX_PANES: usize = 4;
const THIS_PC: &str = "::{20D04FE0-3AEA-1069-A2D8-08002B30309D}";
/// Explorer's Home (Quick access): pinned folders in the user's order, plus recent and often-used items.
const QUICK_ACCESS: &str = "::{679F85CB-0220-4080-B29B-5540CC05AAB6}";
const WM_APP_NAV: u32 = WM_APP + 1;
const WM_APP_TREE: u32 = WM_APP + 2;
/// the shell says Quick access changed
const WM_APP_QUICK: u32 = WM_APP + 10;
/// a direct search's results: wparam = its WALK number, lparam = a boxed net::Batch
const WM_APP_WALK: u32 = WM_APP + 20;
const EVERYTHING_REPLY: u32 = 0x4558;
const EVERYTHING_REPLY_NET: u32 = 0x4559;
/// most results one search shows
const MAX_RESULTS: u32 = 500;
const TIMER_QUERY: usize = 1;
const TIMER_SELECT: usize = 2;
const TIMER_DRIVES: usize = 3;
/// polls whether the network drive index is being built
const TIMER_INDEX: usize = 4;
/// turns the indexing spinner
const TIMER_SPIN: usize = 5;
/// drives pane and panel transitions and leaving-pane ghosts
const TIMER_ANIM: usize = 6;
/// frames of the layout buttons' sliding highlight
const TIMER_PILL: usize = 7;
/// Quick access changed a moment ago
const TIMER_QUICK: usize = 10;
/// a tab group is folding or opening (on the pane)
const TIMER_FOLD: usize = 11;
const ID_OPEN: u16 = 203;

// Segoe Fluent Icons / Segoe MDL2 Assets code points.
const G_BACK: char = '\u{E72B}';
const G_FORWARD: char = '\u{E72A}';
const G_UP: char = '\u{E74A}';
const G_NEW_FOLDER: char = '\u{E8F4}';
const G_VIEW: char = '\u{E8A9}';
const G_REFRESH: char = '\u{E72C}';
const G_SEARCH: char = '\u{E721}';
const G_SETTINGS: char = '\u{E713}';
const G_MIN: char = '\u{E921}';
const G_MAX: char = '\u{E922}';
const G_RESTORE: char = '\u{E923}';
const G_CLOSE: char = '\u{E8BB}';
const G_ADD: char = '\u{E710}';
const G_CHECK: char = '\u{E73E}';
const G_HELP: char = '\u{E897}';
const G_SYNC: char = '\u{E895}';
const G_STAR: char = '\u{E735}';
const G_LEFT: char = '\u{E76B}';
const G_RIGHT: char = '\u{E76C}';
const G_MINUS: char = '\u{E738}';

// ---------- small Win32 helpers ----------

fn inst() -> HINSTANCE {
    unsafe { GetModuleHandleW(None).map(Into::into).unwrap_or_default() }
}

fn send(h: HWND, msg: u32, w: usize, l: isize) -> isize {
    unsafe { SendMessageW(h, msg, Some(WPARAM(w)), Some(LPARAM(l))).0 }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

fn get_text(h: HWND) -> String {
    let mut buf = vec![0u16; unsafe { GetWindowTextLengthW(h) } as usize + 1];
    let n = unsafe { GetWindowTextW(h, &mut buf) } as usize;
    String::from_utf16_lossy(&buf[..n])
}

fn set_text(h: HWND, s: &str) {
    unsafe {
        let _ = SetWindowTextW(h, &HSTRING::from(s));
    }
}

fn child(class: PCWSTR, text: &str, style: WINDOW_STYLE, parent: HWND, id: u16) -> HWND {
    unsafe {
        let h = CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            class,
            &HSTRING::from(text),
            WS_CHILD | WS_VISIBLE | style,
            0,
            0,
            10,
            10,
            Some(parent),
            Some(HMENU(id as usize as _)),
            Some(inst()),
            None,
        )
        .unwrap_or_default();
        send(h, WM_SETFONT, FONT.get().0 as usize, 1);
        h
    }
}

fn host_window(class: PCWSTR, parent: HWND) -> Result<HWND> {
    unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            class,
            None,
            WS_CHILD | WS_CLIPCHILDREN,
            0,
            0,
            100,
            100,
            Some(parent),
            None,
            Some(inst()),
            None,
        )
    }
}

fn place(h: HWND, x: i32, y: i32, w: i32, hgt: i32) {
    unsafe {
        let _ = MoveWindow(h, x, y, w.max(0), hgt.max(0), true);
    }
}

fn show(h: HWND, on: bool) {
    if FROZEN.with_borrow(|f| f.contains(&(h.0 as isize))) {
        if on {
            return; // it becomes visible again when it thaws
        }
        thaw(h, false);
    }
    unsafe {
        let _ = ShowWindow(h, if on { SW_SHOW } else { SW_HIDE });
    }
}

fn invalidate(h: HWND) {
    unsafe {
        let _ = InvalidateRect(Some(h), None, false);
    }
}

fn lparam_xy(lp: LPARAM) -> (i32, i32) {
    ((lp.0 & 0xffff) as i16 as i32, ((lp.0 >> 16) & 0xffff) as i16 as i32)
}

fn contains(r: &RECT, x: i32, y: i32) -> bool {
    x >= r.left && x < r.right && y >= r.top && y < r.bottom
}

fn screen_pt(h: HWND, x: i32, y: i32) -> POINT {
    let mut pt = POINT { x, y };
    unsafe {
        let _ = ClientToScreen(h, &mut pt);
    }
    pt
}

/// Asks for WM_MOUSELEAVE so hover highlights clear when the mouse leaves.
fn track_leave(h: HWND) {
    let mut t = TRACKMOUSEEVENT {
        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
        dwFlags: TME_LEAVE,
        hwndTrack: h,
        dwHoverTime: 0,
    };
    unsafe {
        let _ = TrackMouseEvent(&mut t);
    }
}

thread_local! {
    static DPI: Cell<i32> = const { Cell::new(96) };
    static FONT: Cell<HFONT> = Cell::new(HFONT::default());
    static ICON: Cell<HFONT> = Cell::new(HFONT::default());
    static ICON_SM: Cell<HFONT> = Cell::new(HFONT::default());
    /// the × on tabs and shortcut boxes
    static ICON_XS: Cell<HFONT> = Cell::new(HFONT::default());
    /// pane address-row buttons
    static ICON_MD: Cell<HFONT> = Cell::new(HFONT::default());
    /// Index the registered network and cloud folders, NET_DIRS.
    static EV_NET: Cell<bool> = const { Cell::new(true) };
    static NET_DIRS: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    /// The network instance may be running with another folder list than ours.
    static NET_STALE: Cell<bool> = const { Cell::new(true) };
    /// Drive letters mounted since TIMER_DRIVES was set, as a bit mask.
    static DRIVES: Cell<u32> = const { Cell::new(0) };
    /// The last query did not get the network index, which was not ready; asked again once it is.
    static NET_MISSED: Cell<bool> = const { Cell::new(false) };
    /// Folders the network instance has listed so far in its first scan, about.
    static NET_SEEN: Cell<Option<u64>> = const { Cell::new(None) };
    /// Query of the direct search whose results are shown; empty when Everything answers.
    static WALK_Q: RefCell<String> = const { RefCell::new(String::new()) };
    /// the user's "Animations" setting
    static MOTION: Cell<bool> = const { Cell::new(true) };
    /// tabs and group labels with round corners, or square ones
    static ROUND_TABS: Cell<bool> = const { Cell::new(true) };
    /// keys of each keys::ACTS action
    static KEYS: RefCell<Vec<[u32; 2]>> = RefCell::new(keys::defaults());
    static SET: RefCell<SetUi> = RefCell::new(SetUi::default());
    static INTRO_UI: RefCell<IntroUi> = RefCell::new(IntroUi::default());
    /// the first-run tour was finished or skipped
    static INTRO_SEEN: Cell<bool> = const { Cell::new(false) };
    /// tour page title
    static TITLE: Cell<HFONT> = Cell::new(HFONT::default());
    /// [big, small] icons of the main window and of the settings window
    static LOGO: Cell<[HICON; 2]> = Cell::new([HICON::default(); 2]);
    static GEAR: Cell<[HICON; 2]> = Cell::new([HICON::default(); 2]);
    /// what is typed in the global search box
    static BIG: Cell<HFONT> = Cell::new(HFONT::default());
    static THEME: Cell<usize> = const { Cell::new(0) };
    static LANG: Cell<i18n::Lang> = const { Cell::new(i18n::Lang::Ko) };
    /// (input background, sidebar background) brushes for WM_CTLCOLOR*.
    static BRUSHES: Cell<(HBRUSH, HBRUSH)> = Cell::new((HBRUSH::default(), HBRUSH::default()));
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
    static TREE_SEL: RefCell<Option<IShellItem>> = const { RefCell::new(None) };
    /// Pinned folders the tree shows now.
    static QUICK: RefCell<Option<Vec<String>>> = const { RefCell::new(None) };
    /// Folder last selected in the tree to follow the active tab.
    static TREE_AT: RefCell<String> = const { RefCell::new(String::new()) };
    static RESULTS: RefCell<Vec<everything::Item>> = const { RefCell::new(Vec::new()) };
    /// Latest results from this PC's Everything and from the network instance.
    static PARTS: RefCell<[Vec<everything::Item>; 2]> = const { RefCell::new([Vec::new(), Vec::new()]) };
    /// When the network instance was last started.
    static NET_SINCE: Cell<Option<std::time::Instant>> = const { Cell::new(None) };
    static FILTER: RefCell<Filter> = RefCell::new(Filter::default());
    /// the global search box's own filter, off at every start
    static SPOT_FILTER: RefCell<Filter> = RefCell::new(Filter::default());
    /// extensions the user added, offered by both filters
    static CUSTOM: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    static CHIP_HOVER: Cell<Option<(Ui, Chip)>> = const { Cell::new(None) };
    /// filter popup, whether it is the date one or the developer one, its hovered cell, and when it last closed
    static POP: Cell<HWND> = Cell::new(HWND::default());
    static POP_DATE: Cell<bool> = const { Cell::new(false) };
    static POP_HOVER: Cell<Option<usize>> = const { Cell::new(None) };
    static POP_CLOSED: Cell<Option<std::time::Instant>> = const { Cell::new(None) };
    /// group card, the (pane, group) it shows, and its hovered dot or row
    static CARD: Cell<HWND> = Cell::new(HWND::default());
    static CARD_OF: Cell<(usize, u32)> = const { Cell::new((0, 0)) };
    static CARD_HOVER: Cell<Option<usize>> = const { Cell::new(None) };
    /// Current folder of each tab, keyed by tab id; written by navigation events.
    static NAVS: RefCell<HashMap<usize, Nav>> = RefCell::new(HashMap::new());
    static NEXT_TAB: Cell<usize> = const { Cell::new(1) };
    /// shell view hosts whose drawing is held while they navigate
    static FROZEN: RefCell<Vec<isize>> = const { RefCell::new(Vec::new()) };
}

/// Number of the current direct search; a search thread stops once it has changed.
static WALK: AtomicUsize = AtomicUsize::new(0);

/// Screen text in the chosen language.
fn tr(t: T) -> &'static str {
    i18n::get(LANG.get(), t)
}

fn s(px: i32) -> i32 {
    px * DPI.get() / 96
}

fn title_h() -> i32 {
    s(40)
}
fn tab_h() -> i32 {
    s(34)
}
/// Where a tab's body starts: round tabs stand a little below the top of the strip, as in Chrome.
fn tab_top() -> i32 {
    if round_ui() { s(6) } else { 0 }
}
/// Round tabs and panes: the setting, unless the theme insists on square corners.
fn round_ui() -> bool {
    ROUND_TABS.get() && !theme().brutal()
}
fn addr_h() -> i32 {
    s(32)
}
fn pane_radius() -> i32 {
    s(8)
}
fn gap() -> i32 {
    if theme().brutal() { s(12) } else { s(6) }
}

fn make_font(height: i32, face: PCWSTR) -> HFONT {
    unsafe {
        CreateFontW(
            height,
            0,
            0,
            0,
            FW_NORMAL.0 as i32,
            0,
            0,
            0,
            DEFAULT_CHARSET,
            OUT_DEFAULT_PRECIS,
            CLIP_DEFAULT_PRECIS,
            CLEARTYPE_QUALITY,
            0,
            face,
        )
    }
}

/// (Re)creates the fonts for the current DPI. Segoe Fluent Icons ships with Windows 11,
/// Segoe MDL2 Assets with Windows 10; both use the same code points.
fn make_fonts() {
    let windir = std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".into());
    let fluent = std::path::Path::new(&windir).join("Fonts").join("SegoeIcons.ttf").exists();
    let face = if fluent { w!("Segoe Fluent Icons") } else { w!("Segoe MDL2 Assets") };
    // Segoe UI has no CJK letters; Windows' fallback for Japanese and Chinese spaces them oddly
    let (ui, title) = match LANG.get() {
        i18n::Lang::Ja => (w!("Yu Gothic UI"), w!("Yu Gothic UI Semibold")),
        i18n::Lang::ZhHans => (w!("Microsoft YaHei UI"), w!("Microsoft YaHei UI")),
        i18n::Lang::ZhHant => (w!("Microsoft JhengHei UI"), w!("Microsoft JhengHei UI")),
        _ => (w!("Segoe UI"), w!("Segoe UI Semibold")),
    };
    for (cell, f) in [
        (&FONT, make_font(-(9 * DPI.get() / 72), ui)),
        (&ICON, make_font(-s(16), face)),
        (&ICON_SM, make_font(-s(10), face)),
        (&ICON_XS, make_font(-s(6), face)),
        (&ICON_MD, make_font(-s(12), face)),
        (&TITLE, make_font(-s(17), title)),
        (&BIG, make_font(-s(18), ui)),
    ] {
        let old = cell.with(|c| c.replace(f));
        if !old.is_invalid() {
            unsafe {
                let _ = DeleteObject(old.into());
            }
        }
    }
}

/// Makes the fonts again (DPI or language changed) and hands them to the child controls.
fn refresh_fonts() {
    make_fonts();
    let font = FONT.get().0 as usize;
    if let Some(hs) = app(|a| {
        let mut hs: Vec<HWND> = a.panes.iter().map(|p| p.addr).collect();
        hs.extend([a.search.query, a.search.ext, a.search.status, a.search.list, a.search.open]);
        hs
    }) {
        for h in hs {
            send(h, WM_SETFONT, font, 1);
        }
    }
}

/// Mutable access to the app state. Returns None while it is already borrowed
/// (a re-entrant window message), so callers must do Win32 calls outside the closure.
fn app<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|c| c.try_borrow_mut().ok().and_then(|mut g| g.as_mut().map(f)))
}

// ---------- theme ----------

fn theme() -> theme::Theme {
    theme::THEMES[THEME.get()]
}

fn cr(rgb: u32) -> COLORREF {
    COLORREF(theme::bgr(rgb))
}

fn make_brushes() {
    let t = theme();
    let new = unsafe { (CreateSolidBrush(cr(t.input)), CreateSolidBrush(cr(t.side))) };
    let (a, b) = BRUSHES.replace(new);
    for old in [a, b] {
        if !old.is_invalid() {
            unsafe {
                let _ = DeleteObject(old.into());
            }
        }
    }
}

/// Dark popup menus (including the shell context menu) and dark scrollbars.
fn set_app_dark(dark: bool) {
    unsafe {
        let Ok(ux) = LoadLibraryW(w!("uxtheme.dll")) else { return };
        // Undocumented but stable since Windows 10 1903: #135 SetPreferredAppMode, #136 FlushMenuThemes.
        if let Some(f) = GetProcAddress(ux, PCSTR(135 as *const u8)) {
            let f: extern "system" fn(i32) -> i32 = std::mem::transmute(f);
            f(if dark { 2 } else { 3 });
        }
        if let Some(f) = GetProcAddress(ux, PCSTR(136 as *const u8)) {
            let f: extern "system" fn() = std::mem::transmute(f);
            f();
        }
    }
}

fn control_theme() -> PCWSTR {
    if theme().dark { w!("DarkMode_Explorer") } else { w!("Explorer") }
}

/// Colors one shell view. Each navigation creates a new view, so this runs per view.
fn style_view(v: &IShellView) {
    let t = theme();
    unsafe {
        if let Ok(vp) = v.cast::<IVisualProperties>() {
            let _ = vp.SetColor(VPCF_BACKGROUND, cr(t.bg));
            let _ = vp.SetColor(VPCF_TEXT, cr(t.fg));
            let _ = vp.SetColor(VPCF_SUBTEXT, cr(t.dim()));
            let _ = vp.SetColor(VPCF_SORTCOLUMN, cr(t.bg));
            let _ = vp.SetTheme(if t.dark { w!("DarkMode_ItemsView") } else { w!("ItemsView") }, PCWSTR::null());
        }
        // header and scrollbars of the classic list view
        let Ok(dv) = v.GetWindow() else { return };
        if let Ok(lv) = FindWindowExW(Some(dv), None, w!("SysListView32"), None) {
            let _ = SetWindowTheme(lv, if t.dark { w!("DarkMode_Explorer") } else { w!("Explorer") }, None);
            let hdr = HWND(send(lv, LVM_GETHEADER, 0, 0) as _);
            let _ = SetWindowTheme(hdr, if t.dark { w!("DarkMode_ItemsView") } else { w!("ItemsView") }, None);
            let _ = SetWindowSubclass(lv, Some(header_text), 1, 0);
        }
    }
}

/// The dark header theme keeps dark text, so header items are drawn with the theme's text color.
unsafe extern "system" fn header_text(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM, _: usize, _: usize) -> LRESULT {
    unsafe {
        if msg == WM_NOTIFY && theme().dark {
            let nm = &*(lp.0 as *const NMHDR);
            if nm.code == NM_CUSTOMDRAW && nm.hwndFrom.0 as isize == send(h, LVM_GETHEADER, 0, 0) {
                let cd = &*(lp.0 as *const NMCUSTOMDRAW);
                if cd.dwDrawStage == CDDS_PREPAINT {
                    return LRESULT(CDRF_NOTIFYITEMDRAW as isize);
                }
                if cd.dwDrawStage == CDDS_ITEMPREPAINT {
                    SetTextColor(cd.hdc, cr(theme().fg));
                    return LRESULT(CDRF_DODEFAULT as isize);
                }
            }
        }
        DefSubclassProc(h, msg, wp, lp)
    }
}

/// Dark or light window frame to match the theme.
fn dwm_theme(h: HWND) {
    let t = theme();
    unsafe {
        let dark = BOOL::from(t.dark);
        let _ = DwmSetWindowAttribute(h, DWMWA_USE_IMMERSIVE_DARK_MODE, &dark as *const _ as _, 4);
        let border = cr(t.border());
        let _ = DwmSetWindowAttribute(h, DWMWA_BORDER_COLOR, &border as *const _ as _, 4);
    }
}

/// Taskbar / Alt-Tab icon drawn in the current theme's colours.
fn set_logo(h: HWND) {
    set_icon(h, &LOGO, |n| theme().logo(n));
    tray::icon(h, NIM_MODIFY);
}

/// Settings window icon: the toolbar's gear in the theme's text colour.
fn set_gear(h: HWND) {
    set_icon(h, &GEAR, gear);
}

/// The gear as n×n ARGB rows top-down: drawn white on black, its brightness becomes the alpha.
fn gear(n: usize) -> Vec<u32> {
    let mut px = vec![0u32; n * n];
    unsafe {
        let mut lf = LOGFONTW::default();
        GetObjectW(ICON.get().into(), size_of::<LOGFONTW>() as i32, Some(&mut lf as *mut _ as _));
        lf.lfHeight = -(n as i32);
        lf.lfQuality = ANTIALIASED_QUALITY; // ClearType has no single alpha per pixel
        let font = CreateFontIndirectW(&lf);
        let dc = CreateCompatibleDC(None);
        let mut bits = std::ptr::null_mut();
        if let Ok(bmp) = CreateDIBSection(None, &argb_info(n), DIB_RGB_COLORS, &mut bits, None, 0) {
            let old = SelectObject(dc, bmp.into());
            glyph(dc, RECT { left: 0, top: 0, right: n as i32, bottom: n as i32 }, G_SETTINGS, 0xFFFFFF, font);
            let _ = GdiFlush();
            std::ptr::copy_nonoverlapping(bits as *const u32, px.as_mut_ptr(), px.len());
            SelectObject(dc, old);
            let _ = DeleteObject(bmp.into());
        }
        let _ = DeleteDC(dc);
        let _ = DeleteObject(font.into());
    }
    let fg = theme().fg;
    px.iter().map(|p| (p & 0xff) << 24 | fg).collect()
}

/// An n×n top-down 32-bit bitmap.
fn argb_info(n: usize) -> BITMAPINFO {
    BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: n as i32,
            biHeight: -(n as i32),
            biPlanes: 1,
            biBitCount: 32,
            ..Default::default()
        },
        ..Default::default()
    }
}

/// Gives a window `draw`'s picture as its icons; `made` keeps them so the previous ones can be freed.
fn set_icon(h: HWND, made: &'static std::thread::LocalKey<Cell<[HICON; 2]>>, draw: impl Fn(usize) -> Vec<u32>) {
    unsafe {
        for (i, (which, metric)) in [(ICON_BIG, SM_CXICON), (ICON_SMALL, SM_CXSMICON)].into_iter().enumerate() {
            let n = GetSystemMetricsForDpi(metric, DPI.get() as u32).max(16) as usize;
            let px = draw(n);
            let mut bits = std::ptr::null_mut();
            let Ok(color) = CreateDIBSection(None, &argb_info(n), DIB_RGB_COLORS, &mut bits, None, 0) else { continue };
            std::ptr::copy_nonoverlapping(px.as_ptr(), bits as *mut u32, px.len());
            let mask = CreateBitmap(n as i32, n as i32, 1, 1, None);
            let info = ICONINFO { fIcon: TRUE, hbmMask: mask, hbmColor: color, ..Default::default() };
            if let Ok(icon) = CreateIconIndirect(&info) {
                send(h, WM_SETICON, which as usize, icon.0 as isize);
                let mut now = made.get();
                let old = std::mem::replace(&mut now[i], icon);
                made.set(now);
                if !old.is_invalid() {
                    let _ = DestroyIcon(old);
                }
            }
            let _ = DeleteObject(color.into());
            let _ = DeleteObject(mask.into());
        }
    }
}

/// A pinned taskbar button shows its shortcut's icon, not the window's, so shortcuts to this
/// exe in the pinned folder get the theme's logo as an .ico. A thread redoes it whenever the
/// theme changes or the folder does (the user pins it while it runs).
static PIN_THEME: AtomicUsize = AtomicUsize::new(0);
static PIN_WATCH: AtomicBool = AtomicBool::new(false);

fn theme_pins(i: usize) {
    PIN_THEME.store(i, Ordering::Relaxed);
    let Some(dir) = std::env::var_os("APPDATA")
        .map(|a| PathBuf::from(a).join(r"Microsoft\Internet Explorer\Quick Launch\User Pinned\TaskBar"))
    else {
        return;
    };
    let watch = !PIN_WATCH.swap(true, Ordering::Relaxed);
    std::thread::spawn(move || unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let filter = FILE_NOTIFY_CHANGE_FILE_NAME | FILE_NOTIFY_CHANGE_LAST_WRITE;
        let change = if watch { FindFirstChangeNotificationW(&HSTRING::from(dir.as_os_str()), false, filter).ok() } else { None };
        loop {
            fix_pins(&dir, PIN_THEME.load(Ordering::Relaxed));
            // our own Save also fires the folder change; the next pass finds nothing to do
            let Some(c) = change else { return };
            WaitForSingleObject(c, INFINITE);
            let _ = FindNextChangeNotification(c);
        }
    });
}

fn fix_pins(dir: &std::path::Path, i: usize) {
    let (Ok(exe), Some(local)) = (std::env::current_exe(), std::env::var_os("LOCALAPPDATA")) else { return };
    let exe = exe.to_string_lossy().to_lowercase();
    // one file per theme, so the shell's icon cache never serves the old colours
    let ico = PathBuf::from(local).join("explite").join(format!("icon-{i}.ico"));
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for lnk in entries.flatten().map(|e| e.path()) {
        if !lnk.extension().is_some_and(|e| e.eq_ignore_ascii_case("lnk")) {
            continue;
        }
        unsafe {
            let Ok(link) = CoCreateInstance::<_, IShellLinkW>(&ShellLink, None, CLSCTX_INPROC_SERVER) else { return };
            let Ok(file) = link.cast::<IPersistFile>() else { return };
            let lnk_w = HSTRING::from(lnk.as_os_str());
            let (mut target, mut icon, mut idx) = ([0u16; 520], [0u16; 520], 0);
            if file.Load(&lnk_w, STGM_READWRITE).is_err()
                || link.GetPath(&mut target, std::ptr::null_mut(), 0).is_err()
                || wstr(&target).to_lowercase() != exe
            {
                continue;
            }
            let _ = link.GetIconLocation(&mut icon, &mut idx);
            if PathBuf::from(wstr(&icon)) == ico && ico.exists() {
                continue;
            }
            if !ico.exists() {
                // written beside it first, so the shell never reads half an icon
                let tmp = ico.with_extension("tmp");
                let _ = std::fs::create_dir_all(ico.parent().unwrap());
                if std::fs::write(&tmp, theme::THEMES[i].ico()).and_then(|_| std::fs::rename(&tmp, &ico)).is_err() {
                    return;
                }
            }
            if link.SetIconLocation(&HSTRING::from(ico.as_os_str()), 0).is_ok() && file.Save(None, true).is_ok() {
                SHChangeNotify(SHCNE_UPDATEITEM, SHCNF_PATHW, Some(lnk_w.as_ptr() as _), None);
            }
        }
    }
}

/// Colors a search result list.
fn style_list(list: HWND) {
    let t = theme();
    unsafe {
        let _ = SetWindowTheme(list, control_theme(), None);
    }
    send(list, LVM_SETBKCOLOR, 0, cr(t.side).0 as isize);
    send(list, LVM_SETTEXTBKCOLOR, 0, cr(t.side).0 as isize);
    send(list, LVM_SETTEXTCOLOR, 0, cr(t.fg).0 as isize);
}

fn apply_theme(i: usize) {
    THEME.set(i.min(theme::THEMES.len() - 1));
    theme_pins(THEME.get());
    let t = theme();
    make_brushes();
    set_app_dark(t.dark);
    let Some((main, tv, list, tip, ebs)) = app(|a| {
        let ebs: Vec<IExplorerBrowser> = a.panes.iter().flat_map(|p| p.tabs.iter().map(|t| t.eb.clone())).collect();
        (a.main, a.tree_tv, a.search.list, a.tip, ebs)
    }) else {
        return;
    };
    dwm_theme(main);
    set_logo(main);
    let set = SET.with_borrow(|s| s.hwnd);
    if !set.is_invalid() {
        set_gear(set);
    }
    for w in [SET.with_borrow(|s| s.hwnd), INTRO_UI.with_borrow(|i| i.hwnd)] {
        if !w.is_invalid() {
            dwm_theme(w);
            invalidate(w);
        }
    }
    unsafe {
        let _ = SetWindowTheme(tv, control_theme(), None);
        send(tv, TVM_SETBKCOLOR, 0, cr(t.side).0 as isize);
        send(tv, TVM_SETTEXTCOLOR, 0, cr(t.fg).0 as isize);
        style_list(list);
        let _ = SetWindowTheme(tip, control_theme(), None);
        for eb in ebs {
            if let Ok(v) = eb.GetCurrentView::<IShellView>() {
                style_view(&v);
            }
        }
    }
    // gaps, margins and pane corners differ by theme
    relayout();
    unsafe {
        let _ = RedrawWindow(Some(main), None, None, RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN | RDW_FRAME);
    }
}

// ---------- drawing ----------

fn fill(dc: HDC, r: RECT, rgb: u32) {
    unsafe {
        SetDCBrushColor(dc, cr(rgb));
        FillRect(dc, &r, HBRUSH(GetStockObject(DC_BRUSH).0));
    }
}

fn frame(dc: HDC, r: RECT, rgb: u32, t: i32) {
    for e in [
        RECT { bottom: r.top + t, ..r },
        RECT { top: r.bottom - t, ..r },
        RECT { right: r.left + t, ..r },
        RECT { left: r.right - t, ..r },
    ] {
        fill(dc, e, rgb);
    }
}

fn round(dc: HDC, r: RECT, rgb: u32) {
    unsafe {
        SelectObject(dc, GetStockObject(DC_BRUSH));
        SelectObject(dc, GetStockObject(DC_PEN));
        SetDCBrushColor(dc, cr(rgb));
        SetDCPenColor(dc, cr(rgb));
        let k = if theme().brutal() { 0 } else { s(8) };
        let _ = RoundRect(dc, r.left, r.top, r.right, r.bottom, k, k);
    }
}

fn text(dc: HDC, r: RECT, s: &str, rgb: u32, font: HFONT, flags: DRAW_TEXT_FORMAT) {
    // DrawTextW faults on an empty buffer with DT_END_ELLIPSIS
    if s.is_empty() {
        return;
    }
    let mut w: Vec<u16> = s.encode_utf16().collect();
    let mut r = r;
    unsafe {
        SelectObject(dc, font.into());
        SetTextColor(dc, cr(rgb));
        SetBkMode(dc, TRANSPARENT);
        DrawTextW(dc, &mut w, &mut r, flags | DT_SINGLELINE | DT_NOPREFIX | DT_VCENTER);
    }
}

fn glyph(dc: HDC, r: RECT, ch: char, rgb: u32, font: HFONT) {
    text(dc, r, &ch.to_string(), rgb, font, DT_CENTER);
}

/// The sync glyph turned by `step` x 30 degrees about the centre of `r`.
fn spinner(dc: HDC, r: RECT, step: u32, rgb: u32, font: HFONT) {
    let (cx, cy) = ((r.left + r.right) as f32 / 2.0, (r.top + r.bottom) as f32 / 2.0);
    let (sn, cs) = ((step % 12) as f32 * std::f32::consts::PI / 6.0).sin_cos();
    let x = XFORM { eM11: cs, eM12: sn, eM21: -sn, eM22: cs, eDx: cx - cx * cs + cy * sn, eDy: cy - cx * sn - cy * cs };
    unsafe {
        let old = SetGraphicsMode(dc, GM_ADVANCED);
        let _ = SetWorldTransform(dc, &x);
        glyph(dc, r, G_SYNC, rgb, font);
        let _ = ModifyWorldTransform(dc, None, MWT_IDENTITY);
        SetGraphicsMode(dc, GRAPHICS_MODE(old));
    }
}

fn text_width(dc: HDC, s: &str) -> i32 {
    let w: Vec<u16> = s.encode_utf16().collect();
    let mut sz = SIZE::default();
    unsafe {
        SelectObject(dc, FONT.get().into());
        let _ = GetTextExtentPoint32W(dc, &w, &mut sz);
    }
    sz.cx
}

/// Folder tree picture: a trunk line with three branches, each ending in a rounded node.
fn tree_icon(dc: HDC, r: RECT, rgb: u32, on: bool) {
    let (w, h, t) = (s(20), s(20), s(1).max(1));
    let (x, y) = ((r.left + r.right - w) / 2, (r.top + r.bottom - h) / 2);
    let tx = x + s(2);
    let mids = [y + s(3), y + s(10), y + s(17)];
    fill(dc, RECT { left: tx, top: y, right: tx + t, bottom: mids[2] + t }, rgb);
    for m in mids {
        fill(dc, RECT { left: tx, top: m, right: x + s(9), bottom: m + t }, rgb);
    }
    unsafe {
        // fill() above uses the DC brush, so its colour is set only now
        SelectObject(dc, GetStockObject(DC_PEN));
        SelectObject(dc, GetStockObject(if on { DC_BRUSH } else { NULL_BRUSH }));
        SetDCPenColor(dc, cr(rgb));
        SetDCBrushColor(dc, cr(theme::mix(theme().title, rgb, 0.25)));
        for m in mids {
            let _ = RoundRect(dc, x + s(9), m - s(2), x + w, m + s(2) + t, s(4), s(4));
        }
    }
}

/// Layout picture: a small window outline split into n panes.
fn split_icon(dc: HDC, r: RECT, n: usize, rgb: u32, on: bool) {
    let (w, h, t) = (s(20), s(15), s(1).max(1));
    let (x, y) = ((r.left + r.right - w) / 2, (r.top + r.bottom - h) / 2);
    let o = RECT { left: x, top: y, right: x + w, bottom: y + h };
    if on {
        fill(dc, o, theme::mix(theme().title, rgb, 0.25));
    }
    frame(dc, o, rgb, t);
    let cols = if n == 4 { 2 } else { n as i32 };
    for k in 1..cols {
        let cx = x + w * k / cols;
        fill(dc, RECT { left: cx, top: y, right: cx + t, bottom: y + h }, rgb);
    }
    if n == 4 {
        let cy = y + h / 2;
        fill(dc, RECT { left: x, top: cy, right: x + w, bottom: cy + t }, rgb);
    }
}

/// Paints into an off-screen bitmap first so redraws do not flicker.
fn buffered(hwnd: HWND, f: impl FnOnce(HDC, RECT)) {
    unsafe {
        let mut ps = PAINTSTRUCT::default();
        let dc = BeginPaint(hwnd, &mut ps);
        let mut rc = RECT::default();
        let _ = GetClientRect(hwnd, &mut rc);
        let mem = CreateCompatibleDC(Some(dc));
        let (w, h) = (rc.right.max(1), rc.bottom.max(1));
        let bmp = CreateCompatibleBitmap(dc, w, h);
        let old = SelectObject(mem, bmp.into());
        f(mem, rc);
        let _ = BitBlt(dc, 0, 0, rc.right, rc.bottom, Some(mem), 0, 0, SRCCOPY);
        SelectObject(mem, old);
        let _ = DeleteObject(bmp.into());
        let _ = DeleteDC(mem);
        let _ = EndPaint(hwnd, &ps);
    }
}

// ---------- shell helpers ----------

fn names_of(pidl: *const ITEMIDLIST) -> (String, String) {
    let name = |kind| unsafe {
        SHGetNameFromIDList(pidl, kind)
            .map(|p| {
                let s = p.to_string().unwrap_or_default();
                CoTaskMemFree(Some(p.0 as _));
                s
            })
            .unwrap_or_default()
    };
    (name(SIGDN_DESKTOPABSOLUTEPARSING), name(SIGDN_NORMALDISPLAY))
}

fn parse(path: &str) -> Result<*mut ITEMIDLIST> {
    let mut pidl: *mut ITEMIDLIST = std::ptr::null_mut();
    unsafe { SHParseDisplayName(&HSTRING::from(path), None, &mut pidl, 0, None)? };
    Ok(pidl)
}

fn browse(eb: &IExplorerBrowser, path: &str) -> Result<()> {
    let pidl = parse(path)?;
    unsafe {
        let r = eb.BrowseToIDList(pidl, SBSP_ABSOLUTE);
        CoTaskMemFree(Some(pidl as _));
        r
    }
}

/// This PC opens as tiles, where the shell shows each drive's free space.
fn in_this_pc(fv: &IFolderView2) -> bool {
    unsafe {
        let Ok(pidl) = fv.GetFolder::<IPersistFolder2>().and_then(|f| f.GetCurFolder()) else { return false };
        let here = names_of(pidl).0.eq_ignore_ascii_case(THIS_PC);
        CoTaskMemFree(Some(pidl as _));
        here
    }
}

fn select_item(eb: &IExplorerBrowser, full: &str) -> Result<()> {
    let pidl = parse(full)?;
    unsafe {
        let r = eb.GetCurrentView::<IShellView>().and_then(|v| {
            v.SelectItem(
                ILFindLastID(pidl),
                (SVSI_SELECT.0 | SVSI_DESELECTOTHERS.0 | SVSI_ENSUREVISIBLE.0 | SVSI_FOCUSED.0) as _,
            )
        });
        CoTaskMemFree(Some(pidl as _));
        r
    }
}

fn focus_view(eb: &IExplorerBrowser) {
    unsafe {
        if let Ok(v) = eb.GetCurrentView::<IShellView>() {
            if let Ok(h) = v.GetWindow() {
                let _ = SetFocus(Some(h));
            }
        }
    }
}

/// A navigation tears down the shell view and builds a new one, which shows white before it is
/// coloured. The host keeps the old picture on screen until the new view is ready.
fn freeze(h: HWND) {
    let visible = unsafe { GetWindowLongW(h, GWL_STYLE) } as u32 & WS_VISIBLE.0 != 0;
    if !visible || FROZEN.with_borrow(|f| f.contains(&(h.0 as isize))) {
        return;
    }
    FROZEN.with_borrow_mut(|f| f.push(h.0 as isize));
    send(h, WM_SETREDRAW, 0, 0);
    unsafe {
        // in case the navigation never reports back
        SetTimer(Some(h), 1, 2000, None);
    }
}

fn thaw(h: HWND, redraw: bool) {
    let was = FROZEN.with_borrow_mut(|f| f.iter().position(|&x| x == h.0 as isize).map(|i| f.swap_remove(i)));
    if was.is_none() {
        return;
    }
    send(h, WM_SETREDRAW, 1, 0);
    unsafe {
        let _ = KillTimer(Some(h), 1);
        if redraw {
            let _ = RedrawWindow(Some(h), None, None, RDW_ERASE | RDW_FRAME | RDW_INVALIDATE | RDW_ALLCHILDREN);
        }
    }
}

#[derive(Default, Clone)]
struct Nav {
    path: String,
    display: String,
}

// COM sinks must be Send + Sync, so they hold plain numbers; the shell calls them on the UI thread.
#[implement(IExplorerBrowserEvents)]
struct NavEvents {
    id: usize,
    notify: isize,
    view: isize,
}

impl IExplorerBrowserEvents_Impl for NavEvents_Impl {
    fn OnNavigationPending(&self, _: *const ITEMIDLIST) -> Result<()> {
        freeze(HWND(self.view as _));
        Ok(())
    }
    fn OnViewCreated(&self, view: Ref<IShellView>) -> Result<()> {
        if let Ok(v) = view.ok() {
            // set on this view alone, so the tab's own mode comes back in the next folder
            if let Ok(fv) = v.cast::<IFolderView2>()
                && in_this_pc(&fv)
            {
                let _ = unsafe { fv.SetViewModeAndIconSize(FVM_TILE, 48) };
            }
            style_view(v);
        }
        Ok(())
    }
    fn OnNavigationComplete(&self, pidl: *const ITEMIDLIST) -> Result<()> {
        thaw(HWND(self.view as _), true);
        let (path, display) = names_of(pidl);
        NAVS.with(|m| {
            if let Ok(mut m) = m.try_borrow_mut() {
                m.insert(self.id, Nav { path, display });
            }
        });
        unsafe {
            let _ = PostMessageW(Some(HWND(self.notify as _)), WM_APP_NAV, WPARAM(0), LPARAM(0));
        }
        Ok(())
    }
    fn OnNavigationFailed(&self, _: *const ITEMIDLIST) -> Result<()> {
        thaw(HWND(self.view as _), true);
        Ok(())
    }
}

#[implement(INameSpaceTreeControlEvents)]
struct TreeEvents {
    notify: isize,
}

impl INameSpaceTreeControlEvents_Impl for TreeEvents_Impl {
    // S_FALSE = "not handled": let the tree do its default click/keyboard handling.
    fn OnItemClick(&self, _: Ref<IShellItem>, _: u32, _: u32) -> Result<()> {
        Err(S_FALSE.into())
    }
    fn OnPropertyItemCommit(&self, _: Ref<IShellItem>) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
    fn OnItemStateChanging(&self, _: Ref<IShellItem>, _: u32, _: u32) -> Result<()> {
        Ok(())
    }
    fn OnItemStateChanged(&self, _: Ref<IShellItem>, _: u32, _: u32) -> Result<()> {
        Ok(())
    }
    fn OnSelectionChanged(&self, sel: Ref<IShellItemArray>) -> Result<()> {
        if let Ok(item) = sel.ok().and_then(|a| unsafe { a.GetItemAt(0) })
            && !is_quick(&item) // Favorites is only a group to fold, not a place to go
        {
            TREE_SEL.with_borrow_mut(|t| *t = Some(item));
            unsafe {
                let _ = PostMessageW(Some(HWND(self.notify as _)), WM_APP_TREE, WPARAM(0), LPARAM(0));
            }
        }
        Ok(())
    }
    fn OnKeyboardInput(&self, _: u32, _: WPARAM, _: LPARAM) -> Result<()> {
        Err(S_FALSE.into())
    }
    fn OnBeforeExpand(&self, _: Ref<IShellItem>) -> Result<()> {
        Ok(())
    }
    fn OnAfterExpand(&self, _: Ref<IShellItem>) -> Result<()> {
        Ok(())
    }
    fn OnBeginLabelEdit(&self, _: Ref<IShellItem>) -> Result<()> {
        Ok(())
    }
    fn OnEndLabelEdit(&self, _: Ref<IShellItem>) -> Result<()> {
        Ok(())
    }
    fn OnGetToolTip(&self, _: Ref<IShellItem>, _: PWSTR, _: i32) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
    fn OnBeforeItemDelete(&self, _: Ref<IShellItem>) -> Result<()> {
        Ok(())
    }
    fn OnItemAdded(&self, _: Ref<IShellItem>, _: BOOL) -> Result<()> {
        Ok(())
    }
    fn OnItemDeleted(&self, _: Ref<IShellItem>, _: BOOL) -> Result<()> {
        Ok(())
    }
    fn OnBeforeContextMenu(&self, _: Ref<IShellItem>, _: *const GUID, _: *mut *mut core::ffi::c_void) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
    fn OnAfterContextMenu(
        &self,
        _: Ref<IShellItem>,
        _: Ref<IContextMenu>,
        _: *const GUID,
        _: *mut *mut core::ffi::c_void,
    ) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
    fn OnBeforeStateImageChange(&self, _: Ref<IShellItem>) -> Result<()> {
        Ok(())
    }
    fn OnGetDefaultIconIndex(&self, _: Ref<IShellItem>, _: *mut i32, _: *mut i32) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
}

/// Keeps the often-used folders that Explorer adds by itself out of the pinned ones.
#[implement(IShellItemFilter)]
struct PinnedOnly;

impl IShellItemFilter_Impl for PinnedOnly_Impl {
    fn IncludeItem(&self, item: Ref<IShellItem>) -> Result<()> {
        if shown_in_quick(is_pinned(item.ok()?)) { Ok(()) } else { Err(S_FALSE.into()) }
    }
    fn GetEnumFlagsForItem(&self, _: Ref<IShellItem>) -> Result<u32> {
        Ok(SHCONTF_FOLDERS.0 as u32)
    }
}

fn is_pinned(item: &IShellItem) -> Option<bool> {
    let item = item.cast::<IShellItem2>().ok()?;
    unsafe { item.GetBool(&PKEY_Home_IsPinned) }.ok().map(|b| b.as_bool())
}

/// Folders below a pinned one have no pinned flag at all (None) and stay.
fn shown_in_quick(pinned: Option<bool>) -> bool {
    pinned != Some(false)
}

// ---------- state ----------

/// Title bar and sidebar buttons, all drawn by the main window.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Cmd {
    Back,
    Forward,
    Up,
    NewFolder,
    View,
    Refresh,
    Split(usize),
    Search,
    Settings,
    Min,
    Max,
    Close,
    Tree,
    Help,
}

/// Tooltip ids are indexes into this list.
const ALL_CMDS: [Cmd; 17] = [
    Cmd::Back,
    Cmd::Forward,
    Cmd::Up,
    Cmd::NewFolder,
    Cmd::View,
    Cmd::Refresh,
    Cmd::Split(1),
    Cmd::Split(2),
    Cmd::Split(3),
    Cmd::Split(4),
    Cmd::Search,
    Cmd::Settings,
    Cmd::Min,
    Cmd::Max,
    Cmd::Close,
    Cmd::Tree,
    Cmd::Help,
];

impl Cmd {
    fn tip(self) -> String {
        let t = match self {
            Cmd::Back => T::TipBack,
            Cmd::Forward => T::TipForward,
            Cmd::Up => T::TipUp,
            Cmd::NewFolder => T::TipNewFolder,
            Cmd::View => T::TipView,
            Cmd::Refresh => T::TipRefresh,
            Cmd::Split(n) => {
                let name = tr(T::TipSplit).replace("{n}", &n.to_string());
                let key = KEYS.with_borrow(|m| m[act_index(keys::Act::LayoutN)].into_iter().find(|k| *k != 0));
                // the layout key names one digit of its row
                return match key {
                    Some(k) if n <= 9 => format!("{name} ({})", keys::name(k & !0xFFFF | (0x30 + n as u32), 0)),
                    _ => name,
                };
            }
            Cmd::Search => T::TipSearch,
            Cmd::Settings => T::TipSettings,
            Cmd::Min => T::TipMin,
            Cmd::Max => T::TipMax,
            Cmd::Close => T::TipClose,
            Cmd::Tree => T::TipTree,
            Cmd::Help => T::TipHelp,
        };
        let act = match self {
            Cmd::Back => keys::Act::Back,
            Cmd::Forward => keys::Act::Forward,
            Cmd::Up => keys::Act::Up,
            Cmd::Search => keys::Act::Search,
            Cmd::Tree => keys::Act::Tree,
            _ => return tr(t).into(),
        };
        with_keys(tr(t), act, " (", ")")
    }
    fn caption(self) -> bool {
        matches!(self, Cmd::Min | Cmd::Max | Cmd::Close)
    }
}

fn act_index(a: keys::Act) -> usize {
    keys::ACTS.iter().position(|x| x.0 == a).unwrap_or(0)
}

/// `text` followed by the action's keys between `open` and `close`, or alone when it has none.
fn with_keys(text: &str, a: keys::Act, open: &str, close: &str) -> String {
    let k = KEYS.with_borrow(|m| keys::names(m, a));
    if k.is_empty() { text.into() } else { format!("{text}{open}{k}{close}") }
}

/// Buttons left of each pane's address box, in this order.
const PANE_BTNS: [Cmd; 6] = [Cmd::Back, Cmd::Forward, Cmd::Up, Cmd::Refresh, Cmd::View, Cmd::NewFolder];

fn pane_glyph(c: Cmd) -> char {
    match c {
        Cmd::Back => G_BACK,
        Cmd::Forward => G_FORWARD,
        Cmd::Up => G_UP,
        Cmd::NewFolder => G_NEW_FOLDER,
        Cmd::View => G_VIEW,
        _ => G_REFRESH,
    }
}

/// Address row of a pane `w` wide: its buttons, then the address box filling the rest.
fn addr_row(w: i32) -> (Vec<(Cmd, RECT)>, RECT) {
    let (th, ah, bw, bh) = (tab_h(), addr_h(), s(26), s(24));
    let y = th + (ah - bh) / 2;
    let at = |x: i32| RECT { left: x, top: y, right: x + bw, bottom: y + bh };
    let v: Vec<(Cmd, RECT)> = PANE_BTNS.iter().enumerate().map(|(i, c)| (*c, at(s(4) + i as i32 * bw))).collect();
    let n = PANE_BTNS.len() as i32;
    let bx = RECT { left: s(10) + n * bw, top: th + s(4), right: w - s(6), bottom: th + ah - s(4) };
    (v, bx)
}

struct Tab {
    view: HWND,
    eb: IExplorerBrowser,
    cookie: u32,
    id: usize,
    name: Option<String>,
    group: Option<u32>,
}

impl Tab {
    fn label(&self) -> String {
        if let Some(n) = &self.name {
            return n.clone();
        }
        let n = self.nav();
        if n.display.is_empty() { n.path } else { n.display }
    }
    fn nav(&self) -> Nav {
        NAVS.with_borrow(|m| m.get(&self.id).cloned().unwrap_or_default())
    }
    fn path(&self) -> String {
        self.nav().path
    }
}

#[derive(Clone, Copy, PartialEq)]
enum TabHit {
    Tab(usize),
    /// the × that shows on a hovered tab
    Close(usize),
    Plus,
    Strip,
    Btn(Cmd, RECT),
    /// a tab group's label
    Group(u32),
}

/// What is held with the mouse on a tab strip.
#[derive(Clone, Copy, PartialEq)]
enum Grab {
    Tab(usize),
    Group(u32),
}

/// Where a held tab or group would land if dropped on pane `q`: at place `at`, in group `join`,
/// marked at `x` on that pane's strip.
#[derive(Clone, Copy, PartialEq)]
struct TabDrop {
    q: usize,
    at: usize,
    join: Option<u32>,
    x: i32,
}

struct Pane {
    host: HWND,
    addr: HWND,
    tabs: Vec<Tab>,
    cur: usize,
    groups: Vec<Group>,
    /// Strip entries and the "+" rectangle from the last paint, for mouse hit tests.
    strip: Vec<(Item, RECT)>,
    plus: RECT,
    hover: Option<TabHit>,
}

impl Pane {
    /// each tab's group
    fn of(&self) -> Vec<Option<u32>> {
        self.tabs.iter().map(|t| t.group).collect()
    }
    fn span(&self, g: u32) -> Range<usize> {
        groups::span(&self.of(), g)
    }
    fn group(&mut self, g: u32) -> Option<&mut Group> {
        self.groups.iter_mut().find(|x| x.id == g)
    }
    fn folded(&self, g: u32) -> bool {
        self.groups.iter().any(|x| x.id == g && x.folded)
    }
    fn rect(&self, it: Item) -> Option<RECT> {
        self.strip.iter().find(|s| s.0 == it).map(|s| s.1)
    }
    /// Forgets the groups left without tabs.
    fn tidy(&mut self) {
        let of = self.of();
        self.groups.retain(|g| of.contains(&Some(g.id)));
    }
    /// Moves the tabs in `from` so they start at place `to` once moved; the open tab stays open.
    /// Returns `to`.
    fn shift(&mut self, from: Range<usize>, to: usize) -> usize {
        let id = self.tabs[self.cur].id;
        let n = from.len();
        if to < from.start {
            self.tabs[to..from.end].rotate_right(n);
        } else {
            self.tabs[from.start..to + n].rotate_left(n);
        }
        self.cur = self.tabs.iter().position(|t| t.id == id).unwrap_or(0);
        to
    }
    /// A group's name for menus, or its first tab's name and how many tabs it has.
    fn group_label(&self, g: &Group) -> String {
        if !g.name.is_empty() {
            return g.name.clone();
        }
        let sp = self.span(g.id);
        format!("{} ({})", self.tabs[sp.start].label(), sp.len())
    }
}

struct Search {
    host: HWND,
    query: HWND,
    /// "add extension" box with suggestions
    ext: HWND,
    _complete: Option<IAutoComplete2>,
    status: HWND,
    list: HWND,
    open: HWND,
}

#[derive(Clone, Copy)]
enum Drag {
    Pane(Hit),
    Tree,
    Search,
}

struct App {
    main: HWND,
    tip: HWND,
    tree_host: HWND,
    tree: INameSpaceTreeControl,
    tree_hwnd: HWND,
    tree_tv: HWND,
    tree_cookie: u32,
    search: Search,
    panes: Vec<Pane>,
    layout: Layout,
    active: usize,
    show_tree: bool,
    tree_w: i32,
    show_search: bool,
    search_w: i32,
    /// where the tree and search panels sit while shown
    tree_rc: RECT,
    search_rc: RECT,
    /// the layout buttons' highlight: where it started sliding from, and when
    pill: (i32, std::time::Instant),
    drag: Option<Drag>,
    rects: Vec<RECT>,
    area: RECT,
    strip: RECT,
    bar: Vec<(Cmd, RECT)>,
    hover: Option<Cmd>,
    pressed: Option<Cmd>,
    rename: Option<(usize, usize, HWND)>,
    /// a tab or group held down with the mouse: (pane, what, x where it was pressed, being dragged yet)
    tab_drag: Option<(usize, Grab, i32, bool)>,
    /// where it would land if dropped on another pane
    tab_drop: Option<TabDrop>,
    /// (pane, group, folding, start) while a group folds or opens
    fold_anim: Option<(usize, u32, bool, std::time::Instant)>,
    /// (pane, folder being opened, file to select, attempts so far)
    pending_select: Option<(usize, String, String, u32)>,
    /// closed tabs, newest last: (pane, place, folder, name)
    closed: Vec<(usize, usize, String, Option<String>)>,
    /// The bundled Everything was started by us; polls while it comes up.
    ev_started: bool,
    ev_wait: u32,
    /// A query to the network instance is still unanswered.
    net_pending: bool,
    /// The network instance is still building its index; `spin` is the spinner frame.
    indexing: bool,
    spin: u32,
}

/// Where the panes and panels are, to animate between.
struct Scene {
    panes: Vec<RECT>,
    tree: Option<RECT>,
    search: Option<RECT>,
}

fn scene(a: &App) -> Scene {
    Scene { panes: a.rects.clone(), tree: a.show_tree.then_some(a.tree_rc), search: a.show_search.then_some(a.search_rc) }
}

fn lerp_rect(a: RECT, b: RECT, e: f32) -> RECT {
    use anim::lerp;
    RECT { left: lerp(a.left, b.left, e), top: lerp(a.top, b.top, e), right: lerp(a.right, b.right, e), bottom: lerp(a.bottom, b.bottom, e) }
}

fn grow(r: RECT, d: i32) -> RECT {
    RECT { left: r.left - d, top: r.top - d, right: r.right + d, bottom: r.bottom + d }
}

fn shift(r: RECT, dx: i32) -> RECT {
    RECT { left: r.left + dx, right: r.right + dx, ..r }
}

/// `r` shrunk around its centre to `k` of its size.
fn shrunk(r: RECT, k: f32) -> RECT {
    let (w, h) = (r.right - r.left, r.bottom - r.top);
    let (dw, dh) = (((1.0 - k) * w as f32 / 2.0) as i32, ((1.0 - k) * h as f32 / 2.0) as i32);
    RECT { left: r.left + dw, top: r.top + dh, right: r.right - dw, bottom: r.bottom - dh }
}

/// A `w` wide rectangle shaped like `like`, centred on `at`.
fn sized_on(at: RECT, like: RECT, w: i32) -> RECT {
    let h = w * (like.bottom - like.top) / (like.right - like.left).max(1);
    let (cx, cy) = ((at.left + at.right) / 2, (at.top + at.bottom) / 2);
    RECT { left: cx - w / 2, top: cy - h / 2, right: cx - w / 2 + w, bottom: cy - h / 2 + h }
}

/// The "Animations" setting and Windows' "Show animations"; either off means every change is instant.
fn motion_allowed() -> bool {
    if !MOTION.get() {
        return false;
    }
    let mut on = BOOL(1);
    unsafe {
        let _ = SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some(&mut on as *mut _ as _), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0));
    }
    on.as_bool()
}

/// The part of the main window that transitions cover: everything under the title bar.
fn stage_rect(main: HWND) -> RECT {
    let mut rc = RECT::default();
    unsafe {
        let _ = GetClientRect(main, &mut rc);
    }
    RECT { top: title_h(), ..rc }
}

/// Applies a layout or panel change and moves everything to its new place smoothly.
///
/// The real windows jump to their new places once, under a picture of how things looked; the
/// compositor then plays pictures of the old and new state into each other. Moving the shell
/// views themselves every frame makes them redraw and stutter.
fn animate(change: impl FnOnce(&mut App)) {
    let Some((main, before, n0)) = app(|a| (a.main, scene(a), a.layout.n)) else { return };
    let stage = stage_rect(main);
    comp::clear(main);
    let old = if motion_allowed() { comp::shot(main, stage) } else { None };
    let covered = old
        .as_ref()
        .and_then(|o| o.pic(stage))
        .is_some_and(|(pic, at)| comp::show(main, &[comp::Layer::still(pic, at)]));
    if covered {
        comp::sync();
    }
    app(|a| {
        change(a);
        if a.layout.n != n0 {
            let x = a.bar.iter().find(|b| b.0 == Cmd::Split(n0)).map_or(0, |b| b.1.left);
            a.pill = (x, std::time::Instant::now());
        }
    });
    relayout();
    unsafe {
        // also wipes leftovers of earlier positions
        let _ = RedrawWindow(Some(main), None, None, RDW_INVALIDATE | RDW_ERASE | RDW_FRAME | RDW_ALLCHILDREN | RDW_UPDATENOW);
        SetTimer(Some(main), TIMER_PILL, 10, None);
    }
    let (Some(old), true) = (old, covered) else { return };
    let Some((after, button)) = app(|a| (scene(a), a.bar.iter().find(|b| b.0 == Cmd::Split(a.layout.n)).map(|b| b.1))) else {
        return;
    };
    let layers = comp::shot(main, stage).and_then(|new| transition(&old, &new, &before, &after, stage, button?));
    if layers.as_ref().is_some_and(|l| comp::show(main, l)) {
        unsafe {
            SetTimer(Some(main), TIMER_ANIM, anim::MS as u32 + 40, None);
        }
    } else {
        comp::clear(main);
    }
}

/// Where the layout buttons' highlight is drawn now, and whether it is still moving.
fn pill_x(a: &App) -> (i32, bool) {
    let to = a.bar.iter().find(|b| b.0 == Cmd::Split(a.layout.n)).map_or(0, |b| b.1.left);
    let (from, t0) = a.pill;
    let ms = t0.elapsed().as_secs_f32() * 1000.0;
    if from == 0 || ms >= anim::MS || !motion_allowed() {
        return (to, false);
    }
    (anim::lerp(from, to, anim::ease(ms)), true)
}

fn pill_tick(main: HWND) {
    let Some((moving, area)) = app(|a| {
        let splits: Vec<RECT> = a.bar.iter().filter(|b| matches!(b.0, Cmd::Split(_))).map(|b| b.1).collect();
        let area = RECT { left: splits.first()?.left, right: splits.last()?.right, ..splits[0] };
        Some((pill_x(a).1, area))
    })
    .flatten() else {
        return;
    };
    unsafe {
        let _ = InvalidateRect(Some(main), Some(&area), false);
        let _ = UpdateWindow(main);
        if moving {
            // one step per screen refresh, so the slide is even
            let _ = DwmFlush();
        } else {
            let _ = KillTimer(Some(main), TIMER_PILL);
        }
    }
}

/// The layers of one transition, back to front.
fn transition(old: &comp::Shot, new: &comp::Shot, a: &Scene, b: &Scene, stage: RECT, button: RECT) -> Option<Vec<comp::Layer>> {
    use comp::Layer;
    let mut v = vec![Layer { scale: true, ..Layer::still(comp::solid(theme().side)?, stage) }];
    let mut top = Vec::new();
    for i in 0..a.panes.len().max(b.panes.len()) {
        // one pixel more for the frame around each pane
        let (r0, r1) = (a.panes.get(i).map(|r| grow(*r, 1)), b.panes.get(i).map(|r| grow(*r, 1)));
        match (r0, r1) {
            (Some(r0), Some(r1)) => {
                // the old picture underneath, the new one fading in over it, both cut to the moving frame
                let (p0, c0) = old.pic(r0)?;
                let (p1, c1) = new.pic(r1)?;
                if r0 != r1 {
                    v.push(Layer { from: c0, to: c1, ..Layer::still(p0, c0) });
                }
                v.push(Layer { from: c0, to: c1, fade: (if r0 == r1 { 1.0 } else { 0.0 }, 1.0), ..Layer::still(p1, c1) });
            }
            (Some(r0), None) => {
                // a pane leaving shrinks into the layout button that was pressed
                let (p, c) = old.pic(r0)?;
                top.push(Layer { pic: p, from: c, to: sized_on(button, c, button.right - button.left), fade: (1.0, 0.0), scale: true });
            }
            (None, Some(r1)) => {
                let (p, c) = new.pic(r1)?;
                v.push(Layer { pic: p, from: shrunk(c, 0.85), to: c, fade: (0.0, 1.0), scale: true });
            }
            (None, None) => {}
        }
    }
    // the panels slide in from and out to their window edge as one piece
    for (r0, r1, left) in [(a.tree, b.tree, true), (a.search, b.search, false)] {
        let away = |r: RECT| if left { shift(r, stage.left - r.right) } else { shift(r, stage.right - r.left) };
        match (r0, r1) {
            (_, Some(r1)) => {
                let (p, c) = new.pic(r1)?;
                let from = if r0.is_some() { c } else { away(c) };
                v.push(Layer { from, ..Layer::still(p, c) });
            }
            (Some(r0), None) => {
                let (p, c) = old.pic(r0)?;
                v.push(Layer { to: away(c), ..Layer::still(p, c) });
            }
            (None, None) => {}
        }
    }
    v.extend(top);
    Some(v)
}

fn create_tab(host: HWND, path: &str, notify: HWND) -> Result<Tab> {
    unsafe {
        let view = host_window(w!("ExpliteView"), host)?;
        let eb: IExplorerBrowser = CoCreateInstance(&ExplorerBrowser, None, CLSCTX_INPROC_SERVER)?;
        // The classic list view takes custom colors (dark themes); the default DirectUI view does not.
        if let Ok(o) = eb.cast::<IFolderViewOptions>() {
            let _ = o.SetFolderViewOptions(FVO_VISTALAYOUT, FVO_VISTALAYOUT);
        }
        let fs = FOLDERSETTINGS { ViewMode: FVM_DETAILS.0 as u32, fFlags: 0 };
        eb.Initialize(view, &RECT { left: 0, top: 0, right: 100, bottom: 100 }, Some(&fs))?;
        eb.SetOptions(EBO_NOBORDER)?;
        let id = NEXT_TAB.get();
        NEXT_TAB.set(id + 1);
        NAVS.with_borrow_mut(|m| m.insert(id, Nav { path: path.into(), display: String::new() }));
        let ev: IExplorerBrowserEvents = NavEvents { id, notify: notify.0 as isize, view: view.0 as isize }.into();
        let cookie = eb.Advise(&ev)?;
        if browse(&eb, path).is_err() {
            let _ = browse(&eb, "C:\\");
        }
        Ok(Tab { view, eb, cookie, id, name: None, group: None })
    }
}

fn destroy_tab(t: Tab) {
    unsafe {
        let _ = t.eb.Unadvise(t.cookie);
        let _ = t.eb.Destroy();
        let _ = DestroyWindow(t.view);
    }
    NAVS.with_borrow_mut(|m| m.remove(&t.id));
}

fn create_pane(main: HWND, tip: HWND, paths: &[TabS], cur: usize, groups: &[Group]) -> Result<Pane> {
    let host = host_window(w!("ExplitePane"), main)?;
    maildrop::register(host);
    add_tips(tip, host, &PANE_BTNS);
    let addr = child(w!("EDIT"), "", WINDOW_STYLE(ES_AUTOHSCROLL as u32), host, 0);
    let mut tabs = Vec::new();
    for t in paths {
        let mut tab = create_tab(host, &t.path, main)?;
        tab.name = t.name.clone();
        tab.group = t.group;
        tabs.push(tab);
    }
    let cur = cur.min(tabs.len().saturating_sub(1));
    Ok(Pane { host, addr, tabs, cur, groups: groups.to_vec(), strip: vec![], plus: RECT::default(), hover: None })
}

fn create_search(main: HWND) -> Search {
    unsafe {
        let host = host_window(w!("ExpliteSearch"), main).unwrap_or_default();
        // Everything may run elevated; let its WM_COPYDATA replies through UIPI.
        let _ = ChangeWindowMessageFilterEx(host, WM_COPYDATA, MSGFLT_ALLOW, None);
        let query = child(w!("EDIT"), "", WINDOW_STYLE(ES_AUTOHSCROLL as u32), host, 0);
        set_cue(query, FILTER.with_borrow(|f| f.opts.here));
        let ext = child(w!("EDIT"), "", WINDOW_STYLE(ES_AUTOHSCROLL as u32), host, 0);
        send(ext, EM_SETCUEBANNER, 1, wide(tr(T::CueExt)).as_ptr() as isize);
        let _complete = autocomplete(ext);
        let status = child(w!("STATIC"), "", WINDOW_STYLE::default(), host, 0);
        let list = result_list(host);
        let open = child(w!("BUTTON"), tr(T::OpenBtn), WINDOW_STYLE(BS_OWNERDRAW as u32), host, ID_OPEN);
        Search { host, query, ext, _complete, status, list, open }
    }
}

/// An empty list of search results: name with its icon, then folder.
fn result_list(host: HWND) -> HWND {
    unsafe {
        let list = child(
            WC_LISTVIEWW,
            "",
            WINDOW_STYLE(LVS_REPORT | LVS_SINGLESEL | LVS_SHOWSELALWAYS | LVS_NOCOLUMNHEADER | LVS_SHAREIMAGELISTS),
            host,
            0,
        );
        let ex = LVS_EX_FULLROWSELECT | LVS_EX_DOUBLEBUFFER;
        send(list, LVM_SETEXTENDEDLISTVIEWSTYLE, ex as usize, ex as isize);
        // the shell's small icon list, so folders and file types are told apart at a glance
        let mut fi = SHFILEINFOW::default();
        let icons = SHGetFileInfoW(w!(".txt"), FILE_ATTRIBUTE_NORMAL, Some(&mut fi), size_of::<SHFILEINFOW>() as u32, ICON_FLAGS);
        send(list, LVM_SETIMAGELIST, LVSIL_SMALL as usize, icons as isize);
        for (i, cx) in [160, 320].iter().enumerate() {
            let col = LVCOLUMNW { mask: LVCF_WIDTH, cx: s(*cx), ..Default::default() };
            send(list, LVM_INSERTCOLUMNW, i, &col as *const _ as isize);
        }
        list
    }
}

fn create_tree(main: HWND) -> Result<(HWND, INameSpaceTreeControl, HWND, HWND, u32)> {
    unsafe {
        let host = host_window(w!("ExpliteView"), main)?;
        let tree: INameSpaceTreeControl = CoCreateInstance(&NamespaceTreeControl, None, CLSCTX_INPROC_SERVER)?;
        let style = NSTCS_HASEXPANDOS.0
            | NSTCS_ROOTHASEXPANDO.0
            | NSTCS_FADEINOUTEXPANDOS.0
            | NSTCS_AUTOHSCROLL.0
            | NSTCS_SHOWSELECTIONALWAYS.0
            | NSTCS_FULLROWSELECT.0
            | NSTCS_ALLOWJUNCTIONS.0;
        tree.Initialize(host, &RECT { left: 0, top: 0, right: 100, bottom: 100 }, style as _)?;
        let ev: INameSpaceTreeControlEvents = TreeEvents { notify: main.0 as isize }.into();
        let cookie = tree.TreeAdvise(&ev)?;
        let desktop: IShellItem = SHGetKnownFolderItem(&FOLDERID_Desktop, KF_FLAG_DEFAULT, None)?;
        tree.AppendRoot(&desktop, SHCONTF_FOLDERS.0 as u32, NSTCRS_EXPANDED.0 as _, None)?;
        let hwnd = tree.cast::<IOleWindow>()?.GetWindow()?;
        let tv = FindWindowExW(Some(hwnd), None, w!("SysTreeView32"), None).unwrap_or(hwnd);
        show_quick(&tree, tv);
        if let Ok(parent) = GetParent(tv) {
            let _ = SetWindowSubclass(parent, Some(draw_star), 1, 0);
        }
        sticky::attach(host, hwnd, tv)?;
        if let Ok(pidl) = quick_access().and_then(|q| SHGetIDListFromObject(&q)) {
            let e = SHChangeNotifyEntry { pidl, fRecursive: FALSE };
            // pinning and unpinning arrive as an "extended event" on the Home folder
            SHChangeNotifyRegister(main, SHCNRF_ShellLevel, SHCNE_EXTENDED_EVENT.0 as i32, WM_APP_QUICK, 1, &e);
            CoTaskMemFree(Some(pidl as _));
        }
        Ok((host, tree, hwnd, tv, cookie))
    }
}

fn quick_access() -> Result<IShellItem> {
    unsafe { SHCreateItemFromParsingName(&HSTRING::from(format!("shell:{QUICK_ACCESS}")), None) }
}

/// Parsing name of a shell item: a path, or ::{...} for a virtual folder.
fn parsing_name(item: &IShellItem) -> Result<String> {
    unsafe {
        let name = item.GetDisplayName(SIGDN_DESKTOPABSOLUTEPARSING)?;
        let s = name.to_string().unwrap_or_default();
        CoTaskMemFree(Some(name.0 as _));
        Ok(s)
    }
}

fn is_quick(item: &IShellItem) -> bool {
    parsing_name(item).is_ok_and(|n| n.eq_ignore_ascii_case(QUICK_ACCESS))
}

/// Paths of the folders pinned to Quick access, in Explorer's order.
fn quick_pins(quick: &IShellItem) -> Result<Vec<String>> {
    let mut pins = Vec::new();
    unsafe {
        let all: IEnumShellItems = quick.BindToHandler(None, &BHID_EnumItems)?;
        let mut one = [None];
        while all.Next(&mut one, None).is_ok() {
            let Some(item) = one[0].take() else { break };
            if is_pinned(&item) == Some(true) {
                pins.push(parsing_name(&item)?);
            }
        }
    }
    Ok(pins)
}

/// Puts Favorites, with the pinned folders under it, above the desktop in the tree; again whenever
/// they changed, because the tree control does not follow Quick access by itself.
fn show_quick(tree: &INameSpaceTreeControl, tv: HWND) {
    let Ok(quick) = quick_access() else { return };
    let Ok(pins) = quick_pins(&quick) else { return };
    if QUICK.with_borrow(|q| q.as_ref() != Some(&pins)) {
        let st = NSTCIS_EXPANDED.0 as u32;
        unsafe {
            let open = QUICK.replace(Some(pins)).is_none() || tree.GetItemState(&quick, st).is_ok_and(|s| s & st != 0);
            // a selected row that goes away hands its selection to a neighbour, and the tab would follow it
            TREE_AT.with_borrow_mut(String::clear);
            sync_tree();
            let _ = tree.RemoveRoot(&quick);
            let filter: IShellItemFilter = PinnedOnly.into();
            let style = if open { NSTCRS_EXPANDED.0 } else { NSTCRS_VISIBLE.0 };
            if tree.InsertRoot(0, &quick, SHCONTF_FOLDERS.0 as u32, style as _, &filter).is_err() {
                QUICK.set(None);
            }
        }
    }
    name_quick(tv);
}

/// The shell shows the folder as "Home"; the tree's first row says Favorites in the chosen language.
fn name_quick(tv: HWND) {
    if QUICK.with_borrow(Option::is_none) {
        return; // the first row is the desktop
    }
    let mut name = wide(tr(T::Favorites));
    let root = HTREEITEM(send(tv, TVM_GETNEXTITEM, TVGN_ROOT as usize, 0));
    let item = TVITEMW { mask: TVIF_TEXT, hItem: root, pszText: PWSTR(name.as_mut_ptr()), ..Default::default() };
    send(tv, TVM_SETITEMW, 0, &item as *const _ as isize);
}

/// Draws Favorites' yellow star in place of the row's icon. An index into the shell's image list is not
/// enough: the tree shows another image while the row is open, and none until the shell has loaded it.
unsafe extern "system" fn draw_star(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM, _: usize, _: usize) -> LRESULT {
    unsafe {
        let r = DefSubclassProc(h, msg, wp, lp);
        if msg != WM_NOTIFY || (*(lp.0 as *const NMHDR)).code != NM_CUSTOMDRAW || QUICK.with_borrow(Option::is_none) {
            return r;
        }
        let cd = &*(lp.0 as *const NMCUSTOMDRAW);
        if cd.dwDrawStage == CDDS_PREPAINT {
            return LRESULT(r.0 | CDRF_NOTIFYITEMDRAW as isize);
        }
        let tv = cd.hdr.hwndFrom;
        let root = send(tv, TVM_GETNEXTITEM, TVGN_ROOT as usize, 0);
        if cd.dwItemSpec as isize != root {
            return r;
        }
        if cd.dwDrawStage == CDDS_ITEMPREPAINT {
            return LRESULT(r.0 | (TVCDRF_NOIMAGES | CDRF_NOTIFYPOSTPAINT) as isize);
        }
        if cd.dwDrawStage == CDDS_ITEMPOSTPAINT {
            // TVM_GETITEMRECT takes the row in the rectangle it fills
            let mut rc = RECT::default();
            *(&mut rc as *mut _ as *mut isize) = root;
            if send(tv, TVM_GETITEMRECT, 1, &mut rc as *mut _ as isize) != 0 {
                glyph(cd.hdc, RECT { left: rc.left - s(19), right: rc.left - s(3), ..rc }, G_STAR, 0xFFB900, ICON.get());
            }
        }
        r
    }
}

fn create_tips(main: HWND) -> HWND {
    unsafe {
        let tip = CreateWindowExW(
            WS_EX_TOPMOST,
            TOOLTIPS_CLASSW,
            None,
            WS_POPUP | WINDOW_STYLE(TTS_ALWAYSTIP | TTS_NOPREFIX),
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            Some(main),
            None,
            Some(inst()),
            None,
        )
        .unwrap_or_default();
        add_tips(tip, main, &ALL_CMDS);
        tip
    }
}

/// One tooltip per command on window `owner`; the tool id is the command's ALL_CMDS index.
fn add_tips(tip: HWND, owner: HWND, cmds: &[Cmd]) {
    for c in cmds {
        let Some(i) = ALL_CMDS.iter().position(|k| k == c) else { continue };
        let mut t = wide(&c.tip());
        let ti = TTTOOLINFOW {
            cbSize: size_of::<TTTOOLINFOW>() as u32,
            uFlags: TTF_SUBCLASS,
            hwnd: owner,
            uId: i,
            lpszText: PWSTR(t.as_mut_ptr()),
            ..Default::default()
        };
        send(tip, TTM_ADDTOOLW, 0, &ti as *const _ as isize);
    }
}

/// New text for tooltips that `add_tips` registered.
fn retip(tip: HWND, owner: HWND, cmds: &[Cmd]) {
    for c in cmds {
        let Some(i) = ALL_CMDS.iter().position(|k| k == c) else { continue };
        let mut t = wide(&c.tip());
        let ti = TTTOOLINFOW { cbSize: size_of::<TTTOOLINFOW>() as u32, hwnd: owner, uId: i, lpszText: PWSTR(t.as_mut_ptr()), ..Default::default() };
        send(tip, TTM_UPDATETIPTEXTW, 0, &ti as *const _ as isize);
    }
}

fn tool_rect(tip: HWND, owner: HWND, c: Cmd, r: RECT) {
    let Some(id) = ALL_CMDS.iter().position(|k| *k == c) else { return };
    let ti = TTTOOLINFOW { cbSize: size_of::<TTTOOLINFOW>() as u32, hwnd: owner, uId: id, rect: r, ..Default::default() };
    send(tip, TTM_NEWTOOLRECTW, 0, &ti as *const _ as isize);
}

// ---------- layout ----------

fn relayout() {
    struct Plan {
        main: HWND,
        tip: HWND,
        bar: Vec<(Cmd, RECT)>,
        tree: (HWND, HWND, bool),
        search: (HWND, HWND, HWND, HWND, HWND, HWND, bool),
        indexing: bool,
        panes: Vec<(HWND, HWND, Vec<(HWND, IExplorerBrowser)>, usize)>,
        rects: Vec<RECT>,
        tree_rc: RECT,
        search_rc: RECT,
    }
    let Some(p) = app(|a| {
        let mut rc = RECT::default();
        unsafe { GetClientRect(a.main, &mut rc).ok()? };
        // neo-brutalism leaves room for the panes' hard shadows
        let (m, g, top) = (if theme().brutal() { s(10) } else { s(4) }, gap(), title_h());
        let mut left = m;
        let mut right = rc.right - m;
        let bottom = rc.bottom - m;
        let tree_rc = RECT { left, top, right: left + a.tree_w, bottom };
        a.tree_rc = tree_rc;
        a.strip = RECT::default();
        if a.show_tree {
            left += a.tree_w;
            a.strip = RECT { left, top, right: left + g, bottom };
            left += g;
        }
        let search_rc = RECT { left: right - a.search_w, top, right, bottom };
        a.search_rc = search_rc;
        if a.show_search {
            right -= a.search_w + g;
        }
        a.area = RECT { left, top, right: right.max(left), bottom };
        let (aw, ah) = (a.area.right - a.area.left, a.area.bottom - a.area.top);
        a.rects = a
            .layout
            .rects(aw, ah, g)
            .into_iter()
            .map(|(x, y, w, h)| RECT { left: left + x, top: top + y, right: left + x + w, bottom: top + y + h })
            .collect();

        // title bar: layouts on the left; search, settings, caption on the right
        let (bw, bh) = (s(36), s(32));
        let by = (top - bh) / 2;
        let mut bar = Vec::new();
        let mut x = s(8);
        bar.push((Cmd::Tree, RECT { left: x, top: by, right: x + bw, bottom: by + bh }));
        x += bw + s(12);
        for n in 1..=4 {
            bar.push((Cmd::Split(n), RECT { left: x, top: by, right: x + bw, bottom: by + bh }));
            x += bw + s(2);
        }
        let mut rx = rc.right;
        for c in [Cmd::Close, Cmd::Max, Cmd::Min] {
            rx -= s(46);
            bar.push((c, RECT { left: rx, top: 0, right: rx + s(46), bottom: top }));
        }
        rx -= s(6);
        for c in [Cmd::Settings, Cmd::Search, Cmd::Help] {
            rx -= bw;
            bar.push((c, RECT { left: rx, top: by, right: rx + bw, bottom: by + bh }));
            rx -= s(2);
        }
        a.bar = bar;

        Some(Plan {
            main: a.main,
            tip: a.tip,
            bar: a.bar.clone(),
            tree: (a.tree_host, a.tree_hwnd, a.show_tree),
            search: (a.search.host, a.search.query, a.search.ext, a.search.status, a.search.list, a.search.open, a.show_search),
            indexing: a.indexing,
            panes: a
                .panes
                .iter()
                .map(|p| {
                    let tabs = p.tabs.iter().map(|t| (t.view, t.eb.clone())).collect();
                    (p.host, p.addr, tabs, p.cur)
                })
                .collect(),
            rects: a.rects.clone(),
            tree_rc,
            search_rc,
        })
    })
    .flatten() else {
        return;
    };

    for (c, r) in &p.bar {
        tool_rect(p.tip, p.main, *c, *r);
    }

    let (th, tw, on) = p.tree;
    show(th, on);
    if on {
        let r = p.tree_rc;
        place(th, r.left, r.top, r.right - r.left, r.bottom - r.top);
        place(tw, 0, 0, r.right - r.left, r.bottom - r.top);
    }

    let (sh, q, ext, st, list, open, on) = p.search;
    show(sh, on);
    if on {
        let r = p.search_rc;
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        place(sh, r.left, r.top, w, h);
        let opts_left = opt_rects(Ui::Panel, w)[0].left;
        place(q, s(10), (s(32) - s(18)) / 2, opts_left - s(16), s(18));
        let (_, add, bottom) = chip_layout(Ui::Panel, w);
        place(ext, add.left + s(8), (add.top + add.bottom - s(18)) / 2, add.right - add.left - s(12), s(18));
        let st_right = if p.indexing { indexing_rect(w, bottom).left - s(6) } else { w };
        place(st, s(4), bottom + s(6), st_right - s(4), s(18));
        let ly = bottom + s(28);
        place(list, 0, ly, w, h - ly - s(40));
        invalidate(sh);
        let name_w = w * 45 / 100;
        send(list, LVM_SETCOLUMNWIDTH, 0, name_w as isize);
        send(list, LVM_SETCOLUMNWIDTH, 1, (w - name_w - s(22)) as isize);
        place(open, 0, h - s(34), w, s(34));
    }

    for (i, (host, addr, tabs, cur)) in p.panes.iter().enumerate() {
        let Some(r) = p.rects.get(i) else {
            show(*host, false);
            continue;
        };
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        place(*host, r.left, r.top, w, h);
        unsafe {
            // GDI regions have hard edges; paint_main draws the corners smooth over the cut
            let rgn = round_ui().then(|| CreateRoundRectRgn(0, 0, w + 1, h + 1, 2 * pane_radius(), 2 * pane_radius()));
            SetWindowRgn(*host, rgn, true);
        }
        show(*host, true);
        let (btns, bx) = addr_row(w);
        for (c, r) in btns {
            tool_rect(p.tip, *host, c, r);
        }
        place(*addr, bx.left + s(6), (bx.top + bx.bottom - s(18)) / 2, bx.right - bx.left - s(12), s(18));
        let vy = tab_h() + addr_h();
        for (k, (view, eb)) in tabs.iter().enumerate() {
            if k == *cur {
                place(*view, 0, vy, w, h - vy);
                unsafe {
                    let _ = eb.SetRect(None, RECT { left: 0, top: 0, right: w, bottom: h - vy });
                }
            }
            show(*view, k == *cur);
        }
        invalidate(*host);
    }
    invalidate(p.main);
}

fn refresh_labels() {
    let focus = unsafe { GetFocus() };
    let items = app(|a| {
        a.panes
            .iter()
            .map(|p| {
                let n = p.tabs[p.cur].nav();
                let addr = if n.path.starts_with("::") { n.display.clone() } else { n.path.clone() };
                (p.host, p.addr, addr)
            })
            .collect::<Vec<_>>()
    })
    .unwrap_or_default();
    for (host, addr, text) in items {
        if focus != addr && get_text(addr) != text {
            set_text(addr, &text);
        }
        invalidate(host);
    }
    sync_tree();
}

// ---------- painting ----------

fn paint_main(dc: HDC, rc: RECT) {
    let t = theme();
    let Some((main, bar, hover, pressed, n, show_search, show_tree, rects, active, spin, pill)) = app(|a| {
        let spin = a.indexing.then_some(a.spin);
        (a.main, a.bar.clone(), a.hover, a.pressed, a.layout.n, a.show_search, a.show_tree, a.rects.clone(), a.active, spin, pill_x(a).0)
    }) else {
        return;
    };
    fill(dc, rc, t.side);
    fill(dc, RECT { bottom: title_h(), ..rc }, t.title);
    for (i, r) in rects.iter().enumerate() {
        let o = RECT { left: r.left - 1, top: r.top - 1, right: r.right + 1, bottom: r.bottom + 1 };
        let edge = if i == active { t.accent } else { t.border() };
        if round_ui() {
            // the pane window is cut to a round rect (relayout); its corners are drawn here, smooth,
            // in the colours the pane shows there: the tab strip on top, the file view below
            let rad = pane_radius();
            soft_round(dc, o, rad + 1, edge);
            soft_round(dc, RECT { bottom: r.top + 2 * rad, ..*r }, rad, t.tab);
            soft_round(dc, RECT { top: r.bottom - 2 * rad, ..*r }, rad, t.bg);
            fill(dc, RECT { top: r.top + 2 * rad, bottom: r.bottom - 2 * rad, ..*r }, t.side);
        } else if t.brutal() {
            // a hard shadow with no blur; the active pane stands higher and casts the longer one
            let (b, sh) = (s(2), if i == active { s(7) } else { s(3) });
            let o = RECT { left: r.left - b, top: r.top - b, right: r.right + b, bottom: r.bottom + b };
            fill(dc, RECT { left: o.left + sh, top: o.top + sh, right: o.right + sh, bottom: o.bottom + sh }, 0x000000);
            frame(dc, o, 0x000000, b);
        } else {
            frame(dc, o, edge, 1);
        }
    }
    if t.brutal() {
        // the tree and search panels are boxes too
        let side = app(|a| [(a.show_tree, a.tree_rc), (a.show_search, a.search_rc)]).unwrap_or_default();
        for r in side.iter().filter(|x| x.0).map(|x| x.1) {
            let (b, sh) = (s(2), s(3));
            let o = RECT { left: r.left - b, top: r.top - b, right: r.right + b, bottom: r.bottom + b };
            fill(dc, RECT { left: o.left + sh, top: o.top + sh, right: o.right + sh, bottom: o.bottom + sh }, 0x000000);
            frame(dc, o, 0x000000, b);
        }
    }
    let zoomed = unsafe { IsZoomed(main) }.as_bool();
    let (icon, small) = (ICON.get(), ICON_SM.get());
    // the chosen layout's highlight slides between the layout buttons
    if let Some((_, r)) = bar.iter().find(|b| b.0 == Cmd::Split(n)) {
        round(dc, RECT { left: pill, right: pill + r.right - r.left, ..*r }, theme::mix(t.title, t.accent, 0.22));
    }
    for (c, r) in &bar {
        let (c, r) = (*c, *r);
        let hot = hover == Some(c);
        let on = match c {
            Cmd::Search => show_search,
            Cmd::Tree => show_tree,
            Cmd::Split(k) => k == n,
            _ => false,
        };
        let toggle = matches!(c, Cmd::Search | Cmd::Tree);
        let bg = if c == Cmd::Close && hot {
            Some(0xE81123)
        } else if hot && pressed == Some(c) {
            Some(theme::mix(t.title, t.fg, 0.24))
        } else if hot && !(on && matches!(c, Cmd::Split(_))) {
            Some(t.hover())
        } else if toggle && on {
            Some(theme::mix(t.title, t.accent, 0.22))
        } else {
            None
        };
        if let Some(bg) = bg {
            if c.caption() { fill(dc, r, bg) } else { round(dc, r, bg) }
        }
        let fg = if c == Cmd::Close && hot { 0xFFFFFF } else { t.fg };
        match c {
            Cmd::Split(k) => {
                if k == 1 {
                    // divider between the tree toggle and the layout buttons
                    let x = r.left - s(7);
                    fill(dc, RECT { left: x, right: x + s(1).max(1), top: r.top + s(8), bottom: r.bottom - s(8) }, t.border());
                }
                split_icon(dc, r, k, if on { t.accent } else { fg }, on);
            }
            Cmd::Search => glyph(dc, r, G_SEARCH, if on { t.accent } else { fg }, icon),
            Cmd::Settings => glyph(dc, r, G_SETTINGS, fg, icon),
            Cmd::Min => glyph(dc, r, G_MIN, fg, small),
            Cmd::Max => glyph(dc, r, if zoomed { G_RESTORE } else { G_MAX }, fg, small),
            Cmd::Close => glyph(dc, r, G_CLOSE, fg, small),
            Cmd::Tree => tree_icon(dc, r, if on { t.accent } else { fg }, on),
            Cmd::Help => glyph(dc, r, G_HELP, fg, icon),
            _ => {}
        }
        if let (Cmd::Search, Some(k)) = (c, spin) {
            // the network drive index is being built
            let b = RECT { left: r.right - s(14), top: r.bottom - s(14), right: r.right, bottom: r.bottom };
            round(dc, b, t.title);
            spinner(dc, b, k, t.accent, ICON_SM.get());
        }
    }
}

/// Tab strip and address box of one pane; also stores the tab rectangles for hit tests.
fn paint_pane(dc: HDC, rc: RECT, host: HWND) {
    let t = theme();
    let Some(Some((p, labels, cur, active, focus_addr, of, grs))) = app(|a| {
        let p = a.panes.iter().position(|p| p.host == host)?;
        let pane = &a.panes[p];
        let labels: Vec<String> = pane.tabs.iter().map(Tab::label).collect();
        Some((p, labels, pane.cur, a.active == p, pane.addr, pane.of(), pane.groups.clone()))
    }) else {
        return;
    };
    let (hover, drop, moving) = app(|a| (a.panes[p].hover, a.tab_drop.filter(|d| d.q == p).map(|d| d.x), a.fold_anim.filter(|f| f.0 == p))).unwrap_or_default();
    // the folding or opening group's tabs are drawn at `open` (0..1) of their width
    let (moving, open) = match moving {
        Some((_, g, on, t0)) => {
            let e = anim::ease(t0.elapsed().as_secs_f32() * 1000.0);
            (Some(g), if on { 1.0 - e } else { e })
        }
        None => (None, 1.0),
    };
    let (th, ah) = (tab_h(), addr_h());
    fill(dc, RECT { bottom: th, ..rc }, t.tab);
    let rule = if t.brutal() { s(2) } else { 1 };
    fill(dc, RECT { left: 0, top: th - rule, right: rc.right, bottom: th }, t.border());

    let pad = s(14);
    let rounded = round_ui();
    // a switch-like label and count: round, or a square with soft corners (hard ones in neo-brutalism)
    let corner = |h: i32| if rounded { h / 2 } else if t.brutal() { 0 } else { s(4).min(h / 4) };
    let (bt, mid, rad) = (tab_top(), (tab_top() + th) / 2, s(8));
    let grp = |g: u32| grs.iter().find(|x| x.id == g);
    let items = groups::items(&of, |g| grp(g).is_some_and(|x| x.folded) && moving != Some(g));
    let shrinks = |i: usize| moving.is_some() && of[i] == moving;
    // a folded group's label also counts its tabs, in a circle: (name, count, count width, name width)
    let chip = |g: u32| {
        let x = grp(g)?;
        let n = if x.folded { groups::span(&of, g).len().to_string() } else { String::new() };
        let nw = if n.is_empty() { 0 } else { (text_width(dc, &n) + s(8)).max(s(16)) };
        let w = if x.name.is_empty() { 0 } else { text_width(dc, &x.name) };
        Some((x.name.clone(), n, nw, w))
    };
    let want: Vec<i32> = items
        .iter()
        .map(|it| match *it {
            Item::Tab(i) => {
                let w = (text_width(dc, &labels[i]) + 2 * pad).clamp(s(72), s(220));
                if shrinks(i) { (w as f32 * open) as i32 } else { w }
            }
            Item::Chip(g) => match chip(g) {
                Some((_, _, 0, 0)) | None => s(28),
                Some((_, _, nw, 0)) => nw + s(18),
                Some((_, _, nw, w)) => (w + s(28)).min(s(180)) + nw,
            },
        })
        .collect();
    let plus_w = s(30);
    let spans = layout::tabs(&want, rc.right - plus_w - s(6));
    let strip: Vec<(Item, RECT)> =
        items.iter().zip(&spans).map(|(it, (x, w))| (*it, RECT { left: *x, top: 0, right: x + w, bottom: th })).collect();
    // the current tab last, so its feet lie over its neighbours
    let is_cur_item = |s: &&(Item, RECT)| s.0 == Item::Tab(cur);
    for &(it, ref r) in strip.iter().filter(|s| !is_cur_item(s)).chain(strip.iter().filter(is_cur_item)) {
        let i = match it {
            Item::Tab(i) => i,
            Item::Chip(g) => {
                let Some(x) = grp(g) else { continue };
                if hover == Some(TabHit::Group(g)) {
                    soft_round(dc, RECT { left: r.left + s(2), top: mid - s(12), right: r.right - s(2), bottom: mid + s(12) }, s(4), theme::mix(t.tab, t.fg, 0.08));
                }
                let c = x.color;
                let Some((name, n, nw, _)) = chip(g) else { continue };
                let (w, h) = if name.is_empty() && n.is_empty() { (s(12), s(12)) } else { (r.right - r.left - s(12), s(22)) };
                let (cx, cy) = ((r.left + r.right) / 2, mid);
                let pill = RECT { left: cx - w / 2, top: cy - h / 2, right: cx - w / 2 + w, bottom: cy - h / 2 + h };
                soft_round(dc, pill, corner(h), c);
                if t.brutal() {
                    frame(dc, pill, 0x000000, s(2));
                }
                // dark letters on the light colours
                let (r8, g8, b8) = (c >> 16, (c >> 8) & 0xFF, c & 0xFF);
                let ink = if r8 * 299 + g8 * 587 + b8 * 114 > 150_000 { 0x202124 } else { 0xFFFFFF };
                let mut room = RECT { left: pill.left + s(8), right: pill.right - s(8), ..pill };
                if !n.is_empty() {
                    let bh = s(16);
                    // set in from the edge, like the knob of a switch
                    let right = if name.is_empty() { cx + nw / 2 } else { pill.right - s(3) };
                    let badge = RECT { left: right - nw, top: cy - bh / 2, right, bottom: cy - bh / 2 + bh };
                    soft_round(dc, badge, corner(bh), ink);
                    text(dc, badge, &n, c, FONT.get(), DT_CENTER);
                    room.right = badge.left - s(4);
                }
                let align = if n.is_empty() { DT_CENTER } else { DT_LEFT };
                text(dc, room, &name, ink, FONT.get(), align | DT_END_ELLIPSIS);
                continue;
            }
        };
        // a shrinking tab is drawn at its full width and cut off at its shrunk edge
        let clip = *r;
        let full = if shrinks(i) && open > 0.01 { RECT { right: r.left + ((r.right - r.left) as f32 / open) as i32, ..*r } } else { *r };
        let r = &full;
        let is_cur = i == cur;
        if is_cur && rounded {
            // no accent line (the pane's outline shows which pane is active): the tab is cut from the address
            // row's colour, with a hairline round it and feet that flow into the row below
            let body = RECT { top: bt, bottom: th + rad, ..clip };
            soft_round(dc, RECT { left: body.left - 1, top: body.top - 1, right: body.right + 1, ..body }, rad + 1, t.border());
            soft_round(dc, body, rad, t.bg);
            for (x0, cx) in [(clip.left - rad, clip.left - rad), (clip.right, clip.right + rad)] {
                let sq = RECT { left: x0, top: th - rad, right: x0 + rad, bottom: th };
                foot(dc, sq, cx, th - rad, rad - 1, t.border());
                foot(dc, sq, cx, th - rad, rad, t.bg);
            }
        }
        unsafe {
            SaveDC(dc);
            let _ = IntersectClipRect(dc, clip.left, clip.top, clip.right, clip.bottom);
        }
        if is_cur && t.brutal() {
            // a box ruled on three sides, open to the address row below
            let b = s(2);
            fill(dc, *r, t.bg);
            for e in [RECT { bottom: r.top + b, ..*r }, RECT { right: r.left + b, ..*r }, RECT { left: r.right - b, ..*r }] {
                fill(dc, e, 0x000000);
            }
        } else if is_cur && !rounded {
            fill(dc, *r, t.bg);
            fill(dc, RECT { bottom: r.top + s(2), ..*r }, if active { t.accent } else { t.border() });
        } else if !is_cur {
            if hover == Some(TabHit::Tab(i)) {
                let c = theme::mix(t.tab, t.fg, 0.08);
                if rounded {
                    soft_round(dc, RECT { left: r.left + s(3), top: mid - s(12), right: r.right - s(3), bottom: mid + s(12) }, s(8), c);
                } else {
                    fill(dc, RECT { bottom: th - 1, ..*r }, c);
                }
            }
            if i + 1 != cur {
                fill(dc, RECT { left: r.right - 1, top: r.top + bt + s(8), right: r.right, bottom: r.bottom - s(8) }, t.border());
            }
        }
        let mut tr = RECT { left: r.left + pad, right: r.right - pad / 2, top: bt, ..*r };
        if matches!(hover, Some(TabHit::Tab(h) | TabHit::Close(h)) if h == i) && labels.len() > 1 {
            let x = tab_close_rect(r);
            if hover == Some(TabHit::Close(i)) {
                round(dc, x, theme::mix(if is_cur { t.bg } else { t.tab }, t.fg, 0.14));
            }
            glyph(dc, x, G_CLOSE, if hover == Some(TabHit::Close(i)) { t.fg } else { t.dim() }, ICON_XS.get());
            tr.right = x.left;
        }
        text(dc, tr, &labels[i], if is_cur { t.fg } else { t.dim() }, FONT.get(), DT_LEFT | DT_END_ELLIPSIS);
        unsafe {
            let _ = RestoreDC(dc, -1);
        }
    }
    // an open group is underlined in its colour from its label to its last tab
    for x in grs.iter().filter(|x| !x.folded || moving == Some(x.id)) {
        let sp = groups::span(&of, x.id);
        let at = |it| strip.iter().find(|s| s.0 == it).map(|s| s.1);
        if let (Some(a), Some(b)) = (at(Item::Chip(x.id)), sp.end.checked_sub(1).and_then(|e| at(Item::Tab(e)))) {
            let line = RECT { left: a.left + s(6), top: th - s(2), right: b.right - s(2), bottom: th };
            // a round current tab stands on the address row, so the line breaks round it and its feet
            let gap = strip.iter().find(|s| rounded && s.0 == Item::Tab(cur)).map(|s| (s.1.left - rad, s.1.right + rad));
            let parts = match gap {
                Some((l, r)) => [RECT { right: l.min(line.right), ..line }, RECT { left: r.max(line.left), ..line }],
                None => [line, RECT::default()],
            };
            for p in parts.into_iter().filter(|p| p.left < p.right) {
                fill(dc, p, x.color);
            }
        }
    }
    // where a tab or group dragged in from another pane would land
    if let Some(x) = drop {
        fill(dc, RECT { left: (x - s(1)).max(0), top: s(4), right: x + s(2), bottom: th - s(4) }, t.accent);
    }
    let x = strip.last().map_or(0, |s| s.1.right) + s(3);
    let plus = RECT { left: x, top: mid - s(13), right: x + s(26), bottom: mid + s(13) };
    if hover == Some(TabHit::Plus) {
        round(dc, plus, theme::mix(t.tab, t.fg, 0.12));
    }
    glyph(dc, plus, G_ADD, if hover == Some(TabHit::Plus) { t.fg } else { t.dim() }, ICON_SM.get());

    fill(dc, RECT { left: 0, top: th, right: rc.right, bottom: th + ah }, t.bg);
    let (btns, bx) = addr_row(rc.right);
    for (c, r) in btns {
        if matches!(hover, Some(TabHit::Btn(h, _)) if h == c) {
            round(dc, r, theme::mix(t.bg, t.fg, 0.12));
        }
        glyph(dc, r, pane_glyph(c), t.fg, ICON_MD.get());
    }
    fill(dc, bx, t.input);
    let focused = unsafe { GetFocus() } == focus_addr;
    frame(dc, bx, if focused { t.accent } else { t.border() }, if t.brutal() { s(2) } else { 1 });

    app(|a| {
        a.panes[p].strip = strip;
        a.panes[p].plus = plus;
    });
}

fn paint_search(dc: HDC, rc: RECT) {
    let t = theme();
    fill(dc, rc, t.side);
    let bx = RECT { left: 0, top: 0, right: rc.right, bottom: s(32) };
    fill(dc, bx, t.input);
    frame(dc, bx, t.border(), 1);
    let add = paint_chips(dc, Ui::Panel, rc.right);
    if let Some(Some(k)) = app(|a| a.indexing.then_some(a.spin)) {
        let r = indexing_rect(rc.right, add.bottom);
        spinner(dc, RECT { right: r.left + s(18), ..r }, k, t.accent, ICON_MD.get());
        text(dc, RECT { left: r.left + s(22), ..r }, tr(T::Indexing), t.dim(), FONT.get(), DT_LEFT | DT_END_ELLIPSIS);
    }
}

/// Draws the filter toggles and chips; returns the "add extension" box.
fn paint_chips(dc: HDC, ui: Ui, w: i32) -> RECT {
    let t = theme();
    let (chips, add, _) = chip_layout(ui, w);
    let f = ui.filter().with_borrow(|f| f.clone());
    let hover = CHIP_HOVER.get().filter(|h| h.0 == ui).map(|h| h.1);
    for (c, r) in chips {
        if let Chip::Opt(i) = c {
            let on = f.is_on(c);
            if on {
                round(dc, r, theme::mix(t.input, t.accent, 0.25));
            } else if hover == Some(c) {
                round(dc, r, theme::mix(t.input, t.fg, 0.1));
            } else if i == 3 {
                // the scope switch shows a state either way, so it always looks like a button
                pill(dc, r, t.input, t.border());
            }
            let fg = if on { t.accent } else if i == 3 { t.fg } else { t.dim() };
            text(dc, r, opt_label(i), fg, FONT.get(), DT_CENTER);
            if i == 1 {
                // "ab" with an underline, as in VS Code's whole-word button
                let y = r.bottom - s(6);
                fill(dc, RECT { left: r.left + s(7), top: y, right: r.right - s(7), bottom: y + s(1).max(1) }, fg);
            }
            continue;
        }
        let on = f.is_on(c);
        let hot = hover == Some(c) || matches!((c, hover), (Chip::Custom(i), Some(Chip::Remove(j))) if i == j);
        let bg = if on { theme::mix(t.side, t.accent, 0.24) } else if hot { theme::mix(t.side, t.fg, 0.08) } else { t.side };
        pill(dc, r, bg, if on { t.accent } else { t.border() });
        let fg = if on { t.fg } else { t.dim() };
        text(dc, RECT { left: r.left + s(10), ..r }, &f.label(c), fg, FONT.get(), DT_LEFT);
        if let Chip::Custom(i) = c {
            let x = RECT { left: r.right - s(20), right: r.right - s(4), ..r };
            let hot_x = hover == Some(Chip::Remove(i));
            glyph(dc, x, G_CLOSE, if hot_x { t.fg } else { t.dim() }, ICON_SM.get());
        }
    }
    pill(dc, add, t.input, t.border());
    add
}

/// Right end of the status row, where the indexing spinner and its label go.
fn indexing_rect(w: i32, chips_bottom: i32) -> RECT {
    RECT { left: (w - s(176)).max(s(4)), top: chips_bottom + s(6), right: w - s(4), bottom: chips_bottom + s(24) }
}

/// Rounded rectangle with its own border color.
fn pill(dc: HDC, r: RECT, bg: u32, border: u32) {
    unsafe {
        SelectObject(dc, GetStockObject(DC_BRUSH));
        SelectObject(dc, GetStockObject(DC_PEN));
        SetDCBrushColor(dc, cr(bg));
        SetDCPenColor(dc, cr(border));
        let k = if theme().brutal() { 0 } else { s(10) };
        let _ = RoundRect(dc, r.left, r.top, r.right, r.bottom, k, k);
    }
}

// ---------- actions ----------

fn active_eb() -> Option<(usize, IExplorerBrowser)> {
    app(|a| (a.active, a.panes[a.active].tabs[a.panes[a.active].cur].eb.clone()))
}

/// Select the active tab's folder in the tree (expanding its parents), like Explorer's sidebar.
fn sync_tree() {
    let Some((tree, tv, path)) = app(|a| {
        let p = &a.panes[a.active];
        a.show_tree.then(|| (a.tree.clone(), a.tree_tv, p.tabs[p.cur].path()))
    })
    .flatten() else {
        return;
    };
    if path.is_empty() || TREE_AT.with_borrow(|t| *t == path) {
        return;
    }
    if let Ok(item) = unsafe { SHCreateItemFromParsingName::<_, _, IShellItem>(&HSTRING::from(&path), None) } {
        unsafe {
            let st = (NSTCIS_SELECTED.0 | NSTCIS_SELECTEDNOEXPAND.0) as u32;
            let _ = tree.SetItemState(&item, st, st);
            let _ = tree.EnsureItemVisible(&item);
            sticky::uncover(tv);
        }
    }
    TREE_AT.with_borrow_mut(|t| *t = path);
}

fn set_active(i: usize) {
    let changed = app(|a| {
        let c = i < a.layout.n && a.active != i;
        let old = a.panes[a.active].host;
        if c {
            a.active = i;
        }
        (c, a.main, old, a.panes.get(i).map(|p| p.host))
    });
    if let Some((true, main, old, Some(new))) = changed {
        rerun_scoped();
        sync_tree();
        invalidate(main);
        invalidate(old);
        invalidate(new);
    }
}

fn pane_of(h: HWND) -> Option<usize> {
    if h.is_invalid() {
        return None;
    }
    app(|a| {
        a.panes
            .iter()
            .take(a.layout.n)
            .position(|p| p.host == h || unsafe { IsChild(p.host, h) }.as_bool())
    })
    .flatten()
}

fn set_layout(n: usize) {
    animate(|a| {
        a.layout = Layout::new(n);
        a.active = a.active.min(n - 1);
    });
}

fn toggle_tree() {
    animate(|a| a.show_tree = !a.show_tree);
    TREE_AT.with_borrow_mut(String::clear);
    sync_tree();
}

fn toggle_search(force_on: bool) {
    let q = app(|a| (force_on || !a.show_search).then_some(a.search.query)).flatten();
    animate(|a| a.show_search = force_on || !a.show_search);
    if let Some(q) = q {
        unsafe {
            let _ = SetFocus(Some(q));
        }
        send(q, EM_SETSEL, 0, -1);
        rerun_scoped();
    } else {
        stop_walk();
    }
}

fn switch_tab(p: usize, t: usize) {
    let r = app(|a| {
        let pane = &mut a.panes[p];
        if t >= pane.tabs.len() {
            return None;
        }
        pane.cur = t;
        if let Some(x) = pane.tabs[t].group.and_then(|g| pane.group(g)) {
            x.folded = false;
        }
        a.active = p;
        Some(pane.tabs[t].eb.clone())
    })
    .flatten();
    if let Some(eb) = r {
        relayout();
        refresh_labels();
        focus_view(&eb);
    }
}

fn new_tab(p: usize, path: Option<String>) {
    let Some((path, at)) = app(|a| {
        let pane = &a.panes[p];
        (path.unwrap_or_else(|| pane.tabs[pane.cur].path()), pane.cur + 1)
    }) else {
        return;
    };
    insert_tab(p, at, &path, None, None);
}

/// Opens a copy of tab `t` (folder and name) right after it.
fn duplicate_tab(p: usize, t: usize) {
    if let Some((path, name)) = app(|a| (a.panes[p].tabs[t].path(), a.panes[p].tabs[t].name.clone())) {
        insert_tab(p, t + 1, &path, name, None);
    }
}

/// Opens a tab at place `at`, in `group`, or else in the group on both sides of that place.
fn insert_tab(p: usize, at: usize, path: &str, name: Option<String>, group: Option<u32>) {
    let Some((host, main)) = app(|a| (a.panes[p].host, a.main)) else { return };
    let Ok(mut tab) = create_tab(host, path, main) else { return };
    tab.name = name;
    app(|a| {
        let pane = &mut a.panes[p];
        tab.group = group.or_else(|| groups::inside(&pane.of(), at));
        pane.tabs.insert(at, tab);
    });
    switch_tab(p, at);
}

fn close_tab(p: usize, t: usize) {
    let r = app(|a| {
        let pane = &mut a.panes[p];
        if pane.tabs.len() < 2 || t >= pane.tabs.len() {
            return None;
        }
        let tab = pane.tabs.remove(t);
        a.closed.push((p, t, tab.path(), tab.name.clone()));
        if a.closed.len() > 30 {
            a.closed.remove(0);
        }
        let pane = &mut a.panes[p];
        pane.tidy();
        if pane.cur >= t && pane.cur > 0 {
            pane.cur -= 1;
        }
        Some((tab, pane.cur))
    })
    .flatten();
    if let Some((tab, cur)) = r {
        destroy_tab(tab);
        switch_tab(p, cur);
    }
}

/// Opens the last closed tab again where it was, or a new tab in pane `p` when none is left.
fn reopen_tab(p: usize) {
    let Some(last) = app(|a| {
        let (q, at, path, name) = a.closed.pop()?;
        // its pane may be hidden now
        let q = if q < a.layout.n { q } else { p };
        Some((q, at.min(a.panes[q].tabs.len()), path, name))
    }) else {
        return;
    };
    match last {
        Some((q, at, path, name)) => insert_tab(q, at, &path, name, None),
        None => new_tab(p, None),
    }
}

/// Splits off one more pane, side by side or one above the other, as far as the layouts go.
fn split(vertical: bool) {
    let Some(Some((l, moved))) = app(|a| a.layout.split(vertical)) else { return };
    animate(move |a| {
        for (k, &to) in moved.iter().enumerate().rev() {
            if to != k {
                a.panes.swap(k, to);
                if a.active == k {
                    a.active = to;
                } else if a.active == to {
                    a.active = k;
                }
            }
        }
        a.layout = l;
    });
}

/// Makes the nearest pane in direction (dx, dy) active and puts the keyboard in it.
fn move_pane(dx: i32, dy: i32) {
    let Some(Some(j)) = app(|a| a.layout.neighbor(a.active, dx, dy)) else { return };
    set_active(j);
    if let Some((_, eb)) = active_eb() {
        focus_view(&eb);
    }
}

/// Moves a held tab or group one step at a time toward the mouse, repainting between steps.
fn drag_tab(host: HWND, x: i32) {
    loop {
        let moved = app(|a| {
            let (p, grab, x0, dragging) = a.tab_drag?;
            if !dragging && (x - x0).abs() < s(6) {
                return None;
            }
            let pane = &mut a.panes[p];
            let next = match grab {
                Grab::Tab(i) => tab_step(pane, i, x).map(Grab::Tab),
                Grab::Group(g) => group_step(pane, g, x).then_some(grab),
            };
            a.tab_drag = Some((p, next.unwrap_or(grab), x0, true));
            next
        })
        .flatten();
        if moved.is_none() {
            return;
        }
        // repaint now so the strip is where the tabs are before looking again
        invalidate(host);
        unsafe {
            let _ = UpdateWindow(host);
        }
    }
}

/// One step of held tab `i` toward the mouse at `x`: past a neighbour once the mouse is over its
/// middle, into a group at its edge, or out of its group once the mouse leaves the tab past that edge.
/// Returns the tab's place after the step.
fn tab_step(pane: &mut Pane, i: usize, x: i32) -> Option<usize> {
    let of = pane.of();
    let k = pane.strip.iter().position(|s| s.0 == Item::Tab(i))?;
    let r = pane.strip[k].1;
    let mid = |r: RECT| (r.left + r.right) / 2;
    let g = of[i];
    if g.is_some() && of.get(i + 1) != Some(&g) {
        // the last tab of its group
        if x > r.right {
            pane.tabs[i].group = None;
            pane.tidy();
            return Some(i);
        }
    } else if let Some(&(next, _)) = pane.strip.get(k + 1).filter(|n| x > mid(n.1)) {
        return Some(match next {
            Item::Chip(h) if pane.folded(h) => {
                let e = pane.span(h).end;
                pane.shift(i..i + 1, e - 1)
            }
            Item::Chip(h) => {
                pane.tabs[i].group = Some(h);
                i
            }
            Item::Tab(j) => pane.shift(i..i + 1, j),
        });
    }
    let (prev, pr) = *pane.strip.get(k.checked_sub(1)?)?;
    match prev {
        Item::Chip(h) if Some(h) == g => (x < mid(pr)).then(|| {
            pane.tabs[i].group = None;
            pane.tidy();
            i
        }),
        // a folded group goes by whole
        Item::Chip(h) => (x < mid(pr)).then(|| {
            let s = pane.span(h).start;
            pane.shift(i..i + 1, s)
        }),
        Item::Tab(j) if of[j] != g => (x < r.left).then(|| {
            pane.tabs[i].group = of[j];
            i
        }),
        Item::Tab(j) => (x < mid(pr)).then(|| pane.shift(i..i + 1, j)),
    }
}

/// One step of held group `g` toward the mouse at `x`, past a whole neighbour (a lone tab or a
/// group) once the mouse is over its middle. True if it moved.
fn group_step(pane: &mut Pane, g: u32, x: i32) -> bool {
    let sp = pane.span(g);
    let mid = |r: RECT| (r.left + r.right) / 2;
    if let Some((u, r)) = sp.start.checked_sub(1).and_then(|j| unit(pane, j)) {
        if x < mid(r) {
            pane.shift(sp, u.start);
            return true;
        }
    }
    if let Some((u, r)) = unit(pane, sp.end) {
        if x > mid(r) {
            let n = sp.len();
            pane.shift(sp, u.end - n);
            return true;
        }
    }
    false
}

/// Tab `j` taken with the rest of its group, if it has one: those tabs, and where they show on the strip.
fn unit(pane: &Pane, j: usize) -> Option<(Range<usize>, RECT)> {
    let Some(g) = pane.tabs.get(j)?.group else { return Some((j..j + 1, pane.rect(Item::Tab(j))?)) };
    let sp = pane.span(g);
    let first = pane.rect(Item::Chip(g))?;
    let last = if pane.folded(g) { first } else { pane.rect(Item::Tab(sp.end - 1))? };
    Some((sp, RECT { right: last.right, ..first }))
}

/// While a held tab or group is over another pane, marks where it would land there: after the
/// strip entries whose middle is left of the mouse, or last when over the folder view. A tab
/// dropped inside a group joins it; a group never lands inside another. False over its own pane.
fn drop_target(x: i32, y: i32) -> bool {
    let Some((old, new, hosts)) = app(|a| {
        let (p, grab, ..) = a.tab_drag?;
        let o = a.rects.get(p)?;
        let (mx, my) = (o.left + x, o.top + y);
        let q = a.rects.iter().position(|r| contains(r, mx, my)).filter(|&q| q != p);
        // a pane never goes empty
        let src = &a.panes[p];
        let movable = match grab {
            Grab::Tab(_) => src.tabs.len() > 1,
            Grab::Group(g) => src.span(g).len() < src.tabs.len(),
        };
        let new = q.filter(|_| movable).map(|q| {
            let (r, pane) = (a.rects[q], &a.panes[q]);
            let (mut at, mut join) = (pane.tabs.len(), None);
            if my - r.top < tab_h() {
                at = 0;
                for &(it, ir) in &pane.strip {
                    if (ir.left + ir.right) / 2 >= mx - r.left {
                        break;
                    }
                    match it {
                        Item::Chip(h) if pane.folded(h) => {
                            at += pane.span(h).len();
                            join = None;
                        }
                        Item::Chip(h) => join = Some(h),
                        Item::Tab(_) => {
                            at += 1;
                            join = None;
                        }
                    }
                }
            }
            join = join.or_else(|| groups::inside(&pane.of(), at));
            if let (Grab::Group(_), Some(h)) = (grab, join.take()) {
                let sp = pane.span(h);
                if at != sp.start {
                    at = sp.end;
                }
            }
            TabDrop { q, at, join, x: slot_x(pane, at, join) }
        });
        let old = std::mem::replace(&mut a.tab_drop, new);
        Some((old, new, a.panes.iter().map(|p| p.host).collect::<Vec<_>>()))
    })
    .flatten() else {
        return false;
    };
    if old != new {
        for d in old.into_iter().chain(new) {
            invalidate(hosts[d.q]);
        }
    }
    new.is_some()
}

/// Where on a pane's strip place `at` is: before that tab, or before its group's label when it
/// starts a group it does not `join`; after the last entry at the end.
fn slot_x(pane: &Pane, at: usize, join: Option<u32>) -> i32 {
    let of = pane.of();
    let it = match of.get(at) {
        Some(&Some(g)) if join.is_none() && groups::inside(&of, at).is_none() => Item::Chip(g),
        _ => Item::Tab(at),
    };
    pane.rect(it).map_or_else(|| pane.strip.last().map_or(0, |s| s.1.right), |r| r.left)
}

/// Moves tab `t` of pane `p` to place `at` in pane `q`, in group `join` there, folder view and history included.
fn move_tab_to(p: usize, t: usize, q: usize, at: usize, join: Option<u32>) {
    let r = app(|a| {
        if p == q || q >= a.layout.n || a.panes[p].tabs.len() < 2 || t >= a.panes[p].tabs.len() {
            return None;
        }
        let mut tab = a.panes[p].tabs.remove(t);
        tab.group = join;
        let src = &mut a.panes[p];
        src.tidy();
        if src.cur >= t && src.cur > 0 {
            src.cur -= 1;
        }
        let view = tab.view;
        let at = at.min(a.panes[q].tabs.len());
        a.panes[q].tabs.insert(at, tab);
        Some((view, a.panes[q].host, at))
    })
    .flatten();
    if let Some((view, host, at)) = r {
        unsafe {
            let _ = SetParent(view, Some(host));
        }
        switch_tab(q, at);
    }
}

/// Moves group `g` of pane `p`, with all its tabs, to place `at` in pane `q`.
fn move_group_to(p: usize, g: u32, q: usize, at: usize) {
    let r = app(|a| {
        let sp = a.panes[p].span(g);
        if p == q || q >= a.layout.n || sp.is_empty() || sp.len() >= a.panes[p].tabs.len() {
            return None;
        }
        let src = &mut a.panes[p];
        let group = src.groups.remove(src.groups.iter().position(|x| x.id == g)?);
        let id = src.tabs[src.cur].id;
        let tabs: Vec<Tab> = src.tabs.drain(sp.clone()).collect();
        src.cur = src.tabs.iter().position(|t| t.id == id).unwrap_or(sp.start.min(src.tabs.len() - 1));
        let views: Vec<HWND> = tabs.iter().map(|t| t.view).collect();
        let dst = &mut a.panes[q];
        let at = at.min(dst.tabs.len());
        let id = dst.tabs[dst.cur].id;
        dst.tabs.splice(at..at, tabs);
        dst.cur = dst.tabs.iter().position(|t| t.id == id).unwrap_or(0);
        let open = (!group.folded).then_some(at);
        dst.groups.push(group);
        Some((views, dst.host, open))
    })
    .flatten();
    let Some((views, host, open)) = r else { return };
    for v in views {
        unsafe {
            let _ = SetParent(v, Some(host));
        }
    }
    match open {
        Some(t) => switch_tab(q, t),
        None => {
            set_active(q);
            relayout();
            refresh_labels();
        }
    }
}

/// The close button at the right end of tab rectangle `r`.
fn tab_close_rect(r: &RECT) -> RECT {
    let w = s(14);
    let right = r.right - s(7);
    let (top, bottom) = (r.top + tab_top(), r.bottom);
    RECT { left: right - w, top: (top + bottom - w) / 2, right, bottom: (top + bottom + w) / 2 }
}

fn tab_hit(p: usize, x: i32, y: i32) -> Option<TabHit> {
    app(|a| {
        let pane = &a.panes[p];
        if y >= tab_h() {
            let mut rc = RECT::default();
            unsafe {
                let _ = GetClientRect(pane.host, &mut rc);
            }
            return addr_row(rc.right).0.into_iter().find(|(_, r)| contains(r, x, y)).map(|(c, r)| TabHit::Btn(c, r));
        }
        if contains(&pane.plus, x, y) {
            return Some(TabHit::Plus);
        }
        // the last tab cannot close, so it shows no ×
        Some(match pane.strip.iter().find(|(_, r)| contains(r, x, y)) {
            Some(&(Item::Chip(g), _)) => TabHit::Group(g),
            Some(&(Item::Tab(i), r)) if pane.tabs.len() > 1 && contains(&tab_close_rect(&r), x, y) => TabHit::Close(i),
            Some(&(Item::Tab(i), _)) => TabHit::Tab(i),
            None => TabHit::Strip,
        })
    })
    .flatten()
}

fn start_rename(p: usize, t: usize) {
    commit_rename(true);
    let Some(Some((host, label, r))) = app(|a| {
        let pane = &a.panes[p];
        Some((pane.host, pane.tabs.get(t)?.label(), pane.rect(Item::Tab(t)).unwrap_or_default()))
    }) else {
        return;
    };
    let edit = child(w!("EDIT"), &label, WS_BORDER | WINDOW_STYLE(ES_AUTOHSCROLL as u32), host, 0);
    unsafe {
        let h = s(24);
        let y = (tab_h() - h) / 2;
        let _ = SetWindowPos(edit, Some(HWND_TOP), r.left + s(4), y, (r.right - r.left - s(8)).max(s(140)), h, SWP_SHOWWINDOW);
        let _ = SetFocus(Some(edit));
    }
    send(edit, EM_SETSEL, 0, -1);
    app(|a| a.rename = Some((p, t, edit)));
}

/// Ends an in-place tab rename. An empty name goes back to the folder name.
fn commit_rename(keep: bool) {
    let Some((p, t, edit)) = app(|a| a.rename.take()).flatten() else { return };
    if keep {
        let name = session::clean_name(&get_text(edit));
        app(|a| {
            if let Some(tab) = a.panes[p].tabs.get_mut(t) {
                tab.name = (!name.is_empty()).then_some(name);
            }
        });
    }
    unsafe {
        let _ = DestroyWindow(edit);
    }
    refresh_labels();
    if let Some((_, eb)) = active_eb() {
        focus_view(&eb);
    }
}

/// Shows a popup menu at a screen point and returns the chosen id (0 = none).
fn popup(items: &[(usize, String, bool)], pt: POINT) -> usize {
    app(|a| a.main).map_or(0, |main| popup_on(main, items, pt))
}

fn popup_on(owner: HWND, items: &[(usize, String, bool)], pt: POINT) -> usize {
    unsafe {
        let Ok(menu) = CreatePopupMenu() else { return 0 };
        for (id, text, checked) in items {
            let flags = match (*id, *checked) {
                (0, _) if text.is_empty() => MF_SEPARATOR,
                (0, _) => MF_STRING | MF_GRAYED,
                (_, true) => MF_STRING | MF_CHECKED,
                _ => MF_STRING,
            };
            let _ = AppendMenuW(menu, flags, *id, &HSTRING::from(text.as_str()));
        }
        let c = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON, pt.x, pt.y, None, owner, None).0;
        let _ = DestroyMenu(menu);
        c as usize
    }
}

fn item(id: usize, text: &str) -> (usize, String, bool) {
    (id, text.into(), false)
}

fn tab_menu(p: usize, t: usize, pt: POINT) {
    let Some((own, others)) = app(|a| {
        let pane = &a.panes[p];
        let own = pane.tabs[t].group;
        let others: Vec<(u32, String)> = pane.groups.iter().filter(|g| Some(g.id) != own).map(|g| (g.id, pane.group_label(g))).collect();
        (own, others)
    }) else {
        return;
    };
    let mut items = vec![
        item(1, &with_keys(tr(T::TabNew), keys::Act::NewTab, "\t", "")),
        item(5, tr(T::TabDup)),
        item(2, tr(T::TabRename)),
        item(3, tr(T::TabResetName)),
        item(0, ""),
        item(6, &with_keys(tr(T::TabReopen), keys::Act::ReopenTab, "\t", "")),
        item(4, &with_keys(tr(T::TabClose), keys::Act::CloseTab, "\t", "")),
        item(0, ""),
        item(7, tr(T::TabToNewGroup)),
    ];
    items.extend(others.iter().enumerate().map(|(k, (_, l))| item(100 + k, &tr(T::TabToGroup).replace("{name}", l))));
    if own.is_some() {
        items.push(item(8, tr(T::TabUngroup)));
    }
    match popup(&items, pt) {
        7 => new_group(p, t),
        8 => group_tab(p, t, None),
        c if c >= 100 => {
            if let Some((g, _)) = others.get(c - 100) {
                group_tab(p, t, Some(*g));
            }
        }
        1 => new_tab(p, None),
        6 => reopen_tab(p),
        5 => duplicate_tab(p, t),
        2 => start_rename(p, t),
        3 => {
            app(|a| a.panes[p].tabs[t].name = None);
            refresh_labels();
        }
        4 => close_tab(p, t),
        _ => {}
    }
}

/// Starts a group with tab `t` in it, in the next unused colour, and opens its name for editing.
fn new_group(p: usize, t: usize) {
    let Some((g, host)) = app(|a| {
        let id = a.panes.iter().flat_map(|p| &p.groups).map(|g| g.id).max().map_or(1, |m| m + 1);
        let pane = &mut a.panes[p];
        let free = groups::COLORS.into_iter().find(|c| !pane.groups.iter().any(|g| g.color == *c));
        let color = free.unwrap_or(groups::COLORS[id as usize % groups::COLORS.len()]);
        pane.groups.push(Group { id, name: String::new(), color, folded: false });
        (id, pane.host)
    }) else {
        return;
    };
    group_tab(p, t, Some(g));
    // paint first, so the card opens under the new label
    unsafe {
        let _ = UpdateWindow(host);
    }
    open_card(p, g);
}

/// Takes tab `t` out of its group, to just after it, then puts it at the end of group `to` if given.
fn group_tab(p: usize, t: usize, to: Option<u32>) {
    app(|a| {
        let pane = &mut a.panes[p];
        let mut t = t;
        if let Some(h) = pane.tabs[t].group {
            let end = pane.span(h).end;
            t = pane.shift(t..t + 1, end - 1);
            pane.tabs[t].group = None;
        }
        if let Some(g) = to {
            let sp = pane.span(g);
            if !sp.is_empty() {
                t = pane.shift(t..t + 1, if t < sp.start { sp.end - 1 } else { sp.end });
            }
            pane.tabs[t].group = Some(g);
        }
        pane.tidy();
    });
    refresh_labels();
}

/// Folds group `g` down to its label, or opens it. The open tab never hides: folding its group
/// opens the next tab outside it, and a group holding every tab of the pane does not fold.
fn fold(p: usize, g: u32, on: bool) {
    let r = app(|a| {
        let pane = &mut a.panes[p];
        let sp = pane.span(g);
        let to = if on && sp.contains(&pane.cur) {
            Some(if sp.end < pane.tabs.len() { sp.end } else { sp.start.checked_sub(1)? })
        } else {
            None
        };
        pane.group(g)?.folded = on;
        Some(to)
    })
    .flatten();
    if r.is_some() && motion_allowed() {
        if let Some(host) = app(|a| {
            a.fold_anim = Some((p, g, on, std::time::Instant::now()));
            a.panes[p].host
        }) {
            unsafe {
                SetTimer(Some(host), TIMER_FOLD, 10, None);
            }
        }
    }
    match r {
        Some(Some(t)) => switch_tab(p, t),
        Some(None) => refresh_labels(),
        None => {}
    }
}

/// Dissolves group `g`; its tabs stay where they are.
fn ungroup(p: usize, g: u32) {
    app(|a| {
        let pane = &mut a.panes[p];
        for t in pane.tabs.iter_mut().filter(|t| t.group == Some(g)) {
            t.group = None;
        }
        pane.tidy();
    });
    refresh_labels();
}

/// Closes every tab of group `g`; when they are all the pane has, a new tab takes their place.
fn close_group(p: usize, g: u32) {
    let Some((sp, len, path)) = app(|a| {
        let pane = &a.panes[p];
        (pane.span(g), pane.tabs.len(), pane.tabs[pane.cur].path())
    }) else {
        return;
    };
    if sp.len() == len {
        insert_tab(p, len, &path, None, None);
    }
    for t in sp.rev() {
        close_tab(p, t);
    }
}

// group card: the group's name, a row of colour dots and its actions, under its label, as in Chrome

const CARD_ACTS: [(usize, char); 4] = [(1, G_ADD), (2, '\u{E70E}'), (3, '\u{E8E6}'), (4, '\u{E711}')];

/// (name box, colour dots, action rows by id, separator y, width, height)
fn card_layout() -> (RECT, Vec<RECT>, Vec<(usize, RECT)>, i32, i32, i32) {
    let (pad, row) = (s(12), s(32));
    let n = groups::COLORS.len() as i32;
    let cw = s(26);
    let w = 2 * pad + n * cw;
    let name = RECT { left: pad, top: pad, right: w - pad, bottom: pad + s(32) };
    let dots = (0..n).map(|i| RECT { left: pad + i * cw, top: name.bottom + s(8), right: pad + (i + 1) * cw, bottom: name.bottom + s(34) }).collect::<Vec<_>>();
    let sep = name.bottom + s(42);
    let mut y = sep + s(4);
    let rows = CARD_ACTS
        .iter()
        .map(|&(id, _)| {
            // a gap with a line between the group's own actions and the ones that end it
            if id == 3 {
                y += s(9);
            }
            let r = RECT { left: 0, top: y, right: w, bottom: y + row };
            y += row;
            (id, r)
        })
        .collect();
    (name, dots, rows, sep, w, y + s(4))
}

fn open_card(p: usize, g: u32) {
    close_card();
    commit_rename(true);
    let Some(Some((main, host, chip, name))) = app(|a| {
        let pane = &a.panes[p];
        Some((a.main, pane.host, pane.rect(Item::Chip(g))?, pane.groups.iter().find(|x| x.id == g)?.name.clone()))
    }) else {
        return;
    };
    let (nr, _, _, _, w, h) = card_layout();
    let at = screen_pt(host, chip.left, tab_h());
    unsafe {
        let mut mi = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(MonitorFromPoint(at, MONITOR_DEFAULTTONEAREST), &mut mi);
        let x = at.x.min(mi.rcWork.right - w).max(mi.rcWork.left);
        let y = at.y.min(mi.rcWork.bottom - h).max(mi.rcWork.top);
        let Ok(card) = CreateWindowExW(WS_EX_TOOLWINDOW, w!("ExpliteGroupCard"), None, WS_POPUP, x, y, w, h, Some(main), None, Some(inst()), None) else {
            return;
        };
        CARD.set(card);
        CARD_OF.set((p, g));
        CARD_HOVER.set(None);
        let edit = child(w!("EDIT"), &name, WINDOW_STYLE(ES_AUTOHSCROLL as u32), card, 1);
        let eh = s(18);
        let _ = SetWindowPos(edit, None, nr.left + s(10), (nr.top + nr.bottom - eh) / 2, nr.right - nr.left - s(20), eh, SWP_NOZORDER);
        send(edit, EM_SETCUEBANNER, 1, wide(tr(T::GroupName)).as_ptr() as isize);
        let _ = ShowWindow(card, SW_SHOW);
        let _ = SetFocus(Some(edit));
        send(edit, EM_SETSEL, 0, -1);
    }
}

fn close_card() {
    let card = CARD.get();
    if !card.is_invalid() {
        unsafe {
            let _ = DestroyWindow(card);
        }
    }
}

fn card_hit(x: i32, y: i32) -> Option<usize> {
    let (_, dots, rows, ..) = card_layout();
    dots.iter().position(|r| contains(r, x, y)).or_else(|| rows.iter().find(|(_, r)| contains(r, x, y)).map(|(id, _)| 100 + id))
}

/// A rounded rectangle with smooth corners, over what is already drawn; `rad` half the height makes a pill
/// or a circle. GDI's RoundRect and Ellipse have no anti-aliasing, so each corner pixel mixes in the part it covers.
fn soft_round(dc: HDC, r: RECT, rad: i32, rgb: u32) {
    let (hw, hh) = ((r.right - r.left) as f32 / 2.0, (r.bottom - r.top) as f32 / 2.0);
    let rad = (rad as f32).min(hw).min(hh);
    let (cx, cy) = (r.left as f32 + hw, r.top as f32 + hh);
    // the cross between the corners is solid; only the four corner squares need mixing
    let k = rad.ceil() as i32;
    for c in [RECT { left: r.left + k, right: r.right - k, ..r }, RECT { top: r.top + k, bottom: r.bottom - k, ..r }] {
        if c.left < c.right && c.top < c.bottom {
            fill(dc, c, rgb);
        }
    }
    let xs = (r.left..(r.left + k).min(r.right)).chain((r.right - k).max(r.left + k)..r.right);
    let ys: Vec<i32> = (r.top..(r.top + k).min(r.bottom)).chain((r.bottom - k).max(r.top + k)..r.bottom).collect();
    for x in xs {
        for &y in &ys {
            let dx = ((x as f32 + 0.5 - cx).abs() - (hw - rad)).max(0.0);
            let dy = ((y as f32 + 0.5 - cy).abs() - (hh - rad)).max(0.0);
            let cov = (rad - dx.hypot(dy) + 0.5).clamp(0.0, 1.0);
            if cov <= 0.0 {
                continue;
            }
            unsafe {
                let c = if cov >= 1.0 { rgb } else { theme::mix(theme::bgr(GetPixel(dc, x, y).0), rgb, cov) };
                let _ = SetPixelV(dc, x, y, cr(c));
            }
        }
    }
}

/// A concave corner: the part of `r` outside the circle of radius `rad` around (cx, cy), smooth at the arc.
/// It joins the selected round tab to the address row, like Chrome's.
fn foot(dc: HDC, r: RECT, cx: i32, cy: i32, rad: i32, rgb: u32) {
    for y in r.top..r.bottom {
        for x in r.left..r.right {
            let d = (x as f32 + 0.5 - cx as f32).hypot(y as f32 + 0.5 - cy as f32);
            let cov = (d - rad as f32 + 0.5).clamp(0.0, 1.0);
            if cov > 0.0 {
                unsafe {
                    let c = if cov >= 1.0 { rgb } else { theme::mix(theme::bgr(GetPixel(dc, x, y).0), rgb, cov) };
                    let _ = SetPixelV(dc, x, y, cr(c));
                }
            }
        }
    }
}

/// A smooth circle of diameter `d` centred on (cx, cy).
fn disc(dc: HDC, cx: i32, cy: i32, d: i32, rgb: u32) {
    soft_round(dc, RECT { left: cx - d / 2, top: cy - d / 2, right: cx - d / 2 + d, bottom: cy - d / 2 + d }, d, rgb);
}

fn paint_card(dc: HDC, rc: RECT) {
    let t = theme();
    let (p, g) = CARD_OF.get();
    let Some(Some((color, folded))) = app(|a| a.panes.get(p)?.groups.iter().find(|x| x.id == g).map(|x| (x.color, x.folded))) else { return };
    let (name, dots, rows, sep, w, _) = card_layout();
    let hover = CARD_HOVER.get();
    fill(dc, rc, t.bg);
    frame(dc, rc, t.border(), 1);
    round(dc, RECT { left: name.left - s(1), top: name.top - s(1), right: name.right + s(1), bottom: name.bottom + s(1) }, t.accent);
    round(dc, RECT { left: name.left + s(1), top: name.top + s(1), right: name.right - s(1), bottom: name.bottom - s(1) }, t.input);
    for (i, r) in dots.iter().enumerate() {
        let c = groups::COLORS[i];
        let (cx, cy) = ((r.left + r.right) / 2, (r.top + r.bottom) / 2);
        if c == color {
            disc(dc, cx, cy, s(20), c);
            disc(dc, cx, cy, s(16), t.bg);
            disc(dc, cx, cy, s(12), c);
        } else {
            disc(dc, cx, cy, if hover == Some(i) { s(18) } else { s(16) }, c);
        }
    }
    let line = |y| fill(dc, RECT { left: 0, top: y, right: w, bottom: y + 1 }, t.border());
    line(sep);
    for (&(id, ch), (_, r)) in CARD_ACTS.iter().zip(&rows) {
        if id == 3 {
            line(r.top - s(5));
        }
        if hover == Some(100 + id) {
            fill(dc, RECT { left: s(1), right: w - s(1), ..*r }, theme::mix(t.bg, t.fg, 0.08));
        }
        let (label, ch) = match id {
            1 => (tr(T::GroupNewTab), ch),
            2 if folded => (tr(T::GroupUnfold), '\u{E70D}'),
            2 => (tr(T::GroupFold), ch),
            3 => (tr(T::GroupUngroup), ch),
            _ => (tr(T::GroupClose), ch),
        };
        let (label, keys) = label.split_once('\t').unwrap_or((label, ""));
        glyph(dc, RECT { left: s(12), right: s(32), ..*r }, ch, t.fg, ICON_MD.get());
        text(dc, RECT { left: s(42), right: w - s(12), ..*r }, label, t.fg, FONT.get(), DT_LEFT);
        text(dc, RECT { left: s(42), right: w - s(14), ..*r }, keys, t.dim(), FONT.get(), DT_RIGHT);
    }
}

fn card_click(i: usize) {
    let (p, g) = CARD_OF.get();
    if let Some(&c) = groups::COLORS.get(i) {
        if let Some(Some(host)) = app(|a| a.panes[p].group(g).map(|x| x.color = c).map(|_| a.panes[p].host)) {
            invalidate(host);
        }
        return invalidate(CARD.get());
    }
    close_card();
    match i - 100 {
        1 => {
            if let Some((path, end)) = app(|a| (a.panes[p].tabs[a.panes[p].cur].path(), a.panes[p].span(g).end)) {
                insert_tab(p, end, &path, None, Some(g));
            }
        }
        2 => {
            if let Some(f) = app(|a| a.panes[p].folded(g)) {
                fold(p, g, !f);
            }
        }
        3 => ungroup(p, g),
        _ => close_group(p, g),
    }
}

extern "system" fn card_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_ERASEBKGND => return LRESULT(1),
            WM_PAINT => {
                buffered(hwnd, paint_card);
                return LRESULT(0);
            }
            WM_CTLCOLOREDIT => {
                let t = theme();
                return ctl_color(wp, t.fg, t.input, BRUSHES.get().0);
            }
            // the name changes as it is typed; an empty name leaves only the colour
            WM_COMMAND if (wp.0 >> 16) as u32 == EN_CHANGE => {
                let name = session::clean_name(&get_text(HWND(lp.0 as _)));
                let (p, g) = CARD_OF.get();
                if let Some(Some(host)) = app(|a| a.panes[p].group(g).map(|x| x.name = name).map(|_| a.panes[p].host)) {
                    invalidate(host);
                }
            }
            WM_MOUSEMOVE => {
                let (x, y) = lparam_xy(lp);
                let h = card_hit(x, y);
                if CARD_HOVER.replace(h) != h {
                    invalidate(hwnd);
                }
                track_leave(hwnd);
            }
            WM_MOUSELEAVE => {
                CARD_HOVER.set(None);
                invalidate(hwnd);
            }
            WM_LBUTTONUP => {
                let (x, y) = lparam_xy(lp);
                if let Some(i) = card_hit(x, y) {
                    card_click(i);
                }
            }
            // a click anywhere else closes it
            WM_ACTIVATE if wp.0 & 0xffff == WA_INACTIVE as usize => {
                let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
            }
            WM_DESTROY => CARD.set(HWND::default()),
            _ => return DefWindowProcW(hwnd, msg, wp, lp),
        }
        LRESULT(0)
    }
}

fn go_address(p: usize) {
    let Some((addr, eb)) = app(|a| (a.panes[p].addr, a.panes[p].tabs[a.panes[p].cur].eb.clone())) else {
        return;
    };
    let text = get_text(addr);
    let target = text.trim().trim_matches('"');
    if browse(&eb, target).is_ok() {
        focus_view(&eb);
    } else {
        unsafe {
            MessageBeep(MB_ICONWARNING).ok();
        }
        refresh_labels();
    }
}

fn navigate(flag: u32) {
    if let Some((_, eb)) = active_eb() {
        unsafe {
            let _ = eb.BrowseToIDList(std::ptr::null(), flag);
        }
    }
}

fn refresh_view() {
    if let Some((_, eb)) = active_eb() {
        unsafe {
            if let Ok(v) = eb.GetCurrentView::<IShellView>() {
                let _ = v.Refresh();
            }
        }
    }
}

/// Runs the folder background's "NewFolder" verb, so the shell names it and starts the rename.
fn new_folder() {
    let (Some((_, eb)), Some(main)) = (active_eb(), app(|a| a.main)) else { return };
    focus_view(&eb);
    unsafe {
        let Ok(view) = eb.GetCurrentView::<IShellView>() else { return };
        let Ok(cm) = view.GetItemObject::<IContextMenu>(SVGIO_BACKGROUND) else { return };
        let Ok(menu) = CreatePopupMenu() else { return };
        let _ = cm.QueryContextMenu(menu, 0, 1, 0x7fff, CMF_NORMAL);
        let info = CMINVOKECOMMANDINFO {
            cbSize: size_of::<CMINVOKECOMMANDINFO>() as u32,
            hwnd: main,
            lpVerb: s!("NewFolder"),
            nShow: SW_SHOWNORMAL.0,
            ..Default::default()
        };
        if cm.InvokeCommand(&info).is_err() {
            MessageBeep(MB_ICONWARNING).ok();
        }
        let _ = DestroyMenu(menu);
    }
}

const VIEWS: [(FOLDERVIEWMODE, i32, T); 8] = [
    (FVM_ICON, 256, T::ViewXL),
    (FVM_ICON, 96, T::ViewL),
    (FVM_ICON, 48, T::ViewM),
    (FVM_SMALLICON, 16, T::ViewS),
    (FVM_LIST, 16, T::ViewList),
    (FVM_DETAILS, 16, T::ViewDetails),
    (FVM_TILE, 48, T::ViewTiles),
    (FVM_CONTENT, 32, T::ViewContent),
];

fn view_menu(pt: POINT) {
    let Some((_, eb)) = active_eb() else { return };
    let Ok(fv) = (unsafe { eb.GetCurrentView::<IFolderView2>() }) else { return };
    let (mut mode, mut size) = (FOLDERVIEWMODE(0), 0);
    unsafe {
        let _ = fv.GetViewModeAndIconSize(&mut mode, &mut size);
    }
    let cur = (0..VIEWS.len()).filter(|&i| VIEWS[i].0 == mode).min_by_key(|&i| (VIEWS[i].1 - size).abs());
    let items: Vec<_> = VIEWS.iter().enumerate().map(|(i, v)| (i + 1, tr(v.2).to_string(), Some(i) == cur)).collect();
    let c = popup(&items, pt);
    if c == 0 {
        return;
    }
    let (m, sz, _) = VIEWS[c - 1];
    unsafe {
        let _ = fv.SetViewModeAndIconSize(m, sz);
        // later navigations in this tab start in the same mode, but a choice made in This PC stays there
        if !in_this_pc(&fv) {
            let _ = eb.SetFolderSettings(&FOLDERSETTINGS { ViewMode: m.0 as u32, fFlags: 0 });
        }
    }
    // the shell view can leave pieces of the old layout behind
    if let Some(host) = app(|a| a.panes.get(a.active).map(|p| p.host)).flatten() {
        unsafe {
            let _ = RedrawWindow(Some(host), None, None, RDW_INVALIDATE | RDW_ERASE | RDW_FRAME | RDW_ALLCHILDREN);
        }
    }
}

/// Runs a toolbar command; `below` is the screen point where its menu (if any) opens.
fn run_cmd(c: Cmd, below: POINT) {
    let Some(main) = app(|a| a.main) else { return };
    unsafe {
        match c {
            Cmd::Back => navigate(SBSP_NAVIGATEBACK),
            Cmd::Forward => navigate(SBSP_NAVIGATEFORWARD),
            Cmd::Up => navigate(SBSP_PARENT),
            Cmd::NewFolder => new_folder(),
            Cmd::View => view_menu(below),
            Cmd::Refresh => refresh_view(),
            Cmd::Split(n) => set_layout(n),
            Cmd::Search => toggle_search(false),
            Cmd::Settings => open_settings(),
            Cmd::Min => {
                send(main, WM_SYSCOMMAND, SC_MINIMIZE as usize, 0);
            }
            Cmd::Max => {
                let sc = if IsZoomed(main).as_bool() { SC_RESTORE } else { SC_MAXIMIZE };
                send(main, WM_SYSCOMMAND, sc as usize, 0);
            }
            Cmd::Close => {
                let _ = PostMessageW(Some(main), WM_CLOSE, WPARAM(0), LPARAM(0));
            }
            Cmd::Tree => toggle_tree(),
            Cmd::Help => open_intro(true),
        }
    }
}

// ---------- Everything ----------

/// Everything 1.4 portable (voidtools, MIT licence) carried inside explite.exe, so one file is enough to share.
const EVERYTHING_EXE: &[u8] = include_bytes!("../vendor/everything/everything.exe");
const EVERYTHING_LICENSE: &[u8] = include_bytes!("../vendor/everything/License.txt");

/// A copy in an `everything` folder next to explite.exe wins; otherwise the built-in copy is
/// written to %LOCALAPPDATA%\explite\everything on first use, with its licence beside it.
fn everything_exe() -> Option<PathBuf> {
    let side = std::env::current_exe().ok()?.with_file_name("everything").join("everything.exe");
    if side.exists() {
        return Some(side);
    }
    let dir = PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("explite").join("everything");
    let exe = dir.join("everything.exe");
    if std::fs::metadata(&exe).map(|m| m.len()).ok() != Some(EVERYTHING_EXE.len() as u64) {
        std::fs::create_dir_all(&dir).ok()?;
        // written beside it first, so a half-written exe is never started
        let tmp = dir.join("everything.exe.tmp");
        std::fs::write(&tmp, EVERYTHING_EXE).ok()?;
        if std::fs::rename(&tmp, &exe).is_err() && !exe.exists() {
            return None;
        }
        let _ = std::fs::write(dir.join("License.txt"), EVERYTHING_LICENSE);
    }
    Some(exe)
}

fn wstr(b: &[u16]) -> String {
    String::from_utf16_lossy(&b[..b.iter().position(|&c| c == 0).unwrap_or(b.len())])
}

/// "Z:" for a drive Everything does not index on its own: a mapped network drive or a local
/// volume that is not NTFS/ReFS (cloud drives).
fn is_extra_drive(d: &str) -> bool {
    const DRIVE_FIXED: u32 = 3;
    const DRIVE_REMOTE: u32 = 4;
    let root = HSTRING::from(format!("{d}\\"));
    match unsafe { GetDriveTypeW(&root) } {
        DRIVE_REMOTE => true,
        DRIVE_FIXED => {
            let mut fs = [0u16; 32];
            let ok = unsafe { GetVolumeInformationW(&root, None, None, None, None, Some(&mut fs)) }.is_ok();
            ok && !matches!(wstr(&fs).as_str(), "NTFS" | "ReFS")
        }
        _ => false,
    }
}

fn extra_drives() -> Vec<String> {
    let mask = unsafe { GetLogicalDrives() };
    let all = (0..26u8).filter(|i| mask & (1 << i) != 0).map(|i| format!("{}:", (b'A' + i) as char));
    all.filter(|d| is_extra_drive(d)).collect()
}

/// A mapped drive path as \\server\share\…; any other path unchanged.
fn unc(path: &str) -> String {
    let Some((drive, rest)) = path.split_at_checked(2).filter(|p| p.0.ends_with(':')) else { return path.into() };
    let mut buf = [0u16; 520];
    let mut n = buf.len() as u32;
    let r = unsafe { WNetGetConnectionW(&HSTRING::from(drive), Some(PWSTR(buf.as_mut_ptr())), &mut n) };
    if r == NO_ERROR { wstr(&buf) + rest } else { path.into() }
}

/// A folder this PC's own index does not hold.
fn is_net(dir: &str) -> bool {
    net::is_share(dir) || dir.get(..2).is_some_and(|d| d.ends_with(':') && is_extra_drive(d))
}

/// A bundled Everything process. `Local` indexes this PC's NTFS/ReFS volumes, `Net` only the
/// registered network and cloud folders, so a slow network scan never holds up local search.
#[derive(Clone, Copy, PartialEq)]
enum Ev {
    Local,
    Net,
}

impl Ev {
    fn instance(self) -> &'static str {
        if self == Ev::Local { everything::INSTANCE } else { everything::NET_INSTANCE }
    }
    /// Settings and index live under %LOCALAPPDATA%\explite so the program folder can stay read-only.
    fn file(self, ext: &str) -> Option<PathBuf> {
        let stem = if self == Ev::Local { "Everything" } else { "Everything-net" };
        Some(PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("explite").join(format!("{stem}.{ext}")))
    }
}

/// Starts a bundled Everything hidden, after writing its folder list.
fn start_everything(ev: Ev) -> bool {
    let (Some(exe), Some(ini), Some(db)) = (everything_exe(), ev.file("ini"), ev.file("db")) else { return false };
    if ini.parent().is_some_and(|d| std::fs::create_dir_all(d).is_err()) {
        return false;
    }
    let old = std::fs::read_to_string(&ini).unwrap_or_else(|_| "[Everything]\r\nshow_tray_icon=0\r\n".into());
    let text = match ev {
        Ev::Local => everything::set_folders(&old, &[]),
        Ev::Net => everything::net_ini(&old, &net_folders()),
    };
    let _ = std::fs::write(&ini, text);
    let ok = std::process::Command::new(exe)
        .args(["-startup", "-instance", ev.instance()])
        .arg("-config")
        .arg(&ini)
        .arg("-db")
        .arg(&db)
        .spawn()
        .is_ok();
    if ok && ev == Ev::Net {
        NET_SINCE.set(Some(std::time::Instant::now()));
    }
    ok
}

fn stop_everything(ev: Ev) {
    if let Some(exe) = everything_exe() {
        let _ = std::process::Command::new(exe).args(["-instance", ev.instance(), "-exit"]).spawn();
    }
}

/// Ends the network instance. Everything answers "-exit" only after a running scan, and sometimes
/// not at all while it watches a share, so it is ended soon after; a finished index is saved already (EV_SAVE).
fn end_net() {
    unsafe {
        if let Some(h) = find_class(everything::NET_CLASS) {
            let mut pid = 0;
            GetWindowThreadProcessId(h, Some(&mut pid));
            if let Ok(proc) = OpenProcess(PROCESS_SYNCHRONIZE | PROCESS_TERMINATE, false, pid) {
                stop_everything(Ev::Net);
                if WaitForSingleObject(proc, 500) != WAIT_OBJECT_0 {
                    let _ = TerminateProcess(proc, 1);
                    WaitForSingleObject(proc, 2000);
                }
                let _ = CloseHandle(proc);
            }
        }
    }
    NET_SINCE.set(None);
}

/// After the last explite window closed: lets a running network scan finish, so its index is kept.
/// shortcut: a scan still running after 10 minutes is dropped and starts over next time (some NAS shares
/// stall it for good); split the folder list over several runs if people register folders that large.
fn finish_net() {
    let start = std::time::Instant::now();
    let scanning = || ev_running(everything::NET_CLASS) && net_indexing() && start.elapsed().as_secs() < 600;
    let reopened = || find_class("ExpliteMain").is_some();
    while scanning() && !reopened() {
        unsafe {
            // COM's hidden windows still have to answer system broadcasts
            let mut msg = MSG::default();
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                DispatchMessageW(&msg);
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(250));
    }
    // another explite window goes on using it
    if !reopened() {
        net_ipc(EV_SAVE, 10_000);
        end_net();
    }
}

/// Everything IPC command: write the index file now. It is otherwise written only on a clean exit.
const EV_SAVE: usize = 407;

/// Sends the network instance an IPC command; None when it does not answer in time.
fn net_ipc(cmd: usize, wait_ms: u32) -> Option<usize> {
    let h = find_class(everything::NET_CLASS)?;
    let mut r = 0usize;
    let flags = SMTO_ABORTIFHUNG | SMTO_BLOCK;
    let ok = unsafe { SendMessageTimeoutW(h, WM_USER, WPARAM(cmd), LPARAM(0), flags, wait_ms, Some(&mut r)) };
    (ok.0 != 0).then_some(r)
}

/// Folders the network instance indexes: the registered ones, or none when the option is off.
fn net_folders() -> Vec<String> {
    if EV_NET.get() { NET_DIRS.with_borrow(Vec::clone) } else { vec![] }
}

/// Starts the network instance when it is needed. With NET_STALE set it also restarts or stops one
/// that runs with another list; its ini holds the list it runs with (written back on exit).
/// Only then, or two explite windows with different lists would keep restarting it.
fn sync_net() {
    let want = net_folders();
    let line = |t: &str| t.lines().find(|l| l.starts_with("folders=")).unwrap_or("folders=").to_string();
    if ev_running(everything::NET_CLASS) {
        if !NET_STALE.take() {
            return;
        }
        let cur = Ev::Net.file("ini").and_then(|p| std::fs::read_to_string(p).ok()).unwrap_or_default();
        if line(&cur) == line(&everything::set_folders("", &want)) {
            return;
        }
        end_net();
    } else if NET_SINCE.get().is_some_and(|t| t.elapsed().as_secs() < 30) {
        return; // started a moment ago; its window is not up yet
    }
    NET_STALE.set(false);
    if !want.is_empty() {
        start_everything(Ev::Net);
    }
}

/// Puts a changed folder list to use.
fn net_changed() {
    NET_STALE.set(true);
    sync_net();
}

fn add_net_dirs(dirs: &[String]) {
    NET_DIRS.with_borrow_mut(|list| dirs.iter().for_each(|d| net::register(list, d, unc)));
    EV_NET.set(true);
    net_changed();
}

/// The system's folder picker.
fn pick_folder(owner: HWND) -> Option<String> {
    unsafe {
        let dlg: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        dlg.SetOptions(dlg.GetOptions().ok()? | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM).ok()?;
        dlg.Show(Some(owner)).ok()?;
        let name = dlg.GetResult().ok()?.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let path = name.to_string().ok();
        CoTaskMemFree(Some(name.0 as _));
        path
    }
}

/// Everything does not notice a registered folder that was offline when it started, so a drive
/// that comes back has it rescan its folders (IPC 406). `mask` has bit 0 for A:.
fn drives_arrived(mask: u32) {
    let on = |d: &String| d.as_bytes()[0].to_ascii_uppercase().checked_sub(b'A').is_some_and(|i| i < 26 && mask & (1 << i) != 0);
    if net_folders().iter().any(on) {
        net_ipc(406, 200);
    }
}

fn send_query(ev: HWND, host: HWND, reply: u32, q: &str) -> bool {
    let buf = everything::build_query(host.0 as usize as u32, reply, q, MAX_RESULTS);
    let cds = COPYDATASTRUCT { dwData: everything::COPYDATA_QUERY2W, cbData: buf.len() as u32, lpData: buf.as_ptr() as *mut _ };
    // An Everything that is busy (finishing a scan before it exits) must not hang explite.
    let mut ok = 0usize;
    let r = unsafe {
        SendMessageTimeoutW(
            ev,
            WM_COPYDATA,
            WPARAM(host.0 as usize),
            LPARAM(&cds as *const _ as isize),
            SMTO_ABORTIFHUNG | SMTO_BLOCK,
            1000,
            Some(&mut ok),
        )
    };
    r.0 != 0 && ok != 0
}

/// The network instance is starting, or its index is not built yet
/// (Everything IPC 401 = "is the database loaded", 402 = "is the database busy").
fn net_indexing() -> bool {
    if !ev_running(everything::NET_CLASS) {
        return NET_SINCE.get().is_some_and(|t| t.elapsed().as_secs() < 30);
    }
    // A hung window (stuck in its scan) answers nothing: that counts as indexing too.
    net_ipc(401, 50).is_none_or(|loaded| loaded == 0) || net_ipc(402, 50).is_some_and(|busy| busy != 0)
}

/// About how many folders the network instance has listed since it started. Everything 1.4 reports no
/// progress, but its count of I/O calls gives it away: measured over SMB, about 3,500 to start and 5 a folder.
/// shortcut: folders with thousands of files take more calls and count as several; exact only if explite lists itself.
fn net_seen() -> Option<u64> {
    // after the first scan the calls also hold change watching and rescans
    if net_ipc(401, 50).is_some_and(|loaded| loaded != 0) {
        return None;
    }
    let mut io = IO_COUNTERS::default();
    unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(find_class(everything::NET_CLASS)?, Some(&mut pid));
        let proc = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let ok = GetProcessIoCounters(proc, &mut io);
        let _ = CloseHandle(proc);
        ok.ok()?;
    }
    Some(io.OtherOperationCount.saturating_sub(3500) / 5).filter(|n| *n > 0)
}

/// 1234567 as "1,234,567".
fn grouped(n: u64) -> String {
    let d = n.to_string();
    let comma = |i: usize| if i > 0 && (d.len() - i) % 3 == 0 { "," } else { "" };
    d.char_indices().map(|(i, c)| format!("{}{c}", comma(i))).collect()
}

/// Updates the indexing state and runs the spinner only while it is on.
fn check_indexing() {
    let on = net_indexing();
    let seen = if on { net_seen() } else { None };
    if NET_SEEN.replace(seen) != seen {
        let set = SET.with_borrow(|s| s.hwnd);
        if !set.is_invalid() {
            invalidate(set);
        }
    }
    let Some((main, changed)) = app(|a| (a.main, std::mem::replace(&mut a.indexing, on) != on)) else { return };
    if let Some(net) = find_class(everything::NET_CLASS).filter(|_| !on) {
        // NET_SINCE: a small index can be ready before it was ever seen being built
        if NET_SINCE.take().is_some() || changed {
            let _ = unsafe { PostMessageW(Some(net), WM_USER, WPARAM(EV_SAVE), LPARAM(0)) };
        }
        if NET_MISSED.take() && app(|a| a.show_search) == Some(true) {
            run_query();
        }
    }
    if !changed {
        return;
    }
    unsafe {
        if on {
            SetTimer(Some(main), TIMER_SPIN, 80, None);
        } else {
            let _ = KillTimer(Some(main), TIMER_SPIN);
        }
    }
    relayout();
    let set = SET.with_borrow(|s| s.hwnd);
    if !set.is_invalid() {
        invalidate(set);
    }
}

fn find_class(c: &str) -> Option<HWND> {
    unsafe { FindWindowW(&HSTRING::from(c), None) }.ok().filter(|h| !h.is_invalid())
}

fn run_query() {
    let Some((host, query, status, list)) = app(|a| (a.search.host, a.search.query, a.search.status, a.search.list))
    else {
        return;
    };
    let text = get_text(query);
    let opts = FILTER.with_borrow(|f| f.opts);
    let scope = if opts.here { pane_folder() } else { None };
    let compose = |dir: Option<&str>| FILTER.with_borrow(|f| everything::compose(&text, opts, dir, f.folder, &f.exts()));
    let q = compose(scope.as_deref());
    // a network folder the index does not hold (or not yet) is searched directly
    let net_dir = scope.as_deref().filter(|d| !q.is_empty() && is_net(d));
    let indexed = net_dir.and_then(|d| net::indexed_as(d, &net_folders(), unc));
    sync_net();
    if let Some(dir) = net_dir.filter(|_| indexed.is_none() || net_indexing()) {
        NET_MISSED.set(indexed.is_some());
        if WALK_Q.with_borrow(|w| *w != q) {
            start_walk(host, dir, &text, opts, q);
        }
        return;
    }
    stop_walk();
    PARTS.with_borrow_mut(|p| p[1].clear());
    if q.is_empty() {
        send(list, LVM_DELETEALLITEMS, 0, 0);
        PARTS.with_borrow_mut(|p| p[0].clear());
        RESULTS.with_borrow_mut(Vec::clear);
        set_text(status, "");
        return;
    }
    let net_q = indexed.map_or(q.clone(), |d| compose(Some(&d)));
    let pending = find_class(everything::NET_CLASS).is_some_and(|net| send_query(net, host, EVERYTHING_REPLY_NET, &net_q));
    NET_MISSED.set(!net_folders().is_empty() && (!pending || net_indexing()));
    app(|a| a.net_pending = pending);
    let Some(ev) = everything::WINDOW_CLASSES.iter().find_map(|c| find_class(c)) else {
        // Not running: start the bundled copy once, then poll until its window appears.
        let (started, wait) = app(|a| (a.ev_started, a.ev_wait)).unwrap_or((false, 0));
        let started = started || (start_everything(Ev::Local) && app(|a| a.ev_started = true).is_some());
        if !started {
            set_text(status, tr(T::EngineMissing));
        } else if wait < 60 {
            app(|a| a.ev_wait += 1);
            set_text(status, tr(T::EngineStarting));
            unsafe {
                SetTimer(Some(host), TIMER_QUERY, 500, None);
            }
        } else {
            set_text(status, tr(T::EngineNotStarted));
        }
        return;
    };
    app(|a| a.ev_wait = 0);
    if !send_query(ev, host, EVERYTHING_REPLY, &q) {
        set_text(status, tr(T::EngineNoRequest));
    }
}

fn stop_walk() {
    WALK.fetch_add(1, Ordering::Relaxed);
    WALK_Q.with_borrow_mut(String::clear);
}

/// Searches `dir` on a thread of its own; results arrive as WM_APP_WALK.
fn start_walk(host: HWND, dir: &str, text: &str, opts: everything::Opts, q: String) {
    let Some(list) = app(|a| a.search.list) else { return };
    let id = WALK.fetch_add(1, Ordering::Relaxed) + 1;
    WALK_Q.set(q);
    send(list, LVM_DELETEALLITEMS, 0, 0);
    RESULTS.with_borrow_mut(Vec::clear);
    PARTS.with_borrow_mut(|p| p.iter_mut().for_each(Vec::clear));
    show_walk(net::Batch::default());
    let want = FILTER.with_borrow(|f| net::Want::new(text, opts, f.folder, f.exts()));
    let (dir, to) = (dir.to_string(), host.0 as isize);
    std::thread::spawn(move || {
        net::walk(&dir, &want, MAX_RESULTS as usize, || WALK.load(Ordering::Relaxed) == id, |b| {
            let b = Box::into_raw(Box::new(b));
            unsafe {
                if PostMessageW(Some(HWND(to as _)), WM_APP_WALK, WPARAM(id), LPARAM(b as isize)).is_err() {
                    drop(Box::from_raw(b));
                }
            }
        });
    });
}

/// Adds a direct search's new results under the ones shown, keeping the selection and scroll place.
fn show_walk(b: net::Batch) {
    let Some((list, status, query)) = app(|a| (a.search.list, a.search.status, a.search.query)) else { return };
    let shown = RESULTS.with_borrow(Vec::len);
    if !b.items.is_empty() {
        send(list, WM_SETREDRAW, 0, 0);
        add_rows(list, shown, &b.items);
        send(list, WM_SETREDRAW, 1, 0);
    }
    let n = shown + b.items.len();
    RESULTS.with_borrow_mut(|r| r.extend(b.items));
    let num = |t: T, n: usize| tr(t).replace("{n}", &n.to_string());
    let mut line = if n < MAX_RESULTS as usize {
        num(T::Count, n) + &num(if b.done { T::WalkDone } else { T::WalkOn }, b.folders)
    } else {
        // stopped at the limit, so there may be more
        tr(T::Count).replace("{n}", &format!("{n}+"))
    };
    if b.unread > 0 {
        line += &num(T::WalkUnread, b.unread);
    }
    if net::Want::simplified(&get_text(query), FILTER.with_borrow(|f| f.opts)) {
        line += tr(T::WalkPlain);
    }
    set_text(status, &(line + &inside_text()));
}

/// " · <folder> 안" for the status line, when only the pane's folder is searched.
fn inside_text() -> String {
    if !FILTER.with_borrow(|f| f.opts.here) {
        return String::new();
    }
    match pane_folder() {
        Some(p) => tr(T::InFolder).replace("{name}", p.trim_end_matches('\\').rsplit('\\').next().unwrap_or(&p)),
        None => tr(T::AllNotFolder).into(),
    }
}

fn add_rows(list: HWND, first: usize, items: &[everything::Item]) {
    for (i, it) in items.iter().enumerate().map(|(i, it)| (first + i, it)) {
        let mut name = wide(&it.name);
        let item = LVITEMW {
            mask: LVIF_TEXT | LVIF_IMAGE,
            iItem: i as i32,
            pszText: PWSTR(name.as_mut_ptr()),
            iImage: icon_index(&it.name, it.folder),
            ..Default::default()
        };
        send(list, LVM_INSERTITEMW, 0, &item as *const _ as isize);
        let mut path = wide(&it.path);
        let sub = LVITEMW { iSubItem: 1, pszText: PWSTR(path.as_mut_ptr()), ..Default::default() };
        send(list, LVM_SETITEMTEXTW, i, &sub as *const _ as isize);
    }
}

/// Stores one instance's reply (0 = this PC, 1 = network drives) and shows both together.
fn show_results(src: usize, items: Vec<everything::Item>) {
    if !WALK_Q.with_borrow(String::is_empty) {
        return; // a late reply; a direct search has taken over since
    }
    let Some((list, status, pending)) = app(|a| {
        if src == 1 {
            a.net_pending = false;
        }
        // while it indexes, the spinner beside the count already says so
        (a.search.list, a.search.status, a.net_pending && !a.indexing)
    }) else {
        return;
    };
    PARTS.with_borrow_mut(|p| p[src] = items);
    let items = fill_results(list, PARTS.with_borrow(|p| p.clone()));
    let more = if pending { tr(T::NetWaiting) } else { "" };
    set_text(status, &format!("{}{}{more}", tr(T::Count).replace("{n}", &items.len().to_string()), inside_text()));
    RESULTS.with_borrow_mut(|r| *r = items);
}

/// Shows both instances' results in `list`; returns them as listed.
fn fill_results(list: HWND, parts: [Vec<everything::Item>; 2]) -> Vec<everything::Item> {
    // an installed Everything may index the same network folders: keep one row per path
    let mut seen = std::collections::HashSet::new();
    let items: Vec<everything::Item> =
        parts.concat().into_iter().filter(|it| seen.insert(it.full().to_lowercase())).collect();
    send(list, WM_SETREDRAW, 0, 0);
    send(list, LVM_DELETEALLITEMS, 0, 0);
    add_rows(list, 0, &items);
    send(list, WM_SETREDRAW, 1, 0);
    items
}

fn selected_result() -> Option<everything::Item> {
    let list = app(|a| a.search.list)?;
    let i = send(list, LVM_GETNEXTITEM, usize::MAX, LVNI_SELECTED as isize);
    RESULTS.with_borrow(|r| r.get(usize::try_from(i).ok()?).cloned())
}

/// Opens a search result in pane `p`: a folder opens itself, a file opens its folder with the file selected.
/// Opens the result's folder in a new tab of pane `p`, so the tab already open there stays.
fn open_result(p: usize, it: &everything::Item) {
    let full = it.full();
    let target = if it.folder { full.clone() } else { it.path.clone() };
    // create_tab falls back to C:\ on a bad path; warn instead of opening that.
    if !std::path::Path::new(&target).is_dir() {
        unsafe {
            MessageBeep(MB_ICONWARNING).ok();
        }
        return;
    }
    set_active(p); // before new_tab: switch_tab sets `active` itself and would skip the repaint
    new_tab(p, Some(target.clone()));
    if !it.folder {
        app(|a| a.pending_select = Some((p, target, full, 0)));
    }
}

/// Selects the searched file once its folder has finished loading. The view may still be
/// enumerating right after navigation, so it selects again on a short timer a few times.
fn try_pending_select() {
    let Some((main, eb, here, folder, full)) = app(|a| {
        let (p, folder, full, _) = a.pending_select.clone()?;
        let tab = &a.panes[p].tabs[a.panes[p].cur];
        Some((a.main, tab.eb.clone(), tab.path(), folder, full))
    })
    .flatten() else {
        return;
    };
    let same = |a: &str, b: &str| a.trim_end_matches('\\').eq_ignore_ascii_case(b.trim_end_matches('\\'));
    if !same(&here, &folder) {
        return; // still navigating; WM_APP_NAV calls again
    }
    let _ = select_item(&eb, &full);
    let more = app(|a| match a.pending_select.as_mut() {
        Some(ps) if ps.3 < 3 => {
            ps.3 += 1;
            true
        }
        _ => {
            a.pending_select = None;
            false
        }
    });
    if more == Some(true) {
        unsafe {
            SetTimer(Some(main), TIMER_SELECT, 250, None);
        }
    }
}

fn open_menu() {
    let Some(it) = selected_result() else {
        if let Some(st) = app(|a| a.search.status) {
            set_text(st, tr(T::PickFirst));
        }
        return;
    };
    let Some((open, labels)) = app(|a| {
        let labels: Vec<String> = a
            .panes
            .iter()
            .take(a.layout.n)
            .enumerate()
            .map(|(i, p)| tr(T::PaneN).replace("{n}", &(i + 1).to_string()).replace("{name}", &p.tabs[p.cur].label()))
            .collect();
        (a.search.open, labels)
    }) else {
        return;
    };
    let mut r = RECT::default();
    unsafe {
        let _ = GetWindowRect(open, &mut r);
    }
    let items: Vec<_> = labels.iter().enumerate().map(|(i, l)| item(i + 1, l)).collect();
    let cmd = popup(&items, POINT { x: r.left, y: r.top - s(4) - items.len() as i32 * s(28) });
    if cmd > 0 {
        open_result(cmd - 1, &it);
    }
}

fn snapshot() -> Option<Session> {
    app(|a| {
        let mut wp = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
        let window = unsafe { GetWindowPlacement(a.main, &mut wp) }.ok().map(|_| {
            let r = wp.rcNormalPosition;
            (r.left, r.top, r.right - r.left, r.bottom - r.top, wp.showCmd == SW_SHOWMAXIMIZED.0 as u32 || tray::waits_maximized())
        });
        Session {
            window,
            n: a.layout.n,
            cols: a.layout.cols().to_vec(),
            row: a.layout.row(),
            rows: a.layout.rows(),
            tree: (a.show_tree, a.tree_w),
            search: (a.show_search, a.search_w),
            active: a.active,
            theme: theme().name.to_string(),
            lang: i18n::code(LANG.get()).into(),
            net: EV_NET.get(),
            net_dirs: NET_DIRS.with_borrow(Vec::clone),
            filter: FILTER.with_borrow(|f| (f.folder, f.on.clone(), CUSTOM.with_borrow(Vec::clone))),
            intro: INTRO_SEEN.get(),
            motion: MOTION.get(),
            round: ROUND_TABS.get(),
            tray: tray::ON_CLOSE.get(),
            tray_told: tray::TOLD.get(),
            opts: FILTER.with_borrow(|f| [f.opts.case, f.opts.word, f.opts.regex, f.opts.here]),
            keys: KEYS.with_borrow(|m| keys::save(m)),
            panes: a
                .panes
                .iter()
                .map(|p| PaneS {
                    cur: p.cur,
                    tabs: p.tabs.iter().map(|t| TabS { path: t.path(), name: t.name.clone(), group: t.group }).collect(),
                    groups: p.groups.clone(),
                })
                .collect(),
        }
    })
}

// ---------- search filter ----------

/// The two places to search from: the panel at the right, and the box the global key brings up.
#[derive(Clone, Copy, PartialEq)]
enum Ui {
    Panel,
    Spot,
}

impl Ui {
    fn filter(self) -> &'static std::thread::LocalKey<RefCell<Filter>> {
        if self == Ui::Spot { &SPOT_FILTER } else { &FILTER }
    }
}

/// Search type filter. `on` holds checked keys: Office labels, developer and added extensions.
#[derive(Clone, Default)]
struct Filter {
    folder: bool,
    on: Vec<String>,
    opts: everything::Opts,
}

/// Toggles at the right end of the search box: match case, whole word, regex, only under the pane's folder.
/// The scope toggle names the scope in use: the whole PC, or this pane's folder.
fn opt_label(i: usize) -> &'static str {
    let here = FILTER.with_borrow(|f| f.opts.here);
    ["Aa", "ab", ".*"].get(i).copied().unwrap_or_else(|| tr(if here { T::OptHere } else { T::OptAll }))
}

fn opt_mut(o: &mut everything::Opts, i: usize) -> &mut bool {
    match i {
        0 => &mut o.case,
        1 => &mut o.word,
        2 => &mut o.regex,
        _ => &mut o.here,
    }
}

/// The search box toggles, right-aligned inside the query box. The global box has no folder of its own,
/// so it goes without the scope toggle.
fn opt_rects(ui: Ui, w: i32) -> Vec<RECT> {
    let here_w = unsafe {
        let dc = CreateCompatibleDC(None);
        // as wide as the longer of its two labels, so it does not jump when clicked
        let tw = text_width(dc, tr(T::OptHere)).max(text_width(dc, tr(T::OptAll)));
        let _ = DeleteDC(dc);
        tw + s(16)
    };
    let (edge, top, skip) = if ui == Ui::Spot { (s(16), (spot::input_h() - s(24)) / 2, 1) } else { (s(4), s(4), 0) };
    let mut right = w - edge;
    let mut out: Vec<RECT> = [here_w, s(26), s(26), s(26)]
        .iter()
        .skip(skip)
        .map(|&bw| {
            let r = RECT { left: right - bw, top, right, bottom: top + s(24) };
            right -= bw + s(2);
            r
        })
        .collect();
    out.reverse();
    out
}

/// The active pane's folder, if it is a real one (not This PC or another virtual folder).
fn pane_folder() -> Option<String> {
    let path = app(|a| a.panes[a.active].tabs[a.panes[a.active].cur].path())?;
    (!path.is_empty() && !path.starts_with("::")).then_some(path)
}

/// With "this folder" on, results follow the active pane's folder.
fn rerun_scoped() {
    if FILTER.with_borrow(|f| f.opts.here) && app(|a| a.show_search) == Some(true) {
        run_query();
    }
}

/// Switches the screen language and rewrites every text that is not painted on demand.
fn apply_lang(l: i18n::Lang) {
    LANG.set(l);
    refresh_fonts();
    let Some((main, tip, hosts, query, ext, open)) =
        app(|a| (a.main, a.tip, a.panes.iter().map(|p| p.host).collect::<Vec<_>>(), a.search.query, a.search.ext, a.search.open))
    else {
        return;
    };
    retip(tip, main, &ALL_CMDS);
    for h in hosts {
        retip(tip, h, &PANE_BTNS);
        invalidate(h);
    }
    set_cue(query, FILTER.with_borrow(|f| f.opts.here));
    send(ext, EM_SETCUEBANNER, 1, wide(tr(T::CueExt)).as_ptr() as isize);
    set_text(open, tr(T::OpenBtn));
    app(|a| a.tree_tv).map(name_quick);
    let set = SET.with_borrow(|s| s.hwnd);
    if !set.is_invalid() {
        set_text(set, tr(T::SettingsTitle));
        invalidate(set);
    }
    relayout();
    place_intro();
    run_query();
    invalidate(main);
}

fn set_cue(query: HWND, here: bool) {
    let cue = tr(if here { T::CueHere } else { T::CueSearch });
    send(query, EM_SETCUEBANNER, 1, wide(cue).as_ptr() as isize);
}

#[derive(Clone, Copy, PartialEq)]
enum Chip {
    Folder,
    Office(usize),
    Custom(usize),
    /// the × on an added extension
    Remove(usize),
    Dev,
    /// when the file was modified
    Date,
    /// a search box toggle: match case, whole word, regex, this folder
    Opt(usize),
}

impl Filter {
    fn has(&self, k: &str) -> bool {
        self.on.iter().any(|x| x == k)
    }
    fn toggle(&mut self, k: &str) {
        if self.has(k) {
            self.on.retain(|x| x != k);
        } else {
            self.on.push(k.into());
        }
    }
    fn dev_count(&self) -> usize {
        everything::DEV.iter().filter(|e| self.has(e)).count()
    }
    fn is_on(&self, c: Chip) -> bool {
        match c {
            Chip::Folder => self.folder,
            Chip::Office(i) => self.has(everything::OFFICE[i].0),
            Chip::Custom(i) | Chip::Remove(i) => CUSTOM.with_borrow(|v| v.get(i).is_some_and(|k| self.has(k))),
            Chip::Dev => self.dev_count() > 0,
            Chip::Date => self.opts.when.is_some(),
            Chip::Opt(i) => {
                let mut o = self.opts;
                *opt_mut(&mut o, i)
            }
        }
    }
    fn label(&self, c: Chip) -> String {
        match c {
            Chip::Folder => tr(T::ChipFolder).into(),
            Chip::Office(i) => everything::OFFICE[i].0.into(),
            Chip::Custom(i) | Chip::Remove(i) => CUSTOM.with_borrow(|v| v.get(i).cloned()).unwrap_or_default(),
            Chip::Dev => match self.dev_count() {
                0 => tr(T::ChipDev).into(),
                n => format!("{} {n}", tr(T::ChipDev)),
            },
            Chip::Date => self.opts.when.map_or_else(|| tr(T::ChipDate).into(), |w| w.label()),
            Chip::Opt(i) => opt_label(i).into(),
        }
    }
    /// Extensions to search for; an Office label stands for its formats.
    fn exts(&self) -> Vec<String> {
        let mut v: Vec<String> = Vec::new();
        for k in &self.on {
            match everything::OFFICE.iter().find(|o| o.0 == k) {
                Some(o) => v.extend(o.1.split(';').map(String::from)),
                None => v.push(k.clone()),
            }
        }
        let mut seen = std::collections::HashSet::new();
        v.retain(|e| seen.insert(e.clone()));
        v
    }
}

/// An extension as typed ("*.DWG", ".dwg") in the form Everything takes, or None if it could break the query.
fn clean_ext(e: &str) -> Option<String> {
    let e = e.trim().trim_start_matches('*').trim_start_matches('.').to_lowercase();
    (!e.is_empty() && e.len() <= 16 && e.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '-')).then_some(e)
}

/// Adds the extensions typed in the box (separated by spaces, commas or semicolons) and checks them.
fn add_exts(ui: Ui, text: &str) {
    ui.filter().with_borrow_mut(|f| {
        for e in text.split(|c: char| c == ';' || c == ',' || c.is_whitespace()).filter_map(clean_ext) {
            let builtin = everything::OFFICE.iter().any(|o| o.0 == e) || everything::DEV.contains(&e.as_str());
            CUSTOM.with_borrow_mut(|v| {
                if !builtin && !v.contains(&e) {
                    v.push(e.clone());
                }
            });
            if !f.has(&e) {
                f.on.push(e);
            }
        }
    });
}

/// Filter chips of a search box `w` wide, wrapped into rows under the query box;
/// also the "add extension" box after them and the bottom of the last row.
fn chip_layout(ui: Ui, w: i32) -> (Vec<(Chip, RECT)>, RECT, i32) {
    let f = ui.filter().with_borrow(|f| f.clone());
    let mut chips = vec![Chip::Folder];
    chips.extend((0..everything::OFFICE.len()).map(Chip::Office));
    chips.extend((0..CUSTOM.with_borrow(Vec::len)).map(Chip::Custom));
    chips.extend([Chip::Dev, Chip::Date]);
    let (h, gap) = (s(24), s(4));
    let (edge, top) = if ui == Ui::Spot { (s(16), spot::input_h() + s(8)) } else { (s(6), s(38)) };
    let (mut x, mut y) = (edge, top);
    let mut next = |cw: i32| {
        if x + cw > w - edge && x > edge {
            x = edge;
            y += h + gap;
        }
        let r = RECT { left: x, top: y, right: x + cw, bottom: y + h };
        x += cw + gap;
        r
    };
    let mut out = Vec::new();
    unsafe {
        let dc = CreateCompatibleDC(None);
        for c in chips {
            let extra = if matches!(c, Chip::Custom(_)) { s(16) } else { 0 };
            out.push((c, next(text_width(dc, &f.label(c)) + s(20) + extra)));
        }
        let _ = DeleteDC(dc);
    }
    let add = next(s(92));
    out.extend(opt_rects(ui, w).into_iter().enumerate().map(|(i, r)| (Chip::Opt(i), r)));
    (out, add, add.bottom)
}

fn chip_at(ui: Ui, w: i32, x: i32, y: i32) -> Option<Chip> {
    let (c, r) = chip_layout(ui, w).0.into_iter().find(|(_, r)| contains(r, x, y))?;
    Some(match c {
        Chip::Custom(i) if x >= r.right - s(20) => Chip::Remove(i),
        c => c,
    })
}

/// Lays the chips out again (their rows may change) and searches with the new filter.
fn filter_changed(ui: Ui) {
    if ui == Ui::Spot {
        return spot::filter_changed();
    }
    relayout();
    run_query();
}

/// Mouse over and on the chips of `host`.
fn chip_mouse(ui: Ui, host: HWND, msg: u32, lp: LPARAM) {
    let (x, y) = lparam_xy(lp);
    let mut rc = RECT::default();
    unsafe {
        let _ = GetClientRect(host, &mut rc);
    }
    let at = if msg == WM_MOUSELEAVE { None } else { chip_at(ui, rc.right, x, y) };
    if msg == WM_LBUTTONUP {
        if let Some(c) = at {
            click_chip(ui, c, host, rc.right);
        }
        return;
    }
    let at = at.map(|c| (ui, c));
    if CHIP_HOVER.replace(at) != at {
        invalidate(host);
    }
    if msg == WM_MOUSEMOVE {
        track_leave(host);
    }
}

fn click_chip(ui: Ui, c: Chip, host: HWND, w: i32) {
    let filter = ui.filter();
    match c {
        Chip::Folder => filter.with_borrow_mut(|f| f.folder = !f.folder),
        Chip::Office(i) => filter.with_borrow_mut(|f| f.toggle(everything::OFFICE[i].0)),
        Chip::Custom(i) => {
            if let Some(k) = CUSTOM.with_borrow(|v| v.get(i).cloned()) {
                filter.with_borrow_mut(|f| f.toggle(&k));
            }
        }
        Chip::Remove(i) => {
            let k = CUSTOM.with_borrow_mut(|v| v.remove(i));
            for u in [Ui::Panel, Ui::Spot] {
                u.filter().with_borrow_mut(|f| f.on.retain(|x| *x != k));
            }
            if ui == Ui::Spot {
                filter_changed(Ui::Panel);
            }
        }
        Chip::Opt(i) => {
            let here = filter.with_borrow_mut(|f| {
                let v = opt_mut(&mut f.opts, i);
                *v = !*v;
                f.opts.here
            });
            if let (Ui::Panel, Some(q)) = (ui, app(|a| a.search.query)) {
                set_cue(q, here);
            }
        }
        Chip::Dev | Chip::Date => {
            // a click that just closed the popup (by taking the focus from it) should not reopen it
            if POP_CLOSED.get().is_some_and(|t| t.elapsed().as_millis() < 300) {
                return;
            }
            if let Some((_, r)) = chip_layout(ui, w).0.into_iter().find(|(k, _)| *k == c) {
                open_pop(ui, c == Chip::Date, screen_pt(host, r.left, r.bottom + s(2)));
            }
            return;
        }
    }
    filter_changed(ui);
}

/// Suggestions for the "add extension" box (IAutoComplete pulls them through IEnumString).
#[implement(IEnumString)]
struct Words {
    words: Vec<String>,
    pos: AtomicUsize,
}

impl IEnumString_Impl for Words_Impl {
    fn Next(&self, celt: u32, rgelt: *mut PWSTR, fetched: *mut u32) -> HRESULT {
        let mut n = 0u32;
        while n < celt {
            let i = self.pos.load(Ordering::Relaxed);
            let Some(w) = self.words.get(i) else { break };
            let u: Vec<u16> = w.encode_utf16().chain(Some(0)).collect();
            unsafe {
                let p = CoTaskMemAlloc(u.len() * 2) as *mut u16;
                if p.is_null() {
                    break;
                }
                std::ptr::copy_nonoverlapping(u.as_ptr(), p, u.len());
                *rgelt.add(n as usize) = PWSTR(p);
            }
            self.pos.store(i + 1, Ordering::Relaxed);
            n += 1;
        }
        if !fetched.is_null() {
            unsafe { *fetched = n };
        }
        if n == celt { S_OK } else { S_FALSE }
    }
    fn Skip(&self, celt: u32) -> HRESULT {
        self.pos.fetch_add(celt as usize, Ordering::Relaxed);
        S_OK
    }
    fn Reset(&self) -> Result<()> {
        self.pos.store(0, Ordering::Relaxed);
        Ok(())
    }
    fn Clone(&self) -> Result<IEnumString> {
        Ok(Words { words: self.words.clone(), pos: AtomicUsize::new(self.pos.load(Ordering::Relaxed)) }.into())
    }
}

fn autocomplete(edit: HWND) -> Option<IAutoComplete2> {
    let mut words: Vec<String> = everything::OFFICE
        .iter()
        .flat_map(|o| o.1.split(';'))
        .chain(everything::DEV)
        .chain(everything::MORE)
        .map(String::from)
        .collect();
    words.sort();
    words.dedup();
    unsafe {
        let ac: IAutoComplete2 = CoCreateInstance(&CLSID_AutoComplete, None, CLSCTX_INPROC_SERVER).ok()?;
        let list: IEnumString = Words { words, pos: AtomicUsize::new(0) }.into();
        ac.Init(edit, &list, PCWSTR::null(), PCWSTR::null()).ok()?;
        let _ = ac.SetOptions((ACO_AUTOSUGGEST.0 | ACO_AUTOAPPEND.0 | ACO_UPDOWNKEYDROPSLIST.0) as u32);
        Some(ac)
    }
}

const ICON_FLAGS: SHGFI_FLAGS = SHGFI_FLAGS(SHGFI_SYSICONINDEX.0 | SHGFI_SMALLICON.0 | SHGFI_USEFILEATTRIBUTES.0);

/// System icon index by name and kind only; the file itself is not touched.
fn icon_index(name: &str, folder: bool) -> i32 {
    let mut fi = SHFILEINFOW::default();
    let attr = if folder { FILE_ATTRIBUTE_DIRECTORY } else { FILE_ATTRIBUTE_NORMAL };
    unsafe { SHGetFileInfoW(&HSTRING::from(name), attr, Some(&mut fi), size_of::<SHFILEINFOW>() as u32, ICON_FLAGS) };
    fi.iIcon
}

// developer filter popup: a grid of checkboxes under the "</> 개발" chip

const POP_COLS: usize = 4;

/// (cell rects by DEV index, "모두 해제" rect, width, height)
fn pop_layout() -> (Vec<RECT>, RECT, i32, i32) {
    let (cw, ch, pad, top) = (s(80), s(26), s(12), s(40));
    let rows = everything::DEV.len().div_ceil(POP_COLS) as i32;
    let cells = (0..everything::DEV.len())
        .map(|i| {
            let (c, r) = ((i % POP_COLS) as i32, (i / POP_COLS) as i32);
            RECT { left: pad + c * cw, top: top + r * ch, right: pad + (c + 1) * cw, bottom: top + (r + 1) * ch }
        })
        .collect();
    let w = 2 * pad + POP_COLS as i32 * cw;
    let clear = RECT { left: w - pad - s(72), top: s(8), right: w - pad, bottom: s(32) };
    (cells, clear, w, top + rows * ch + s(10))
}

fn open_pop(ui: Ui, date: bool, at: POINT) {
    let Some(main) = (if ui == Ui::Spot { Some(spot::window()) } else { app(|a| a.main) }) else { return };
    let (w, h) = if date {
        when::prepare(ui)
    } else {
        let (_, _, w, h) = pop_layout();
        (w, h)
    };
    POP_DATE.set(date);
    let mut m = RECT::default();
    unsafe {
        let _ = GetWindowRect(main, &mut m);
        let x = at.x.min(m.right - w - s(8)).max(m.left);
        let mut mi = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(MonitorFromPoint(at, MONITOR_DEFAULTTONEAREST), &mut mi);
        let y = at.y.min(mi.rcWork.bottom - h).max(mi.rcWork.top);
        // shown without taking the focus, like a combo box list; clicks elsewhere close it
        let Ok(pop) = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            w!("ExpliteFilterPop"),
            None,
            WS_POPUP | WS_BORDER,
            x,
            y,
            w,
            h,
            Some(main),
            None,
            Some(inst()),
            None,
        ) else {
            return;
        };
        POP.set(pop);
        POP_HOVER.set(None);
        let _ = ShowWindow(pop, SW_SHOWNOACTIVATE);
    }
}

/// Whose filter the open popup shows.
fn pop_ui() -> Ui {
    let owner = unsafe { GetWindow(POP.get(), GW_OWNER) };
    if owner.is_ok_and(|h| h == spot::window()) { Ui::Spot } else { Ui::Panel }
}

/// Presses the date popup's item `i`; or toggles the developer popup's extension `i`, or clears them all (usize::MAX).
fn pop_click(i: usize) {
    let ui = pop_ui();
    if POP_DATE.get() {
        if when::click(ui, i) {
            close_pop();
        }
        return invalidate(POP.get());
    }
    ui.filter().with_borrow_mut(|f| match everything::DEV.get(i) {
        Some(e) => f.toggle(e),
        None => f.on.retain(|k| !everything::DEV.contains(&k.as_str())),
    });
    invalidate(POP.get());
    filter_changed(ui);
}

fn close_pop() {
    let pop = POP.get();
    if !pop.is_invalid() {
        unsafe {
            let _ = DestroyWindow(pop);
        }
    }
}

fn paint_pop(dc: HDC, rc: RECT) {
    if POP_DATE.get() {
        return when::paint(dc, rc, pop_ui(), POP_HOVER.get());
    }
    let t = theme();
    let (cells, clear, _, _) = pop_layout();
    let f = pop_ui().filter().with_borrow(|f| f.clone());
    let hover = POP_HOVER.get();
    fill(dc, rc, t.bg);
    frame(dc, rc, t.border(), 1);
    text(dc, RECT { left: s(14), top: s(8), right: clear.left, bottom: s(32) }, tr(T::DevTitle), t.fg, FONT.get(), DT_LEFT);
    let hot = hover == Some(usize::MAX);
    text(dc, clear, tr(T::ClearAll), if hot { t.accent } else { t.dim() }, FONT.get(), DT_RIGHT);
    for (i, r) in cells.iter().enumerate() {
        let ext = everything::DEV[i];
        let on = f.has(ext);
        if hover == Some(i) {
            round(dc, *r, theme::mix(t.bg, t.fg, 0.08));
        }
        let bx = RECT { left: r.left + s(6), top: r.top + s(6), right: r.left + s(20), bottom: r.bottom - s(6) };
        if on {
            round(dc, bx, t.accent);
            glyph(dc, bx, G_CHECK, t.on_accent(), ICON_SM.get());
        } else {
            frame(dc, bx, t.dim(), 1);
        }
        text(dc, RECT { left: r.left + s(26), ..*r }, ext, if on { t.fg } else { t.dim() }, FONT.get(), DT_LEFT);
    }
}

fn pop_hit(x: i32, y: i32) -> Option<usize> {
    if POP_DATE.get() {
        return when::hit(x, y);
    }
    let (cells, clear, _, _) = pop_layout();
    if contains(&clear, x, y) {
        return Some(usize::MAX);
    }
    cells.iter().position(|r| contains(r, x, y))
}

extern "system" fn pop_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_ERASEBKGND => return LRESULT(1),
            WM_PAINT => {
                buffered(hwnd, paint_pop);
                return LRESULT(0);
            }
            WM_MOUSEMOVE => {
                let (x, y) = lparam_xy(lp);
                let h = pop_hit(x, y);
                if POP_HOVER.replace(h) != h {
                    invalidate(hwnd);
                }
                track_leave(hwnd);
            }
            WM_MOUSELEAVE => {
                POP_HOVER.set(None);
                invalidate(hwnd);
            }
            WM_LBUTTONUP => {
                let (x, y) = lparam_xy(lp);
                if let Some(i) = pop_hit(x, y) {
                    pop_click(i);
                }
            }
            WM_MOUSEWHEEL if POP_DATE.get() => {
                let (x, y) = lparam_xy(lp);
                let mut p = POINT { x, y };
                let _ = ScreenToClient(hwnd, &mut p);
                when::wheel(pop_ui(), p.x, p.y, (wp.0 >> 16) as i16 > 0);
                invalidate(hwnd);
            }
            WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
            WM_DESTROY => {
                POP.set(HWND::default());
                POP_CLOSED.set(Some(std::time::Instant::now()));
            }
            _ => return DefWindowProcW(hwnd, msg, wp, lp),
        }
        LRESULT(0)
    }
}

// ---------- settings window ----------

#[derive(Clone, Copy, PartialEq)]
enum SetHit {
    Page(usize),
    Theme(usize),
    Motion,
    /// tab corners: round or not
    Corner(bool),
    TrayClose,
    AutoStart,
    Net,
    /// × of a registered network folder
    NetDel(usize),
    NetAdd,
    NetAddAll,
    Reindex,
    Lang(usize),
    /// (action, slot) key box, and the × that clears it
    Key(usize, usize),
    KeyClear(usize, usize),
    KeysReset,
}

#[derive(Default)]
struct SetUi {
    hwnd: HWND,
    page: usize,
    /// clickable rectangles from the last paint
    hits: Vec<(SetHit, RECT)>,
    hover: Option<SetHit>,
    /// the window is invisible while its picture grows out of the settings button
    opening: bool,
    /// selection highlights of the page list [0] and of the page's rows [1]: where each started
    /// sliding from and when, and where each was last drawn
    slide: [Option<(i32, std::time::Instant)>; 2],
    drawn: [i32; 2],
    /// the key box waiting for a key press
    capture: Option<(usize, usize)>,
    /// how far the shortcut list is scrolled down
    scroll: i32,
}

/// frames of the sliding selection highlights
const TIMER_SLIDE: usize = 2;

/// Top edge for highlight `k` heading to `to`, as it slides; records where it was drawn.
fn slid(k: usize, to: i32) -> i32 {
    SET.with_borrow_mut(|s| {
        let y = match s.slide[k] {
            Some((from, t0)) => anim::lerp(from, to, anim::ease(t0.elapsed().as_secs_f32() * 1000.0)),
            None => to,
        };
        s.drawn[k] = y;
        y
    })
}

/// Starts highlight `k` sliding from where it is now to the newly chosen row.
fn slide_from_here(hwnd: HWND, k: usize) {
    if !motion_allowed() {
        return;
    }
    SET.with_borrow_mut(|s| s.slide[k] = Some((s.drawn[k], std::time::Instant::now())));
    unsafe {
        SetTimer(Some(hwnd), TIMER_SLIDE, 10, None);
    }
}

fn slide_tick(hwnd: HWND) {
    let moving = SET.with_borrow(|s| s.slide.iter().flatten().any(|(_, t0)| t0.elapsed().as_secs_f32() * 1000.0 < anim::MS));
    invalidate(hwnd);
    unsafe {
        let _ = UpdateWindow(hwnd);
        if moving {
            let _ = DwmFlush();
        } else {
            let _ = KillTimer(Some(hwnd), TIMER_SLIDE);
            SET.with_borrow_mut(|s| s.slide = [None, None]);
        }
    }
}

/// The settings button, in screen coordinates.
fn settings_button() -> Option<RECT> {
    app(|a| {
        let r = a.bar.iter().find(|b| b.0 == Cmd::Settings)?.1;
        let p = screen_pt(a.main, r.left, r.top);
        Some(RECT { left: p.x, top: p.y, right: p.x + r.right - r.left, bottom: p.y + r.bottom - r.top })
    })
    .flatten()
}

/// Plays a picture of window `pic` (on screen at `win`) growing out of the settings button, or
/// shrinking into it, in a see-through window above everything. False when that cannot be done.
fn genie(pic: comp::Pic, win: RECT, open: bool) -> bool {
    let (Some(btn), Some(main)) = (settings_button(), app(|a| a.main)) else { return false };
    let u = RECT { left: win.left.min(btn.left), top: win.top.min(btn.top), right: win.right.max(btn.right), bottom: win.bottom.max(btn.bottom) };
    let Ok(fx) = (unsafe {
        CreateWindowExW(
            WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST,
            w!("ExpliteFx"),
            None,
            WS_POPUP,
            u.left,
            u.top,
            u.right - u.left,
            u.bottom - u.top,
            Some(main),
            None,
            Some(inst()),
            None,
        )
    }) else {
        return false;
    };
    let local = |r: RECT| RECT { left: r.left - u.left, top: r.top - u.top, right: r.right - u.left, bottom: r.bottom - u.top };
    let (big, small) = (local(win), sized_on(local(btn), local(win), btn.right - btn.left));
    let (from, to, fade) = if open { (small, big, (0.0, 1.0)) } else { (big, small, (1.0, 0.0)) };
    if !comp::show(fx, &[comp::Layer { pic, from, to, fade, scale: true }]) {
        unsafe {
            let _ = DestroyWindow(fx);
        }
        return false;
    }
    unsafe {
        let _ = ShowWindow(fx, SW_SHOWNOACTIVATE);
        SetTimer(Some(fx), 1, anim::MS as u32 + 20, None);
    }
    true
}

/// The see-through window a genie plays in; it lets clicks through and goes away when done.
extern "system" fn fx_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_NCHITTEST => LRESULT(HTTRANSPARENT as isize),
            WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
            WM_ERASEBKGND => LRESULT(1),
            WM_TIMER => {
                let _ = KillTimer(Some(hwnd), 1);
                // an opening settings window shows itself in the picture's place
                let set = SET.with_borrow_mut(|s| std::mem::take(&mut s.opening).then_some(s.hwnd));
                if let Some(set) = set {
                    let _ = SetLayeredWindowAttributes(set, COLORREF(0), 255, LWA_ALPHA);
                    let _ = DwmFlush();
                }
                let _ = DestroyWindow(hwnd);
                LRESULT(0)
            }
            WM_DESTROY => {
                comp::forget(hwnd);
                LRESULT(0)
            }
            _ => DefWindowProcW(hwnd, msg, wp, lp),
        }
    }
}

const SET_PAGES: [T; 6] = [T::PageTheme, T::PageSearch, T::PageLang, T::PagePerf, T::PageKeys, T::PageTray];

fn open_settings() {
    let old = SET.with_borrow(|s| s.hwnd);
    unsafe {
        // the settings button opens and closes it
        if !old.is_invalid() && IsWindow(Some(old)).as_bool() {
            let _ = PostMessageW(Some(old), WM_CLOSE, WPARAM(0), LPARAM(0));
            return;
        }
        let Some(main) = app(|a| a.main) else { return };
        let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU;
        let mut r = RECT { left: 0, top: 0, right: s(700), bottom: s(540) };
        let _ = AdjustWindowRectExForDpi(&mut r, style, false, WINDOW_EX_STYLE::default(), DPI.get() as u32);
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        let mut m = RECT::default();
        let _ = GetWindowRect(main, &mut m);
        let motion = motion_allowed();
        let Ok(hwnd) = CreateWindowExW(
            if motion { WS_EX_LAYERED } else { WINDOW_EX_STYLE::default() },
            w!("ExpliteSettings"),
            &HSTRING::from(tr(T::SettingsTitle)),
            style,
            (m.left + m.right - w) / 2,
            (m.top + m.bottom - h) / 2,
            w,
            h,
            Some(main),
            None,
            Some(inst()),
            None,
        ) else {
            return;
        };
        SET.with_borrow_mut(|s| {
            s.hwnd = hwnd;
            s.hover = None;
            s.opening = false;
            s.slide = [None, None];
        });
        dwm_theme(hwnd);
        set_gear(hwnd);
        // our genie replaces the system's open/close zoom, and with animations off there is none
        let off = BOOL(1);
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_TRANSITIONS_FORCEDISABLED, &off as *const _ as _, 4);
        if motion {
            // the window stays clear until the genie is done
            let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 0, LWA_ALPHA);
        }
        let _ = ShowWindow(hwnd, SW_SHOW);
        if motion {
            let _ = UpdateWindow(hwnd);
            let _ = DwmFlush();
            let played = comp::grab_window(hwnd).is_some_and(|(pic, r)| genie(pic, r, true));
            if played {
                SET.with_borrow_mut(|s| s.opening = true);
            } else {
                let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA);
            }
        }
    }
}

fn paint_settings(dc: HDC, rc: RECT) {
    let t = theme();
    let (page, hover, capture, scroll) = SET.with_borrow(|s| (s.page, s.hover, s.capture, s.scroll));
    let font = FONT.get();
    let mut hits = Vec::new();
    let side = s(176);
    fill(dc, rc, t.bg);
    fill(dc, RECT { right: side, ..rc }, t.side);
    let y = slid(0, s(14) + page as i32 * s(38));
    let r = RECT { left: s(10), top: y, right: side - s(10), bottom: y + s(34) };
    round(dc, r, theme::mix(t.side, t.accent, 0.16));
    fill(dc, RECT { left: r.left, top: r.top + s(9), right: r.left + s(3), bottom: r.bottom - s(9) }, t.accent);
    for (i, name) in SET_PAGES.iter().enumerate() {
        let y = s(14) + i as i32 * s(38);
        let r = RECT { left: s(10), top: y, right: side - s(10), bottom: y + s(34) };
        if page != i && hover == Some(SetHit::Page(i)) {
            round(dc, r, theme::mix(t.side, t.fg, 0.08));
        }
        text(dc, RECT { left: r.left + s(14), ..r }, tr(*name), t.fg, font, DT_LEFT);
        hits.push((SetHit::Page(i), r));
    }
    let (x0, x1) = (side + s(28), rc.right - s(28));
    let line = |y: i32, h: i32| RECT { left: x0, top: y, right: x1, bottom: y + h };
    text(dc, line(s(14), s(34)), tr(SET_PAGES[page]), t.fg, font, DT_LEFT);
    fill(dc, RECT { top: s(50), bottom: s(51), ..line(0, 0) }, t.border());
    // the chosen row's highlight, sliding between rows
    let row = match page {
        0 => Some(THEME.get()),
        2 => i18n::LANGS.iter().position(|(l, _, _)| *l == LANG.get()),
        _ => None,
    };
    if let Some(k) = row {
        let r = line(slid(1, s(62) + k as i32 * s(33)), s(30));
        round(dc, r, theme::mix(t.bg, t.accent, 0.14));
    }
    if page == 0 {
        // "Tab corners  [Square][Round]" at the right of the title row
        let mut x = x1;
        for (round_it, label) in [(true, T::CornerRound), (false, T::CornerSquare)] {
            let w = text_width(dc, tr(label)) + s(24);
            let r = RECT { left: x - w, top: s(17), right: x, bottom: s(45) };
            x = r.left - s(4);
            let on = round_ui() == round_it;
            if on || hover == Some(SetHit::Corner(round_it)) {
                round(dc, r, theme::mix(t.bg, if on { t.accent } else { t.fg }, if on { 0.2 } else { 0.07 }));
            }
            text(dc, r, tr(label), if on { t.fg } else { t.dim() }, font, DT_CENTER);
            // neo-brutalism is square only
            if !t.brutal() {
                hits.push((SetHit::Corner(round_it), r));
            }
        }
        text(dc, RECT { left: x0, top: s(17), right: x - s(8), bottom: s(45) }, tr(T::TabCorner), t.dim(), font, DT_RIGHT);
        for (i, th) in theme::THEMES.iter().enumerate() {
            let r = line(s(62) + i as i32 * s(33), s(30));
            let cur = i == THEME.get();
            if !cur && hover == Some(SetHit::Theme(i)) {
                round(dc, r, theme::mix(t.bg, t.fg, 0.07));
            }
            // a small preview: title, file list and accent colors of that theme
            for (k, c) in [th.title, th.bg, th.accent].iter().enumerate() {
                let x = r.left + s(10) + k as i32 * s(16);
                let sw = RECT { left: x, top: r.top + s(8), right: x + s(14), bottom: r.bottom - s(8) };
                fill(dc, sw, *c);
                frame(dc, sw, t.border(), 1);
            }
            text(dc, RECT { left: r.left + s(68), ..r }, th.name, t.fg, font, DT_LEFT);
            if cur {
                glyph(dc, RECT { left: r.right - s(36), ..r }, G_CHECK, t.accent, ICON_MD.get());
            }
            hits.push((SetHit::Theme(i), r));
        }
    } else if page == 2 {
        let cur = LANG.get();
        for (i, (l, _, name)) in i18n::LANGS.iter().enumerate() {
            let r = line(s(62) + i as i32 * s(33), s(30));
            if *l == cur {
                glyph(dc, RECT { left: r.right - s(36), ..r }, G_CHECK, t.accent, ICON_MD.get());
            } else if hover == Some(SetHit::Lang(i)) {
                round(dc, r, theme::mix(t.bg, t.fg, 0.07));
            }
            text(dc, RECT { left: r.left + s(14), ..r }, name, t.fg, font, DT_LEFT);
            hits.push((SetHit::Lang(i), r));
        }
        let y = s(62) + i18n::LANGS.len() as i32 * s(33) + s(10);
        para(dc, RECT { left: x0, top: y, right: x1, bottom: rc.bottom - s(8) }, tr(T::LangNote), t.dim(), font);
    } else if page == 3 {
        let r = line(s(62), s(34));
        if hover == Some(SetHit::Motion) {
            round(dc, r, theme::mix(t.bg, t.fg, 0.07));
        }
        let bx = RECT { left: r.left + s(8), top: r.top + s(8), right: r.left + s(26), bottom: r.bottom - s(8) };
        if MOTION.get() {
            round(dc, bx, t.accent);
            glyph(dc, bx, G_CHECK, t.on_accent(), ICON_SM.get());
        } else {
            frame(dc, bx, t.dim(), 1);
        }
        text(dc, RECT { left: r.left + s(38), ..r }, tr(T::Motion), t.fg, font, DT_LEFT);
        hits.push((SetHit::Motion, r));
        para(dc, RECT { left: x0, top: s(104), right: x1, bottom: rc.bottom - s(8) }, tr(T::MotionNote), t.dim(), font);
    } else if page == 4 {
        // rows scroll between the page title and the note and button kept at the bottom
        let (top, bottom, row_h, box_w) = (s(58), rc.bottom - s(84), s(32), s(118));
        let total = keys::ACTS.len() as i32 * row_h;
        let scroll = scroll.clamp(0, (total - (bottom - top)).max(0));
        SET.with_borrow_mut(|s| s.scroll = scroll);
        let map = KEYS.with_borrow(|m| m.clone());
        unsafe {
            let _ = IntersectClipRect(dc, x0, top, x1, bottom);
        }
        for (i, (act, _, _)) in keys::ACTS.iter().enumerate() {
            let y = top + i as i32 * row_h - scroll;
            if y + row_h <= top || y >= bottom {
                continue;
            }
            let r = line(y, row_h);
            text(dc, RECT { right: x1 - 2 * box_w - s(12), ..r }, tr(act_text(*act)), t.fg, font, DT_LEFT | DT_END_ELLIPSIS);
            for slot in 0..2 {
                let right = x1 - (1 - slot as i32) * (box_w + s(6));
                let b = RECT { left: right - box_w, top: y + s(3), right, bottom: y + row_h - s(3) };
                let waiting = capture == Some((i, slot));
                let hot = matches!(hover, Some(SetHit::Key(a, b) | SetHit::KeyClear(a, b)) if (a, b) == (i, slot));
                fill(dc, b, t.input);
                let taken = *act == keys::Act::Spotlight && tray::is_taken(slot);
                frame(dc, b, if taken { 0xD13438 } else if waiting || hot { t.accent } else { t.border() }, 1);
                let k = map[i][slot];
                let label = if waiting { "…".into() } else { keys::name(k, keys::digits(*act)) };
                let visible = b.top >= top && b.bottom <= bottom;
                if hot && k != 0 && !waiting {
                    let x = RECT { left: b.right - s(20), top: b.top + s(6), right: b.right - s(6), bottom: b.bottom - s(6) };
                    if hover == Some(SetHit::KeyClear(i, slot)) {
                        round(dc, x, theme::mix(t.input, t.fg, 0.14));
                    }
                    glyph(dc, x, G_CLOSE, t.fg, ICON_XS.get());
                    if visible {
                        hits.push((SetHit::KeyClear(i, slot), x));
                    }
                }
                text(dc, RECT { left: b.left + s(8), right: b.right - s(22), ..b }, &label, t.fg, font, DT_LEFT | DT_END_ELLIPSIS);
                if visible {
                    hits.push((SetHit::Key(i, slot), b));
                }
            }
        }
        unsafe {
            let _ = SelectClipRgn(dc, None);
        }
        fill(dc, RECT { top: bottom, bottom: bottom + 1, ..line(0, 0) }, t.border());
        let taken = tray::taken_text();
        let note = match capture {
            Some((i, _)) if keys::ACTS[i].0 == keys::Act::Spotlight => tr(T::KeyPressGlobal),
            Some(_) => tr(T::KeyPress),
            None => taken.as_deref().unwrap_or(tr(T::KeysNote)),
        };
        para(dc, RECT { left: x0, top: bottom + s(8), right: x1 - s(150), bottom: rc.bottom - s(8) }, note, t.dim(), font);
        let b = RECT { left: x1 - s(140), top: bottom + s(14), right: x1, bottom: bottom + s(46) };
        round(dc, b, if hover == Some(SetHit::KeysReset) { theme::mix(t.accent, 0x000000, 0.15) } else { t.accent });
        text(dc, b, tr(T::KeysReset), t.on_accent(), font, DT_CENTER);
        hits.push((SetHit::KeysReset, b));
    } else if page == 5 {
        let rows = [
            (SetHit::TrayClose, tray::ON_CLOSE.get(), T::TrayClose, T::TrayCloseNote),
            (SetHit::AutoStart, tray::autostart(), T::AutoStart, T::AutoStartNote),
        ];
        for (i, (hit, on, label, note)) in rows.into_iter().enumerate() {
            let r = line(s(62) + i as i32 * s(122), s(34));
            if hover == Some(hit) {
                round(dc, r, theme::mix(t.bg, t.fg, 0.07));
            }
            let bx = RECT { left: r.left + s(8), top: r.top + s(8), right: r.left + s(26), bottom: r.bottom - s(8) };
            if on {
                round(dc, bx, t.accent);
                glyph(dc, bx, G_CHECK, t.on_accent(), ICON_SM.get());
            } else {
                frame(dc, bx, t.dim(), 1);
            }
            text(dc, RECT { left: r.left + s(38), ..r }, tr(label), t.fg, font, DT_LEFT);
            hits.push((hit, r));
            para(dc, RECT { left: r.left + s(38), top: r.bottom + s(4), right: x1, bottom: r.bottom + s(80) }, tr(note), t.dim(), font);
        }
    } else {
        let bundled = ev_running(everything::BUNDLED_CLASS);
        let installed = everything::WINDOW_CLASSES.iter().any(|c| *c != everything::BUNDLED_CLASS && ev_running(c));
        let mut state = String::from(if installed {
            tr(T::EngInstalled)
        } else if bundled {
            tr(T::EngBundledOn)
        } else {
            tr(T::EngBundledOff)
        });
        if app(|a| a.indexing) == Some(true) {
            state += tr(T::NetIndexing);
        } else if ev_running(everything::NET_CLASS) {
            state += tr(T::NetReady);
        }
        text(dc, line(s(62), s(24)), &state, t.dim(), font, DT_LEFT);

        let r = line(s(96), s(34));
        if hover == Some(SetHit::Net) {
            round(dc, r, theme::mix(t.bg, t.fg, 0.07));
        }
        let bx = RECT { left: r.left + s(8), top: r.top + s(8), right: r.left + s(26), bottom: r.bottom - s(8) };
        if EV_NET.get() {
            round(dc, bx, t.accent);
            glyph(dc, bx, G_CHECK, t.on_accent(), ICON_SM.get());
        } else {
            frame(dc, bx, t.dim(), 1);
        }
        text(dc, RECT { left: r.left + s(38), ..r }, tr(T::NetToggle), t.fg, font, DT_LEFT);
        hits.push((SetHit::Net, r));
        let notes = format!("{} {}", tr(T::NetNote1), tr(T::NetNote2));
        para(dc, RECT { left: x0, top: s(132), right: x1, bottom: s(188) }, &notes, t.dim(), font);

        // while indexing: why it takes long, and how far it got
        let mut y = s(190);
        if app(|a| a.indexing) == Some(true) {
            para(dc, line(y, s(40)), tr(T::NetSlow), t.fg, font);
            if let Some(n) = NET_SEEN.get() {
                text(dc, line(y + s(40), s(24)), &tr(T::NetSeen).replace("{n}", &grouped(n)), t.accent, font, DT_LEFT);
            }
            y += s(72);
        }

        // registered folders scroll between their heading and the buttons kept at the bottom
        text(dc, line(y, s(24)), tr(T::NetList), t.fg, font, DT_LEFT);
        let dirs = NET_DIRS.with_borrow(Vec::clone);
        let (top, bottom, row_h) = (y + s(26), rc.bottom - s(60), s(26));
        let scroll = scroll.clamp(0, (dirs.len() as i32 * row_h - (bottom - top)).max(0));
        SET.with_borrow_mut(|s| s.scroll = scroll);
        if dirs.is_empty() {
            text(dc, line(top, row_h), tr(T::NoneFound), t.dim(), font, DT_LEFT);
        }
        unsafe {
            let _ = IntersectClipRect(dc, x0, top, x1, bottom);
        }
        for (i, d) in dirs.iter().enumerate() {
            let r = line(top + i as i32 * row_h - scroll, row_h);
            let x = RECT { left: r.right - s(24), top: r.top + s(3), right: r.right - s(4), bottom: r.bottom - s(3) };
            if hover == Some(SetHit::NetDel(i)) {
                round(dc, x, theme::mix(t.bg, t.fg, 0.14));
            }
            glyph(dc, x, G_CLOSE, t.dim(), ICON_SM.get());
            text(dc, RECT { left: r.left + s(8), right: x.left - s(8), ..r }, d, t.fg, font, DT_LEFT | DT_PATH_ELLIPSIS);
            if r.top >= top && r.bottom <= bottom {
                hits.push((SetHit::NetDel(i), x));
            }
        }
        unsafe {
            let _ = SelectClipRgn(dc, None);
        }
        let mut left = x0;
        for (hit, label, w) in
            [(SetHit::NetAdd, T::NetAdd, 124), (SetHit::NetAddAll, T::NetAddAll, 196), (SetHit::Reindex, T::Reindex, 132)]
        {
            let b = RECT { left, top: rc.bottom - s(48), right: left + s(w), bottom: rc.bottom - s(16) };
            round(dc, b, if hover == Some(hit) { theme::mix(t.accent, 0x000000, 0.15) } else { t.accent });
            let label_rc = RECT { left: b.left + s(6), right: b.right - s(6), ..b };
            text(dc, label_rc, tr(label), t.on_accent(), font, DT_CENTER | DT_END_ELLIPSIS);
            hits.push((hit, b));
            left = b.right + s(8);
        }
    }
    SET.with_borrow_mut(|s| s.hits = hits);
}

fn act_text(a: keys::Act) -> T {
    use keys::Act;
    match a {
        Act::NewTab => T::ActNewTab,
        Act::ReopenTab => T::ActReopenTab,
        Act::CloseTab => T::TabClose,
        Act::NextTab => T::ActNextTab,
        Act::PrevTab => T::ActPrevTab,
        Act::TabN => T::ActTabN,
        Act::SplitV => T::ActSplitV,
        Act::SplitH => T::ActSplitH,
        Act::PaneLeft => T::ActPaneLeft,
        Act::PaneRight => T::ActPaneRight,
        Act::PaneUp => T::ActPaneUp,
        Act::PaneDown => T::ActPaneDown,
        Act::Back => T::TipBack,
        Act::Forward => T::TipForward,
        Act::Up => T::TipUp,
        Act::LayoutN => T::ActLayoutN,
        Act::Tree => T::TipTree,
        Act::Search => T::TipSearch,
        Act::Spotlight => T::ActSpotlight,
        Act::Address => T::ActAddress,
    }
}

/// A key pressed while a shortcut box in the settings waits for one. True when it was used.
fn take_key(hwnd: HWND, vk: VIRTUAL_KEY, pressed: u32) -> bool {
    let (set, capture) = SET.with_borrow(|s| (s.hwnd, s.capture));
    let Some((i, slot)) = capture else { return false };
    if hwnd != set {
        return false;
    }
    // a lone Ctrl, Shift or Alt waits for the rest of the combination
    if keys::modifier_only(vk.0 as u32) {
        return true;
    }
    // a global key alone would be lost to every other program
    if vk != VK_ESCAPE && keys::ACTS[i].0 == keys::Act::Spotlight && !keys::global_ok(pressed) {
        unsafe {
            MessageBeep(MB_ICONWARNING).ok();
        }
        return true;
    }
    if vk != VK_ESCAPE {
        KEYS.with_borrow_mut(|m| keys::assign(m, i, slot, pressed));
        keys_changed();
    }
    SET.with_borrow_mut(|s| s.capture = None);
    invalidate(set);
    true
}

/// Tooltips show the keys, so they are written again; the global key is registered anew.
fn keys_changed() {
    tray::register_keys();
    let Some((main, tip, hosts)) = app(|a| (a.main, a.tip, a.panes.iter().map(|p| p.host).collect::<Vec<_>>())) else { return };
    retip(tip, main, &ALL_CMDS);
    for h in hosts {
        retip(tip, h, &PANE_BTNS);
    }
    tray::icon(main, NIM_MODIFY);
}

fn ev_running(class: &str) -> bool {
    unsafe { FindWindowW(&HSTRING::from(class), None) }.is_ok_and(|h| !h.is_invalid())
}

fn settings_hit(x: i32, y: i32) -> Option<SetHit> {
    SET.with_borrow(|s| s.hits.iter().find(|(_, r)| contains(r, x, y)).map(|h| h.0))
}

extern "system" fn settings_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_ERASEBKGND => return LRESULT(1),
            WM_PAINT => {
                buffered(hwnd, paint_settings);
                return LRESULT(0);
            }
            WM_MOUSEMOVE => {
                let (x, y) = lparam_xy(lp);
                let h = settings_hit(x, y);
                if SET.with_borrow_mut(|s| std::mem::replace(&mut s.hover, h) != h) {
                    invalidate(hwnd);
                }
                track_leave(hwnd);
            }
            WM_MOUSELEAVE => {
                if SET.with_borrow_mut(|s| s.hover.take().is_some()) {
                    invalidate(hwnd);
                }
            }
            WM_MOUSEWHEEL => {
                let d = (wp.0 >> 16) as u16 as i16 as i32 * s(96) / 120;
                SET.with_borrow_mut(|u| u.scroll -= d);
                invalidate(hwnd);
            }
            WM_LBUTTONUP => {
                let (x, y) = lparam_xy(lp);
                let hit = settings_hit(x, y);
                SET.with_borrow_mut(|s| s.capture = None);
                match hit {
                    Some(SetHit::Key(i, slot)) => SET.with_borrow_mut(|s| s.capture = Some((i, slot))),
                    Some(SetHit::KeyClear(i, slot)) => {
                        KEYS.with_borrow_mut(|m| m[i][slot] = 0);
                        keys_changed();
                    }
                    Some(SetHit::KeysReset) => {
                        KEYS.set(keys::defaults());
                        keys_changed();
                    }
                    Some(SetHit::Page(i)) => {
                        slide_from_here(hwnd, 0);
                        SET.with_borrow_mut(|s| {
                            s.slide[1] = None;
                            s.scroll = 0;
                            s.page = i;
                        })
                    }
                    Some(SetHit::Theme(i)) => {
                        slide_from_here(hwnd, 1);
                        apply_theme(i)
                    }
                    Some(SetHit::Lang(i)) => {
                        slide_from_here(hwnd, 1);
                        apply_lang(i18n::LANGS[i].0)
                    }
                    Some(SetHit::Motion) => MOTION.set(!MOTION.get()),
                    Some(SetHit::Corner(on)) => {
                        ROUND_TABS.set(on);
                        relayout();
                        if let Some(main) = app(|a| a.main) {
                            let _ = RedrawWindow(Some(main), None, None, RDW_INVALIDATE | RDW_ALLCHILDREN);
                        }
                    }
                    Some(SetHit::TrayClose) => tray::ON_CLOSE.set(!tray::ON_CLOSE.get()),
                    Some(SetHit::AutoStart) => tray::set_autostart(!tray::autostart()),
                    Some(SetHit::Net) => {
                        EV_NET.set(!EV_NET.get());
                        net_changed();
                    }
                    Some(SetHit::NetDel(i)) => {
                        NET_DIRS.with_borrow_mut(|l| drop(l.remove(i)));
                        net_changed();
                    }
                    Some(SetHit::NetAdd) => {
                        if let Some(d) = pick_folder(hwnd) {
                            add_net_dirs(&[d]);
                        }
                    }
                    Some(SetHit::NetAddAll) => {
                        add_net_dirs(&extra_drives().into_iter().map(|d| d + "\\").collect::<Vec<_>>());
                    }
                    Some(SetHit::Reindex) => {
                        end_net();
                        if let Some(db) = Ev::Net.file("db") {
                            let _ = std::fs::remove_file(db);
                        }
                        sync_net();
                    }
                    None => {}
                }
                invalidate(hwnd);
            }
            WM_KEYDOWN if wp.0 == VK_ESCAPE.0 as usize => {
                let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
            }
            WM_CLOSE => {
                // its picture shrinks into the settings button while the window itself goes at once
                let layered = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_LAYERED.0 != 0;
                let opening = SET.with_borrow(|s| s.opening);
                if layered && !opening && motion_allowed() {
                    if comp::grab_window(hwnd).is_some_and(|(pic, r)| genie(pic, r, false)) {
                        comp::sync();
                    }
                }
                let _ = DestroyWindow(hwnd);
            }
            WM_TIMER if wp.0 == TIMER_SLIDE => slide_tick(hwnd),
            WM_DESTROY => SET.with_borrow_mut(|s| {
                s.hwnd = HWND::default();
                s.opening = false;
                s.capture = None;
            }),
            _ => return DefWindowProcW(hwnd, msg, wp, lp),
        }
        LRESULT(0)
    }
}

// ---------- first-run tour ----------

/// What a tour page points at in the main window.
#[derive(Clone, Copy)]
enum Spot {
    Bar(&'static [Cmd]),
    Tabs,
    Addr,
}

/// (spot, title, body) of each tour page.
const INTRO: [(Spot, T, T); 8] = [
    (Spot::Bar(&[Cmd::Tree]), T::Tour1T, T::Tour1B),
    (Spot::Bar(&[Cmd::Split(1), Cmd::Split(2), Cmd::Split(3), Cmd::Split(4)]), T::Tour2T, T::Tour2B),
    (Spot::Tabs, T::Tour3T, T::Tour3B),
    (Spot::Addr, T::Tour4T, T::Tour4B),
    (Spot::Bar(&[Cmd::Search]), T::Tour5T, T::Tour5B),
    (Spot::Bar(&[Cmd::Search]), T::TourWordsT, T::TourWordsB),
    (Spot::Bar(&[Cmd::Help, Cmd::Search, Cmd::Settings]), T::Tour6T, T::Tour6B),
    (Spot::Bar(&[Cmd::Settings]), T::Tour7T, T::Tour7B),
];

#[derive(Clone, Copy, PartialEq)]
enum IntroHit {
    Skip,
    Prev,
    Next,
}

/// The tour: `dim` darkens the main window except the spot, `hwnd` is the callout box.
#[derive(Default)]
struct IntroUi {
    hwnd: HWND,
    dim: HWND,
    step: usize,
    body_h: i32,
    hits: Vec<(IntroHit, RECT)>,
    hover: Option<IntroHit>,
    /// spot (main client) and callout box (screen) as last placed
    shown: Option<(RECT, RECT)>,
    /// moving to another page: when it started, where spot and callout were, and a picture of the
    /// old callout that fades out over the new one
    moving: Option<(std::time::Instant, RECT, RECT, HBITMAP)>,
}

const CALLOUT_W: i32 = 340;
const CALLOUT_PAD: i32 = 20;

/// The spot of page `step` in main-window client coordinates.
fn spot_rect(step: usize) -> Option<RECT> {
    app(|a| {
        let union = |rs: &mut dyn Iterator<Item = RECT>| {
            rs.reduce(|u, r| RECT {
                left: u.left.min(r.left),
                top: u.top.min(r.top),
                right: u.right.max(r.right),
                bottom: u.bottom.max(r.bottom),
            })
        };
        let pane = a.rects.first().copied();
        match INTRO[step].0 {
            Spot::Bar(cmds) => union(&mut a.bar.iter().filter(|(c, _)| cmds.contains(c)).map(|b| b.1)),
            Spot::Tabs => pane.map(|r| RECT { bottom: r.top + tab_h(), ..r }),
            Spot::Addr => pane.map(|r| RECT { top: r.top + tab_h(), bottom: r.top + tab_h() + addr_h(), ..r }),
        }
    })
    .flatten()
}

/// Starts the tour on page 1. `activate` is false when explite itself was started without taking the focus.
fn open_intro(activate: bool) {
    close_intro();
    let Some(main) = app(|a| a.main) else { return };
    unsafe {
        let ex = WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        let Ok(dim) = CreateWindowExW(ex, w!("ExpliteDim"), None, WS_POPUP, 0, 0, 1, 1, Some(main), None, Some(inst()), None)
        else {
            return;
        };
        let _ = SetLayeredWindowAttributes(dim, COLORREF(0), 120, LWA_ALPHA);
        let Ok(hwnd) = CreateWindowExW(
            WS_EX_TOOLWINDOW,
            w!("ExpliteIntro"),
            &HSTRING::from(tr(T::TourTitle)),
            WS_POPUP,
            0,
            0,
            1,
            1,
            Some(dim),
            None,
            Some(inst()),
            None,
        ) else {
            let _ = DestroyWindow(dim);
            return;
        };
        let round = 2u32; // DWMWCP_ROUND, Windows 11
        let _ = DwmSetWindowAttribute(hwnd, DWMWINDOWATTRIBUTE(33), &round as *const _ as _, 4);
        dwm_theme(hwnd);
        INTRO_UI.with_borrow_mut(|i| *i = IntroUi { hwnd, dim, ..Default::default() });
        place_intro();
        let show = if activate { SW_SHOW } else { SW_SHOWNOACTIVATE };
        let _ = ShowWindow(dim, SW_SHOWNOACTIVATE);
        let _ = ShowWindow(hwnd, show);
    }
}

fn close_intro() {
    let h = INTRO_UI.with_borrow(|i| i.hwnd);
    if !h.is_invalid() {
        unsafe {
            let _ = DestroyWindow(h);
        }
    }
}

/// Where the spot (main client) and the callout box (screen) of the current page go.
fn intro_target() -> Option<(RECT, RECT)> {
    let step = INTRO_UI.with_borrow(|i| i.step);
    let (main, spot) = (app(|a| a.main)?, spot_rect(step)?);
    unsafe {
        let mut c = RECT::default();
        let _ = GetClientRect(main, &mut c);
        let o = screen_pt(main, 0, 0);
        let p = s(4);
        // callout height follows its text
        let (cw, pad) = (s(CALLOUT_W), s(CALLOUT_PAD));
        let mut w: Vec<u16> = tr(INTRO[step].2).encode_utf16().collect();
        let mut r = RECT { left: 0, top: 0, right: cw - 2 * pad, bottom: 0 };
        let dc = CreateCompatibleDC(None);
        SelectObject(dc, FONT.get().into());
        DrawTextW(dc, &mut w, &mut r, DT_CALCRECT | DT_WORDBREAK | DT_NOPREFIX);
        let _ = DeleteDC(dc);
        let body_h = r.bottom;
        INTRO_UI.with_borrow_mut(|i| i.body_h = body_h);
        let ch = pad + s(24) + s(12) + s(26) + s(6) + body_h + s(18) + s(14) + s(36) + pad;

        let gapv = s(14);
        let below = spot.bottom + p + gapv;
        let y = if below + ch <= c.bottom { below } else { (spot.top - p - gapv - ch).max(0) };
        let x = spot.left.clamp(s(8), (c.right - cw - s(8)).max(s(8)));
        Some((spot, RECT { left: o.x + x, top: o.y + y, right: o.x + x + cw, bottom: o.y + y + ch }))
    }
}

/// Fits the dim layer over the main window with a hole at `spot`, and puts the callout at `box_`.
fn intro_apply(spot: RECT, box_: RECT) {
    let (hwnd, dim) = INTRO_UI.with_borrow(|i| (i.hwnd, i.dim));
    let Some(main) = app(|a| a.main) else { return };
    if hwnd.is_invalid() {
        return;
    }
    unsafe {
        let mut c = RECT::default();
        let _ = GetClientRect(main, &mut c);
        let o = screen_pt(main, 0, 0);
        let _ = SetWindowPos(dim, None, o.x, o.y, c.right, c.bottom, SWP_NOACTIVATE | SWP_NOZORDER);
        let p = s(4);
        let all = CreateRectRgn(0, 0, c.right, c.bottom);
        let hole = CreateRoundRectRgn(spot.left - p, spot.top - p, spot.right + p + 1, spot.bottom + p + 1, s(12), s(12));
        CombineRgn(Some(all), Some(all), Some(hole), RGN_DIFF);
        let _ = DeleteObject(hole.into());
        SetWindowRgn(dim, Some(all), true); // the window owns the region now
        let _ = SetWindowPos(hwnd, None, box_.left, box_.top, box_.right - box_.left, box_.bottom - box_.top, SWP_NOACTIVATE | SWP_NOZORDER);
        INTRO_UI.with_borrow_mut(|i| i.shown = Some((spot, box_)));
        invalidate(hwnd);
    }
}

/// Puts the tour in place at once (the window moved or changed size).
fn place_intro() {
    end_intro_move();
    if let Some((spot, box_)) = intro_target() {
        intro_apply(spot, box_);
    }
}

fn end_intro_move() {
    let (hwnd, m) = INTRO_UI.with_borrow_mut(|i| (i.hwnd, i.moving.take()));
    if let Some((_, _, _, pic)) = m {
        unsafe {
            let _ = KillTimer(Some(hwnd), 1);
            let _ = DeleteObject(pic.into());
        }
    }
}

/// One frame of the move between pages: the hole and the callout glide, the old text fades out.
fn intro_tick() {
    let Some((t0, spot0, box0)) = INTRO_UI.with_borrow(|i| i.moving.map(|m| (m.0, m.1, m.2))) else { return };
    let Some((spot1, box1)) = intro_target() else { return };
    let e = anim::ease(t0.elapsed().as_secs_f32() * 1000.0);
    intro_apply(lerp_rect(spot0, spot1, e), lerp_rect(box0, box1, e));
    let hwnd = INTRO_UI.with_borrow(|i| i.hwnd);
    unsafe {
        let _ = UpdateWindow(hwnd);
        let _ = DwmFlush();
    }
    if e >= 1.0 {
        end_intro_move();
        invalidate(hwnd);
    }
}

/// Word-wrapped text, top-aligned.
fn para(dc: HDC, r: RECT, s: &str, rgb: u32, font: HFONT) {
    let mut w: Vec<u16> = s.encode_utf16().collect();
    let mut r = r;
    unsafe {
        SelectObject(dc, font.into());
        SetTextColor(dc, cr(rgb));
        SetBkMode(dc, TRANSPARENT);
        DrawTextW(dc, &mut w, &mut r, DT_LEFT | DT_WORDBREAK | DT_NOPREFIX);
    }
}

fn paint_intro(dc: HDC, rc: RECT) {
    let t = theme();
    let (step, hover, body_h) = INTRO_UI.with_borrow(|i| (i.step, i.hover, i.body_h));
    let (title, body) = (tr(INTRO[step].1), tr(INTRO[step].2));
    let (font, pad, n, last) = (FONT.get(), s(CALLOUT_PAD), INTRO.len(), step + 1 == INTRO.len());
    let mut hits = Vec::new();
    fill(dc, rc, t.bg);
    frame(dc, rc, t.border(), 1);

    let badge = RECT { left: pad, top: pad, right: pad + s(46), bottom: pad + s(24) };
    round(dc, badge, theme::mix(t.bg, t.accent, 0.14));
    text(dc, badge, &format!("{} / {n}", step + 1), t.accent, font, DT_CENTER);
    let x = RECT { left: rc.right - pad - s(24), top: pad, right: rc.right - pad + s(4), bottom: pad + s(24) };
    if hover == Some(IntroHit::Skip) {
        round(dc, x, theme::mix(t.bg, t.fg, 0.08));
    }
    glyph(dc, x, G_CLOSE, t.dim(), ICON_SM.get());
    hits.push((IntroHit::Skip, x));

    let ty = badge.bottom + s(12);
    text(dc, RECT { left: pad, top: ty, right: rc.right - pad, bottom: ty + s(26) }, title, t.fg, TITLE.get(), DT_LEFT);
    let by = ty + s(26) + s(6);
    para(dc, RECT { left: pad, top: by, right: rc.right - pad, bottom: by + body_h }, body, t.dim(), font);

    let dy = by + body_h + s(14);
    let dw = s(10);
    let x0 = rc.right / 2 - n as i32 * dw / 2;
    unsafe {
        SelectObject(dc, GetStockObject(DC_BRUSH));
        SelectObject(dc, GetStockObject(DC_PEN));
        for i in 0..n {
            let (c, d) = if i == step { (t.accent, s(7)) } else { (t.border(), s(5)) };
            let (mx, my) = (x0 + i as i32 * dw + dw / 2, dy);
            SetDCBrushColor(dc, cr(c));
            SetDCPenColor(dc, cr(c));
            let _ = Ellipse(dc, mx - d / 2, my - d / 2, mx - d / 2 + d, my - d / 2 + d);
        }
    }

    let (bt, bh) = (rc.bottom - pad - s(36), s(36));
    // button widths follow their words, which differ a lot between languages
    let bw = |t: T| (text_width(dc, tr(t)) + s(32)).max(s(64));
    let label = if last { T::Done } else { T::Next };
    let next = RECT { left: rc.right - pad - bw(label), top: bt, right: rc.right - pad, bottom: bt + bh };
    round(dc, next, if hover == Some(IntroHit::Next) { theme::mix(t.accent, 0x000000, 0.15) } else { t.accent });
    text(dc, next, tr(label), t.on_accent(), font, DT_CENTER);
    hits.push((IntroHit::Next, next));
    let prev = RECT { left: next.left - s(8) - bw(T::Prev), right: next.left - s(8), ..next };
    let hot = step > 0 && hover == Some(IntroHit::Prev);
    pill(dc, prev, if hot { theme::mix(t.bg, t.fg, 0.08) } else { t.bg }, t.border());
    text(dc, prev, tr(T::Prev), if step > 0 { t.fg } else { theme::mix(t.bg, t.fg, 0.35) }, font, DT_CENTER);
    if step > 0 {
        hits.push((IntroHit::Prev, prev));
    }
    if let Some((t0, _, b0, pic)) = INTRO_UI.with_borrow(|i| i.moving) {
        let a = 1.0 - anim::ease(t0.elapsed().as_secs_f32() * 1000.0);
        let (w, h) = ((b0.right - b0.left).min(rc.right), (b0.bottom - b0.top).min(rc.bottom));
        unsafe {
            let mem = CreateCompatibleDC(Some(dc));
            let old = SelectObject(mem, pic.into());
            let bf = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: (a * 255.0) as u8, AlphaFormat: 0 };
            let _ = AlphaBlend(dc, 0, 0, w, h, mem, 0, 0, w, h, bf);
            SelectObject(mem, old);
            let _ = DeleteDC(mem);
        }
    }
    if !last {
        let skip = RECT { left: pad - s(8), top: bt, right: pad - s(8) + bw(T::Skip), bottom: bt + bh };
        if hover == Some(IntroHit::Skip) {
            round(dc, skip, theme::mix(t.bg, t.fg, 0.08));
        }
        text(dc, skip, tr(T::Skip), t.accent, font, DT_CENTER);
        hits.push((IntroHit::Skip, skip));
    }
    INTRO_UI.with_borrow_mut(|i| i.hits = hits);
}

/// Moves to page `to`; past the last page the tour ends.
fn intro_go(to: usize) {
    if to >= INTRO.len() {
        close_intro();
        return;
    }
    let (hwnd, shown, step) = INTRO_UI.with_borrow(|i| (i.hwnd, i.shown, i.step));
    end_intro_move();
    INTRO_UI.with_borrow_mut(|i| i.step = to);
    let Some((spot, box_)) = shown.filter(|_| to != step && motion_allowed()) else {
        place_intro();
        return;
    };
    // a picture of the page being left, to fade out over the new one
    let (w, h) = (box_.right - box_.left, box_.bottom - box_.top);
    unsafe {
        let src = GetDC(Some(hwnd));
        let mem = CreateCompatibleDC(Some(src));
        let pic = CreateCompatibleBitmap(src, w, h);
        let old = SelectObject(mem, pic.into());
        let _ = BitBlt(mem, 0, 0, w, h, Some(src), 0, 0, SRCCOPY);
        SelectObject(mem, old);
        let _ = DeleteDC(mem);
        ReleaseDC(Some(hwnd), src);
        INTRO_UI.with_borrow_mut(|i| i.moving = Some((std::time::Instant::now(), spot, box_, pic)));
        SetTimer(Some(hwnd), 1, 10, None);
    }
    intro_tick();
}

extern "system" fn intro_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_ERASEBKGND => return LRESULT(1),
            WM_PAINT => {
                buffered(hwnd, paint_intro);
                return LRESULT(0);
            }
            WM_MOUSEMOVE => {
                let (x, y) = lparam_xy(lp);
                let h = INTRO_UI.with_borrow(|i| i.hits.iter().find(|(_, r)| contains(r, x, y)).map(|h| h.0));
                if INTRO_UI.with_borrow_mut(|i| std::mem::replace(&mut i.hover, h) != h) {
                    invalidate(hwnd);
                }
                track_leave(hwnd);
            }
            WM_MOUSELEAVE => {
                if INTRO_UI.with_borrow_mut(|i| i.hover.take().is_some()) {
                    invalidate(hwnd);
                }
            }
            WM_LBUTTONUP => {
                let (x, y) = lparam_xy(lp);
                let (step, hit) =
                    INTRO_UI.with_borrow(|i| (i.step, i.hits.iter().find(|(_, r)| contains(r, x, y)).map(|h| h.0)));
                match hit {
                    Some(IntroHit::Skip) => intro_go(INTRO.len()),
                    Some(IntroHit::Prev) => intro_go(step.saturating_sub(1)),
                    Some(IntroHit::Next) => intro_go(step + 1),
                    None => {}
                }
            }
            WM_KEYDOWN => {
                let step = INTRO_UI.with_borrow(|i| i.step);
                match VIRTUAL_KEY(wp.0 as u16) {
                    VK_ESCAPE => intro_go(INTRO.len()),
                    VK_RIGHT | VK_RETURN | VK_SPACE => intro_go(step + 1),
                    VK_LEFT => intro_go(step.saturating_sub(1)),
                    _ => return DefWindowProcW(hwnd, msg, wp, lp),
                }
            }
            WM_TIMER if wp.0 == 1 => intro_tick(),
            WM_DESTROY => {
                end_intro_move();
                let dim = INTRO_UI.with_borrow_mut(|i| std::mem::take(i).dim);
                let _ = DestroyWindow(dim);
                INTRO_SEEN.set(true);
            }
            _ => return DefWindowProcW(hwnd, msg, wp, lp),
        }
        LRESULT(0)
    }
}

/// The dark layer around the spot: swallows clicks, never takes the focus.
extern "system" fn dim_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_ERASEBKGND => return LRESULT(1),
            WM_PAINT => buffered(hwnd, |dc, rc| fill(dc, rc, 0x000000)),
            WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
            WM_LBUTTONDOWN | WM_RBUTTONDOWN => {}
            _ => return DefWindowProcW(hwnd, msg, wp, lp),
        }
        LRESULT(0)
    }
}

// ---------- input ----------

fn focus_class_is_edit() -> bool {
    let mut buf = [0u16; 16];
    let len = unsafe { GetClassNameW(GetFocus(), &mut buf) } as usize;
    String::from_utf16_lossy(&buf[..len]).eq_ignore_ascii_case("Edit")
}

/// App-level keys. Returns true when consumed.
fn handle_key(msg: &MSG) -> bool {
    let vk = VIRTUAL_KEY(msg.wParam.0 as u16);
    let ctrl = unsafe { GetKeyState(VK_CONTROL.0 as i32) } < 0;
    let shift = unsafe { GetKeyState(VK_SHIFT.0 as i32) } < 0;
    let alt = unsafe { GetKeyState(VK_MENU.0 as i32) } < 0;
    let pressed = vk.0 as u32 | if ctrl { keys::CTRL } else { 0 } | if shift { keys::SHIFT } else { 0 } | if alt { keys::ALT } else { 0 };
    let focus = unsafe { GetFocus() };
    if (vk == VK_RETURN || vk == VK_ESCAPE) && unsafe { GetParent(msg.hwnd) }.is_ok_and(|h| h == CARD.get()) {
        close_card();
        if let Some((_, eb)) = active_eb() {
            focus_view(&eb);
        }
        return true;
    }
    if take_key(msg.hwnd, vk, pressed) || spot::key(msg.hwnd, vk, ctrl, shift) {
        return true;
    }
    let Some((main, rename, addrs, query, ext, list, active)) = app(|a| {
        (
            a.main,
            a.rename.map(|r| r.2),
            a.panes.iter().map(|p| p.addr).collect::<Vec<_>>(),
            a.search.query,
            a.search.ext,
            a.search.list,
            a.active,
        )
    }) else {
        return false;
    };

    if vk == VK_ESCAPE && !POP.get().is_invalid() {
        close_pop();
        return true;
    }
    // the settings and tour windows keep their own keys
    if msg.hwnd != main && !unsafe { IsChild(main, msg.hwnd) }.as_bool() {
        return false;
    }
    if rename == Some(focus) {
        match vk {
            VK_RETURN => commit_rename(true),
            VK_ESCAPE => commit_rename(false),
            _ => return false,
        }
        return true;
    }
    if let Some(p) = addrs.iter().position(|&h| h == focus) {
        match vk {
            VK_RETURN => go_address(p),
            VK_ESCAPE => {
                set_text(focus, "");
                refresh_labels();
                if let Some((_, eb)) = active_eb() {
                    focus_view(&eb);
                }
            }
            _ if !ctrl && !alt => return false,
            _ => {}
        }
        if matches!(vk, VK_RETURN | VK_ESCAPE) {
            return true;
        }
    }
    if focus == ext && matches!(vk, VK_RETURN | VK_ESCAPE) {
        if vk == VK_RETURN {
            add_exts(Ui::Panel, &get_text(ext));
        }
        set_text(ext, "");
        filter_changed(Ui::Panel);
        return true;
    }
    if focus == query {
        match vk {
            VK_RETURN => {
                run_query();
                return true;
            }
            VK_DOWN => {
                unsafe {
                    let _ = SetFocus(Some(list));
                }
                return true;
            }
            _ => {}
        }
    }

    let Some((act, n)) = KEYS.with_borrow(|m| keys::find(m, pressed)) else { return false };
    // keys without Ctrl or Alt type in boxes and pick files by name, so they only act in a folder view
    if !ctrl && !alt && (focus_class_is_edit() || pane_of(focus).is_none()) {
        return false;
    }
    run_act(act, n, active);
    true
}

fn run_act(act: keys::Act, n: usize, p: usize) {
    use keys::Act;
    match act {
        Act::NewTab => new_tab(p, None),
        Act::ReopenTab => reopen_tab(p),
        Act::CloseTab => {
            if let Some(t) = app(|a| a.panes[p].cur) {
                close_tab(p, t);
            }
        }
        Act::NextTab | Act::PrevTab => {
            // tabs of folded groups are passed over
            if let Some((cur, shown)) = app(|a| {
                let pane = &a.panes[p];
                (pane.cur, pane.tabs.iter().map(|t| !t.group.is_some_and(|g| pane.folded(g))).collect::<Vec<_>>())
            }) {
                let (len, step) = (shown.len(), if act == Act::PrevTab { shown.len() - 1 } else { 1 });
                let mut t = (cur + step) % len;
                while t != cur && !shown[t] {
                    t = (t + step) % len;
                }
                switch_tab(p, t);
            }
        }
        Act::TabN => switch_tab(p, n - 1),
        Act::SplitV => split(true),
        Act::SplitH => split(false),
        Act::PaneLeft => move_pane(-1, 0),
        Act::PaneRight => move_pane(1, 0),
        Act::PaneUp => move_pane(0, -1),
        Act::PaneDown => move_pane(0, 1),
        Act::Back => navigate(SBSP_NAVIGATEBACK),
        Act::Forward => navigate(SBSP_NAVIGATEFORWARD),
        Act::Up => navigate(SBSP_PARENT),
        Act::LayoutN if n <= MAX_PANES => set_layout(n),
        Act::LayoutN => {}
        Act::Tree => toggle_tree(),
        Act::Search => toggle_search(true),
        Act::Spotlight => spot::toggle(),
        Act::Address => {
            if let Some(addr) = app(|a| a.panes[p].addr) {
                unsafe {
                    let _ = SetFocus(Some(addr));
                }
                send(addr, EM_SETSEL, 0, -1);
            }
        }
    }
}

/// Let the focused shell view handle its accelerators (Del, F2, Ctrl+C ...).
fn shell_translate(msg: &MSG) -> bool {
    if !(WM_KEYFIRST..=WM_KEYLAST).contains(&msg.message) || focus_class_is_edit() {
        return false;
    }
    let Some(p) = pane_of(unsafe { GetFocus() }) else { return false };
    let Some(eb) = app(|a| a.panes[p].tabs[a.panes[p].cur].eb.clone()) else { return false };
    let Ok(view) = (unsafe { eb.GetCurrentView::<IShellView>() }) else { return false };
    // Raw call: the wrapper maps S_FALSE ("not handled") to Ok too.
    let hr = unsafe { (Interface::vtable(&view).TranslateAccelerator)(Interface::as_raw(&view), msg) };
    hr == S_OK
}

fn bar_at(x: i32, y: i32) -> Option<(Cmd, RECT)> {
    app(|a| a.bar.iter().find(|(_, r)| contains(r, x, y)).copied()).flatten()
}

fn hit_at(x: i32, y: i32) -> Option<Drag> {
    app(|a| {
        let g = gap();
        if y < a.area.top || y > a.area.bottom {
            return None;
        }
        if a.show_tree && contains(&a.strip, x, y) {
            return Some(Drag::Tree);
        }
        if a.show_search && (x - (a.area.right + g / 2)).abs() <= g / 2 + s(2) {
            return Some(Drag::Search);
        }
        let (w, h) = (a.area.right - a.area.left, a.area.bottom - a.area.top);
        a.layout.hit(x - a.area.left, y - a.area.top, w, h, g).map(Drag::Pane)
    })
    .flatten()
}

// ---------- window procedures ----------

extern "system" fn main_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            // Client area takes the caption's place; side and bottom resize borders stay.
            WM_NCCALCSIZE if wp.0 != 0 => {
                let p = lp.0 as *mut NCCALCSIZE_PARAMS;
                let top = (*p).rgrc[0].top;
                let r = DefWindowProcW(hwnd, msg, wp, lp);
                (*p).rgrc[0].top = top;
                if IsZoomed(hwnd).as_bool() {
                    // a maximized window hangs past the monitor edge by its frame
                    let dpi = GetDpiForWindow(hwnd);
                    (*p).rgrc[0].top += GetSystemMetricsForDpi(SM_CYFRAME, dpi) + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi);
                }
                return r;
            }
            WM_NCHITTEST => {
                let r = DefWindowProcW(hwnd, msg, wp, lp);
                if r.0 != HTCLIENT as isize {
                    return r;
                }
                let (sx, sy) = lparam_xy(lp);
                let mut pt = POINT { x: sx, y: sy };
                let _ = ScreenToClient(hwnd, &mut pt);
                let mut rc = RECT::default();
                let _ = GetClientRect(hwnd, &mut rc);
                if !IsZoomed(hwnd).as_bool() && pt.y < s(5) {
                    let code = if pt.x < s(12) {
                        HTTOPLEFT
                    } else if pt.x >= rc.right - s(12) {
                        HTTOPRIGHT
                    } else {
                        HTTOP
                    };
                    return LRESULT(code as isize);
                }
                if pt.y < title_h() && bar_at(pt.x, pt.y).is_none() {
                    return LRESULT(HTCAPTION as isize);
                }
                return r;
            }
            WM_SIZE => {
                comp::clear(hwnd);
                close_pop();
                relayout();
                place_intro();
            }
            WM_MOVE => place_intro(),
            WM_ACTIVATEAPP if wp.0 == 0 => close_pop(),
            WM_ERASEBKGND => return LRESULT(1),
            WM_SETCURSOR if HWND(wp.0 as _) == hwnd => {
                let mut pt = POINT::default();
                let _ = GetCursorPos(&mut pt);
                let _ = ScreenToClient(hwnd, &mut pt);
                if bar_at(pt.x, pt.y).is_some() {
                    return DefWindowProcW(hwnd, msg, wp, lp);
                }
                let id = match hit_at(pt.x, pt.y) {
                    Some(Drag::Pane(Hit::Row)) => IDC_SIZENS,
                    Some(_) => IDC_SIZEWE,
                    None => return DefWindowProcW(hwnd, msg, wp, lp),
                };
                if let Ok(c) = LoadCursorW(None, id) {
                    SetCursor(Some(c));
                }
                return LRESULT(1);
            }
            WM_LBUTTONDOWN => {
                let (x, y) = lparam_xy(lp);
                if let Some((c, _)) = bar_at(x, y) {
                    app(|a| a.pressed = Some(c));
                    SetCapture(hwnd);
                    invalidate(hwnd);
                } else if let Some(d) = hit_at(x, y) {
                    app(|a| a.drag = Some(d));
                    SetCapture(hwnd);
                }
            }
            WM_LBUTTONDBLCLK => {
                let (x, y) = lparam_xy(lp);
                if let Some(Drag::Pane(_)) = hit_at(x, y) {
                    app(|a| a.layout = Layout::grid(a.layout.n, a.layout.rows()));
                    relayout();
                }
            }
            WM_MOUSEMOVE => {
                let (x, y) = lparam_xy(lp);
                let moved = app(|a| {
                    let (min, g) = (s(120), gap());
                    let (aw, ah) = (a.area.right - a.area.left, a.area.bottom - a.area.top);
                    match a.drag? {
                        Drag::Pane(h) => a.layout.drag(h, x - a.area.left, y - a.area.top, aw, ah, g),
                        Drag::Tree => a.tree_w = (x - s(4) - g / 2).clamp(min, (a.area.right - s(200)).max(min)),
                        Drag::Search => {
                            let mut rc = RECT::default();
                            let _ = GetClientRect(a.main, &mut rc);
                            a.search_w = (rc.right - s(4) - x - g / 2).clamp(min, (rc.right - a.area.left - s(200)).max(min));
                        }
                    }
                    Some(())
                })
                .flatten();
                if moved.is_some() {
                    relayout();
                } else {
                    let h = bar_at(x, y).map(|b| b.0);
                    if app(|a| std::mem::replace(&mut a.hover, h) != h) == Some(true) {
                        invalidate(hwnd);
                    }
                    track_leave(hwnd);
                }
            }
            WM_MOUSELEAVE => {
                if app(|a| a.hover.take().is_some()) == Some(true) {
                    invalidate(hwnd);
                }
            }
            WM_LBUTTONUP => {
                let pressed = app(|a| {
                    a.drag = None;
                    a.pressed.take()
                })
                .flatten();
                let _ = ReleaseCapture();
                if let Some(c) = pressed {
                    invalidate(hwnd);
                    let (x, y) = lparam_xy(lp);
                    if let Some((h, r)) = bar_at(x, y) {
                        if h == c {
                            run_cmd(c, screen_pt(hwnd, r.left, r.bottom));
                        }
                    }
                }
            }
            WM_CAPTURECHANGED => {
                app(|a| {
                    a.drag = None;
                    a.pressed = None;
                });
            }
            WM_PAINT => buffered(hwnd, paint_main),
            WM_APP_NAV => {
                refresh_labels();
                try_pending_select();
                rerun_scoped();
            }
            // a drive was mounted (mapped network drives and cloud drives included)
            WM_DEVICECHANGE if wp.0 == 0x8000 && lp.0 != 0 => {
                // DEV_BROADCAST_VOLUME: size, type (2 = volume), reserved, drive letters
                let d = std::slice::from_raw_parts(lp.0 as *const u32, 4);
                if d[1] == 2 {
                    DRIVES.set(DRIVES.get() | d[3]);
                    SetTimer(Some(hwnd), TIMER_DRIVES, 2000, None);
                }
            }
            WM_TIMER if wp.0 == TIMER_DRIVES => {
                let _ = KillTimer(Some(hwnd), TIMER_DRIVES);
                drives_arrived(DRIVES.take());
            }
            WM_TIMER if wp.0 == TIMER_INDEX => check_indexing(),
            WM_TIMER if wp.0 == TIMER_ANIM => {
                let _ = KillTimer(Some(hwnd), TIMER_ANIM);
                comp::clear(hwnd);
            }
            WM_TIMER if wp.0 == TIMER_PILL => pill_tick(hwnd),
            WM_TIMER if wp.0 == TIMER_SPIN => {
                if let Some(Some((btn, host, shown))) = app(|a| {
                    a.spin = a.spin.wrapping_add(1);
                    Some((a.bar.iter().find(|b| b.0 == Cmd::Search)?.1, a.search.host, a.show_search))
                }) {
                    let _ = InvalidateRect(Some(hwnd), Some(&btn), false);
                    if shown {
                        invalidate(host);
                    }
                }
            }
            WM_TIMER if wp.0 == TIMER_SELECT => {
                let _ = KillTimer(Some(hwnd), TIMER_SELECT);
                try_pending_select();
            }
            WM_APP_TREE => {
                // Only follow selections the user made in the tree, not ones set while it loads.
                let item = TREE_SEL.with_borrow_mut(Option::take);
                let tree_focus = app(|a| IsChild(a.tree_host, GetFocus()).as_bool()).unwrap_or(false);
                let at = app(|a| a.panes[a.active].tabs[a.panes[a.active].cur].path()).unwrap_or_default();
                if let (Some(item), true, Some((_, eb))) = (item, tree_focus, active_eb()) {
                    // following the tab from a pinned folder to its place under the desktop is not a new visit
                    if parsing_name(&item).is_ok_and(|n| n == at) {
                        return LRESULT(0);
                    }
                    if let Ok(pidl) = SHGetIDListFromObject(&item) {
                        let _ = eb.BrowseToIDList(pidl, SBSP_ABSOLUTE);
                        CoTaskMemFree(Some(pidl as _));
                    }
                }
            }
            // one pin can send several; the timer waits until they stop
            WM_APP_QUICK => {
                SetTimer(Some(hwnd), TIMER_QUICK, 300, None);
            }
            WM_TIMER if wp.0 == TIMER_QUICK => {
                let _ = KillTimer(Some(hwnd), TIMER_QUICK);
                if let Some((tree, tv)) = app(|a| (a.tree.clone(), a.tree_tv)) {
                    show_quick(&tree, tv);
                }
            }
            WM_DPICHANGED => {
                DPI.set((wp.0 & 0xffff) as i32);
                refresh_fonts();
                set_logo(hwnd);
                let r = &*(lp.0 as *const RECT);
                let _ = SetWindowPos(hwnd, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER);
            }
            WM_CLOSE | WM_ENDSESSION => {
                if msg == WM_CLOSE {
                    tray::tell_once(hwnd);
                }
                if let Some(snap) = snapshot() {
                    let _ = session::save(&snap);
                }
                if msg == WM_CLOSE {
                    if tray::stays(hwnd) {
                        tray::hide(hwnd);
                    } else {
                        let _ = DestroyWindow(hwnd);
                    }
                }
            }
            WM_HOTKEY => tray::hotkey(lp),
            tray::WM_APP_TRAY => tray::clicked(hwnd, lp.0 as u32),
            WM_COMMAND => tray::command(hwnd, wp.0 as u16),
            WM_DESTROY => {
                stop_walk();
                tray::end(hwnd);
                if let Some(a) = APP.take() {
                    if a.ev_started {
                        stop_everything(Ev::Local);
                    }
                    let _ = a.tree.TreeUnadvise(a.tree_cookie);
                    let _ = a.tree.RemoveAllRoots();
                    for p in a.panes {
                        p.tabs.into_iter().for_each(destroy_tab);
                    }
                }
                PostQuitMessage(0);
            }
            _ if msg != 0 && msg == tray::TASKBAR.get() => tray::icon(hwnd, NIM_ADD),
            _ => return DefWindowProcW(hwnd, msg, wp, lp),
        }
        LRESULT(0)
    }
}

fn ctl_color(wp: WPARAM, fg: u32, bg: u32, brush: HBRUSH) -> LRESULT {
    let dc = HDC(wp.0 as _);
    unsafe {
        SetTextColor(dc, cr(fg));
        SetBkColor(dc, cr(bg));
    }
    LRESULT(brush.0 as isize)
}

extern "system" fn pane_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let pane = || app(|a| a.panes.iter().position(|p| p.host == hwnd)).flatten();
    unsafe {
        match msg {
            WM_ERASEBKGND => return LRESULT(1),
            WM_PAINT => {
                buffered(hwnd, |dc, rc| paint_pane(dc, rc, hwnd));
                return LRESULT(0);
            }
            WM_TIMER if wp.0 == TIMER_FOLD => {
                let done = app(|a| {
                    let done = a.fold_anim.is_none_or(|f| f.3.elapsed().as_secs_f32() * 1000.0 >= anim::MS);
                    if done {
                        a.fold_anim = None;
                    }
                    done
                });
                if done != Some(false) {
                    let _ = KillTimer(Some(hwnd), TIMER_FOLD);
                }
                invalidate(hwnd);
            }
            WM_CTLCOLOREDIT => {
                let t = theme();
                return ctl_color(wp, t.fg, t.input, BRUSHES.get().0);
            }
            // the address box border follows focus
            WM_COMMAND if matches!((wp.0 >> 16) as u32, EN_SETFOCUS | EN_KILLFOCUS) => invalidate(hwnd),
            WM_LBUTTONUP | WM_CAPTURECHANGED if app(|a| a.tab_drag.is_some()) == Some(true) => {
                let (drag, drop, hosts) = app(|a| (a.tab_drag.take(), a.tab_drop.take(), a.panes.iter().map(|p| p.host).collect::<Vec<_>>())).unwrap_or_default();
                let up = msg == WM_LBUTTONUP;
                if up {
                    let _ = ReleaseCapture();
                }
                match (drag, drop) {
                    (Some((p, Grab::Tab(t), ..)), Some(d)) if up => move_tab_to(p, t, d.q, d.at, d.join),
                    (Some((p, Grab::Group(g), ..)), Some(d)) if up => move_group_to(p, g, d.q, d.at),
                    // a click on a group's label folds or opens it
                    (Some((p, Grab::Group(g), _, false)), None) if up => {
                        if let Some(f) = app(|a| a.panes[p].folded(g)) {
                            fold(p, g, !f);
                        }
                    }
                    (_, Some(d)) => invalidate(hosts[d.q]),
                    _ => {}
                }
                return LRESULT(0);
            }
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK | WM_LBUTTONUP | WM_MBUTTONUP | WM_RBUTTONUP => {
                let (x, y) = lparam_xy(lp);
                if let Some(p) = pane() {
                    match (msg, tab_hit(p, x, y)) {
                        (WM_LBUTTONDOWN, Some(TabHit::Tab(t))) => {
                            switch_tab(p, t);
                            app(|a| a.tab_drag = Some((p, Grab::Tab(t), x, false)));
                            SetCapture(hwnd);
                        }
                        (WM_LBUTTONDOWN, Some(TabHit::Group(g))) => {
                            app(|a| a.tab_drag = Some((p, Grab::Group(g), x, false)));
                            SetCapture(hwnd);
                        }
                        (WM_RBUTTONUP, Some(TabHit::Group(g))) => open_card(p, g),
                        (WM_LBUTTONDOWN | WM_LBUTTONDBLCLK, Some(TabHit::Plus)) => new_tab(p, None),
                        (WM_LBUTTONDBLCLK, Some(TabHit::Tab(t))) => start_rename(p, t),
                        (WM_LBUTTONDBLCLK, Some(TabHit::Strip)) => new_tab(p, None),
                        (WM_LBUTTONUP, Some(TabHit::Close(t))) | (WM_MBUTTONUP, Some(TabHit::Tab(t) | TabHit::Close(t))) => close_tab(p, t),
                        (WM_RBUTTONUP, Some(TabHit::Tab(t) | TabHit::Close(t))) => tab_menu(p, t, screen_pt(hwnd, x, y)),
                        // the button-down already made this pane active
                        (WM_LBUTTONUP, Some(TabHit::Btn(c, r))) => run_cmd(c, screen_pt(hwnd, r.left, r.bottom)),
                        _ => {}
                    }
                }
                return LRESULT(0);
            }
            WM_MOUSEMOVE if app(|a| a.tab_drag.is_some()) == Some(true) => {
                let (x, y) = lparam_xy(lp);
                if !drop_target(x, y) {
                    drag_tab(hwnd, x);
                }
                return LRESULT(0);
            }
            WM_MOUSEMOVE => {
                let (x, y) = lparam_xy(lp);
                if let Some(p) = pane() {
                    let h = tab_hit(p, x, y).filter(|h| *h != TabHit::Strip);
                    if app(|a| std::mem::replace(&mut a.panes[p].hover, h) != h) == Some(true) {
                        invalidate(hwnd);
                    }
                    track_leave(hwnd);
                }
            }
            WM_MOUSELEAVE => {
                if let Some(p) = pane() {
                    if app(|a| a.panes[p].hover.take().is_some()) == Some(true) {
                        invalidate(hwnd);
                    }
                }
            }
            _ => {}
        }
        DefWindowProcW(hwnd, msg, wp, lp)
    }
}

extern "system" fn search_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_ERASEBKGND => return LRESULT(1),
            WM_PAINT => {
                buffered(hwnd, paint_search);
                return LRESULT(0);
            }
            WM_CTLCOLOREDIT => {
                let t = theme();
                return ctl_color(wp, t.fg, t.input, BRUSHES.get().0);
            }
            WM_CTLCOLORSTATIC => {
                let t = theme();
                return ctl_color(wp, t.dim(), t.side, BRUSHES.get().1);
            }
            WM_DRAWITEM => {
                let d = &*(lp.0 as *const DRAWITEMSTRUCT);
                let t = theme();
                let down = d.itemState.0 & ODS_SELECTED.0 != 0;
                fill(d.hDC, d.rcItem, if down { theme::mix(t.accent, 0x000000, 0.2) } else { t.accent });
                text(d.hDC, d.rcItem, &get_text(d.hwndItem), t.on_accent(), FONT.get(), DT_CENTER);
                return LRESULT(1);
            }
            WM_COMMAND => match ((wp.0 & 0xffff) as u16, (wp.0 >> 16) as u32) {
                (ID_OPEN, _) => open_menu(),
                (_, EN_CHANGE) => {
                    app(|a| a.ev_wait = 0);
                    SetTimer(Some(hwnd), TIMER_QUERY, 150, None);
                }
                _ => {}
            },
            WM_TIMER if wp.0 == TIMER_QUERY => {
                let _ = KillTimer(Some(hwnd), TIMER_QUERY);
                run_query();
            }
            WM_MOUSEMOVE | WM_MOUSELEAVE | WM_LBUTTONUP => chip_mouse(Ui::Panel, hwnd, msg, lp),
            WM_COPYDATA => {
                let cds = &*(lp.0 as *const COPYDATASTRUCT);
                let src = [EVERYTHING_REPLY, EVERYTHING_REPLY_NET].iter().position(|m| cds.dwData == *m as usize);
                if let (Some(src), false) = (src, cds.lpData.is_null()) {
                    let buf = std::slice::from_raw_parts(cds.lpData as *const u8, cds.cbData as usize);
                    match everything::parse_reply(buf) {
                        Some(items) => show_results(src, items),
                        None => {
                            if let Some(st) = app(|a| a.search.status) {
                                set_text(st, tr(T::ReadFail));
                            }
                        }
                    }
                    return LRESULT(1);
                }
            }
            WM_APP_WALK => {
                let b = Box::from_raw(lp.0 as *mut net::Batch);
                if wp.0 == WALK.load(Ordering::Relaxed) {
                    show_walk(*b);
                }
                return LRESULT(0);
            }
            WM_NOTIFY => {
                let hdr = &*(lp.0 as *const NMHDR);
                if hdr.code == LVN_ITEMACTIVATE {
                    if let (Some(it), Some(p)) = (selected_result(), app(|a| a.active)) {
                        open_result(p, &it);
                    }
                }
            }
            _ => {}
        }
        DefWindowProcW(hwnd, msg, wp, lp)
    }
}

extern "system" fn view_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        if msg == WM_TIMER || msg == WM_DESTROY {
            thaw(hwnd, msg == WM_TIMER);
        }
        if msg == WM_ERASEBKGND {
            let mut rc = RECT::default();
            let _ = GetClientRect(hwnd, &mut rc);
            fill(HDC(wp.0 as _), rc, theme().bg);
            return LRESULT(1);
        }
        DefWindowProcW(hwnd, msg, wp, lp)
    }
}

// ---------- startup ----------

fn default_session() -> Session {
    let home = std::env::var("USERPROFILE").unwrap_or_else(|_| "C:\\".into());
    let pane = |p: &str| PaneS { cur: 0, tabs: vec![TabS { path: p.into(), name: None, group: None }], groups: vec![] };
    Session {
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
        panes: vec![pane(&home), pane("D:\\"), pane("\\\\wsl.localhost"), pane(THIS_PC)],
    }
}

/// Command-line folders win over the saved session; each opens in its own pane.
fn start_session() -> Session {
    let args: Vec<String> = std::env::args().skip(1).filter(|a| a != tray::ARG).take(MAX_PANES).collect();
    let mut s = session::load().unwrap_or_else(default_session);
    if !args.is_empty() {
        s.n = args.len().max(2);
        s.cols.clear();
        for (i, a) in args.iter().enumerate() {
            let pane = PaneS { cur: 0, tabs: vec![TabS { path: a.clone(), name: None, group: None }], groups: vec![] };
            if i < s.panes.len() {
                s.panes[i] = pane;
            } else {
                s.panes.push(pane);
            }
        }
    }
    let defaults = default_session().panes;
    s.panes.extend(defaults.into_iter().skip(s.panes.len()));
    s.panes.truncate(MAX_PANES);
    s
}

fn register(name: PCWSTR, proc: WNDPROC, style: WNDCLASS_STYLES) {
    unsafe {
        RegisterClassW(&WNDCLASSW {
            style,
            lpfnWndProc: proc,
            hInstance: inst(),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            lpszClassName: name,
            ..Default::default()
        });
    }
}

fn main() -> Result<()> {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let background = std::env::args().any(|a| a == tray::ARG);
        if tray::hand_over(background, std::env::args().skip(1).any(|a| a != tray::ARG)) {
            return Ok(());
        }
        OleInitialize(None)?; // shell views need OLE for drag and drop
        let icc = INITCOMMONCONTROLSEX {
            dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32,
            dwICC: ICC_LISTVIEW_CLASSES | ICC_STANDARD_CLASSES | ICC_BAR_CLASSES,
        };
        let _ = InitCommonControlsEx(&icc);

        register(w!("ExpliteMain"), Some(main_proc), CS_DBLCLKS);
        register(w!("ExplitePane"), Some(pane_proc), CS_DBLCLKS);
        register(w!("ExpliteView"), Some(view_proc), WNDCLASS_STYLES(0));
        register(w!("ExpliteSearch"), Some(search_proc), WNDCLASS_STYLES(0));
        register(w!("ExpliteSettings"), Some(settings_proc), WNDCLASS_STYLES(0));
        register(w!("ExpliteIntro"), Some(intro_proc), WNDCLASS_STYLES(0));
        register(w!("ExpliteDim"), Some(dim_proc), WNDCLASS_STYLES(0));
        register(w!("ExpliteFilterPop"), Some(pop_proc), WNDCLASS_STYLES(0));
        register(w!("ExpliteGroupCard"), Some(card_proc), CS_DROPSHADOW);
        register(w!("ExpliteFx"), Some(fx_proc), WNDCLASS_STYLES(0));
        register(w!("ExpliteSpot"), Some(spot::spot_proc), WNDCLASS_STYLES(0));
        register(w!("ExpliteSticky"), Some(sticky::sticky_proc), WNDCLASS_STYLES(0));

        let ses = start_session();
        THEME.set(theme::by_name(&ses.theme));
        // first run: the Windows display language
        LANG.set(i18n::from_code(&ses.lang).unwrap_or_else(|| i18n::from_langid(GetUserDefaultUILanguage())));
        EV_NET.set(ses.net);
        NET_DIRS.set(ses.net_dirs);
        MOTION.set(ses.motion);
        ROUND_TABS.set(ses.round);
        tray::ON_CLOSE.set(ses.tray);
        tray::TOLD.set(ses.tray_told);
        KEYS.set(keys::load(&ses.keys));
        // keys end up in the Everything query, so only well-formed extensions are kept
        let keep = |v: &Vec<String>| v.iter().filter_map(|k| clean_ext(k)).collect::<Vec<_>>();
        let [case, word, regex, here] = ses.opts;
        let opts = everything::Opts { case, word, regex, here, when: None }; // an old date would hide files unnoticed
        FILTER.set(Filter { folder: ses.filter.0, on: keep(&ses.filter.1), opts });
        CUSTOM.set(keep(&ses.filter.2));
        set_app_dark(theme().dark);
        let main = CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            w!("ExpliteMain"),
            w!("explite"),
            WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            1500,
            900,
            None,
            None,
            Some(inst()),
            None,
        )?;
        DPI.set(GetDpiForWindow(main).max(96) as i32);
        make_fonts();

        let tip = create_tips(main);
        let (tree_host, tree, tree_hwnd, tree_tv, tree_cookie) = create_tree(main)?;
        let search = create_search(main);
        let mut panes = Vec::new();
        for p in &ses.panes {
            panes.push(create_pane(main, tip, &p.tabs, p.cur, &p.groups)?);
        }

        APP.set(Some(App {
            main,
            tip,
            tree_host,
            tree,
            tree_hwnd,
            tree_tv,
            tree_cookie,
            search,
            panes,
            layout: Layout::from_parts(ses.n, ses.rows, &ses.cols, ses.row),
            active: ses.active.min(ses.n - 1),
            show_tree: ses.tree.0,
            tree_w: ses.tree.1.max(s(120)),
            show_search: ses.search.0,
            search_w: ses.search.1.max(s(120)),
            tree_rc: RECT::default(),
            search_rc: RECT::default(),
            pill: (0, std::time::Instant::now()),
            drag: None,
            rects: vec![],
            area: RECT::default(),
            strip: RECT::default(),
            bar: vec![],
            hover: None,
            pressed: None,
            rename: None,
            tab_drag: None,
            tab_drop: None,
            fold_anim: None,
            pending_select: None,
            closed: vec![],
            ev_started: false,
            ev_wait: 0,
            net_pending: false,
            indexing: false,
            spin: 0,
        }));
        apply_theme(THEME.get());
        spot::create()?;
        tray::start(main);

        let mut show_cmd = SW_SHOWDEFAULT;
        if let Some((x, y, w, h, max)) = ses.window {
            let wp = WINDOWPLACEMENT {
                length: size_of::<WINDOWPLACEMENT>() as u32,
                showCmd: SW_HIDE.0 as u32,
                rcNormalPosition: RECT { left: x, top: y, right: x + w, bottom: y + h },
                ..Default::default()
            };
            let _ = SetWindowPlacement(main, &wp);
            show_cmd = if max { SW_SHOWMAXIMIZED } else { SW_SHOWNORMAL };
        }
        // re-run WM_NCCALCSIZE so the custom title bar takes effect
        let _ = SetWindowPos(main, None, 0, 0, 0, 0, SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER);
        relayout();
        refresh_labels();
        // a launcher that asked for "show without activating" keeps the focus
        let mut si = STARTUPINFOW::default();
        GetStartupInfoW(&mut si);
        if si.dwFlags.contains(STARTF_USESHOWWINDOW) && si.wShowWindow == SW_SHOWNOACTIVATE.0 as u16 {
            show_cmd = SW_SHOWNOACTIVATE;
        }
        if background {
            tray::start_hidden(show_cmd);
        } else {
            let _ = ShowWindow(main, show_cmd);
        }
        SetTimer(Some(main), TIMER_INDEX, 1000, None);
        INTRO_SEEN.set(ses.intro);
        if !ses.intro && !background {
            open_intro(show_cmd != SW_SHOWNOACTIVATE);
        }

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            match msg.message {
                WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_NCLBUTTONDOWN | WM_NCRBUTTONDOWN => {
                    if msg.hwnd != POP.get() {
                        close_pop();
                    }
                    if let Some((_, _, edit)) = app(|a| a.rename).flatten() {
                        if msg.hwnd != edit {
                            commit_rename(true);
                        }
                    }
                    if let Some(p) = pane_of(msg.hwnd) {
                        set_active(p);
                    }
                }
                WM_KEYDOWN => {
                    if let Some(p) = pane_of(GetFocus()) {
                        set_active(p);
                    }
                }
                _ => {}
            }
            if (msg.message == WM_KEYDOWN || msg.message == WM_SYSKEYDOWN) && handle_key(&msg) {
                continue;
            }
            if shell_translate(&msg) {
                continue;
            }
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        comp::shutdown();
        finish_net();
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_get_thousands_separators() {
        assert_eq!([0, 999, 1000, 60845, 1234567].map(grouped), ["0", "999", "1,000", "60,845", "1,234,567"]);
    }

    #[test]
    fn typed_extensions_are_cleaned() {
        assert_eq!(clean_ext(" *.DWG ").as_deref(), Some("dwg"));
        assert_eq!(clean_ext(".x_t").as_deref(), Some("x_t"));
        assert_eq!(clean_ext("a|b"), None);
        assert_eq!(clean_ext("<x>"), None);
        assert_eq!(clean_ext(""), None);
    }

    #[test]
    fn only_unpinned_quick_folders_are_hidden() {
        assert!(shown_in_quick(Some(true)));
        assert!(!shown_in_quick(Some(false)));
        assert!(shown_in_quick(None));
    }

    #[test]
    fn this_pc_is_known_by_its_parsing_name() {
        let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let pidl = parse(THIS_PC).unwrap();
        assert!(names_of(pidl).0.eq_ignore_ascii_case(THIS_PC));
        unsafe { CoTaskMemFree(Some(pidl as _)) };
    }

    #[test]
    fn office_label_expands_to_its_formats() {
        let f = Filter {
            folder: false,
            on: vec!["docx".into(), "dwg".into(), "doc".into()],
            ..Default::default()
        };
        assert_eq!(f.exts(), ["docx", "doc", "dwg"]);
    }
}
