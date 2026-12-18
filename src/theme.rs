//! Color themes modeled on VS Code's built-in themes. Colors are 0xRRGGBB.

#[derive(Clone, Copy, Debug)]
pub struct Theme {
    pub name: &'static str,
    pub dark: bool,
    pub title: u32,
    pub side: u32,
    pub bg: u32,
    pub fg: u32,
    /// inactive tab
    pub tab: u32,
    pub accent: u32,
    pub input: u32,
}

const fn t(name: &'static str, dark: bool, c: [u32; 7]) -> Theme {
    Theme { name, dark, title: c[0], side: c[1], bg: c[2], fg: c[3], tab: c[4], accent: c[5], input: c[6] }
}

//                                      title     side      bg        fg        tab       accent    input
pub const THEMES: [Theme; 13] = [
    t("Light Modern", false, [0xF8F8F8, 0xF8F8F8, 0xFFFFFF, 0x3B3B3B, 0xF0F0F0, 0x005FB8, 0xFFFFFF]),
    t("Dark Modern", true, [0x181818, 0x181818, 0x1F1F1F, 0xCCCCCC, 0x181818, 0x0078D4, 0x313131]),
    t("Light+", false, [0xDDDDDD, 0xF3F3F3, 0xFFFFFF, 0x333333, 0xECECEC, 0x007ACC, 0xFFFFFF]),
    t("Dark+", true, [0x3C3C3C, 0x252526, 0x1E1E1E, 0xD4D4D4, 0x2D2D2D, 0x007ACC, 0x3C3C3C]),
    t("Monokai", true, [0x1E1F1C, 0x1E1F1C, 0x272822, 0xF8F8F2, 0x34352F, 0xF92672, 0x414339]),
    t("Solarized Dark", true, [0x002C39, 0x00212B, 0x002B36, 0x93A1A1, 0x004052, 0x2AA198, 0x003847]),
    t("Solarized Light", false, [0xEEE8D5, 0xEEE8D5, 0xFDF6E3, 0x586E75, 0xE4DCC6, 0xB58900, 0xFDF6E3]),
    t("Quiet Light", false, [0xC4B7D7, 0xF2F2F2, 0xF5F5F5, 0x333333, 0xE8E8E8, 0x9769DC, 0xFFFFFF]),
    t("Abyss", true, [0x10192C, 0x060621, 0x000C18, 0x6688CC, 0x10192C, 0x596F99, 0x181F2F]),
    t("Tomorrow Night Blue", true, [0x001126, 0x001C40, 0x002451, 0xFFFFFF, 0x001C40, 0xBBDAFF, 0x001733]),
    t("Kimbie Dark", true, [0x423523, 0x362712, 0x221A0F, 0xD3AF86, 0x131510, 0xA57A4C, 0x51412C]),
    t("Red", true, [0x770000, 0x330000, 0x390000, 0xF8F8F8, 0x300A0A, 0xFF6666, 0x580000]),
    // the stt-live-rs neo-brutalism style
    t("Neo-Brutalism", false, [0xFFE14D, 0xFFE14D, 0xFFFFFF, 0x000000, 0xFFF4B8, 0xFF70A6, 0xFFFFFF]),
];

/// Index of the theme with this name, or 0 (Light Modern).
pub fn by_name(name: &str) -> usize {
    THEMES.iter().position(|t| t.name == name).unwrap_or(0)
}

/// a..b by t in 0..=1, per channel.
pub fn mix(a: u32, b: u32, t: f32) -> u32 {
    let ch = |s: u32| {
        let (x, y) = (((a >> s) & 0xff) as f32, ((b >> s) & 0xff) as f32);
        ((x + (y - x) * t).round() as u32) << s
    };
    ch(16) | ch(8) | ch(0)
}

/// Win32 COLORREF value (0x00BBGGRR).
pub fn bgr(rgb: u32) -> u32 {
    ((rgb & 0xff) << 16) | (rgb & 0xff00) | ((rgb >> 16) & 0xff)
}

fn light(rgb: u32) -> bool {
    let (r, g, b) = ((rgb >> 16) & 0xff, (rgb >> 8) & 0xff, rgb & 0xff);
    r * 299 + g * 587 + b * 114 > 160_000
}

impl Theme {
    pub fn hover(&self) -> u32 {
        mix(self.title, self.fg, 0.14)
    }
    pub fn border(&self) -> u32 {
        // neo-brutalism draws its rules in solid black
        if self.brutal() { return 0x000000 }
        mix(self.bg, self.fg, 0.16)
    }
    pub fn dim(&self) -> u32 {
        mix(self.fg, self.bg, 0.35)
    }
    /// Square corners, thick black rules and hard shadows, whatever the corner setting says.
    pub fn brutal(&self) -> bool {
        self.name == "Neo-Brutalism"
    }
    /// Text color readable on the accent color.
    pub fn on_accent(&self) -> u32 {
        if light(self.accent) { 0x000000 } else { 0xFFFFFF }
    }
}

/// Sizes the exe icon and the taskbar-pin .ico carry.
pub const ICON_SIZES: [usize; 9] = [16, 20, 24, 32, 40, 48, 64, 128, 256];

/// One icon image as a 32-bit DIB: header, bottom-up BGRA rows, then an all-zero AND mask.
pub fn dib(px: &[u32], n: usize) -> Vec<u8> {
    let mut b = Vec::new();
    for v in [40u32, n as u32, 2 * n as u32] {
        b.extend(v.to_le_bytes());
    }
    b.extend(1u16.to_le_bytes()); // planes
    b.extend(32u16.to_le_bytes()); // bits per pixel
    b.extend([0u8; 24]); // BI_RGB, size, resolution, colours
    for row in px.chunks(n).rev() {
        row.iter().for_each(|p| b.extend(p.to_le_bytes()));
    }
    b.extend(vec![0u8; n.div_ceil(32) * 4 * n]);
    b
}

impl Theme {
    /// The logo as an .ico file: header, one 16-byte entry per size (256 written as 0), images.
    pub fn ico(&self) -> Vec<u8> {
        let imgs: Vec<Vec<u8>> = ICON_SIZES.iter().map(|&n| dib(&self.logo(n), n)).collect();
        let mut out = Vec::new();
        for v in [0u16, 1, imgs.len() as u16] {
            out.extend(v.to_le_bytes());
        }
        let mut at = 6 + 16 * imgs.len();
        for (&n, img) in ICON_SIZES.iter().zip(&imgs) {
            out.extend([n as u8, n as u8, 0, 0]);
            out.extend(1u16.to_le_bytes());
            out.extend(32u16.to_le_bytes());
            out.extend((img.len() as u32).to_le_bytes());
            out.extend((at as u32).to_le_bytes());
            at += img.len();
        }
        imgs.iter().for_each(|i| out.extend(i));
        out
    }

    /// App logo, n×n ARGB rows top-down on a clear background: a folder in the accent
    /// colour with a sheet peeking out, and a magnifier whose lens shows two lines.
    pub fn logo(&self, n: usize) -> Vec<u32> {
        let (back, ring) = (mix(self.accent, 0x000000, 0.25), mix(self.accent, 0xFFFFFF, 0.45));
        let (paper, line) = (mix(0xFFFFFF, self.accent, 0.08), mix(0xFFFFFF, 0x202020, 0.55));
        // (kind, params, colour) on a 32 grid, painted in order; kind 0 = rounded rect
        // (x0, y0, x1, y1, r), 1 = disc (cx, cy, r), 2 = capsule (ax, ay, bx, by, r).
        let shapes: [(u8, [f32; 5], u32); 9] = [
            (0, [2.0, 4.0, 12.0, 8.5, 1.5], back),
            (0, [2.0, 6.5, 30.0, 27.0, 2.5], back),
            (0, [5.5, 8.0, 26.5, 16.0, 1.0], paper),
            (0, [2.0, 11.5, 30.0, 27.0, 2.5], self.accent),
            (2, [25.5, 25.5, 29.8, 29.8, 2.0], ring),
            (1, [20.5, 20.5, 7.2, 0.0, 0.0], ring),
            (1, [20.5, 20.5, 5.3, 0.0, 0.0], paper),
            (0, [17.0, 18.3, 24.0, 19.6, 0.6], line),
            (0, [17.0, 21.4, 22.0, 22.7, 0.6], line),
        ];
        // at title-bar size the sheet and lens lines only add noise
        let shapes: Vec<_> = shapes.iter().enumerate().filter(|(i, _)| n > 20 || !matches!(i, 2 | 7 | 8)).map(|(_, s)| *s).collect();
        let inside = |x: f32, y: f32, kind: u8, p: &[f32; 5]| match kind {
            0 => {
                let [x0, y0, x1, y1, r] = *p;
                let dx = (x0 + r - x).max(x - (x1 - r)).max(0.0);
                let dy = (y0 + r - y).max(y - (y1 - r)).max(0.0);
                x >= x0 && x < x1 && y >= y0 && y < y1 && dx * dx + dy * dy <= r * r
            }
            1 => (x - p[0]).powi(2) + (y - p[1]).powi(2) <= p[2] * p[2],
            _ => {
                let [ax, ay, bx, by, r] = *p;
                let (vx, vy) = (bx - ax, by - ay);
                let t = (((x - ax) * vx + (y - ay) * vy) / (vx * vx + vy * vy)).clamp(0.0, 1.0);
                (x - ax - t * vx).powi(2) + (y - ay - t * vy).powi(2) <= r * r
            }
        };
        let (k, u) = (4, 32.0 / n as f32); // 4×4 samples per pixel
        let mut out = vec![0; n * n];
        for (i, px) in out.iter_mut().enumerate() {
            let (mut rgb, mut hits) = ([0.0f32; 3], 0);
            for sy in 0..k {
                for sx in 0..k {
                    let x = ((i % n) as f32 + (sx as f32 + 0.5) / k as f32) * u;
                    let y = ((i / n) as f32 + (sy as f32 + 0.5) / k as f32) * u;
                    if let Some(&(.., c)) = shapes.iter().rev().find(|(k, p, _)| inside(x, y, *k, p)) {
                        hits += 1;
                        for (j, v) in rgb.iter_mut().enumerate() {
                            *v += ((c >> (16 - 8 * j)) & 0xff) as f32;
                        }
                    }
                }
            }
            if hits > 0 {
                let ch = |j: usize| ((rgb[j] / hits as f32).round() as u32) << (16 - 8 * j);
                *px = ((hits * 255 / (k * k)) as u32) << 24 | ch(0) | ch(1) | ch(2);
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_unique_and_found() {
        for (i, t) in THEMES.iter().enumerate() {
            assert_eq!(by_name(t.name), i);
        }
        assert_eq!(by_name("nope"), 0);
    }

    #[test]
    fn color_math() {
        assert_eq!(bgr(0x0078D4), 0xD47800);
        assert_eq!(mix(0x000000, 0xFFFFFF, 0.5), 0x808080);
        assert_eq!(mix(0x102030, 0x102030, 0.3), 0x102030);
        assert_eq!(THEMES[9].on_accent(), 0x000000); // light blue accent
        assert_eq!(THEMES[0].on_accent(), 0xFFFFFF);
    }

    #[test]
    fn logo_has_folder_lens_and_clear_background() {
        let t = &THEMES[1];
        let px = t.logo(32);
        assert_eq!(px[0], 0); // transparent corner
        assert_eq!(px[2 * 32 + 16], 0); // nothing above the folder
        assert_eq!(px[22 * 32 + 4], 0xFF00_0000 | t.accent); // folder front
        assert_eq!(px[22 * 32 + 23], 0xFF00_0000 | mix(0xFFFFFF, t.accent, 0.08)); // lens
        assert_eq!(t.logo(16).len(), 256);
    }

    #[test]
    fn ico_entries_point_at_their_images() {
        let ico = THEMES[2].ico();
        let u32_at = |i: usize| u32::from_le_bytes(ico[i..i + 4].try_into().unwrap()) as usize;
        assert_eq!(&ico[..6], &[0, 0, 1, 0, 9, 0]);
        let mut at = 6 + 16 * 9;
        for (k, &n) in ICON_SIZES.iter().enumerate() {
            let e = 6 + 16 * k;
            assert_eq!(ico[e], n as u8);
            assert_eq!(u32_at(e + 12), at);
            assert_eq!(u32_at(at + 4), n); // DIB width
            at += u32_at(e + 8);
        }
        assert_eq!(at, ico.len());
    }

    #[test]
    fn dark_flag_matches_background() {
        for t in THEMES {
            assert_eq!(t.dark, !light(t.bg), "{}", t.name);
        }
    }
}
