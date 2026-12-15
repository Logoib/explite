// The app logo the window draws at run time, also rendered here as the exe's file icon.
#[allow(dead_code)]
#[path = "src/theme.rs"]
mod theme;

fn main() {
    // Common Controls v6 so the hosted shell views get current visual styles.
    println!("cargo:rustc-link-arg-bins=/MANIFEST:EMBED");
    println!("cargo:rustc-link-arg-bins=/MANIFESTDEPENDENCY:type='win32' name='Microsoft.Windows.Common-Controls' version='6.0.0.0' processorArchitecture='*' publicKeyToken='6595b64144ccf1df' language='*'");
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=src/theme.rs");
    // link.exe takes a compiled .res directly, so no rc.exe or resource crate is needed.
    let res = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap()).join("icon.res");
    std::fs::write(&res, icon_res(&theme::THEMES[0])).unwrap();
    println!("cargo:rustc-link-arg-bins={}", res.display());
}

/// A .res file: the empty lead entry, one RT_ICON per size, then the RT_GROUP_ICON listing them as icon 1.
fn icon_res(t: &theme::Theme) -> Vec<u8> {
    fn entry(out: &mut Vec<u8>, kind: u16, id: u16, flags: u16, data: &[u8]) {
        out.extend((data.len() as u32).to_le_bytes());
        out.extend(32u32.to_le_bytes()); // header size
        for v in [0xFFFF, kind, 0xFFFF, id] {
            out.extend(v.to_le_bytes());
        }
        out.extend(0u32.to_le_bytes()); // data version
        out.extend(flags.to_le_bytes());
        out.extend(if data.is_empty() { 0u16 } else { 0x0409 }.to_le_bytes());
        out.extend([0u8; 8]); // version, characteristics
        out.extend(data);
        out.resize(out.len().next_multiple_of(4), 0);
    }
    let mut out = Vec::new();
    entry(&mut out, 0, 0, 0, &[]);
    let sizes = theme::ICON_SIZES;
    let mut group = Vec::new();
    for v in [0u16, 1, sizes.len() as u16] {
        group.extend(v.to_le_bytes());
    }
    for (i, &n) in sizes.iter().enumerate() {
        let img = theme::dib(&t.logo(n), n);
        entry(&mut out, 3, i as u16 + 1, 0x1010, &img);
        group.extend([n as u8, n as u8, 0, 0]); // 256 is written as 0
        group.extend(1u16.to_le_bytes());
        group.extend(32u16.to_le_bytes());
        group.extend((img.len() as u32).to_le_bytes());
        group.extend((i as u16 + 1).to_le_bytes());
    }
    entry(&mut out, 14, 1, 0x1030, &group);
    out
}
