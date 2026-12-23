//! The plain child window each view lives in. Moving, hiding and stacking a view is moving,
//! hiding and stacking this window, as it was before.

use crate::{view, Rect, Result};
use std::sync::Once;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CreateSolidBrush, DeleteObject, EnumDisplaySettingsW, FillRect, GetMonitorInfoW, MonitorFromWindow, DEVMODEW, ENUM_CURRENT_SETTINGS, HDC, MONITORINFO, MONITORINFOEXW,
    MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::SetFocus;
use windows::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetClientRect, GetWindow, GetWindowLongPtrW, RegisterClassW, SetWindowLongPtrW,
    SetWindowPos, ShowWindow, GWLP_USERDATA, GW_CHILD, HWND_TOP, SIZE_MINIMIZED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER,
    SW_HIDE, SW_SHOWNA, WINDOW_EX_STYLE, WM_CLOSE, WM_DISPLAYCHANGE, WM_ERASEBKGND, WM_MOVE, WM_NCDESTROY, WM_SETFOCUS, WM_SIZE, WNDCLASSW, WS_CHILD,
    WS_CLIPCHILDREN, WS_CLIPSIBLINGS, WS_VISIBLE,
};

const CLASS: PCWSTR = w!("ThorenWebView");
const SUBCLASS: usize = 0x7468_6f72;

pub(crate) fn scale(window: HWND) -> f64 {
    match unsafe { GetDpiForWindow(window) } {
        0 => 1.0,
        dpi => f64::from(dpi) / 96.0,
    }
}

/// A view's place in its window, in screen pixels.
pub(crate) fn pixels(parent: HWND, rect: &Rect) -> (i32, i32, i32, i32) {
    let scale = scale(parent);
    let position = rect.position.to_physical::<i32>(scale);
    let size = rect.size.to_physical::<i32>(scale);
    (position.x, position.y, size.width.max(0), size.height.max(0))
}

/// The screen the window is mostly on.
pub(crate) fn monitor(window: HWND) -> isize {
    unsafe { MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST).0 as isize }
}

/// Frames a second to draw for the screen the window is on: its refresh rate, rounded up (Windows
/// reports 59.94 Hz as 59), or 60 when it does not say.
pub(crate) fn frame_rate(window: HWND) -> i32 {
    let mut info = MONITORINFOEXW::default();
    info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
    let mut mode = DEVMODEW { dmSize: std::mem::size_of::<DEVMODEW>() as u16, ..Default::default() };
    let found = unsafe {
        GetMonitorInfoW(MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST), (&mut info as *mut MONITORINFOEXW).cast::<MONITORINFO>()).as_bool()
            && EnumDisplaySettingsW(PCWSTR(info.szDevice.as_ptr()), ENUM_CURRENT_SETTINGS, &mut mode).as_bool()
    };
    match mode.dmDisplayFrequency {
        hz if found && hz > 1 => (hz as i32 + 1).clamp(30, 241),
        _ => 60,
    }
}

pub(crate) fn client_size(window: HWND) -> (i32, i32) {
    let mut r = RECT::default();
    unsafe {
        let _ = GetClientRect(window, &mut r);
    }
    (r.right - r.left, r.bottom - r.top)
}

/// The child of `window` that the engine drew into it.
pub(crate) fn inner(window: HWND) -> Option<HWND> {
    unsafe { GetWindow(window, GW_CHILD) }.ok().filter(|w| !w.is_invalid())
}

fn register() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| unsafe {
        let Ok(instance) = GetModuleHandleW(None) else { return };
        let class = WNDCLASSW { lpfnWndProc: Some(procedure), hInstance: instance.into(), lpszClassName: CLASS, ..Default::default() };
        RegisterClassW(&class);
    });
}

/// A new view window inside `parent`, on top of the views already there.
pub(crate) fn create(parent: HWND, (x, y, width, height): (i32, i32, i32, i32), visible: bool, color: u32) -> Result<HWND> {
    register();
    let mut style = WS_CHILD | WS_CLIPCHILDREN | WS_CLIPSIBLINGS;
    if visible {
        style |= WS_VISIBLE;
    }
    unsafe {
        let instance = GetModuleHandleW(None)?;
        let window = CreateWindowExW(WINDOW_EX_STYLE(0), CLASS, None, style, x, y, width, height, Some(parent), None, Some(instance.into()), None)?;
        SetWindowLongPtrW(window, GWLP_USERDATA, color as isize);
        raise(window)?;
        Ok(window)
    }
}

/// To the top of the views in its window.
pub(crate) fn raise(window: HWND) -> Result<()> {
    unsafe {
        SetWindowPos(window, Some(HWND_TOP), 0, 0, 0, 0, SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE)?;
    }
    Ok(())
}

pub(crate) fn place(window: HWND, (x, y, width, height): (i32, i32, i32, i32)) -> Result<()> {
    unsafe {
        SetWindowPos(window, None, x, y, width, height, SWP_NOACTIVATE | SWP_NOZORDER)?;
    }
    Ok(())
}

pub(crate) fn show(window: HWND, visible: bool) {
    unsafe {
        let _ = ShowWindow(window, if visible { SW_SHOWNA } else { SW_HIDE });
    }
}

/// Fills with the view's colour until the page has drawn.
pub(crate) fn recolor(window: HWND, color: u32) {
    unsafe {
        SetWindowLongPtrW(window, GWLP_USERDATA, color as isize);
    }
}

pub(crate) fn destroy(window: HWND) {
    unsafe {
        let _ = DestroyWindow(window);
    }
}

pub(crate) fn close_later(window: HWND) {
    unsafe {
        let _ = windows::Win32::UI::WindowsAndMessaging::PostMessageW(Some(window), WM_CLOSE, WPARAM(0), LPARAM(0));
    }
}

/// Watches a program window: views that fill it follow its size, and the engine hears when it moves
/// (so menus and drop-downs on pages stay where they belong).
pub(crate) fn watch(parent: HWND) {
    unsafe {
        let _ = SetWindowSubclass(parent, Some(parent_procedure), SUBCLASS, 0);
    }
}

unsafe extern "system" fn parent_procedure(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM, _: usize, _: usize) -> LRESULT {
    match message {
        WM_MOVE => view::parent_changed(window, false),
        WM_SIZE if wparam.0 != SIZE_MINIMIZED as usize => view::parent_changed(window, true),
        // A screen was added or removed, or its refresh rate changed.
        WM_DISPLAYCHANGE => view::screens_changed(window),
        WM_SETFOCUS => view::refocus(window),
        WM_NCDESTROY => unsafe {
            let _ = RemoveWindowSubclass(window, Some(parent_procedure), SUBCLASS);
        },
        _ => {}
    }
    unsafe { DefSubclassProc(window, message, wparam, lparam) }
}

unsafe extern "system" fn procedure(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match message {
        WM_ERASEBKGND => {
            let color = unsafe { GetWindowLongPtrW(window, GWLP_USERDATA) } as u32;
            let (width, height) = client_size(window);
            unsafe {
                let brush = CreateSolidBrush(COLORREF(color));
                FillRect(HDC(wparam.0 as *mut _), &RECT { left: 0, top: 0, right: width, bottom: height }, brush);
                let _ = DeleteObject(brush.into());
            }
            LRESULT(1)
        }
        WM_SIZE => {
            if let Some(child) = inner(window) {
                let (width, height) = client_size(window);
                let _ = place(child, (0, 0, width, height));
            }
            LRESULT(0)
        }
        WM_SETFOCUS => {
            if let Some(child) = inner(window) {
                unsafe {
                    let _ = SetFocus(Some(child));
                }
            }
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(window, message, wparam, lparam) },
    }
}
