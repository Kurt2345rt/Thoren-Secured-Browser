//! One running copy per data folder. A second start hands its arguments to the first and ends, as
//! Thoren's own Chromium does by itself.

use std::cell::{Cell, RefCell};
use std::hash::{Hash, Hasher};
use std::path::Path;
use std::rc::Rc;
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, FindWindowExW, RegisterClassW, SendMessageTimeoutW, HWND_MESSAGE, SMTO_ABORTIFHUNG, WINDOW_EX_STYLE, WINDOW_STYLE, WM_COPYDATA, WNDCLASSW,
};

type Relaunched = Rc<dyn Fn(Vec<String>)>;

thread_local! {
    static MUTEX: Cell<HANDLE> = const { Cell::new(HANDLE(std::ptr::null_mut())) };
    static WINDOW: Cell<HWND> = const { Cell::new(HWND(std::ptr::null_mut())) };
    static HEAR: RefCell<Option<Relaunched>> = const { RefCell::new(None) };
}

const CLASS: PCWSTR = w!("ThorenEdgeInstance");

/// The mark of one data folder: its path, whatever its letters' case.
fn mark(dir: &Path) -> String {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    dir.to_string_lossy().to_lowercase().hash(&mut h);
    format!("ThorenEdge-{:016x}", h.finish())
}

unsafe extern "system" fn hear(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if message == WM_COPYDATA {
        let data = unsafe { &*(l.0 as *const COPYDATASTRUCT) };
        if !data.lpData.is_null() && data.cbData < 1 << 20 {
            let bytes = unsafe { std::slice::from_raw_parts(data.lpData as *const u8, data.cbData as usize) };
            if let Ok(arguments) = serde_json::from_slice::<Vec<String>>(bytes) {
                let handler = HEAR.with_borrow(Clone::clone);
                if let Some(handler) = handler {
                    handler(arguments);
                }
            }
        }
        return LRESULT(1);
    }
    unsafe { DefWindowProcW(window, message, w, l) }
}

/// True when this program now has the folder. False when another one has it, which has been told
/// what this one was started with.
pub fn claim(dir: &Path, on_relaunch: Option<Box<dyn Fn(Vec<String>)>>) -> bool {
    let name = mark(dir);
    let title = HSTRING::from(name.as_str());
    unsafe {
        let Ok(mutex) = CreateMutexW(None, false, &HSTRING::from(format!("Local\\{name}"))) else { return true };
        if GetLastError() == ERROR_ALREADY_EXISTS {
            let _ = CloseHandle(mutex);
            // The first copy may still be starting.
            for _ in 0..40 {
                if let Ok(window) = FindWindowExW(Some(HWND_MESSAGE), None, CLASS, &title) {
                    let arguments: Vec<String> = std::env::args().collect();
                    let bytes = serde_json::to_vec(&arguments).unwrap_or_default();
                    let data = COPYDATASTRUCT { dwData: 0, cbData: bytes.len() as u32, lpData: bytes.as_ptr() as *mut _ };
                    SendMessageTimeoutW(window, WM_COPYDATA, WPARAM(0), LPARAM(&data as *const _ as isize), SMTO_ABORTIFHUNG, 5000, None);
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            return false;
        }
        MUTEX.set(mutex);
        HEAR.with_borrow_mut(|h| *h = on_relaunch.map(Rc::from));
        let module = GetModuleHandleW(None).unwrap_or_default();
        let class = WNDCLASSW { lpfnWndProc: Some(hear), hInstance: module.into(), lpszClassName: CLASS, ..Default::default() };
        RegisterClassW(&class);
        if let Ok(window) = CreateWindowExW(WINDOW_EX_STYLE(0), CLASS, &title, WINDOW_STYLE(0), 0, 0, 0, 0, Some(HWND_MESSAGE), None, Some(module.into()), None) {
            WINDOW.set(window);
        }
    }
    true
}

pub fn release() {
    HEAR.with_borrow_mut(|h| *h = None);
    unsafe {
        let window = WINDOW.replace(HWND(std::ptr::null_mut()));
        if !window.is_invalid() {
            let _ = DestroyWindow(window);
        }
        let mutex = MUTEX.replace(HANDLE(std::ptr::null_mut()));
        if !mutex.is_invalid() {
            let _ = CloseHandle(mutex);
        }
    }
}
