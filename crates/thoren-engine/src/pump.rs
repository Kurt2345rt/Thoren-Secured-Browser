//! Chromium's work is run from the program's own message loop (CEF's "external message pump"),
//! through a hidden window of ours. That way it also keeps going while Windows runs a loop of its
//! own, as when a window is being dragged.
//!
//! Chromium's waits are timed with a high-resolution timer, watched by a thread of its own which
//! then asks for the turn. A window timer (SetTimer) cannot wait less than 10 ms, which held
//! see-through views to about 100 frames a second on a 180 Hz screen.

use crate::{Error, Result};
use std::cell::Cell;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::time::{Duration, Instant};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HANDLE, HWND, LPARAM, LRESULT, WAIT_OBJECT_0, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{
    CancelWaitableTimer, CreateWaitableTimerExW, SetWaitableTimer, WaitForSingleObject, CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, INFINITE, TIMER_ALL_ACCESS,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, PeekMessageW, PostMessageW, RegisterClassW, TranslateMessage,
    HWND_MESSAGE, MSG, PM_REMOVE, WINDOW_EX_STYLE, WINDOW_STYLE, WM_APP, WNDCLASSW,
};

const CLASS: PCWSTR = w!("ThorenEnginePump");
const WM_WORK: u32 = WM_APP + 0x71;
/// The timer ran out.
const WM_DUE: u32 = WM_APP + 0x73;
/// The longest Chromium waits between turns, as in CEF's own example (30 a second).
const MAX_DELAY: i64 = 1000 / 30;
/// "Come back later, unless a turn is already set."
const LATER: i64 = i64::MAX;

static WINDOW: AtomicIsize = AtomicIsize::new(0);
static TIMER: AtomicIsize = AtomicIsize::new(0);

thread_local! {
    static PENDING: Cell<bool> = const { Cell::new(false) };
    static ACTIVE: Cell<bool> = const { Cell::new(false) };
    static AGAIN: Cell<bool> = const { Cell::new(false) };
    /// When the timer is set to run out.
    static DUE_AT: Cell<Option<Instant>> = const { Cell::new(None) };
}

fn window() -> Option<HWND> {
    let raw = WINDOW.load(Ordering::Acquire);
    (raw != 0).then(|| HWND(raw as *mut _))
}

fn timer() -> Option<HANDLE> {
    let raw = TIMER.load(Ordering::Acquire);
    (raw != 0).then(|| HANDLE(raw as *mut _))
}

/// Has a turn asked for after `delay`, in place of any asked for before; none for None.
fn arm(delay: Option<Duration>) {
    let Some(timer) = timer() else { return };
    DUE_AT.set(delay.map(|delay| Instant::now() + delay));
    unsafe {
        match delay {
            // Counted from now (hence below zero), in tenths of a microsecond.
            Some(delay) => {
                let _ = SetWaitableTimer(timer, &-((delay.as_nanos() / 100) as i64), 0, None, None, false);
            }
            None => {
                let _ = CancelWaitableTimer(timer);
            }
        }
    }
}

/// Makes the timer and the thread that waits for it.
fn start_timer() -> Result<()> {
    // The high-resolution kind needs Windows 10 version 1803; an older one gets the ordinary kind.
    let timer = unsafe {
        CreateWaitableTimerExW(None, None, CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, TIMER_ALL_ACCESS.0)
            .or_else(|_| CreateWaitableTimerExW(None, None, 0, TIMER_ALL_ACCESS.0))
    }
    .map_err(Error::Window)?;
    TIMER.store(timer.0 as isize, Ordering::Release);
    let waited = timer.0 as isize;
    let watch = move || {
        while unsafe { WaitForSingleObject(HANDLE(waited as *mut _), INFINITE) } == WAIT_OBJECT_0 {
            let Some(window) = window() else { break };
            unsafe {
                let _ = PostMessageW(Some(window), WM_DUE, WPARAM(0), LPARAM(0));
            }
        }
    };
    std::thread::Builder::new().name("engine-timer".into()).spawn(watch).map_err(|_| Error::NotStarted)?;
    Ok(())
}

pub(crate) fn start() -> Result<()> {
    if window().is_some() {
        return Ok(());
    }
    unsafe {
        let instance = GetModuleHandleW(None)?;
        let class = WNDCLASSW { lpfnWndProc: Some(procedure), hInstance: instance.into(), lpszClassName: CLASS, ..Default::default() };
        RegisterClassW(&class);
        let hwnd = CreateWindowExW(WINDOW_EX_STYLE(0), CLASS, None, WINDOW_STYLE(0), 0, 0, 0, 0, Some(HWND_MESSAGE), None, Some(instance.into()), None)
            .map_err(Error::Window)?;
        WINDOW.store(hwnd.0 as isize, Ordering::Release);
    }
    if timer().is_none() {
        start_timer()?;
    }
    Ok(())
}

pub(crate) fn stop() {
    if let Some(hwnd) = window() {
        WINDOW.store(0, Ordering::Release);
        // The thread wakes, finds no window, and ends.
        arm(Some(Duration::ZERO));
        TIMER.store(0, Ordering::Release);
        unsafe {
            let _ = DestroyWindow(hwnd);
        }
    }
}

/// Asked by Chromium, from any of its threads: take a turn in `delay` milliseconds.
pub(crate) fn schedule(delay: i64) {
    if let Some(hwnd) = window() {
        unsafe {
            let _ = PostMessageW(Some(hwnd), WM_WORK, WPARAM(0), LPARAM(delay as isize));
        }
    }
}

fn on_schedule(delay: i64) {
    if window().is_none() || (delay == LATER && PENDING.get()) {
        return;
    }
    arm(None);
    PENDING.set(false);
    if delay <= 0 {
        work();
    } else {
        arm(Some(Duration::from_millis(delay.min(MAX_DELAY) as u64)));
        PENDING.set(true);
    }
}

fn work() {
    // A turn can run a message loop of its own and ask for another one from inside it.
    if ACTIVE.get() {
        AGAIN.set(true);
        return;
    }
    ACTIVE.set(true);
    AGAIN.set(false);
    cef::do_message_loop_work();
    ACTIVE.set(false);
    if AGAIN.get() {
        schedule(0);
    } else if !PENDING.get() {
        on_schedule(LATER);
    }
}

unsafe extern "system" fn procedure(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match message {
        WM_WORK => {
            on_schedule(lparam.0 as i64);
            LRESULT(0)
        }
        WM_DUE => {
            match DUE_AT.get().map(|at| at.saturating_duration_since(Instant::now())) {
                // Sent by the timer before it was set again: the new wait goes on.
                Some(left) if left > Duration::from_millis(1) => arm(Some(left)),
                _ => {
                    PENDING.set(false);
                    work();
                }
            }
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, message, wparam, lparam) },
    }
}

/// Runs the engine (and this thread's windows) until `done`, or `limit` passes. Used before the
/// program's own loop runs, and at the end after it has stopped.
pub(crate) fn run_until(mut done: impl FnMut() -> bool, limit: Duration) -> bool {
    let end = Instant::now() + limit;
    loop {
        if done() {
            return true;
        }
        if Instant::now() >= end {
            return false;
        }
        cef::do_message_loop_work();
        unsafe {
            let mut message = MSG::default();
            while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
        std::thread::sleep(Duration::from_millis(2));
    }
}
