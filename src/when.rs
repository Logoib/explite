//! The modified-date filter: its choices, its query text, and the calendar popup that sets it.

use crate::*;
use windows::Win32::Globalization::{DATE_YEARMONTH, ENUM_DATE_FORMATS_FLAGS, GetDateFormatEx, GetLocaleInfoEx, LOCALE_IFIRSTDAYOFWEEK};
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToFileTime, TzSpecificLocalTimeToSystemTime};

/// Minutes of a day. Times here are local, in minutes since 1601, and a range holds its last minute.
const DAY: i64 = 1440;
/// FILETIME ticks in a minute
const TICKS: i64 = 600_000_000;

const PRESETS: [T; 5] = [T::DateToday, T::DateYesterday, T::Date7, T::Date30, T::DateYear];

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum When {
    /// one of PRESETS, counted from the day of the search
    Preset(usize),
    Range(i64, i64),
}

fn minutes(t: &SYSTEMTIME) -> i64 {
    let mut f = FILETIME::default();
    let _ = unsafe { SystemTimeToFileTime(t, &mut f) };
    ((f.dwHighDateTime as i64) << 32 | f.dwLowDateTime as i64) / TICKS
}

fn civil(m: i64) -> SYSTEMTIME {
    let (t, mut out) = (m * TICKS, SYSTEMTIME::default());
    let _ = unsafe { FileTimeToSystemTime(&FILETIME { dwLowDateTime: t as u32, dwHighDateTime: (t >> 32) as u32 }, &mut out) };
    out
}

fn now() -> i64 {
    minutes(&unsafe { GetLocalTime() })
}

fn day(m: i64) -> i64 {
    m - m.rem_euclid(DAY)
}

/// The first day of the month `by` months after the one `m` is in.
fn month(m: i64, by: i32) -> i64 {
    let t = civil(m);
    let n = t.wYear as i32 * 12 + t.wMonth as i32 - 1 + by;
    minutes(&SYSTEMTIME { wYear: (n / 12) as u16, wMonth: (n % 12 + 1) as u16, wDay: 1, ..Default::default() })
}

impl When {
    pub fn range(self) -> (i64, i64) {
        self.range_at(now())
    }

    fn range_at(self, now: i64) -> (i64, i64) {
        let (today, end) = (day(now), day(now) + DAY - 1);
        match self {
            When::Range(a, b) => (a, b),
            When::Preset(0) => (today, end),
            When::Preset(1) => (today - DAY, today - 1),
            When::Preset(2) => (today - 6 * DAY, end),
            When::Preset(3) => (today - 29 * DAY, end),
            When::Preset(_) => (month(now, 1 - civil(now).wMonth as i32), end),
        }
    }

    /// The Everything term. It reads the times as local, and an end without seconds as the whole minute.
    pub fn query(self) -> String {
        let iso = |m: i64| {
            let t = civil(m);
            format!("{:04}-{:02}-{:02}T{:02}:{:02}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute)
        };
        let (a, b) = self.range();
        format!("dm:{}..{}", iso(a), iso(b))
    }

    /// The same range as file times (UTC ticks), the end not included.
    pub fn file_times(self) -> (i64, i64) {
        let utc = |m: i64| {
            let mut u = SYSTEMTIME::default();
            let _ = unsafe { TzSpecificLocalTimeToSystemTime(None, &civil(m), &mut u) };
            minutes(&u) * TICKS
        };
        let (a, b) = self.range();
        (utc(a), utc(b + 1))
    }

    /// Text of the filter chip.
    pub fn label(self) -> String {
        match self {
            When::Preset(i) => tr(PRESETS[i]).into(),
            When::Range(a, b) => range_label(a, b, now()),
        }
    }
}

/// "12-10", "12-10 ~ 12-16" or "12-10 09:00 ~ 12-16 18:00"; with the years when one is not this year.
fn range_label(a: i64, b: i64, now: i64) -> String {
    let years = [a, b].iter().any(|m| civil(*m).wYear != civil(now).wYear);
    let whole = a == day(a) && b == day(b) + DAY - 1;
    let one = |m: i64| {
        let t = civil(m);
        let year = if years { format!("{:04}-", t.wYear) } else { String::new() };
        let time = if whole { String::new() } else { format!(" {:02}:{:02}", t.wHour, t.wMinute) };
        format!("{year}{:02}-{:02}{time}", t.wMonth, t.wDay)
    };
    if whole && day(a) == day(b) { one(a) } else { format!("{} ~ {}", one(a), one(b)) }
}

/// `m` moved by `step` minutes (60, or a part of an hour, up or down) without leaving its day:
/// hours go round, and minutes go round within their hour, stopping at multiples of the step.
fn stepped(m: i64, step: i64) -> i64 {
    let (d, h, min) = (day(m), m.rem_euclid(DAY) / 60, m.rem_euclid(60));
    let k = step.abs();
    if k == 60 {
        return d + (h + step.signum()).rem_euclid(24) * 60 + min;
    }
    let to = if step > 0 { (min / k + 1) * k } else { (min - 1).div_euclid(k) * k };
    d + h * 60 + to.rem_euclid(60)
}

/// The range after a click on day `d`: that day alone, or from the day clicked just before (`anchor`).
/// Chosen times of day stay, unless they would end the range before it starts.
fn pick(old: Option<When>, anchor: Option<i64>, d: i64) -> When {
    let (t0, t1) = match old {
        Some(When::Range(a, b)) => (a - day(a), b - day(b)),
        _ => (0, DAY - 1),
    };
    let other = anchor.unwrap_or(d);
    let (from, to) = (d.min(other), d.max(other));
    if from + t0 <= to + t1 { When::Range(from + t0, to + t1) } else { When::Range(from, to + DAY - 1) }
}

/// The range (today, when there is none) with one end moved by `step`; the other end gives way.
fn retimed(old: Option<When>, side: usize, step: i64) -> When {
    let (a, b) = old.unwrap_or(When::Preset(0)).range();
    let m = stepped([a, b][side], step);
    if side == 0 { When::Range(m, b.max(m)) } else { When::Range(a.min(m), m) }
}

// the popup: presets, a month, and the two times

#[derive(Clone, Copy, PartialEq)]
enum Hit {
    Preset(usize),
    Clear,
    Month(i32),
    Day(i64),
    /// (0 from, 1 to; minutes to move it by)
    Time(usize, i64),
}

thread_local! {
    /// first day of the month on show
    static MONTH: Cell<i64> = const { Cell::new(0) };
    /// the day clicked last, when the next click ends the range
    static ANCHOR: Cell<Option<i64>> = const { Cell::new(None) };
}

struct Places {
    hits: Vec<(Hit, RECT)>,
    /// the day names
    names: RECT,
    /// the from and to rows
    ends: [RECT; 2],
    w: i32,
    h: i32,
}

fn locale() -> HSTRING {
    HSTRING::from(i18n::code(LANG.get()))
}

/// 0 = Monday, as Windows has it for the screen language.
fn first_weekday() -> i64 {
    let mut b = [0u16; 4];
    let n = unsafe { GetLocaleInfoEx(&locale(), LOCALE_IFIRSTDAYOFWEEK, Some(&mut b)) };
    if n == 2 { b[0] as i64 - '0' as i64 } else { 6 }
}

fn places() -> Places {
    let (pad, cw, ch, gap) = (s(12), s(40), s(26), s(4));
    let w = 2 * pad + 7 * cw;
    let mut hits = Vec::new();
    let (mut x, mut y) = (pad, s(40));
    unsafe {
        let dc = CreateCompatibleDC(None);
        for (i, t) in PRESETS.iter().enumerate() {
            let tw = text_width(dc, tr(*t)) + s(16);
            if x + tw > w - pad && x > pad {
                (x, y) = (pad, y + s(24) + gap);
            }
            hits.push((Hit::Preset(i), RECT { left: x, top: y, right: x + tw, bottom: y + s(24) }));
            x += tw + gap;
        }
        let _ = DeleteDC(dc);
    }
    hits.push((Hit::Clear, RECT { left: w - pad - s(90), top: s(8), right: w - pad, bottom: s(32) }));
    y += s(32);
    let arrow = |left: i32| RECT { left, top: y, right: left + s(28), bottom: y + ch };
    hits.push((Hit::Month(-1), arrow(pad)));
    hits.push((Hit::Month(1), arrow(w - pad - s(28))));
    y += ch;
    let names = RECT { left: pad, top: y, right: w - pad, bottom: y + s(22) };
    y += s(22);
    // 1601-01-01, minute 0, was a Monday
    let first = MONTH.get();
    let lead = (first / DAY - first_weekday()).rem_euclid(7);
    for i in 0..42 {
        let (cx, cy) = (pad + (i % 7) as i32 * cw, y + (i / 7) as i32 * ch);
        hits.push((Hit::Day(first + (i - lead) * DAY), RECT { left: cx, top: cy, right: cx + cw, bottom: cy + ch }));
    }
    y += 6 * ch + s(8);
    let ends = [0, 1].map(|i| RECT { left: pad, top: y + i * s(28), right: w - pad, bottom: y + i * s(28) + s(24) });
    for (side, r) in ends.iter().enumerate() {
        // − 09 +  − 30 +
        for (k, step) in [(0, 60), (1, 5)] {
            let left = r.right - s(128) + k * s(66);
            hits.push((Hit::Time(side, -step), RECT { left, right: left + s(20), ..*r }));
            hits.push((Hit::Time(side, step), RECT { left: left + s(42), right: left + s(62), ..*r }));
        }
    }
    Places { hits, names, ends, w, h: ends[1].bottom + s(10) }
}

/// Gets the popup ready to open on the filter's month; returns its size.
pub fn prepare(ui: Ui) -> (i32, i32) {
    let end = ui.filter().with_borrow(|f| f.opts.when).map_or_else(now, |w| w.range().1);
    MONTH.set(month(end, 0));
    ANCHOR.set(None);
    let p = places();
    (p.w, p.h)
}

pub fn hit(x: i32, y: i32) -> Option<usize> {
    places().hits.iter().position(|(_, r)| contains(r, x, y))
}

/// Presses item `i`. True when that finishes the choice, so the popup can close.
pub fn click(ui: Ui, i: usize) -> bool {
    let Some(&(h, _)) = places().hits.get(i) else { return false };
    let old = ui.filter().with_borrow(|f| f.opts.when);
    let new = match h {
        Hit::Preset(i) => Some(When::Preset(i)),
        Hit::Clear => None,
        Hit::Month(by) => {
            MONTH.set(month(MONTH.get(), by));
            return false;
        }
        Hit::Day(d) => {
            let anchor = ANCHOR.take();
            if anchor.is_none() {
                ANCHOR.set(Some(d));
            }
            Some(pick(old, anchor, d))
        }
        Hit::Time(side, step) => Some(retimed(old, side, step)),
    };
    ui.filter().with_borrow_mut(|f| f.opts.when = new);
    filter_changed(ui);
    matches!(h, Hit::Preset(_) | Hit::Clear)
}

/// The wheel over an hour or a minute changes it by one; elsewhere it turns the months.
pub fn wheel(ui: Ui, x: i32, y: i32, up: bool) {
    let sign = if up { 1 } else { -1 };
    let over = places().hits.windows(2).find_map(|p| match (p[0], p[1]) {
        ((Hit::Time(side, a), l), (Hit::Time(_, b), r)) if a == -b && contains(&RECT { right: r.right, ..l }, x, y) => Some((side, b)),
        _ => None,
    });
    let Some((side, step)) = over else {
        MONTH.set(month(MONTH.get(), -sign));
        return;
    };
    let by = sign as i64 * if step == 60 { 60 } else { 1 };
    ui.filter().with_borrow_mut(|f| f.opts.when = Some(retimed(f.opts.when, side, by)));
    filter_changed(ui);
}

/// The item next to `i` in the direction of an arrow key.
pub fn neighbour(i: usize, dx: i32, dy: i32) -> usize {
    let rects: Vec<RECT> = places().hits.into_iter().map(|h| h.1).collect();
    next_to(&rects, i, dx, dy)
}

fn next_to(rects: &[RECT], i: usize, dx: i32, dy: i32) -> usize {
    let mid = |r: &RECT| (r.left + r.right, r.top + r.bottom);
    let Some((x, y)) = rects.get(i).map(mid) else { return 0 };
    rects
        .iter()
        .enumerate()
        .filter_map(|(j, r)| {
            let (a, b) = mid(r);
            let (along, off) = ((a - x) * dx + (b - y) * dy, ((a - x) * dy + (b - y) * dx).abs());
            // left and right stay in their row
            (along > 0 && (dy != 0 || off == 0)).then_some((along + 3 * off, j))
        })
        .min()
        .map_or(i, |m| m.1)
}

pub fn paint(dc: HDC, rc: RECT, ui: Ui, hover: Option<usize>) {
    let t = theme();
    let p = places();
    let when = ui.filter().with_borrow(|f| f.opts.when);
    let (a, b) = when.unwrap_or(When::Preset(0)).range();
    let (first, today) = (MONTH.get(), day(now()));
    let date = |m: i64, flags: ENUM_DATE_FORMATS_FLAGS, fmt: Option<&str>| {
        let mut buf = [0u16; 64];
        let f = fmt.map(HSTRING::from);
        let f = f.as_ref().map_or(PCWSTR::null(), |f| PCWSTR(f.as_ptr()));
        unsafe { GetDateFormatEx(&locale(), flags, Some(&civil(m)), f, Some(&mut buf), PCWSTR::null()) };
        wstr(&buf)
    };
    fill(dc, rc, t.bg);
    frame(dc, rc, t.border(), 1);
    text(dc, RECT { left: s(14), top: s(8), right: rc.right, bottom: s(32) }, tr(T::DateTitle), t.fg, FONT.get(), DT_LEFT);
    for (i, (h, r)) in p.hits.iter().enumerate() {
        let hot = hover == Some(i);
        match *h {
            Hit::Preset(k) => {
                let on = when == Some(When::Preset(k));
                let bg = if on { theme::mix(t.bg, t.accent, 0.24) } else if hot { theme::mix(t.bg, t.fg, 0.08) } else { t.bg };
                pill(dc, *r, bg, if on { t.accent } else { t.border() });
                text(dc, *r, tr(PRESETS[k]), if on || hot { t.fg } else { t.dim() }, FONT.get(), DT_CENTER);
            }
            Hit::Clear => text(dc, *r, tr(T::ClearAll), if hot { t.accent } else { t.dim() }, FONT.get(), DT_RIGHT),
            Hit::Month(_) | Hit::Time(..) => {
                if hot {
                    round(dc, *r, theme::mix(t.bg, t.fg, 0.1));
                }
                let g = match *h {
                    Hit::Month(by) => if by < 0 { G_LEFT } else { G_RIGHT },
                    Hit::Time(_, step) => if step < 0 { G_MINUS } else { G_ADD },
                    _ => unreachable!(),
                };
                glyph(dc, *r, g, if hot { t.fg } else { t.dim() }, ICON_SM.get());
            }
            Hit::Day(d) => {
                let end = when.is_some() && (d == day(a) || d == day(b));
                if when.is_some() && d >= day(a) && d <= day(b) {
                    fill(dc, RECT { top: r.top + s(1), bottom: r.bottom - s(1), ..*r }, theme::mix(t.bg, t.accent, 0.2));
                }
                let cell = grow(*r, -s(1));
                if end {
                    round(dc, cell, t.accent);
                } else if hot {
                    round(dc, cell, theme::mix(t.bg, t.fg, 0.12));
                }
                if hot && end || d == today {
                    frame(dc, cell, if end { t.fg } else { t.accent }, 1);
                }
                let fg = if end { t.on_accent() } else if month(d, 0) == first { t.fg } else { t.dim() };
                text(dc, *r, &civil(d).wDay.to_string(), fg, FONT.get(), DT_CENTER);
                if r.top == p.names.bottom {
                    let c = RECT { top: p.names.top, bottom: p.names.bottom, ..*r };
                    text(dc, c, &date(d, ENUM_DATE_FORMATS_FLAGS(0), Some("ddd")), t.dim(), FONT.get(), DT_CENTER);
                }
                if d == first {
                    let title = RECT { left: 0, right: rc.right, top: p.names.top - s(26), bottom: p.names.top };
                    text(dc, title, &date(d, DATE_YEARMONTH, None), t.fg, FONT.get(), DT_CENTER);
                }
            }
        }
    }
    let fg = if when.is_some() { t.fg } else { t.dim() };
    for (r, (m, name)) in p.ends.iter().zip([(a, T::DateFrom), (b, T::DateTo)]) {
        let c = civil(m);
        text(dc, *r, tr(name), t.dim(), FONT.get(), DT_LEFT);
        let x = r.right - s(128);
        text(dc, RECT { right: x - s(8), ..*r }, &format!("{:04}-{:02}-{:02}", c.wYear, c.wMonth, c.wDay), fg, FONT.get(), DT_RIGHT);
        text(dc, RECT { left: x + s(20), right: x + s(42), ..*r }, &format!("{:02}", c.wHour), fg, FONT.get(), DT_CENTER);
        text(dc, RECT { left: x + s(62), right: x + s(66), ..*r }, ":", fg, FONT.get(), DT_CENTER);
        text(dc, RECT { left: x + s(86), right: x + s(108), ..*r }, &format!("{:02}", c.wMinute), fg, FONT.get(), DT_CENTER);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(y: u16, mo: u16, d: u16, h: u16, mi: u16) -> i64 {
        minutes(&SYSTEMTIME { wYear: y, wMonth: mo, wDay: d, wHour: h, wMinute: mi, ..Default::default() })
    }

    #[test]
    fn presets_count_from_the_given_day() {
        let now = at(2026, 3, 1, 14, 5);
        let r = |i| When::Preset(i).range_at(now);
        assert_eq!(r(0), (at(2026, 3, 1, 0, 0), at(2026, 3, 1, 23, 59)));
        assert_eq!(r(1), (at(2026, 2, 28, 0, 0), at(2026, 2, 28, 23, 59)));
        assert_eq!(r(2), (at(2026, 2, 23, 0, 0), at(2026, 3, 1, 23, 59)));
        assert_eq!(r(3), (at(2026, 1, 31, 0, 0), at(2026, 3, 1, 23, 59)));
        assert_eq!(r(4), (at(2026, 1, 1, 0, 0), at(2026, 3, 1, 23, 59)));
    }

    #[test]
    fn months_and_weekdays() {
        assert_eq!(month(at(2026, 12, 16, 9, 0), 1), at(2027, 1, 1, 0, 0));
        assert_eq!(month(at(2026, 1, 31, 9, 0), -1), at(2025, 12, 1, 0, 0));
        // the calendar counts weekdays from minute 0 as a Monday; Windows has Sunday as 0
        let d = at(2026, 12, 16, 0, 0);
        assert_eq!((d / DAY + 1) % 7, civil(d).wDayOfWeek as i64);
    }

    #[test]
    fn query_and_label() {
        let (a, b) = (at(2026, 12, 10, 9, 0), at(2026, 12, 16, 18, 30));
        assert_eq!(When::Range(a, b).query(), "dm:2026-12-10T09:00..2026-12-16T18:30");
        assert_eq!(range_label(a, b, b), "12-10 09:00 ~ 12-16 18:30");
        assert_eq!(range_label(day(a), day(b) + DAY - 1, b), "12-10 ~ 12-16");
        assert_eq!(range_label(day(a), day(a) + DAY - 1, b), "12-10");
        assert_eq!(range_label(day(a), day(a) + DAY - 1, at(2027, 1, 1, 0, 0)), "2026-12-10");
        let (x, y) = When::Range(a, b).file_times();
        assert_eq!(y - x, (b + 1 - a) * TICKS);
    }

    #[test]
    fn two_clicks_make_a_range_either_way() {
        let (d1, d2) = (at(2026, 12, 10, 0, 0), at(2026, 12, 16, 0, 0));
        assert_eq!(pick(None, None, d2), When::Range(d2, d2 + DAY - 1));
        assert_eq!(pick(None, Some(d2), d1), When::Range(d1, d2 + DAY - 1));
        let times = Some(When::Range(d1 + 600, d2 + 540));
        assert_eq!(pick(times, Some(d1), d2), When::Range(d1 + 600, d2 + 540));
        assert_eq!(pick(times, None, d1), When::Range(d1, d1 + DAY - 1), "10:00 to 09:00 of one day is no range");
    }

    #[test]
    fn times_step_within_their_day() {
        let m = |h, mi| at(2026, 12, 10, h, mi);
        assert_eq!(stepped(m(23, 59), 60), m(0, 59));
        assert_eq!(stepped(m(0, 0), -60), m(23, 0));
        assert_eq!(stepped(m(23, 59), 5), m(23, 0));
        assert_eq!(stepped(m(23, 59), -5), m(23, 55));
        assert_eq!(stepped(m(9, 0), -5), m(9, 55));
        assert_eq!(stepped(m(9, 59), 1), m(9, 0));
        assert_eq!(stepped(m(9, 0), -1), m(9, 59));
        assert_eq!(retimed(Some(When::Range(m(9, 0), m(9, 30))), 0, 60), When::Range(m(10, 0), m(10, 0)));
    }

    #[test]
    fn arrows_move_to_the_item_beside() {
        let r = |x: i32, y: i32| RECT { left: x, top: y, right: x + 10, bottom: y + 10 };
        let grid = [r(0, 0), r(10, 0), r(0, 10), r(10, 10)];
        assert_eq!([(1, 0), (0, 1), (-1, 0), (0, -1)].map(|(dx, dy)| next_to(&grid, 0, dx, dy)), [1, 2, 0, 0]);
        assert_eq!(next_to(&grid, 9, 1, 0), 0);
    }
}
