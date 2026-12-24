//! See-through views. Chromium draws the page off screen, and the view's window shows that picture
//! with its transparency (picture.rs), so what is behind the view (Windows' glass behind the program
//! window) shows through. That window also hands the mouse and keyboard to the page.
//!
//! Only Thoren's own screens use this, and only while see-through is on: websites are drawn by the
//! engine into a window of their own, which is faster and handles input itself.

use crate::{picture, view, window, Result};
use cef::{rc::Rc as _, *};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Once;
use windows::core::{w, HSTRING, PCWSTR, PWSTR};
use windows::Win32::Foundation::{COLORREF, HANDLE, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::{
    ClientToScreen, CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetMonitorInfoW, MonitorFromWindow, ScreenToClient,
    SelectObject, AC_SRC_ALPHA, AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, BLENDFUNCTION, DIB_RGB_COLORS, HBITMAP, HDC, HGDIOBJ,
    PtInRect, MONITORINFO, MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::{
    SetWindowTheme, TOOLTIPS_CLASSW, TTF_ABSOLUTE, TTF_TRACK, TTM_ADDTOOLW, TTM_SETMAXTIPWIDTH, TTM_TRACKACTIVATE, TTM_TRACKPOSITION,
    TTM_UPDATETIPTEXTW, TTS_ALWAYSTIP, TTS_NOPREFIX, TTTOOLINFOW, WM_MOUSELEAVE,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetCapture, GetDoubleClickTime, GetKeyState, GetKeyboardLayout, ReleaseCapture, SetCapture, SetFocus, TrackMouseEvent, VkKeyScanExW,
    TME_LEAVE, TRACKMOUSEEVENT, VK_CAPITAL, VK_CONTROL, VK_F4, VK_MENU, VK_NUMLOCK, VK_RMENU, VK_SHIFT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, DestroyWindow, GetAncestor, GetCursorPos, GetMessageTime, GetWindowRect,
    GetSystemMetrics, GetWindowLongPtrW, PostMessageW, RegisterClassW, SendMessageW, SetCursor, SetLayeredWindowAttributes,
    SetWindowLongPtrW, TrackPopupMenuEx, LWA_ALPHA,
    UpdateLayeredWindowIndirect, CW_USEDEFAULT, GWLP_USERDATA, HCURSOR, HTCLIENT, IDC_ARROW, MF_CHECKED, MF_GRAYED, MF_SEPARATOR,
    MF_STRING, SM_CXDOUBLECLK, SM_CYDOUBLECLK, TPM_RETURNCMD, TPM_RIGHTBUTTON, ULW_ALPHA, UPDATELAYEREDWINDOWINFO, WINDOW_STYLE,
    IsWindowVisible, KillTimer, SetTimer, WindowFromPoint, WM_APP, WM_CAPTURECHANGED, WM_CHAR, WM_TIMER, WM_DPICHANGED_AFTERPARENT, WM_ERASEBKGND, WM_KEYDOWN, WM_KEYUP, WM_KILLFOCUS, WM_LBUTTONDOWN,
    WM_LBUTTONUP, WM_MBUTTONDOWN, WM_MBUTTONUP, WM_MOUSEHWHEEL, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_RBUTTONDOWN, WM_RBUTTONUP, WM_SETCURSOR,
    WM_SETFOCUS, WM_SIZE, WM_SYSCHAR, WM_SYSKEYDOWN, WM_SYSKEYUP, WNDCLASSW, WS_CHILD, WS_CLIPSIBLINGS, WS_EX_LAYERED, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOPMOST,
    WS_POPUP, WS_VISIBLE, LoadCursorW, ShowWindow, GA_ROOT, MA_NOACTIVATE, SW_SHOWNOACTIVATE, WM_MOUSEACTIVATE, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW,
};

const CLASS: PCWSTR = w!("ThorenSeeThrough");
/// A drop-down list of a see-through view: a window of its own, so it can reach past the view.
const LIST: PCWSTR = w!("ThorenDropDown");
/// Shows the right-click menu once the engine has finished asking for it.
const WM_SHOW_MENU: u32 = WM_APP + 0x72;

/// The bitmap the drop-down list's window shows.
struct Bitmap {
    dc: HDC,
    handle: HBITMAP,
    before: HGDIOBJ,
    bits: *mut u32,
    width: i32,
    height: i32,
}

impl Bitmap {
    fn new(width: i32, height: i32) -> Option<Bitmap> {
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        unsafe {
            let dc = CreateCompatibleDC(None);
            let mut bits = std::ptr::null_mut();
            let Ok(handle) = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0) else {
                let _ = DeleteDC(dc);
                return None;
            };
            let before = SelectObject(dc, handle.into());
            Some(Bitmap { dc, handle, before, bits: bits.cast(), width, height })
        }
    }

    fn pixels(&mut self) -> &mut [u32] {
        // The section holds width × height pixels and is this struct's own.
        unsafe { std::slice::from_raw_parts_mut(self.bits, self.width as usize * self.height as usize) }
    }
}

impl Drop for Bitmap {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.before);
            let _ = DeleteObject(self.handle.into());
            let _ = DeleteDC(self.dc);
        }
    }
}

/// A right-click menu the engine asked for.
struct Menu {
    rows: Vec<(i32, String, bool, bool, bool)>,
    callback: RunContextMenuCallback,
}

/// What a see-through view keeps between paints.
#[derive(Default)]
pub(crate) struct Surface {
    /// What the window shows, on the graphics card.
    picture: RefCell<Option<picture::Screen>>,
    /// The drop-down list's window, and where it sits in the view.
    list: Cell<isize>,
    list_at: Cell<(i32, i32)>,
    cursor: Cell<isize>,
    /// The last click: when, where, which button, and how many in a row.
    click: Cell<(i32, i32, i32, u32, i32)>,
    pressed: Cell<bool>,
    tracking: Cell<bool>,
    tooltip: Cell<isize>,
    /// What the label is for, whether it is showing or still waiting.
    tip_text: RefCell<String>,
    menu: RefCell<Option<Menu>>,
    /// The screen the frame rate was last set for.
    screen: Cell<isize>,
    /// Frames that did not reach the screen, in a row, and whether another is already asked for.
    lost: Cell<u32>,
    asking: Cell<bool>,
}

/// Asks a see-through view for its picture again, `wait` milliseconds from now.
pub(crate) fn repaint_later(id: u32, wait: i64) {
    let mut task = Repaint::new(id);
    post_delayed_task(ThreadId::UI, Some(&mut task), wait);
}

// The task repaint_later posts.
wrap_task! {
    struct Repaint {
        id: u32,
    }

    impl Task {
        fn execute(&self) {
            let Some(view) = view::state(self.id) else { return };
            if let Some(surface) = &view.surface {
                surface.asking.set(false);
            }
            if let Some(host) = view.host() {
                host.invalidate(PaintElementType::VIEW);
            }
        }
    }
}

impl Surface {
    /// Chromium drew the page (or its drop-down list) on the graphics card, where the picture stays.
    /// This is the way on any PC with a usable graphics card. Gives back how long to wait before
    /// asking for the frame again, when it did not reach the screen.
    pub fn paint_shared(&self, window: HWND, popup: bool, info: &AcceleratedPaintInfo) -> Option<i64> {
        let handle = HANDLE(info.shared_texture_handle);
        let seen = &info.extra.visible_rect;
        let part = if seen.width > 0 && seen.height > 0 { (seen.x, seen.y, seen.width, seen.height) } else { (0, 0, i32::MAX, i32::MAX) };
        if popup {
            if let Some((pixels, width, height)) = picture::read_shared(handle, part) {
                self.paint_list(window, &pixels, width, height);
            }
            return None;
        }
        picture::show_shared(&mut self.picture.borrow_mut(), window, handle, part)
    }

    /// Chromium drew it in memory instead, which it does when it cannot use the graphics card.
    pub fn paint(&self, window: HWND, popup: bool, buffer: *const u8, width: i32, height: i32) -> Option<i64> {
        if buffer.is_null() || width <= 0 || height <= 0 {
            return None;
        }
        // The whole page, BGRA and premultiplied.
        let source = unsafe { std::slice::from_raw_parts(buffer.cast::<u32>(), width as usize * height as usize) };
        if popup {
            self.paint_list(window, source, width, height);
            return None;
        }
        picture::show_pixels(&mut self.picture.borrow_mut(), window, source, width, height)
    }

    /// A frame that did not reach the screen is asked for again. Chromium sends one only when the page
    /// changes, so a page that stays still would otherwise keep an older picture for good (the sidebar
    /// stayed as it looked before it had your settings).
    fn after_paint(&self, id: u32, wait: Option<i64>) {
        let Some(wait) = wait else {
            self.lost.set(0);
            return;
        };
        if self.asking.replace(true) {
            return;
        }
        let lost = self.lost.get();
        self.lost.set(lost.saturating_add(1));
        // Ever less often while it keeps failing, but never given up.
        repaint_later(id, (wait << lost.min(6)).min(2000));
    }

    /// Frames at the rate of the screen the view is on (180 for a 180 Hz screen), so that scrolling
    /// is as smooth as on web pages. Looked at again when the view reaches another screen.
    pub fn follow_screen(&self, window: HWND, host: &BrowserHost) {
        let screen = window::monitor(window);
        if self.screen.replace(screen) != screen {
            host.set_windowless_frame_rate(window::frame_rate(window));
        }
    }

    /// The screens or their rates changed: looked at again.
    pub fn forget_screen(&self) {
        self.screen.set(0);
    }

    /// The drop-down list was closed.
    pub fn close_list(&self) {
        let list = self.list.replace(0);
        if list != 0 {
            unsafe {
                let _ = DestroyWindow(HWND(list as *mut _));
            }
        }
    }

    pub fn place_list(&self, x: i32, y: i32) {
        self.list_at.set((x, y));
    }

    fn paint_list(&self, window: HWND, source: &[u32], width: i32, height: i32) {
        let list = match self.list.get() {
            0 => {
                let Some(list) = new_list(window) else { return };
                self.list.set(list.0 as isize);
                list
            }
            raw => HWND(raw as *mut _),
        };
        let Some(mut bitmap) = Bitmap::new(width, height) else { return };
        bitmap.pixels().copy_from_slice(source);
        let (x, y) = self.list_at.get();
        let mut at = POINT { x, y };
        unsafe {
            let _ = ClientToScreen(window, &mut at);
        }
        present(list, &bitmap, &at);
        unsafe {
            let _ = ShowWindow(list, SW_SHOWNOACTIVATE);
        }
    }

    pub fn set_cursor(&self, cursor: isize) {
        self.cursor.set(cursor);
        unsafe {
            SetCursor(Some(HCURSOR(cursor as *mut _)));
        }
    }

    /// The engine's label for what is under the pointer (empty: none). It shows once the pointer
    /// has rested there a while, as a hover label should, not the moment it arrives.
    pub fn tooltip(&self, window: HWND, text: &str) {
        if *self.tip_text.borrow() == text {
            return;
        }
        *self.tip_text.borrow_mut() = text.to_string();
        self.hide_tip(window);
        if !text.is_empty() {
            unsafe {
                SetTimer(Some(window), TIP_TIMER, TIP_WAIT_MS, None);
            }
        }
    }

    /// Takes the label down (a click, a key, the wheel), without showing it again for the same thing.
    pub fn hide_tip(&self, window: HWND) {
        unsafe {
            let _ = KillTimer(Some(window), TIP_TIMER);
        }
        let tip = self.tooltip.get();
        if tip != 0 {
            let info = tool(window);
            unsafe {
                SendMessageW(HWND(tip as *mut _), TTM_TRACKACTIVATE, Some(WPARAM(0)), Some(LPARAM(&info as *const _ as isize)));
            }
        }
    }

    /// The wait is over: the label goes next to the pointer, if it is still over this view.
    fn show_tip(&self, window: HWND) {
        unsafe {
            let _ = KillTimer(Some(window), TIP_TIMER);
        }
        let text = self.tip_text.borrow().clone();
        let mut at = POINT::default();
        let mut area = RECT::default();
        unsafe {
            let _ = GetCursorPos(&mut at);
            let _ = GetWindowRect(window, &mut area);
            // Only while the pointer is still on this view, and nothing of another program covers it.
            let ours = GetAncestor(WindowFromPoint(at), GA_ROOT) == GetAncestor(window, GA_ROOT);
            if text.is_empty() || !IsWindowVisible(window).as_bool() || !ours || !PtInRect(&area, at).as_bool() {
                return;
            }
        }
        let tip = match self.tooltip.get() {
            0 => {
                let Some(tip) = new_tooltip(window) else { return };
                self.tooltip.set(tip.0 as isize);
                tip
            }
            raw => HWND(raw as *mut _),
        };
        let wide = HSTRING::from(text);
        let mut info = tool(window);
        info.lpszText = PWSTR(wide.as_ptr() as *mut _);
        unsafe {
            SendMessageW(tip, TTM_UPDATETIPTEXTW, Some(WPARAM(0)), Some(LPARAM(&info as *const _ as isize)));
            let place = ((at.y + 20) << 16) | ((at.x + 12) & 0xffff);
            SendMessageW(tip, TTM_TRACKPOSITION, Some(WPARAM(0)), Some(LPARAM(place as isize)));
            SendMessageW(tip, TTM_TRACKACTIVATE, Some(WPARAM(1)), Some(LPARAM(&info as *const _ as isize)));
        }
    }

    /// The engine asks for a menu; it is shown after this call returns.
    pub fn ask_menu(&self, window: HWND, model: &MenuModel, callback: RunContextMenuCallback) {
        let rows = (0..model.count())
            .map(|i| {
                let label = CefString::from(&model.label_at(i)).to_string();
                (model.command_id_at(i), label, model.type_at(i) == MenuItemType::SEPARATOR, model.is_enabled_at(i) != 0, model.is_checked_at(i) != 0)
            })
            .collect();
        *self.menu.borrow_mut() = Some(Menu { rows, callback });
        unsafe {
            let _ = PostMessageW(Some(window), WM_SHOW_MENU, WPARAM(0), LPARAM(0));
        }
    }

    fn show_menu(&self, window: HWND) {
        let Some(menu) = self.menu.borrow_mut().take() else { return };
        unsafe {
            let Ok(popup) = CreatePopupMenu() else { return menu.callback.cancel() };
            for (id, label, separator, enabled, checked) in &menu.rows {
                if *separator {
                    let _ = AppendMenuW(popup, MF_SEPARATOR, 0, None);
                    continue;
                }
                let mut flags = MF_STRING;
                if !enabled {
                    flags |= MF_GRAYED;
                }
                if *checked {
                    flags |= MF_CHECKED;
                }
                let _ = AppendMenuW(popup, flags, *id as usize, &HSTRING::from(label.as_str()));
            }
            let mut at = POINT::default();
            let _ = GetCursorPos(&mut at);
            let chosen = TrackPopupMenuEx(popup, (TPM_RETURNCMD | TPM_RIGHTBUTTON).0, at.x, at.y, window, None).0;
            let _ = DestroyMenu(popup);
            if chosen == 0 {
                menu.callback.cancel();
            } else {
                menu.callback.cont(chosen, EventFlags::default());
            }
        }
    }

    pub fn forget_picture(&self) {
        if let Some(screen) = self.picture.borrow_mut().take() {
            screen.clear();
        }
    }

    pub fn forget(&self) {
        self.close_list();
        if let Some(menu) = self.menu.borrow_mut().take() {
            menu.callback.cancel();
        }
        let tip = self.tooltip.replace(0);
        if tip != 0 {
            unsafe {
                let _ = DestroyWindow(HWND(tip as *mut _));
            }
        }
    }
}

/// The timer that waits before a hover label shows, and how long it waits.
const TIP_TIMER: usize = 0x7001;
const TIP_WAIT_MS: u32 = 1500;

/// Hands the drop-down list's bitmap to its layered window, moved to `at` (on screen).
fn present(window: HWND, bitmap: &Bitmap, at: &POINT) {
    let size = SIZE { cx: bitmap.width, cy: bitmap.height };
    let origin = POINT { x: 0, y: 0 };
    let how = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
    let info = UPDATELAYEREDWINDOWINFO {
        cbSize: std::mem::size_of::<UPDATELAYEREDWINDOWINFO>() as u32,
        hdcDst: HDC::default(),
        pptDst: at,
        psize: &size,
        hdcSrc: bitmap.dc,
        pptSrc: &origin,
        crKey: COLORREF(0),
        pblend: &how,
        dwFlags: ULW_ALPHA,
        prcDirty: std::ptr::null(),
    };
    unsafe {
        let _ = UpdateLayeredWindowIndirect(window, &info);
    }
}

fn tool(window: HWND) -> TTTOOLINFOW {
    TTTOOLINFOW {
        cbSize: std::mem::size_of::<TTTOOLINFOW>() as u32,
        uFlags: TTF_TRACK | TTF_ABSOLUTE,
        hwnd: window,
        uId: window.0 as usize,
        ..Default::default()
    }
}

fn new_tooltip(window: HWND) -> Option<HWND> {
    unsafe {
        let instance = GetModuleHandleW(None).ok()?;
        let tip = CreateWindowExW(
            WS_EX_TOPMOST,
            TOOLTIPS_CLASSW,
            None,
            WINDOW_STYLE(WS_POPUP.0 | TTS_ALWAYSTIP | TTS_NOPREFIX),
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            Some(window),
            None,
            Some(instance.into()),
            None,
        )
        .ok()?;
        let _ = SetWindowTheme(tip, w!("DarkMode_Explorer"), None);
        let info = tool(window);
        SendMessageW(tip, TTM_ADDTOOLW, Some(WPARAM(0)), Some(LPARAM(&info as *const _ as isize)));
        SendMessageW(tip, TTM_SETMAXTIPWIDTH, Some(WPARAM(0)), Some(LPARAM(420)));
        Some(tip)
    }
}

fn register() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| unsafe {
        let Ok(instance) = GetModuleHandleW(None) else { return };
        let class = WNDCLASSW { lpfnWndProc: Some(procedure), hInstance: instance.into(), lpszClassName: CLASS, ..Default::default() };
        RegisterClassW(&class);
        let arrow = LoadCursorW(None, IDC_ARROW).unwrap_or_default();
        let list = WNDCLASSW { lpfnWndProc: Some(list_procedure), hInstance: instance.into(), lpszClassName: LIST, hCursor: arrow, ..Default::default() };
        RegisterClassW(&list);
    });
}

/// A see-through view window for view `id`, on top of the views already there.
pub(crate) fn create_window(parent: HWND, (x, y, width, height): (i32, i32, i32, i32), visible: bool, id: u32) -> Result<HWND> {
    register();
    let mut style = WS_CHILD | WS_CLIPSIBLINGS;
    if visible {
        style |= WS_VISIBLE;
    }
    unsafe {
        let instance = GetModuleHandleW(None)?;
        // Layered too, though DirectComposition draws it: otherwise Windows cuts the views and web
        // pages underneath to this window's rectangle, and they are missing from its clear margins.
        let ex = WS_EX_NOREDIRECTIONBITMAP | WS_EX_LAYERED;
        let window = CreateWindowExW(ex, CLASS, None, style, x, y, width, height, Some(parent), None, Some(instance.into()), None)?;
        // Full opacity, set once. Without it a layered window took clicks only where it was when it
        // was made, so a view that grew (the window maximized, a menu) let them fall through.
        SetLayeredWindowAttributes(window, COLORREF(0), 255, LWA_ALPHA)?;
        SetWindowLongPtrW(window, GWLP_USERDATA, id as isize);
        window::raise(window)?;
        Ok(window)
    }
}

/// The drop-down list's window: above its program window, never taking the keyboard.
fn new_list(view: HWND) -> Option<HWND> {
    unsafe {
        let instance = GetModuleHandleW(None).ok()?;
        let owner = GetAncestor(view, GA_ROOT);
        let ex = WS_EX_LAYERED | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW;
        let list = CreateWindowExW(ex, LIST, None, WS_POPUP, 0, 0, 0, 0, Some(owner), None, Some(instance.into()), None).ok()?;
        SetWindowLongPtrW(list, GWLP_USERDATA, GetWindowLongPtrW(view, GWLP_USERDATA));
        Some(list)
    }
}

/// The mouse over a drop-down list goes to the page, which counts from the view's corner.
unsafe extern "system" fn list_procedure(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match message {
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        WM_MOUSEMOVE | WM_LBUTTONDOWN | WM_LBUTTONUP => {
            let id = unsafe { GetWindowLongPtrW(window, GWLP_USERDATA) } as u32;
            let found = view::state(id).and_then(|view| view.host().map(|host| (view, host)));
            if let Some((view, host)) = found {
                if let Some(surface) = &view.surface {
                    let ((x, y), (left, top)) = (point(lparam), surface.list_at.get());
                    let at = event(view.window, (left + x, top + y), mouse_flags(wparam));
                    match message {
                        WM_MOUSEMOVE => host.send_mouse_move_event(Some(&at), 0),
                        _ => host.send_mouse_click_event(Some(&at), MouseButtonType::LEFT, i32::from(message == WM_LBUTTONUP), 1),
                    }
                }
            }
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(window, message, wparam, lparam) },
    }
}

// ---------------------------------------------------------------- input

const SHIFT: u32 = 1 << 1;
const CTRL: u32 = 1 << 2;
const ALT: u32 = 1 << 3;
const CAPS: u32 = 1 << 0;
const LEFT_DOWN: u32 = 1 << 4;
const MIDDLE_DOWN: u32 = 1 << 5;
const RIGHT_DOWN: u32 = 1 << 6;
const NUMLOCK: u32 = 1 << 8;
const ALTGR: u32 = 1 << 12;

fn down(key: u16) -> bool {
    unsafe { GetKeyState(i32::from(key)) < 0 }
}

fn keyboard_flags() -> u32 {
    let toggled = |key: u16| unsafe { GetKeyState(i32::from(key)) & 1 != 0 };
    [(down(VK_SHIFT.0), SHIFT), (down(VK_CONTROL.0), CTRL), (down(VK_MENU.0), ALT), (toggled(VK_CAPITAL.0), CAPS), (toggled(VK_NUMLOCK.0), NUMLOCK)]
        .iter()
        .filter(|(on, _)| *on)
        .fold(0, |all, (_, bit)| all | bit)
}

fn mouse_flags(wparam: WPARAM) -> u32 {
    // MK_LBUTTON 1, MK_RBUTTON 2, MK_MBUTTON 0x10.
    let w = wparam.0 as u32;
    keyboard_flags() | if w & 1 != 0 { LEFT_DOWN } else { 0 } | if w & 0x10 != 0 { MIDDLE_DOWN } else { 0 } | if w & 2 != 0 { RIGHT_DOWN } else { 0 }
}

fn point(lparam: LPARAM) -> (i32, i32) {
    (i32::from((lparam.0 & 0xffff) as u16 as i16), i32::from(((lparam.0 >> 16) & 0xffff) as u16 as i16))
}

/// Where the pointer is, as the page counts (before the screen's scaling).
fn event(window: HWND, (x, y): (i32, i32), modifiers: u32) -> MouseEvent {
    let scale = window::scale(window);
    MouseEvent { x: (f64::from(x) / scale) as i32, y: (f64::from(y) / scale) as i32, modifiers }
}

impl Surface {
    /// 1 for a single click, 2 for the second of a double click, 3 for a triple.
    fn count_click(&self, (x, y): (i32, i32), button: u32) -> i32 {
        let (when, was_x, was_y, was_button, count) = self.click.get();
        let now = unsafe { GetMessageTime() };
        let (dx, dy, limit) = unsafe { (GetSystemMetrics(SM_CXDOUBLECLK), GetSystemMetrics(SM_CYDOUBLECLK), GetDoubleClickTime() as i32) };
        let again = button == was_button && now.wrapping_sub(when) <= limit && (x - was_x).abs() <= dx && (y - was_y).abs() <= dy;
        let count = if again { count % 3 + 1 } else { 1 };
        self.click.set((now, x, y, button, count));
        count
    }
}

fn key_event(message: u32, wparam: WPARAM, lparam: LPARAM) -> KeyEvent {
    let type_ = match message {
        WM_KEYDOWN | WM_SYSKEYDOWN => KeyEventType::RAWKEYDOWN,
        WM_KEYUP | WM_SYSKEYUP => KeyEventType::KEYUP,
        _ => KeyEventType::CHAR,
    };
    let mut modifiers = keyboard_flags();
    // AltGr types characters on many keyboards (@ and \ among them); they must not arrive as Ctrl+Alt.
    if message == WM_CHAR && down(VK_RMENU.0) {
        // The shift keys that character needs on this layout: 2 is Ctrl, 4 is Alt.
        let needs = unsafe { VkKeyScanExW(wparam.0 as u16, GetKeyboardLayout(0)) };
        if (needs >> 8) & 6 == 6 {
            modifiers = modifiers & !(CTRL | ALT) | ALTGR;
        }
    }
    KeyEvent {
        size: std::mem::size_of::<sys::cef_key_event_t>(),
        type_,
        modifiers,
        windows_key_code: wparam.0 as i32,
        native_key_code: lparam.0 as i32,
        is_system_key: i32::from(matches!(message, WM_SYSKEYDOWN | WM_SYSKEYUP | WM_SYSCHAR)),
        ..Default::default()
    }
}

/// Handles the input of a see-through view; None leaves a message to Windows.
fn handle(view: &Rc<view::ViewState>, surface: &Surface, window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> Option<LRESULT> {
    let host = view.host();
    let done = Some(LRESULT(0));
    match message {
        WM_ERASEBKGND => Some(LRESULT(1)),
        WM_SIZE => {
            if let Some(host) = host {
                host.was_resized();
            }
            done
        }
        WM_DPICHANGED_AFTERPARENT => {
            let host = host?;
            surface.follow_screen(window, &host);
            host.notify_screen_info_changed();
            host.was_resized();
            done
        }
        WM_MOUSEMOVE => {
            if !surface.tracking.replace(true) {
                let mut track = TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: window, dwHoverTime: 0 };
                unsafe {
                    let _ = TrackMouseEvent(&mut track);
                }
            }
            host?.send_mouse_move_event(Some(&event(window, point(lparam), mouse_flags(wparam))), 0);
            done
        }
        WM_MOUSELEAVE => {
            surface.tracking.set(false);
            let mut at = POINT::default();
            unsafe {
                let _ = GetCursorPos(&mut at);
                let _ = ScreenToClient(window, &mut at);
            }
            surface.tooltip(window, "");
            // With a button held the view keeps the mouse, and the page is not told the pointer has
            // left: told so, with no button held, it took the button for let go and a drag ended at
            // the view's edge (Back held, then slid onto its list). It hears when the button is up.
            if !surface.pressed.get() {
                host?.send_mouse_move_event(Some(&event(window, (at.x, at.y), keyboard_flags())), 1);
            }
            done
        }
        WM_LBUTTONDOWN | WM_MBUTTONDOWN | WM_RBUTTONDOWN | WM_LBUTTONUP | WM_MBUTTONUP | WM_RBUTTONUP => {
            let (button, kind) = match message {
                WM_LBUTTONDOWN | WM_LBUTTONUP => (1, MouseButtonType::LEFT),
                WM_MBUTTONDOWN | WM_MBUTTONUP => (2, MouseButtonType::MIDDLE),
                _ => (3, MouseButtonType::RIGHT),
            };
            let up = matches!(message, WM_LBUTTONUP | WM_MBUTTONUP | WM_RBUTTONUP);
            let at = point(lparam);
            let count = if up { surface.click.get().4.max(1) } else { surface.count_click(at, button) };
            if !up {
                surface.hide_tip(window);
                unsafe {
                    let _ = SetFocus(Some(window));
                    SetCapture(window);
                }
                surface.pressed.set(true);
            }
            let host = host?;
            host.send_mouse_click_event(Some(&event(window, at, mouse_flags(wparam))), kind, i32::from(up), count);
            if up {
                surface.pressed.set(false);
                unsafe {
                    if GetCapture() == window {
                        let _ = ReleaseCapture();
                    }
                }
                // Let go outside the view: now the page hears that the pointer has left.
                let (width, height) = window::client_size(window);
                if at.0 < 0 || at.1 < 0 || at.0 >= width || at.1 >= height {
                    host.send_mouse_move_event(Some(&event(window, at, keyboard_flags())), 1);
                }
            }
            done
        }
        WM_TIMER if wparam.0 == TIP_TIMER => {
            surface.show_tip(window);
            done
        }
        WM_CAPTURECHANGED => {
            // Windows took the mouse away (moving the window, say): the button counts as let go.
            if surface.pressed.replace(false) {
                host?.send_capture_lost_event();
            }
            done
        }
        WM_MOUSEWHEEL | WM_MOUSEHWHEEL => {
            let (x, y) = point(lparam);
            let mut at = POINT { x, y };
            unsafe {
                let _ = ScreenToClient(window, &mut at);
            }
            let delta = i32::from((wparam.0 >> 16) as u16 as i16);
            let (dx, dy) = match message {
                WM_MOUSEHWHEEL => (-delta, 0),
                _ if down(VK_SHIFT.0) => (delta, 0),
                _ => (0, delta),
            };
            surface.hide_tip(window);
            host?.send_mouse_wheel_event(Some(&event(window, (at.x, at.y), mouse_flags(wparam))), dx, dy);
            done
        }
        WM_SYSKEYDOWN | WM_SYSKEYUP if wparam.0 == usize::from(VK_F4.0) => None,
        WM_KEYDOWN | WM_KEYUP | WM_CHAR | WM_SYSKEYDOWN | WM_SYSKEYUP | WM_SYSCHAR => {
            surface.hide_tip(window);
            host?.send_key_event(Some(&key_event(message, wparam, lparam)));
            done
        }
        WM_SETFOCUS => {
            if let Some(host) = host {
                host.set_focus(1);
            }
            view::focused(view);
            done
        }
        WM_KILLFOCUS => {
            host?.set_focus(0);
            done
        }
        WM_SETCURSOR if (lparam.0 & 0xffff) as u32 == HTCLIENT => {
            let cursor = match surface.cursor.get() {
                0 => unsafe { LoadCursorW(None, IDC_ARROW) }.unwrap_or_default(),
                raw => HCURSOR(raw as *mut _),
            };
            unsafe {
                SetCursor(Some(cursor));
            }
            Some(LRESULT(1))
        }
        WM_SHOW_MENU => {
            surface.show_menu(window);
            done
        }
        _ => None,
    }
}

unsafe extern "system" fn procedure(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let id = unsafe { GetWindowLongPtrW(window, GWLP_USERDATA) } as u32;
    let handled = view::state(id).and_then(|view| view.surface.as_ref().and_then(|surface| handle(&view, surface, window, message, wparam, lparam)));
    match handled {
        Some(result) => result,
        None => unsafe { DefWindowProcW(window, message, wparam, lparam) },
    }
}

// ---------------------------------------------------------------- painting

pub(crate) fn render_handler(id: u32) -> RenderHandler {
    Paint::new(id)
}

wrap_render_handler! {
    struct Paint {
        id: u32,
    }

    impl RenderHandler {
        fn view_rect(&self, _browser: Option<&mut Browser>, rect: Option<&mut cef::Rect>) {
            let (Some(rect), Some(view)) = (rect, view::state(self.id)) else { return };
            let (width, height) = window::client_size(view.window);
            let scale = window::scale(view.window);
            *rect = cef::Rect { x: 0, y: 0, width: (f64::from(width) / scale).round().max(1.0) as i32, height: (f64::from(height) / scale).round().max(1.0) as i32 };
        }

        fn screen_info(&self, _browser: Option<&mut Browser>, screen_info: Option<&mut ScreenInfo>) -> ::std::os::raw::c_int {
            let (Some(info), Some(view)) = (screen_info, view::state(self.id)) else { return 0 };
            let scale = window::scale(view.window);
            let mut monitor = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
            if unsafe { !GetMonitorInfoW(MonitorFromWindow(view.window, MONITOR_DEFAULTTONEAREST), &mut monitor).as_bool() } {
                return 0;
            }
            let area = |r: RECT| cef::Rect {
                x: (f64::from(r.left) / scale) as i32,
                y: (f64::from(r.top) / scale) as i32,
                width: (f64::from(r.right - r.left) / scale) as i32,
                height: (f64::from(r.bottom - r.top) / scale) as i32,
            };
            info.device_scale_factor = scale as f32;
            info.depth = 24;
            info.depth_per_component = 8;
            info.rect = area(monitor.rcMonitor);
            info.available_rect = area(monitor.rcWork);
            1
        }

        fn screen_point(
            &self,
            _browser: Option<&mut Browser>,
            view_x: ::std::os::raw::c_int,
            view_y: ::std::os::raw::c_int,
            screen_x: Option<&mut ::std::os::raw::c_int>,
            screen_y: Option<&mut ::std::os::raw::c_int>,
        ) -> ::std::os::raw::c_int {
            let (Some(x), Some(y), Some(view)) = (screen_x, screen_y, view::state(self.id)) else { return 0 };
            let scale = window::scale(view.window);
            let mut at = POINT { x: (f64::from(view_x) * scale) as i32, y: (f64::from(view_y) * scale) as i32 };
            unsafe {
                let _ = ClientToScreen(view.window, &mut at);
            }
            (*x, *y) = (at.x, at.y);
            1
        }

        fn on_popup_show(&self, _browser: Option<&mut Browser>, show: ::std::os::raw::c_int) {
            if let Some(view) = view::state(self.id) {
                if let Some(surface) = view.surface.as_ref().filter(|_| show == 0) {
                    surface.close_list();
                }
            }
        }

        fn on_popup_size(&self, _browser: Option<&mut Browser>, rect: Option<&cef::Rect>) {
            let (Some(rect), Some(view)) = (rect, view::state(self.id)) else { return };
            let scale = window::scale(view.window);
            if let Some(surface) = &view.surface {
                surface.place_list((f64::from(rect.x) * scale) as i32, (f64::from(rect.y) * scale) as i32);
            }
        }

        fn on_accelerated_paint(
            &self,
            _browser: Option<&mut Browser>,
            type_: PaintElementType,
            _dirty_rects: Option<&[cef::Rect]>,
            info: Option<&AcceleratedPaintInfo>,
        ) {
            if let (Some(view), Some(info)) = (view::state(self.id), info) {
                if let Some(surface) = &view.surface {
                    let popup = type_ == PaintElementType::POPUP;
                    let wait = surface.paint_shared(view.window, popup, info);
                    if !popup {
                        surface.after_paint(self.id, wait);
                    }
                }
            }
        }

        fn on_paint(
            &self,
            _browser: Option<&mut Browser>,
            type_: PaintElementType,
            _dirty_rects: Option<&[cef::Rect]>,
            buffer: *const u8,
            width: ::std::os::raw::c_int,
            height: ::std::os::raw::c_int,
        ) {
            if let Some(view) = view::state(self.id) {
                if let Some(surface) = &view.surface {
                    let popup = type_ == PaintElementType::POPUP;
                    let wait = surface.paint(view.window, popup, buffer, width, height);
                    if !popup {
                        surface.after_paint(self.id, wait);
                    }
                }
            }
        }
    }
}
