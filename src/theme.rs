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
pub const THEMES: [Theme; 12] = [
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
        mix(self.bg, self.fg, 0.16)
    }
    pub fn dim(&self) -> u32 {
        mix(self.fg, self.bg, 0.35)
    }
    /// Text color readable on the accent color.
    pub fn on_accent(&self) -> u32 {
        if light(self.accent) { 0x000000 } else { 0xFFFFFF }
    }
}

impl Theme {
    /// App logo, n×n ARGB rows top-down: a folder in the accent colour holding a
    /// two-pane card in the background colour, back flap shaded toward fg.
    pub fn logo(&self, n: usize) -> Vec<u32> {
        let (back, front, card) = (mix(self.accent, self.fg, 0.35), self.accent, self.bg);
        // (x0, y0, x1, y1, corner radius, colour) on a 32 grid, painted in order.
        let shapes = [
            (3.0, 6.0, 14.0, 12.0, 2.0, back),
            (3.0, 9.0, 29.0, 27.0, 2.5, back),
            (3.0, 13.0, 29.0, 27.0, 2.5, front),
            (14.0, 16.0, 27.0, 25.0, 1.5, card),
            (19.75, 16.0, 21.25, 25.0, 0.0, back),
        ];
        let (k, u) = (4, 32.0 / n as f32); // 4×4 samples per pixel
        let mut out = vec![0; n * n];
        for (i, px) in out.iter_mut().enumerate() {
            let (mut rgb, mut hits) = ([0.0f32; 3], 0);
            for sy in 0..k {
                for sx in 0..k {
                    let x = ((i % n) as f32 + (sx as f32 + 0.5) / k as f32) * u;
                    let y = ((i / n) as f32 + (sy as f32 + 0.5) / k as f32) * u;
                    let inside = |&&(x0, y0, x1, y1, r, _): &&(f32, f32, f32, f32, f32, u32)| {
                        let dx = (x0 + r - x).max(x - (x1 - r)).max(0.0);
                        let dy = (y0 + r - y).max(y - (y1 - r)).max(0.0);
                        x >= x0 && x < x1 && y >= y0 && y < y1 && dx * dx + dy * dy <= r * r
                    };
                    if let Some(&(.., c)) = shapes.iter().rev().find(inside) {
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
    fn logo_has_folder_card_and_clear_corners() {
        let t = &THEMES[0];
        let px = t.logo(32);
        assert_eq!(px[0], 0); // transparent corner
        assert_eq!(px[20 * 32 + 6], 0xFF00_0000 | t.accent); // folder front
        assert_eq!(px[22 * 32 + 16], 0xFF00_0000 | t.bg); // card
        assert_eq!(t.logo(16).len(), 256);
    }

    #[test]
    fn dark_flag_matches_background() {
        for t in THEMES {
            assert_eq!(t.dark, !light(t.bg), "{}", t.name);
        }
    }
}
