//! Windows-level helpers: knowing whether another browser window is running, and keyboard
//! shortcuts that web pages cannot fake.

use tao::event_loop::EventLoopProxy;
use webview2_com::{AcceleratorKeyPressedEventHandler, ContainsFullScreenElementChangedEventHandler, FocusChangedEventHandler, WindowCloseRequestedEventHandler, ZoomFactorChangedEventHandler};
use webview2_com::Microsoft::Web::WebView2::Win32::*;
use windows::core::{BOOL, HSTRING};
use windows::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE};
use windows::Win32::System::Threading::{CreateMutexW, OpenMutexW, SYNCHRONIZATION_SYNCHRONIZE};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, GetKeyState, VK_CONTROL, VK_MENU, VK_SHIFT};

use crate::Ev;

const NAME: &str = "Local\\ThorenBrowser.Window";

/// Held by every browser window for as long as it runs.
pub struct WindowMark {
    any: Option<HANDLE>,
    own: Option<HANDLE>,
    /// True for the window that was started when no other of its profile was open. Only it saves
    /// that profile's session.
    pub first: bool,
}

fn profile_mark(id: &str) -> HSTRING {
    HSTRING::from(format!("Local\\ThorenBrowser.Profile.{id}"))
}

/// Holds a mark by name; true when nothing else held it.
fn hold(name: &HSTRING) -> (Option<HANDLE>, bool) {
    unsafe {
        let handle = CreateMutexW(None, false, name).ok();
        let new = handle.is_none() || GetLastError() != ERROR_ALREADY_EXISTS;
        (handle, new)
    }
}

fn held(name: &HSTRING) -> bool {
    unsafe {
        match OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, false, name) {
            Ok(h) => {
                let _ = CloseHandle(h);
                true
            }
            Err(_) => false,
        }
    }
}

/// Whether a window of this profile is open.
pub fn profile_open(id: &str) -> bool {
    held(&profile_mark(id))
}

/// Whether any browser window at all is open.
pub fn any_open() -> bool {
    held(&HSTRING::from(NAME))
}

impl WindowMark {
    pub fn new(profile: &str) -> WindowMark {
        let (any, _) = hold(&HSTRING::from(NAME));
        let (own, first) = hold(&profile_mark(profile));
        WindowMark { any, own, first }
    }

    /// Lets go of this window's marks and says whether other windows of its profile are still open.
    pub fn release(&mut self) -> bool {
        for handle in [self.any.take(), self.own.take()].into_iter().flatten() {
            unsafe {
                let _ = CloseHandle(handle);
            }
        }
        profile_open(crate::profiles::current())
    }
}

/// Held by the lobby window, so that there is only one.
pub struct Lobby(Option<HANDLE>);

impl Lobby {
    pub fn alone() -> Option<Lobby> {
        let (handle, new) = hold(&HSTRING::from("Local\\ThorenBrowser.Lobby"));
        new.then_some(Lobby(handle))
    }
}

impl Drop for Lobby {
    fn drop(&mut self) {
        if let Some(h) = self.0.take() {
            unsafe {
                let _ = CloseHandle(h);
            }
        }
    }
}
/// The browser shortcut for a key press, if it is one.
pub fn shortcut(key: u32, ctrl: bool, shift: bool, alt: bool) -> Option<&'static str> {
    const TABS: [&str; 9] = ["tab1", "tab2", "tab3", "tab4", "tab5", "tab6", "tab7", "tab8", "tab9"];
    const TAB: u32 = 0x09;
    const DELETE: u32 = 0x2E;
    const COMMA: u32 = 0xBC;
    const F6: u32 = 0x75;
    const F9: u32 = 0x78;
    const F11: u32 = 0x7A;
    const F12: u32 = 0x7B;

    if alt {
        // Ctrl+Alt is AltGr on many keyboards: leave it to the page.
        return (!ctrl && key == 'D' as u32).then_some("focusaddress");
    }
    if !ctrl {
        return match key {
            F6 => Some("focusaddress"),
            F9 => Some("reader"),
            F11 => Some("fullscreen"),
            F12 => Some("devtools"),
            _ => None,
        };
    }
    let letter = char::from_u32(key).unwrap_or(' ');
    match (letter, shift) {
        (_, true) if crate::ocr::is_key(key) => Some("ocr"),
        ('T', false) => Some("newtab"),
        ('T', true) => Some("reopen"),
        ('N', false) => Some("newwindow"),
        ('N', true) => Some("newprivate"),
        ('W', false) => Some("closetab"),
        ('L', false) => Some("focusaddress"),
        ('D', false) => Some("bookmark"),
        ('J', false) => Some("downloads"),
        ('H', false) => Some("history"),
        ('O', false) => Some("openfile"),
        ('F', false) => Some("find"),
        ('F', true) => Some("focusmode"),
        ('U', true) => Some("copyurl"),
        ('G', true) => Some("gaming"),
        ('A', true) => Some("tabsearch"),
        // The ways into developer tools, so the warning comes first.
        ('I' | 'C', true) | ('J', true) => Some("devtools"),
        ('1'..='9', false) => Some(TABS[(key - '1' as u32) as usize]),
        _ => match (key, shift) {
            (TAB, false) => Some("nexttab"),
            (TAB, true) => Some("prevtab"),
            (DELETE, true) => Some("cleardata"),
            (COMMA, false) => Some("settings"),
            // "+", "-" and "0", on the main keys and on the number pad.
            (0xBB | 0x6B, _) => Some("zoomin"),
            (0xBD | 0x6D, _) => Some("zoomout"),
            (0x30 | 0x60, false) => Some("zoomreset"),
            _ => None,
        },
    }
}

/// True while Ctrl (without Shift) is held: a link opened now should stay behind the current page.
pub fn wants_background() -> bool {
    unsafe { GetAsyncKeyState(VK_CONTROL.0 as i32) < 0 && GetAsyncKeyState(VK_SHIFT.0 as i32) >= 0 }
}

/// True while Alt is held: the click was a person asking for a glance.
pub fn alt_held() -> bool {
    unsafe { GetAsyncKeyState(VK_MENU.0 as i32) < 0 }
}

/// What a page does by itself: Ctrl+scroll zoom, a video taking the whole screen, window.close().
pub fn watch_page(controller: &ICoreWebView2Controller, core: &ICoreWebView2, id: u32, proxy: EventLoopProxy<Ev>) {
    let (p1, p2, p3) = (proxy.clone(), proxy.clone(), proxy);
    let zoom = ZoomFactorChangedEventHandler::create(Box::new(move |controller: Option<ICoreWebView2Controller>, _| {
        if let Some(c) = controller {
            let mut factor = 1.0;
            unsafe { c.ZoomFactor(&mut factor)? };
            let _ = p1.send_event(Ev::Zoomed(id, factor));
        }
        Ok(())
    }));
    let full = ContainsFullScreenElementChangedEventHandler::create(Box::new(move |core: Option<ICoreWebView2>, _| {
        if let Some(c) = core {
            let mut on = BOOL::default();
            unsafe { c.ContainsFullScreenElement(&mut on)? };
            let _ = p2.send_event(Ev::PageFullscreen(id, on.as_bool()));
        }
        Ok(())
    }));
    let close = WindowCloseRequestedEventHandler::create(Box::new(move |_, _| {
        let _ = p3.send_event(Ev::PageClose(id));
        Ok(())
    }));
    let mut token = 0i64;
    unsafe {
        let _ = controller.add_ZoomFactorChanged(&zoom, &mut token);
        let _ = core.add_ContainsFullScreenElementChanged(&full, &mut token);
        let _ = core.add_WindowCloseRequested(&close, &mut token);
    }
}

/// Reports when a view is given the keyboard, which is what happens when it is clicked. Windows
/// itself reports it, so a website cannot fake it.
pub fn watch_focus(controller: &ICoreWebView2Controller, proxy: EventLoopProxy<Ev>) {
    let handler = FocusChangedEventHandler::create(Box::new(move |_, _| {
        let _ = proxy.send_event(Ev::ClickedAway);
        Ok(())
    }));
    let mut token = 0i64;
    unsafe {
        let _ = controller.add_GotFocus(&handler, &mut token);
    }
}

/// Which page has the keyboard: a floating sidebar panel closes when you go back to the tab.
pub fn watch_page_focus(controller: &ICoreWebView2Controller, id: u32, proxy: EventLoopProxy<Ev>) {
    let handler = FocusChangedEventHandler::create(Box::new(move |_, _| {
        let _ = proxy.send_event(Ev::PageFocused(id));
        Ok(())
    }));
    let mut token = 0i64;
    unsafe {
        let _ = controller.add_GotFocus(&handler, &mut token);
    }
}

/// The same for the shared new tab page, which belongs to whichever tab is showing it.
pub fn watch_shared_focus(controller: &ICoreWebView2Controller, owner: std::sync::Arc<std::sync::atomic::AtomicU32>, proxy: EventLoopProxy<Ev>) {
    let handler = FocusChangedEventHandler::create(Box::new(move |_, _| {
        let _ = proxy.send_event(Ev::PageFocused(owner.load(std::sync::atomic::Ordering::Relaxed)));
        Ok(())
    }));
    let mut token = 0i64;
    unsafe {
        let _ = controller.add_GotFocus(&handler, &mut token);
    }
}

/// Keyboard shortcuts while a web page has the keyboard. They come from WebView2 itself, so a
/// website cannot send them.
pub fn watch_keys(controller: &ICoreWebView2Controller, proxy: EventLoopProxy<Ev>) {
    let handler = AcceleratorKeyPressedEventHandler::create(Box::new(move |_sender, args| {
        let Some(args) = args else { return Ok(()) };
        unsafe {
            let mut kind = COREWEBVIEW2_KEY_EVENT_KIND::default();
            args.KeyEventKind(&mut kind)?;
            if kind != COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN && kind != COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN {
                return Ok(());
            }
            let mut key = 0u32;
            args.VirtualKey(&mut key)?;
            let down = |vk: u16| GetKeyState(vk as i32) < 0;
            let Some(name) = shortcut(key, down(VK_CONTROL.0), down(VK_SHIFT.0), down(VK_MENU.0)) else { return Ok(()) };
            args.SetHandled(true)?;
            // Holding the keys must not flick gaming mode on and off.
            let mut status = COREWEBVIEW2_PHYSICAL_KEY_STATUS::default();
            args.PhysicalKeyStatus(&mut status)?;
            if name == "gaming" && status.WasKeyDown.as_bool() {
                return Ok(());
            }
            let _ = proxy.send_event(Ev::Shortcut(name));
        }
        Ok(())
    }));
    let mut token = 0i64;
    unsafe {
        let _ = controller.add_AcceleratorKeyPressed(&handler, &mut token);
    }
}

#[cfg(test)]
mod tests {
    use super::shortcut;
    #[test]
    fn shortcuts() {
        let c = |k: char| shortcut(k as u32, true, false, false);
        assert_eq!(c('T'), Some("newtab"));
        assert_eq!(c('9'), Some("tab9"));
        assert_eq!(c('H'), Some("history"));
        assert_eq!(shortcut('T' as u32, true, true, false), Some("reopen"));
        assert_eq!(shortcut(0x09, true, true, false), Some("prevtab"));
        assert_eq!(shortcut(0x7A, false, false, false), Some("fullscreen"));
        assert_eq!(shortcut('D' as u32, false, false, true), Some("focusaddress"));
        assert_eq!(shortcut('T' as u32, true, false, true), None); // AltGr
        assert_eq!(shortcut('T' as u32, false, false, false), None); // plain typing
        assert_eq!(c('C'), None); // copy stays with the page
        assert_eq!(c('V'), None);
        assert_eq!(shortcut(0xBB, true, true, false), Some("zoomin")); // Ctrl and "+"
        assert_eq!(shortcut(0x6D, true, false, false), Some("zoomout"));
        assert_eq!(shortcut(0x30, true, false, false), Some("zoomreset"));
    }
}
