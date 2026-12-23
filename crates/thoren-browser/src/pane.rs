//! The pane of a glass theme. The window paints it once, under every page, so the tab strip, the
//! sidebars and the new tab page share one sheet of tinted glass with no seams or borders. Windows
//! blurs what is behind the window (or, with the blur off, shows it sharp), and this paints the
//! tint over that. For other themes it paints their own colour, fully solid: an ordinary brush
//! leaves the pixels see-through to Windows, which showed the desktop after a glass theme.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};

use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DwmEnableBlurBehindWindow, DwmExtendFrameIntoClientArea, DwmSetWindowAttribute, DWMSBT_AUTO, DWMSBT_NONE, DWMSBT_TRANSIENTWINDOW, DWMWA_BORDER_COLOR, DWMWA_SYSTEMBACKDROP_TYPE, DWMWA_USE_IMMERSIVE_DARK_MODE, DWM_BB_BLURREGION, DWM_BB_ENABLE, DWM_BLURBEHIND};
use windows::Win32::Graphics::Gdi::{BitBlt, CreateCompatibleDC, CreateDIBSection, CreateRectRgn, CreateSolidBrush, DeleteDC, DeleteObject, GetDC, GetStockObject, InvalidateRect, ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, BLACK_BRUSH, DIB_RGB_COLORS, HBRUSH, HDC, SRCCOPY};
use windows::Win32::UI::Controls::MARGINS;
use windows::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::{DefWindowProcW, GetClientRect, GetForegroundWindow, IsZoomed, SetClassLongPtrW, SetWindowPos, GCLP_HBRBACKGROUND, NCCALCSIZE_PARAMS, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, WM_ERASEBKGND, WM_NCACTIVATE, WM_NCCALCSIZE, WM_NCDESTROY};

/// Whether this Windows can put glass behind a window (Windows 11 can; learnt on the first try).
static SUPPORTED: AtomicBool = AtomicBool::new(false);

/// What one window paints behind its pages.
#[derive(Clone, Copy, Default)]
struct Glass {
    /// What is painted behind the pages as 0xAARRGGBB, not yet premultiplied: the glass, or for
    /// other themes their own colour, solid. 0 before the window is first set up.
    pane: u32,
    /// Pearl's soft shimmer across the pane.
    shimmer: bool,
    /// Whether Windows really made the window see-through (Windows 10 cannot).
    clear: bool,
    /// Whether it stays see-through while another window is in front. Windows would make it solid.
    keep: bool,
}

thread_local! {
    /// Each window's glass. Windows are only touched on the main thread.
    static GLASS: RefCell<HashMap<isize, Glass>> = RefCell::new(HashMap::new());
}

fn glass(hwnd: HWND) -> Glass {
    GLASS.with_borrow(|all| all.get(&(hwnd.0 as isize)).copied().unwrap_or_default())
}

fn set_glass(hwnd: HWND, change: impl FnOnce(&mut Glass)) {
    GLASS.with_borrow_mut(|all| change(all.entry(hwnd.0 as isize).or_default()));
}

/// What the window looks like behind the pages.
#[derive(Clone, Copy, PartialEq, Default)]
pub struct Look {
    /// The theme's background colour.
    pub solid: (u8, u8, u8),
    pub light: bool,
    /// A glass theme's pane: red, green, blue and how solid it is. None for other themes.
    pub pane: Option<(u8, u8, u8, u8)>,
    pub shimmer: bool,
    /// Windows blurs what is behind the window.
    pub blur: bool,
    /// The blur stays while another window is in front.
    pub keep: bool,
}

impl Look {
    /// Whether only the pane's colour differs: then the window need only be painted again.
    pub fn same_but_colour(&self, other: &Look) -> bool {
        self.pane.is_some() && other.pane.is_some() && (self.solid, self.light, self.shimmer, self.blur, self.keep) == (other.solid, other.light, other.shimmer, other.blur, other.keep)
    }
}

/// A new pane colour, painted at once, with nothing else about the window touched.
pub fn recolour(hwnd: HWND, look: &Look) {
    if !glass(hwnd).clear {
        return;
    }
    set_glass(hwnd, |g| g.pane = packed(look.pane));
    unsafe {
        let dc = GetDC(Some(hwnd));
        if !dc.is_invalid() {
            paint(dc, hwnd);
            ReleaseDC(Some(hwnd), dc);
        }
    }
}

/// Red, green, blue and solidity as one 0xAARRGGBB number; 0 for none.
fn packed(pane: Option<(u8, u8, u8, u8)>) -> u32 {
    pane.map_or(0, |(r, g, b, a)| (a as u32) << 24 | (r as u32) << 16 | (g as u32) << 8 | b as u32)
}

pub fn supported() -> bool {
    SUPPORTED.load(Ordering::Relaxed)
}

/// Sets the window up for a theme. Glass needs Windows 11; on older Windows the window stays solid.
pub fn style(hwnd: HWND, look: &Look) {
    let (r, g, b) = look.solid;
    let color = r as u32 | (g as u32) << 8 | (b as u32) << 16;
    let dark: i32 = if look.light { 0 } else { 1 };
    unsafe {
        let _ = SetWindowSubclass(hwnd, Some(erase), 2, 0);
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, &dark as *const _ as _, 4);
        let glass = look.pane.is_some();
        let backdrop = match (glass, look.blur) {
            (true, true) => DWMSBT_TRANSIENTWINDOW,
            (true, false) => DWMSBT_NONE,
            _ => DWMSBT_AUTO,
        };
        let can = DwmSetWindowAttribute(hwnd, DWMWA_SYSTEMBACKDROP_TYPE, &backdrop as *const _ as _, 4).is_ok();
        SUPPORTED.store(can, Ordering::Relaxed);
        let clear = can && glass;
        set_glass(hwnd, |g| (g.clear, g.keep) = (clear, look.keep));
        // A glass window has no outline; the others have a thin one in their own colour.
        const NO_BORDER: u32 = 0xFFFF_FFFE;
        let border = if clear { NO_BORDER } else { color };
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_BORDER_COLOR, &border as *const _ as _, 4);
        // The frame is stretched from the side, never from the top: from the top, Windows would draw
        // its own minimize and close buttons behind Thoren's.
        let side = if clear && look.blur { 32_000 } else { 0 };
        let _ = DwmExtendFrameIntoClientArea(hwnd, &MARGINS { cxLeftWidth: side, cxRightWidth: 0, cyTopHeight: 0, cyBottomHeight: 0 });
        // Without the blur: an empty blur region lets the pane's own transparency through, sharp.
        let region = CreateRectRgn(0, 0, -1, -1);
        let sharp = DWM_BLURBEHIND { dwFlags: DWM_BB_ENABLE | DWM_BB_BLURREGION, fEnable: (clear && !look.blur).into(), hRgnBlur: region, fTransitionOnMaximized: false.into() };
        let _ = DwmEnableBlurBehindWindow(hwnd, &sharp);
        let _ = DeleteObject(region.into());
        // Painted by `erase` for every theme. Left to the class's brush (shared by every window),
        // the space around the pages stayed see-through after a glass theme.
        let own = if clear { look.pane } else { Some((r, g, b, 255)) };
        set_glass(hwnd, |glass| (glass.pane, glass.shimmer) = (packed(own), look.shimmer && clear));
        let brush = if clear { HBRUSH(GetStockObject(BLACK_BRUSH).0) } else { CreateSolidBrush(COLORREF(color)) };
        SetClassLongPtrW(hwnd, GCLP_HBRBACKGROUND, brush.0 as isize);
        // Measured again, so the strip along the top goes to the page (see `erase`).
        let _ = SetWindowPos(hwnd, None, 0, 0, 0, 0, SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
        // Drawn as it should look right away, not only after the next switch of windows.
        if clear {
            let active = look.keep || GetForegroundWindow() == hwnd;
            DefWindowProcW(hwnd, WM_NCACTIVATE, WPARAM(usize::from(active)), LPARAM(-1));
        }
        let _ = InvalidateRect(Some(hwnd), None, true);
    }
}

/// The pages moved: what they uncovered is painted again.
pub fn repaint(hwnd: HWND) {
    if glass(hwnd).pane != 0 {
        unsafe {
            let _ = InvalidateRect(Some(hwnd), None, true);
        }
    }
}

unsafe extern "system" fn erase(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM, id: usize, _data: usize) -> LRESULT {
    unsafe {
        if msg == WM_NCDESTROY {
            GLASS.with_borrow_mut(|all| all.remove(&(hwnd.0 as isize)));
            let _ = RemoveWindowSubclass(hwnd, Some(erase), id);
        }
        if msg == WM_NCACTIVATE && wparam.0 == 0 && glass(hwnd).clear && glass(hwnd).keep {
            // The program hears that another window has the focus; Windows is then told to go on
            // drawing this one as it was, see-through and blurred.
            let result = DefSubclassProc(hwnd, msg, wparam, lparam);
            DefWindowProcW(hwnd, WM_NCACTIVATE, WPARAM(1), LPARAM(-1));
            return result;
        }
        if msg == WM_NCCALCSIZE {
            // A window without a title bar keeps a one pixel strip along its top, which Windows paints
            // in the accent colour. Thoren takes that strip too.
            let rect = if wparam.0 != 0 { &mut (*(lparam.0 as *mut NCCALCSIZE_PARAMS)).rgrc[0] } else { &mut *(lparam.0 as *mut RECT) };
            let top = rect.top;
            let result = DefSubclassProc(hwnd, msg, wparam, lparam);
            if !IsZoomed(hwnd).as_bool() {
                rect.top = top;
            }
            return result;
        }
        if msg == WM_ERASEBKGND && glass(hwnd).pane != 0 && paint(HDC(wparam.0 as *mut _), hwnd) {
            return LRESULT(1);
        }
        DefSubclassProc(hwnd, msg, wparam, lparam)
    }
}

/// Copies the pane, with its transparency, over the whole window.
unsafe fn paint(dc: HDC, hwnd: HWND) -> bool {
    unsafe {
        let mut area = RECT::default();
        if GetClientRect(hwnd, &mut area).is_err() {
            return false;
        }
        let (w, h) = (area.right.max(1), area.bottom.max(1));
        let Glass { pane, shimmer, .. } = glass(hwnd);
        // A plain pane is one narrow strip repeated; the shimmer is drawn at the window's size.
        let (tw, th) = if shimmer { (w, h) } else { (256, h) };
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER { biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32, biWidth: tw, biHeight: -th, biPlanes: 1, biBitCount: 32, biCompression: BI_RGB.0, ..Default::default() },
            ..Default::default()
        };
        let mut bits = std::ptr::null_mut();
        let Ok(bitmap) = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0) else { return false };
        if bits.is_null() {
            let _ = DeleteObject(bitmap.into());
            return false;
        }
        let pixels = std::slice::from_raw_parts_mut(bits.cast::<u32>(), tw as usize * th as usize);
        fill(pixels, tw as usize, pane, shimmer);
        let memory = CreateCompatibleDC(Some(dc));
        let before = SelectObject(memory, bitmap.into());
        for y in (0..h).step_by(th as usize) {
            for x in (0..w).step_by(tw as usize) {
                let _ = BitBlt(dc, x, y, tw, th, Some(memory), 0, 0, SRCCOPY);
            }
        }
        SelectObject(memory, before);
        let _ = DeleteDC(memory);
        let _ = DeleteObject(bitmap.into());
        true
    }
}

/// A pattern too fine to see (an 8 by 8 ordered dither). A tint is painted in whole shades, and
/// a slow change from one shade to the next shows as stripes; mixing the two by this pattern
/// turns the step into an even blend.
const DITHER: [u8; 64] = [
    0, 32, 8, 40, 2, 34, 10, 42, 48, 16, 56, 24, 50, 18, 58, 26, 12, 44, 4, 36, 14, 46, 6, 38, 60, 28, 52, 20, 62, 30, 54, 22,
    3, 35, 11, 43, 1, 33, 9, 41, 51, 19, 59, 27, 49, 17, 57, 25, 15, 47, 7, 39, 13, 45, 5, 37, 63, 31, 55, 23, 61, 29, 53, 21,
];
/// How far down the extra tint along the top eases away.
const DEPTH: usize = 260;

/// How solid a row of the plain pane is: a touch more along the top, where the tabs and address
/// bar are, easing into the pane below.
fn solidity(a: u32, y: usize) -> f32 {
    if a == 0 || a >= 250 || y >= DEPTH {
        return a as f32;
    }
    let k = 1.0 - y as f32 / DEPTH as f32;
    a as f32 + 30.min(255 - a) as f32 * k * k
}

/// The pixel at (x, y): a colour at a solidity, premultiplied, with the two nearest shades mixed.
fn pixel(colour: [f32; 3], solid: f32, x: usize, y: usize) -> u32 {
    let t = (DITHER[(y % 8) * 8 + x % 8] as f32 + 0.5) / 64.0;
    // No colour can come out stronger than the pixel is solid: each is at most `solid` before `t`.
    let by = |c: f32| (c * solid / 255.0 + t) as u32;
    ((solid + t) as u32) << 24 | by(colour[0]) << 16 | by(colour[1]) << 8 | by(colour[2])
}

/// Pearl's colours, from one corner to the other.
const PEARL: [(u32, u32, u32); 4] = [(244, 196, 226), (192, 222, 255), (200, 240, 226), (228, 212, 255)];

/// The pane's colour everywhere, or with a soft pearl shimmer running across it.
fn fill(pixels: &mut [u32], width: usize, pane: u32, shimmer: bool) {
    let width = width.max(1);
    let a = pane >> 24;
    let base = [(pane >> 16 & 255) as f32, (pane >> 8 & 255) as f32, (pane & 255) as f32];
    if !shimmer {
        for (y, row) in pixels.chunks_mut(width).enumerate() {
            let solid = solidity(a, y);
            // The pattern repeats every eight pixels, so eight are worked out and copied along.
            let eight: [u32; 8] = std::array::from_fn(|x| pixel(base, solid, x, y));
            for chunk in row.chunks_mut(8) {
                chunk.copy_from_slice(&eight[..chunk.len()]);
            }
        }
        return;
    }
    // A third of the way from the pane's own colour towards the pearl colour at that point.
    let shades: Vec<[f32; 3]> = (0..768)
        .map(|i| {
            let (at, part) = (i / 256, (i % 256) as u32);
            let (from, to) = (PEARL[at], PEARL[at + 1]);
            let pearl = [from.0 * (255 - part) + to.0 * part, from.1 * (255 - part) + to.1 * part, from.2 * (255 - part) + to.2 * part];
            std::array::from_fn(|k| (base[k] * 2.0 + pearl[k] as f32 / 255.0) / 3.0)
        })
        .collect();
    let height = pixels.len() / width;
    for (y, row) in pixels.chunks_mut(width).enumerate() {
        for (x, out) in row.iter_mut().enumerate() {
            let at = x * 500 / width + y * 267 / height.max(1);
            *out = pixel(shades[at.min(767)], a as f32, x, y);
        }
    }
}

#[cfg(test)]
mod tests {
    fn premultiplied(p: u32) -> bool {
        (p >> 16 & 255).max(p >> 8 & 255).max(p & 255) <= p >> 24
    }

    #[test]
    fn the_pane_has_no_stripes_and_the_shimmer_keeps_its_transparency() {
        let (width, height) = (16, 600);
        let mut pane = vec![0; width * height];
        super::fill(&mut pane, width, 0x7F10_2030, false);
        assert!(pane.iter().all(|p| premultiplied(*p)));
        // Below the top the pane is one solidity, and its colours are within one shade of each other.
        let below = &pane[super::DEPTH * width..];
        assert!(below.iter().all(|p| *p >> 24 == 0x7F));
        assert!(below.iter().all(|p| (7..=8).contains(&(p >> 16 & 255)) && (23..=24).contains(&(p & 255))));
        assert!(pane[0] >> 24 > 0x7F, "more solid along the top");
        // No stripes: the average solidity falls smoothly, never by a whole shade from one band of
        // eight rows to the next.
        let mean = |band: usize| pane[band * 8 * width..(band + 1) * 8 * width].iter().map(|p| (p >> 24) as f32).sum::<f32>() / (8 * width) as f32;
        let means: Vec<f32> = (0..40).map(mean).collect();
        assert!(means.windows(2).all(|w| w[1] <= w[0] + 0.01 && w[0] - w[1] < 2.5), "{means:?}");
        let mut pearl = vec![0; 64 * 64];
        super::fill(&mut pearl, 64, 0x7FE0_E0F0, true);
        assert!(pearl.iter().all(|p| *p >> 24 == 0x7F && premultiplied(*p)), "the transparency is the pane's");
        assert_ne!(pearl[0], pearl[64 * 64 - 1], "it runs from one colour to another");
    }
}
