//! `--glass`: a window with Windows' blurred glass behind it, a see-through toolbar, an ordinary
//! web page and a see-through pop-up over it. Closes itself after two minutes.

use std::borrow::Cow;
use std::path::PathBuf;
use std::time::{Duration, Instant};
use tao::dpi::LogicalSize;
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder};
use tao::platform::windows::WindowExtWindows;
use tao::window::WindowBuilder;
use thoren_engine::{self as engine, dpi, http, Rect, WebContext, WebViewBuilder};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DwmExtendFrameIntoClientArea, DwmSetWindowAttribute, DWMSBT_TRANSIENTWINDOW, DWMWA_SYSTEMBACKDROP_TYPE, DWMWA_USE_IMMERSIVE_DARK_MODE};
use windows::Win32::Graphics::Gdi::{GetStockObject, StretchDIBits, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, BLACK_BRUSH, DIB_RGB_COLORS, HDC, SRCCOPY};
use windows::Win32::UI::Controls::MARGINS;
use windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::{GetClientRect, SetClassLongPtrW, GCLP_HBRBACKGROUND, WM_ERASEBKGND};

/// A dark tint, 45% solid, premultiplied.
const TINT: u32 = 0x7307_080C;

const BAR: &str = r#"<!doctype html><meta charset=utf-8><title>glass bar</title>
<style>html,body{margin:0;background:transparent;font:14px 'Segoe UI';color:#fff;overflow:hidden}
.bar{margin:10px;padding:10px 12px;border-radius:14px;background:rgba(20,24,34,.45);border:1px solid rgba(255,255,255,.25);display:flex;gap:10px;align-items:center}
.solid{background:#fff;color:#111;border:0;border-radius:8px;padding:7px 14px}
input{padding:7px 9px;border-radius:8px;border:0;width:200px}
select{padding:5px;border-radius:8px}
.half{display:inline-block;width:80px;height:24px;background:rgba(255,0,0,.5)}</style>
<div class=bar><button class=solid id=b title="A tooltip from a see-through screen">Click me</button>
<input id=i placeholder="Type here"><select id=s><option>DuckDuckGo</option><option>Brave Search</option><option>Startpage</option></select>
<span class=half></span><span id=o>see-through</span></div>
<script>
const say = t => { window.ipc.postMessage(t); o.textContent = t; };
b.onclick = e => say('clicked ' + e.detail);
b.onmouseenter = () => say('over button');
b.onmouseleave = () => say('left button');
i.onfocus = () => say('input focused');
i.oninput = () => say('typed ' + i.value);
i.onkeydown = e => { if (e.key === 'Enter') say('enter ' + i.value) };
s.onchange = () => say('picked ' + s.value);
onwheel = e => say('wheel ' + Math.sign(e.deltaY));
const mid = e => { const r = e.getBoundingClientRect(); return (r.x + r.width / 2) + ',' + (r.y + r.height / 2); };
window.ipc.postMessage('ready ' + devicePixelRatio + ' ' + mid(b) + ' ' + mid(i) + ' ' + mid(s));
</script>"#;

const CARD: &str = r#"<!doctype html><meta charset=utf-8><title>card</title>
<style>html,body{margin:0;background:transparent;font:14px 'Segoe UI';overflow:hidden}
.card{margin:24px;height:calc(100vh - 48px);box-sizing:border-box;padding:18px;border-radius:18px;color:#fff;background:rgba(30,32,44,.8);box-shadow:0 8px 24px rgba(0,0,0,.6)}
button{padding:7px 14px;border-radius:8px;border:0}</style>
<div class=card><h3 style="margin-top:0">A see-through pop-up</h3><p>Smooth corners and shadow over the page below.</p><button id=c>Card button</button></div>
<script>c.onclick = () => window.ipc.postMessage('card button');
const r = c.getBoundingClientRect(); window.ipc.postMessage('ready ' + devicePixelRatio + ' ' + (r.x + r.width / 2) + ',' + (r.y + r.height / 2));</script>"#;

const PAGE: &str = r#"<!doctype html><meta charset=utf-8><title>web page</title>
<body style="margin:0;background:#fff;font:18px 'Segoe UI';color:#111;padding:28px">
<h1>An ordinary web page</h1><p>Drawn by the engine into its own window, solid.</p>
<div style="height:200px;background:repeating-linear-gradient(45deg,#2a7,#2a7 24px,#fc3 24px,#fc3 48px)"></div></body>"#;

fn serve(request: http::Request<Vec<u8>>) -> http::Response<Cow<'static, [u8]>> {
    let uri = request.uri().to_string();
    let body = match uri.strip_prefix("thoren://").unwrap_or(&uri) {
        u if u.starts_with("glass/bar") => BAR,
        u if u.starts_with("glass/card") => CARD,
        u if u.starts_with("glass/page") => PAGE,
        _ => "<title>not found</title>",
    };
    http::Response::builder().header("Content-Type", "text/html; charset=utf-8").body(Cow::Borrowed(body.as_bytes())).unwrap()
}

fn rect(x: f64, y: f64, w: f64, h: f64) -> Rect {
    Rect { position: dpi::LogicalPosition::new(x, y).into(), size: dpi::LogicalSize::new(w, h).into() }
}

unsafe extern "system" fn erase(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM, _: usize, _: usize) -> LRESULT {
    unsafe {
        if message == WM_ERASEBKGND {
            let mut area = RECT::default();
            let _ = GetClientRect(window, &mut area);
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER { biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32, biWidth: 1, biHeight: 1, biPlanes: 1, biBitCount: 32, biCompression: BI_RGB.0, ..Default::default() },
                ..Default::default()
            };
            StretchDIBits(HDC(wparam.0 as *mut _), 0, 0, area.right, area.bottom, 0, 0, 1, 1, Some((&TINT as *const u32).cast()), &info, DIB_RGB_COLORS, SRCCOPY);
            return LRESULT(1);
        }
        DefSubclassProc(window, message, wparam, lparam)
    }
}

fn glass(window: HWND) {
    unsafe {
        let on: i32 = 1;
        let _ = DwmSetWindowAttribute(window, DWMWA_USE_IMMERSIVE_DARK_MODE, (&on as *const i32).cast(), 4);
        let backdrop = DWMSBT_TRANSIENTWINDOW;
        let _ = DwmSetWindowAttribute(window, DWMWA_SYSTEMBACKDROP_TYPE, (&backdrop as *const windows::Win32::Graphics::Dwm::DWM_SYSTEMBACKDROP_TYPE).cast(), 4);
        let _ = DwmExtendFrameIntoClientArea(window, &MARGINS { cxLeftWidth: 32_000, cxRightWidth: 0, cyTopHeight: 0, cyBottomHeight: 0 });
        SetClassLongPtrW(window, GCLP_HBRBACKGROUND, GetStockObject(BLACK_BRUSH).0 as isize);
        let _ = SetWindowSubclass(window, Some(erase), 7, 0);
    }
}

pub fn run(root: PathBuf) -> ! {
    let event_loop = EventLoopBuilder::<String>::with_user_event().build();
    let window = WindowBuilder::new().with_title("Thoren glass demo").with_inner_size(LogicalSize::new(1000.0, 640.0)).build(&event_loop).expect("window");
    glass(HWND(window.hwnd() as _));
    let mut context = WebContext::new(Some(root.join("Profile")));
    let mut view = |name: &'static str, url: &str, bounds: Rect, see_through: bool| {
        let proxy = event_loop.create_proxy();
        WebViewBuilder::new_with_web_context(&mut context)
            .with_url(url)
            .with_bounds(bounds)
            .with_see_through(see_through)
            .with_custom_protocol("thoren".into(), |_, req| serve(req))
            .with_https_scheme(true)
            .with_ipc_handler(move |req| {
                let _ = proxy.send_event(format!("{name}: {}", req.into_body()));
            })
            .with_background_color((20, 22, 30, 255))
            .with_focused(false)
            .build_as_child(&window)
            .expect(name)
    };
    let bar = view("bar", "thoren://glass/bar", rect(0.0, 0.0, 1000.0, 110.0), true);
    let page = view("page", "thoren://glass/page", rect(0.0, 110.0, 1000.0, 530.0), false);
    let card = view("card", "thoren://glass/card", rect(560.0, 80.0, 420.0, 260.0), true);
    let deadline = Instant::now() + Duration::from_secs(120);
    let mut held = Some((window, bar, page, card));
    event_loop.run(move |event, _, flow| {
        *flow = ControlFlow::WaitUntil(deadline);
        match event {
            Event::UserEvent(message) => println!("{message}"),
            Event::WindowEvent { event: WindowEvent::CloseRequested, .. } => *flow = ControlFlow::Exit,
            Event::LoopDestroyed => {
                drop(held.take());
                engine::shutdown();
                println!("engine stopped");
            }
            _ if Instant::now() >= deadline => *flow = ControlFlow::Exit,
            _ => {}
        }
    })
}
