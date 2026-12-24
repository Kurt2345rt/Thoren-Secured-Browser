//! The window a click shows at once, while the page engine loads behind it.
//!
//! Windows Defender checks the engine file (libcef.dll, about 300 MB) before the program may load
//! it. After an update of Thoren or of Defender that takes several seconds, and nothing showed on
//! screen meanwhile. The engine is loaded only when it is first used (build.rs), so this window is
//! up first. It is on a thread of its own, so it keeps moving while the engine is checked.

use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::{mpsc, OnceLock};
use std::time::{Duration, Instant};

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, CreateSolidBrush, DeleteDC, DeleteObject, EndPaint, FillRect, GetDC,
    GetMonitorInfoW, MonitorFromPoint, ReleaseDC, SelectObject, UpdateWindow, HDC, MONITORINFO, MONITOR_DEFAULTTOPRIMARY, PAINTSTRUCT, SRCCOPY,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{GetDpiForWindow, SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2};
use windows::Win32::UI::WindowsAndMessaging::{
    AnimateWindow, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, DrawIconEx, GetClientRect, GetForegroundWindow, GetMessageW, LoadCursorW, LoadImageW,
    PostMessageW, PostQuitMessage, RegisterClassExW, SetForegroundWindow, SetTimer, ShowWindow, TranslateMessage, AW_BLEND, AW_HIDE, DI_NORMAL, HICON,
    IDC_ARROW, IMAGE_ICON, LR_DEFAULTCOLOR, MSG, SW_SHOW, WM_CLOSE, WM_DESTROY, WM_ERASEBKGND, WM_PAINT, WM_TIMER, WNDCLASSEXW, WS_EX_APPWINDOW, WS_POPUP,
};

/// The colours of whoever browsed here last, and whether they have animations on.
#[derive(Clone, Copy)]
pub struct Look {
    pub back: (u8, u8, u8),
    pub accent: (u8, u8, u8),
    pub animations: bool,
}

/// A start quicker than this never shows the moving line.
const LINE_AFTER: Duration = Duration::from_millis(600);
/// One pass of the line.
const PASS_MS: u128 = 1100;

static WINDOW: AtomicIsize = AtomicIsize::new(0);
static LOGO: AtomicIsize = AtomicIsize::new(0);
static LOOK: OnceLock<Look> = OnceLock::new();
static SINCE: OnceLock<Instant> = OnceLock::new();

/// Puts the window up, and returns once it is on screen.
pub fn show(look: Look) {
    let _ = LOOK.set(look);
    let _ = SINCE.set(Instant::now());
    let (shown, wait) = mpsc::channel();
    std::thread::spawn(move || run(shown));
    let _ = wait.recv_timeout(Duration::from_millis(500));
}

/// Like `close`, and first gives the keyboard to `next` if this window still has it, so that the
/// window taking over is the one typed into, however Windows stacked the two.
pub fn hand_over(next: HWND) {
    let window = WINDOW.load(Ordering::Acquire);
    if window != 0 && unsafe { GetForegroundWindow() }.0 as isize == window {
        unsafe {
            let _ = SetForegroundWindow(next);
        }
    }
    close();
}

/// Fades it away. Does nothing when there is none.
pub fn close() {
    let window = WINDOW.swap(0, Ordering::AcqRel);
    if window != 0 {
        unsafe {
            let _ = PostMessageW(Some(HWND(window as *mut _)), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
    }
}

fn run(shown: mpsc::Sender<()>) {
    unsafe {
        // The same as the window library asks for later; it must come before the first window.
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let Ok(program) = GetModuleHandleW(None) else { return };
        let class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(procedure),
            hInstance: program.into(),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            lpszClassName: w!("ThorenSplash"),
            ..Default::default()
        };
        RegisterClassExW(&class);
        // Where the browser's own window opens: the whole of the main screen, above the taskbar.
        let mut screen = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY), &mut screen);
        let area = screen.rcWork;
        let made = CreateWindowExW(WS_EX_APPWINDOW, w!("ThorenSplash"), w!("Thoren Browser"), WS_POPUP, area.left, area.top, area.right - area.left, area.bottom - area.top, None, None, Some(program.into()), None);
        let Ok(window) = made else { return };
        let side = scaled(window, 96);
        // 1: the number build.rs gives the logo (package.ps1 copies it into the program).
        if let Ok(logo) = LoadImageW(Some(program.into()), PCWSTR(1 as *const u16), IMAGE_ICON, side, side, LR_DEFAULTCOLOR) {
            LOGO.store(logo.0 as isize, Ordering::Relaxed);
        }
        crate::set_logo(window);
        WINDOW.store(window.0 as isize, Ordering::Release);
        let _ = ShowWindow(window, SW_SHOW);
        let _ = SetForegroundWindow(window);
        let _ = UpdateWindow(window);
        SetTimer(Some(window), 1, 16, None);
        let _ = shown.send(());
        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
}

unsafe extern "system" fn procedure(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match message {
        WM_PAINT => {
            let mut paint = PAINTSTRUCT::default();
            let dc = BeginPaint(window, &mut paint);
            // Into a picture first: the window never shows the colour without the logo on it.
            let mut client = RECT::default();
            let _ = GetClientRect(window, &mut client);
            let memory = CreateCompatibleDC(Some(dc));
            let picture = CreateCompatibleBitmap(dc, client.right, client.bottom);
            let before = SelectObject(memory, picture.into());
            draw(window, memory);
            let _ = BitBlt(dc, 0, 0, client.right, client.bottom, Some(memory), 0, 0, SRCCOPY);
            SelectObject(memory, before);
            let _ = DeleteObject(picture.into());
            let _ = DeleteDC(memory);
            let _ = EndPaint(window, &paint);
            LRESULT(0)
        }
        WM_ERASEBKGND => LRESULT(1),
        WM_TIMER => {
            if line_shows() {
                let dc = GetDC(Some(window));
                draw_line(window, dc);
                ReleaseDC(Some(window), dc);
            }
            LRESULT(0)
        }
        WM_CLOSE => {
            let _ = AnimateWindow(window, 160, AW_BLEND | AW_HIDE);
            let _ = DestroyWindow(window);
            LRESULT(0)
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(window, message, wparam, lparam),
    }
}

/// The whole window: the colour, the logo in the middle, and the line under it once it shows.
unsafe fn draw(window: HWND, dc: HDC) {
    let Some(look) = LOOK.get() else { return };
    let mut client = RECT::default();
    let _ = GetClientRect(window, &mut client);
    fill(dc, &client, look.back);
    let logo = LOGO.load(Ordering::Relaxed);
    if logo != 0 {
        let side = scaled(window, 96);
        let _ = DrawIconEx(dc, (client.right - side) / 2, (client.bottom - side) / 2 - scaled(window, 12), HICON(logo as *mut _), side, side, 0, None, DI_NORMAL);
    }
    if line_shows() {
        draw_line(window, dc);
    }
}

fn line_shows() -> bool {
    LOOK.get().is_some_and(|l| l.animations) && SINCE.get().is_some_and(|s| s.elapsed() >= LINE_AFTER)
}

/// The thin line that moves while the engine loads. Drawn into a picture first, so it does not flicker.
unsafe fn draw_line(window: HWND, dc: HDC) {
    let (Some(look), Some(since)) = (LOOK.get(), SINCE.get()) else { return };
    let mut client = RECT::default();
    let _ = GetClientRect(window, &mut client);
    let (width, height) = (scaled(window, 160), scaled(window, 3));
    let (left, top) = ((client.right - width) / 2, client.bottom / 2 + scaled(window, 62));
    let piece = width * 2 / 5;
    let t = (since.elapsed().saturating_sub(LINE_AFTER).as_millis() % PASS_MS) as f64 / PASS_MS as f64;
    // Slow at both ends, quick in the middle.
    let eased = 0.5 - 0.5 * (std::f64::consts::PI * t).cos();
    let at = -piece + ((width + piece) as f64 * eased) as i32;

    let memory = CreateCompatibleDC(Some(dc));
    let picture = CreateCompatibleBitmap(dc, width, height);
    let before = SelectObject(memory, picture.into());
    let dark = (look.back.0 as u32 * 3 + look.back.1 as u32 * 6 + look.back.2 as u32) / 10 < 128;
    let track = mix(look.back, if dark { (255, 255, 255) } else { (0, 0, 0) }, 0.10);
    fill(memory, &RECT { left: 0, top: 0, right: width, bottom: height }, track);
    fill(memory, &RECT { left: at.max(0), top: 0, right: (at + piece).min(width), bottom: height }, look.accent);
    let _ = BitBlt(dc, left, top, width, height, Some(memory), 0, 0, SRCCOPY);
    SelectObject(memory, before);
    let _ = DeleteObject(picture.into());
    let _ = DeleteDC(memory);
}

unsafe fn fill(dc: HDC, area: &RECT, (r, g, b): (u8, u8, u8)) {
    let brush = CreateSolidBrush(COLORREF(r as u32 | (g as u32) << 8 | (b as u32) << 16));
    FillRect(dc, area, brush);
    let _ = DeleteObject(brush.into());
}

fn mix(a: (u8, u8, u8), b: (u8, u8, u8), t: f32) -> (u8, u8, u8) {
    let m = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t).round() as u8;
    (m(a.0, b.0), m(a.1, b.1), m(a.2, b.2))
}

/// Logical pixels in this window's screen scaling.
fn scaled(window: HWND, pixels: i32) -> i32 {
    let dpi = unsafe { GetDpiForWindow(window) }.max(96);
    pixels * dpi as i32 / 96
}

/// A colour written "#rrggbb".
pub fn colour(text: &str) -> Option<(u8, u8, u8)> {
    let hex = text.strip_prefix('#').filter(|h| h.len() == 6 && h.bytes().all(|b| b.is_ascii_hexdigit()))?;
    let part = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).ok();
    Some((part(0)?, part(2)?, part(4)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_are_read_only_in_the_form_settings_keep() {
        assert_eq!(colour("#3d7bff"), Some((0x3d, 0x7b, 0xff)));
        for wrong in ["3d7bff", "#3d7bf", "#3d7bfg", "#+1+1+1", "", "#ééé"] {
            assert_eq!(colour(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn the_mix_stays_between_the_two_colours() {
        assert_eq!(mix((0, 0, 0), (255, 255, 255), 0.0), (0, 0, 0));
        assert_eq!(mix((0, 0, 0), (255, 255, 255), 1.0), (255, 255, 255));
        assert_eq!(mix((10, 20, 30), (110, 120, 130), 0.5), (60, 70, 80));
    }
}
