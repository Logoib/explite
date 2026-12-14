//! Transitions drawn by the Windows compositor (DirectComposition), the way browsers animate:
//! pictures of the windows move on the GPU at the screen's refresh rate, while the real windows
//! take their final place once, underneath. Every call returns None or false on failure and the
//! caller then changes things without motion.

use crate::anim;
use std::cell::RefCell;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::DirectComposition::*;
use windows::Win32::Graphics::Dwm::{DWMWA_EXTENDED_FRAME_BOUNDS, DwmFlush, DwmGetWindowAttribute};
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::{IDXGIDevice, IDXGISurface};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Storage::Xps::{PRINT_WINDOW_FLAGS, PrintWindow};
use windows::Win32::UI::WindowsAndMessaging::GetWindowRect;
use windows::core::*;

struct Dev {
    _d3d: ID3D11Device,
    ctx: ID3D11DeviceContext,
    dc: IDCompositionDevice,
    /// (window, its target, the root visual drawn above its child windows)
    stages: Vec<(isize, IDCompositionTarget, IDCompositionVisual)>,
}

thread_local! {
    static DEV: RefCell<Option<Dev>> = const { RefCell::new(None) };
}

fn make_dev() -> Result<Dev> {
    unsafe {
        let (mut d3d, mut ctx) = (None, None);
        let mut r = Err(E_FAIL.into());
        // WARP draws on the CPU where there is no usable graphics driver (some remote sessions)
        for kind in [D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP] {
            r = D3D11CreateDevice(
                None,
                kind,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut d3d),
                None,
                Some(&mut ctx),
            );
            if r.is_ok() {
                break;
            }
        }
        r?;
        let (d3d, ctx) = (d3d.ok_or(Error::from(E_FAIL))?, ctx.ok_or(Error::from(E_FAIL))?);
        let dc: IDCompositionDevice = DCompositionCreateDevice(&d3d.cast::<IDXGIDevice>()?)?;
        Ok(Dev { _d3d: d3d, ctx, dc, stages: Vec::new() })
    }
}

fn with_dev<R>(f: impl FnOnce(&mut Dev) -> Result<R>) -> Option<R> {
    DEV.with_borrow_mut(|d| {
        if d.is_none() {
            *d = make_dev().ok();
        }
        let r = f(d.as_mut()?);
        if r.is_err() {
            // e.g. the graphics driver restarted: build a fresh device next time
            *d = None;
        }
        r.ok()
    })
}

/// A picture held by the compositor.
#[derive(Clone)]
pub struct Pic {
    surf: IDCompositionSurface,
    pub w: i32,
    pub h: i32,
}

/// Paints into a 32-bit top-down bitmap and returns its pixels (BGRA).
fn pixels(w: i32, h: i32, draw: impl FnOnce(HDC)) -> Option<Vec<u8>> {
    unsafe {
        let mem = CreateCompatibleDC(None);
        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut p = std::ptr::null_mut();
        let Ok(bmp) = CreateDIBSection(Some(mem), &bmi, DIB_RGB_COLORS, &mut p, None, 0) else {
            let _ = DeleteDC(mem);
            return None;
        };
        let old = SelectObject(mem, bmp.into());
        draw(mem);
        let _ = GdiFlush();
        let v = std::slice::from_raw_parts(p as *const u8, (w * h * 4) as usize).to_vec();
        SelectObject(mem, old);
        let _ = DeleteObject(bmp.into());
        let _ = DeleteDC(mem);
        Some(v)
    }
}

/// Uploads `w`×`h` pixels that start at `bits[0]`, rows `pitch` bytes apart.
fn upload(bits: &[u8], pitch: usize, w: i32, h: i32) -> Option<Pic> {
    if w <= 0 || h <= 0 || bits.len() < pitch * (h as usize - 1) + w as usize * 4 {
        return None;
    }
    with_dev(|d| unsafe {
        let surf = d.dc.CreateSurface(w as u32, h as u32, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_ALPHA_MODE_IGNORE)?;
        let mut off = POINT::default();
        let tex: ID3D11Texture2D = surf.BeginDraw::<IDXGISurface>(None, &mut off)?.cast()?;
        let b = D3D11_BOX {
            left: off.x as u32,
            top: off.y as u32,
            front: 0,
            right: (off.x + w) as u32,
            bottom: (off.y + h) as u32,
            back: 1,
        };
        d.ctx.UpdateSubresource(&tex, 0, Some(&b), bits.as_ptr() as _, pitch as u32, 0);
        surf.EndDraw()?;
        Ok(Pic { surf, w, h })
    })
}

/// Pixels of part of a window's client area as it is on screen now (child windows included).
pub struct Shot {
    bits: Vec<u8>,
    at: RECT,
}

pub fn shot(hwnd: HWND, r: RECT) -> Option<Shot> {
    let (w, h) = (r.right - r.left, r.bottom - r.top);
    if w <= 0 || h <= 0 {
        return None;
    }
    unsafe {
        let src = GetDC(Some(hwnd));
        let bits = pixels(w, h, |mem| {
            let _ = BitBlt(mem, 0, 0, w, h, Some(src), r.left, r.top, SRCCOPY);
        });
        ReleaseDC(Some(hwnd), src);
        Some(Shot { bits: bits?, at: r })
    }
}

impl Shot {
    /// The part of the shot inside `r` (same client coordinates as the shot), and where it sits.
    pub fn pic(&self, r: RECT) -> Option<(Pic, RECT)> {
        let a = self.at;
        let c = RECT { left: r.left.max(a.left), top: r.top.max(a.top), right: r.right.min(a.right), bottom: r.bottom.min(a.bottom) };
        let pitch = (a.right - a.left) as usize * 4;
        let start = (c.top - a.top) as usize * pitch + (c.left - a.left) as usize * 4;
        let pic = upload(self.bits.get(start..)?, pitch, c.right - c.left, c.bottom - c.top)?;
        Some((pic, c))
    }
}

/// A whole top-level window with its title bar, even while it is see-through, and where it is on
/// screen. Only the visible frame: the invisible resize borders around it would come out black.
pub fn grab_window(hwnd: HWND) -> Option<(Pic, RECT)> {
    let mut r = RECT::default();
    unsafe { GetWindowRect(hwnd, &mut r).ok()? };
    let (w, h) = (r.right - r.left, r.bottom - r.top);
    if w <= 0 || h <= 0 {
        return None;
    }
    let mut v = r;
    unsafe {
        let _ = DwmGetWindowAttribute(hwnd, DWMWA_EXTENDED_FRAME_BOUNDS, &mut v as *mut _ as _, size_of::<RECT>() as u32);
    }
    let v = RECT { left: v.left.max(r.left), top: v.top.max(r.top), right: v.right.min(r.right), bottom: v.bottom.min(r.bottom) };
    // PW_RENDERFULLCONTENT: what the compositor shows, not what WM_PRINT would draw
    let bits = pixels(w, h, |mem| unsafe {
        let _ = PrintWindow(hwnd, mem, PRINT_WINDOW_FLAGS(2));
    })?;
    let start = (v.top - r.top) as usize * w as usize * 4 + (v.left - r.left) as usize * 4;
    Some((upload(bits.get(start..)?, w as usize * 4, v.right - v.left, v.bottom - v.top)?, v))
}

/// One flat colour (0xRRGGBB), stretched over whatever rectangle it is given.
pub fn solid(rgb: u32) -> Option<Pic> {
    upload(&[rgb as u8, (rgb >> 8) as u8, (rgb >> 16) as u8, 255], 4, 1, 1)
}

/// A picture on its way from `from` to `to` (client pixels of the stage window).
/// `scale` stretches the picture to the rectangle; otherwise it stays full size with its top-left
/// corner at the rectangle's and is cut off at the rectangle's edges.
pub struct Layer {
    pub pic: Pic,
    pub from: RECT,
    pub to: RECT,
    pub fade: (f32, f32),
    pub scale: bool,
}

impl Layer {
    pub fn still(pic: Pic, at: RECT) -> Layer {
        Layer { pic, from: at, to: at, fade: (1.0, 1.0), scale: false }
    }
}

fn curve(d: &Dev, a: f32, b: f32) -> Result<IDCompositionAnimation> {
    unsafe {
        let c = d.dc.CreateAnimation()?;
        for (at, k) in anim::pieces(a, b) {
            c.AddCubic(at, k[0], k[1], k[2], k[3])?;
        }
        c.End((anim::MS / 1000.0) as f64, b)?;
        Ok(c)
    }
}

/// Sets an animatable property: a fixed value when it does not change, the curve otherwise.
macro_rules! prop {
    ($d:expr, $obj:expr, $anim:ident, $fixed:ident, $a:expr, $b:expr) => {{
        let (a, b) = ($a as f32, $b as f32);
        if (a - b).abs() < 1e-4 { $obj.$fixed(b)? } else { $obj.$anim(&curve($d, a, b)?)? }
    }};
}

fn visual(d: &Dev, l: &Layer) -> Result<IDCompositionVisual> {
    let size = |r: RECT| ((r.right - r.left) as f32, (r.bottom - r.top) as f32);
    let ((w0, h0), (w1, h1)) = (size(l.from), size(l.to));
    unsafe {
        let v = d.dc.CreateVisual()?;
        v.SetContent(&l.pic.surf)?;
        if l.scale {
            let (pw, ph) = (l.pic.w as f32, l.pic.h as f32);
            let mode = if l.pic.w == 1 { DCOMPOSITION_BITMAP_INTERPOLATION_MODE_NEAREST_NEIGHBOR } else { DCOMPOSITION_BITMAP_INTERPOLATION_MODE_LINEAR };
            v.SetBitmapInterpolationMode(mode)?;
            let s = d.dc.CreateScaleTransform()?;
            prop!(d, s, SetScaleX, SetScaleX2, w0 / pw, w1 / pw);
            prop!(d, s, SetScaleY, SetScaleY2, h0 / ph, h1 / ph);
            let t = d.dc.CreateTranslateTransform()?;
            prop!(d, t, SetOffsetX, SetOffsetX2, l.from.left, l.to.left);
            prop!(d, t, SetOffsetY, SetOffsetY2, l.from.top, l.to.top);
            // scale first, then move: the group applies its members in order
            let g = d.dc.CreateTransformGroup(&[Some(s.cast()?), Some(t.cast()?)])?;
            v.SetTransform(&g)?;
        } else {
            prop!(d, v, SetOffsetX, SetOffsetX2, l.from.left, l.to.left);
            prop!(d, v, SetOffsetY, SetOffsetY2, l.from.top, l.to.top);
            let c = d.dc.CreateRectangleClip()?;
            c.SetLeft2(0.0)?;
            c.SetTop2(0.0)?;
            prop!(d, c, SetRight, SetRight2, w0, w1);
            prop!(d, c, SetBottom, SetBottom2, h0, h1);
            v.SetClip(&c)?;
        }
        if l.fade != (1.0, 1.0) {
            let e = d.dc.CreateEffectGroup()?;
            prop!(d, e, SetOpacity, SetOpacity2, l.fade.0, l.fade.1);
            v.SetEffect(&e)?;
        }
        Ok(v)
    }
}

fn root(d: &mut Dev, hwnd: HWND) -> Result<IDCompositionVisual> {
    if let Some(s) = d.stages.iter().find(|s| s.0 == hwnd.0 as isize) {
        return Ok(s.2.clone());
    }
    unsafe {
        // topmost: drawn above the window's child windows
        let target = d.dc.CreateTargetForHwnd(hwnd, true)?;
        let root = d.dc.CreateVisual()?;
        target.SetRoot(&root)?;
        d.stages.push((hwnd.0 as isize, target, root.clone()));
        Ok(root)
    }
}

/// Shows `layers` over `hwnd` (first one at the back), replacing what was there; their motion starts now.
pub fn show(hwnd: HWND, layers: &[Layer]) -> bool {
    with_dev(|d| unsafe {
        let root = root(d, hwnd)?;
        root.RemoveAllVisuals()?;
        let mut below: Option<IDCompositionVisual> = None;
        for l in layers {
            let v = visual(d, l)?;
            match &below {
                Some(b) => root.AddVisual(&v, true, b)?,
                None => root.AddVisual(&v, false, None)?,
            }
            below = Some(v);
        }
        d.dc.Commit()
    })
    .is_some()
}

/// Waits until what was last shown is on screen, so windows can change underneath unseen.
pub fn sync() {
    with_dev(|d| unsafe {
        d.dc.WaitForCommitCompletion()?;
        DwmFlush()
    });
}

/// Takes the layers away; the real windows show again.
pub fn clear(hwnd: HWND) {
    DEV.with_borrow(|d| {
        let Some(d) = d else { return };
        if let Some(s) = d.stages.iter().find(|s| s.0 == hwnd.0 as isize) {
            unsafe {
                let _ = s.2.RemoveAllVisuals();
                let _ = d.dc.Commit();
            }
        }
    });
}

/// Releases the compositor before the program ends; left to thread teardown the release can hang the exit.
pub fn shutdown() {
    DEV.take();
}

/// Lets go of a stage whose window is being destroyed.
pub fn forget(hwnd: HWND) {
    DEV.with_borrow_mut(|d| {
        if let Some(d) = d {
            d.stages.retain(|s| s.0 != hwnd.0 as isize);
            unsafe {
                let _ = d.dc.Commit();
            }
        }
    });
}
