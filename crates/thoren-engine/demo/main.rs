//! A small window on the new engine: a toolbar page and a web page, with `--selftest` to check
//! that pages, messages, scripts, blocking, pop-ups and screenshots work, then quit.

mod glass;

use std::borrow::Cow;
use std::path::PathBuf;
use std::time::{Duration, Instant};
use tao::dpi::LogicalSize;
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder};
use tao::window::WindowBuilder;
use thoren_engine::{self as engine, dpi, http, NewWindowResponse, Rect, WebContext, WebViewBuilder};

#[derive(Debug)]
enum Ev {
    Toolbar(String),
    Page(String),
    Frame(String),
    Note(String),
}

const TOOLBAR: &str = r#"<!doctype html><meta charset=utf-8><title>toolbar</title>
<style>body{font:14px 'Segoe UI';margin:0;padding:12px;background:#1b1d22;color:#e8e8e8}
input{width:60%;padding:6px 8px;border:1px solid #444;border-radius:6px;background:#111;color:#eee}
button{padding:6px 14px;margin-left:6px}</style>
<input id=u value="https://example.com"><button onclick="window.ipc.postMessage('go:'+u.value)">Go</button> <span id=s></span>
<script>window.ipc.postMessage('ready');</script>"#;

const PAGE: &str = r#"<!doctype html><meta charset=utf-8><title>engine page</title>
<body style="font:16px 'Segoe UI';padding:24px"><h1>Thoren on its own Chromium</h1><p id=r></p>
<iframe src="https://thoren.frame/inner" style="width:420px;height:60px;border:1px solid #ccc"></iframe>
<script>
const v = document.createElement('video');
window.ipc.postMessage('report:' + JSON.stringify({
  early: window.__early || null,
  h264: v.canPlayType('video/mp4; codecs="avc1.42E01E"'),
  aac: v.canPlayType('audio/mp4; codecs="mp4a.40.2"'),
  vp9: v.canPlayType('video/webm; codecs="vp9"'),
  av1: v.canPlayType('video/mp4; codecs="av01.0.05M.08"'),
  opus: v.canPlayType('audio/webm; codecs="opus"'),
  mp3: v.canPlayType('audio/mpeg'),
  ua: navigator.userAgent
}));
r.textContent = 'Page, scripts and messages work.';
</script>"#;

const FRAME: &str = r#"<!doctype html><meta charset=utf-8><body style="font:13px 'Segoe UI'">A frame from another site.
<script>window.ipc.postMessage('frame-scripts:' + (window.__all || 'missing'));</script>"#;

fn serve(request: http::Request<Vec<u8>>) -> http::Response<Cow<'static, [u8]>> {
    let uri = request.uri().to_string();
    let body = match uri.strip_prefix("thoren://").unwrap_or(&uri) {
        u if u.starts_with("demo/toolbar") => TOOLBAR,
        u if u.starts_with("demo/page") => PAGE,
        u if u.starts_with("frame/") => FRAME,
        _ => "<title>not found</title>",
    };
    http::Response::builder().header("Content-Type", "text/html; charset=utf-8").body(Cow::Borrowed(body.as_bytes())).unwrap()
}

fn rect(x: f64, y: f64, w: f64, h: f64) -> Rect {
    Rect { position: dpi::LogicalPosition::new(x, y).into(), size: dpi::LogicalSize::new(w, h).into() }
}

fn main() {
    if let Some(code) = engine::run_helper_process() {
        std::process::exit(code);
    }
    let selftest = std::env::args().any(|a| a == "--selftest");
    let shot = std::env::args().skip_while(|a| a != "--shot").nth(1).map(PathBuf::from);
    let probe = std::env::args().skip_while(|a| a != "--probe").nth(1);
    let root = std::env::var_os("THOREN_DEMO_DIR").map(PathBuf::from).unwrap_or_else(|| std::env::temp_dir().join("thoren-engine-demo"));
    let started = Instant::now();
    engine::init(engine::Options {
        root_dir: root.clone(),
        profile_dir: root.join("Profile"),
        switches: ["--no-pings".to_string(), "--disable-domain-reliability".to_string()]
            .into_iter()
            .chain(std::env::var("THOREN_DEMO_SWITCHES").unwrap_or_default().split_whitespace().map(str::to_string))
            .collect(),
        preferences: vec![("credentials_enable_service".into(), false.into())],
        debugging_port: None,
        own_switches: &[],
        on_relaunch: Some(Box::new(|args| println!("relaunched with {args:?}"))),
    })
    .expect("engine");
    println!("engine ready in {} ms", started.elapsed().as_millis());
    if std::env::args().any(|a| a == "--glass") {
        glass::run(root);
    }

    let event_loop = EventLoopBuilder::<Ev>::with_user_event().build();
    let proxy = event_loop.create_proxy();
    let window = WindowBuilder::new()
        .with_title("Thoren engine demo")
        .with_inner_size(LogicalSize::new(1100.0, 750.0))
        .build(&event_loop)
        .expect("window");
    let mut context = WebContext::new(Some(root.join("Profile")));
    let p = proxy.clone();
    let toolbar = WebViewBuilder::new_with_web_context(&mut context)
        .with_url("thoren://demo/toolbar")
        .with_bounds(rect(0.0, 0.0, 1100.0, 64.0))
        .with_custom_protocol("thoren".into(), |_, req| serve(req))
        .with_https_scheme(true)
        .with_ipc_handler(move |req| {
            let _ = p.send_event(Ev::Toolbar(req.into_body()));
        })
        .with_background_color((27, 29, 34, 255))
        .build_as_child(&window)
        .expect("toolbar");
    let (p1, p2, p3, p4, p5) = (proxy.clone(), proxy.clone(), proxy.clone(), proxy.clone(), proxy.clone());
    let page = WebViewBuilder::new_with_web_context(&mut context)
        .with_bounds(rect(0.0, 64.0, 1100.0, 686.0))
        .with_custom_protocol("thoren".into(), |_, req| serve(req))
        .with_https_scheme(true)
        .with_devtools(true)
        .with_initialization_script_for_main_only("window.__early = 'yes';", true)
        .with_initialization_script_for_main_only("window.__all = 'yes';", false)
        .with_ipc_handler(move |req| {
            let from = req.uri().to_string();
            let _ = p1.send_event(Ev::Page(format!("{}|{from}", req.into_body())));
        })
        .with_navigation_handler(move |u| {
            let allowed = !u.contains("blocked");
            if !allowed {
                let _ = p2.send_event(Ev::Note(format!("navigation blocked: {u}")));
            }
            allowed
        })
        .with_new_window_req_handler(move |u, _| {
            let _ = p3.send_event(Ev::Note(format!("new window asked: {u}")));
            NewWindowResponse::Deny
        })
        .with_document_title_changed_handler(move |t| {
            let _ = p4.send_event(Ev::Note(format!("title: {t}")));
        })
        .with_on_page_load_handler(move |e, u| {
            let _ = p5.send_event(Ev::Note(format!("load {e:?}: {u}")));
        })
        .build_as_child(&window)
        .expect("page");
    let f = proxy.clone();
    page.on_frame_message(move |req| {
        let _ = f.send_event(Ev::Frame(format!("{}|{}", req.body(), req.uri())));
    });
    page.on_load_result(move |view, r| {
        println!("load result: nav {} {} error {:?} http {}", r.navigation, r.url, r.error.as_ref().map(|e| (e.code, e.name.clone())), r.http_status);
        if r.error.is_some() || r.url.starts_with("http") {
            let v = view.clone();
            let _ = view.evaluate_script_with_callback("location.href + ' | ' + (document.body ? document.body.innerText.slice(0, 120) : 'no body')", move |a| {
                println!("shown: {a} url() = {:?}", v.url());
            });
        }
    });
    page.on_address(|_, a| println!("address: {a}"));
    let t0 = Instant::now();
    page.on_navigation(move |_, n| {
        println!("navigating at {} ms: {} {} history {} redirect {} gesture {}", t0.elapsed().as_millis(), n.id, n.url, n.history, n.redirected, n.user_gesture);
        true
    });
    page.on_fullscreen(|_, on| println!("fullscreen {on}"));
    page.on_favicon(|_, u| println!("favicon {u}"));
    match &probe {
        Some(url) => page.load_url(url).expect("load"),
        None => page.load_url("thoren://demo/page").expect("load"),
    }

    let deadline = Instant::now() + Duration::from_secs(8);
    let (mut checked, mut over) = (false, false);
    event_loop.run(move |event, _, flow| {
        *flow = if selftest { ControlFlow::WaitUntil(deadline) } else { ControlFlow::Wait };
        if selftest && !over && Instant::now() >= deadline {
            over = true;
            println!("selftest finished");
            *flow = ControlFlow::Exit;
        }
        if over {
            *flow = ControlFlow::Exit;
        }
        match event {
            Event::UserEvent(Ev::Toolbar(m)) => {
                println!("toolbar: {m}");
                if let Some(url) = m.strip_prefix("go:") {
                    let _ = page.load_url(url);
                }
            }
            Event::UserEvent(Ev::Frame(m)) => println!("frame: {m}"),
            Event::UserEvent(Ev::Note(m)) => {
                println!("{m}");
                let _ = toolbar.evaluate_script(&format!("s.textContent = {}", serde_json::Value::String(m)));
            }
            Event::UserEvent(Ev::Page(m)) => {
                println!("page: {m}");
                if selftest && !checked && m.starts_with("report:") {
                    checked = true;
                    for script in ["1 + 2", "document.title", "typeof window.ipc.postMessage + ' ' + Object.isFrozen(window.ipc)", "undefined", "throw new Error('x')"] {
                        let _ = page.evaluate_script_with_callback(script, move |r| println!("eval {script:?} => {r}"));
                    }
                    let _ = page.evaluate_script("window.open('https://example.com/popup'); setTimeout(() => location.href = 'https://thoren.demo/blocked', 300)");
                    // As if clicked: a pop-up the person asked for.
                    let clicked = serde_json::json!({ "expression": "window.open('https://example.com/clicked')", "userGesture": true }).to_string();
                    let _ = page.devtools("Runtime.evaluate", &clicked, |_| {});
                    let shot = shot.clone();
                    let _ = page.devtools("Page.captureScreenshot", "{}", move |r| match r {
                        Ok(json) => {
                            let data = serde_json::from_str::<serde_json::Value>(&json).ok().and_then(|v| v["data"].as_str().map(str::to_string)).unwrap_or_default();
                            println!("screenshot: {} characters of PNG", data.len());
                            if let Some(path) = &shot {
                                let _ = std::fs::write(path, data);
                            }
                        }
                        Err(e) => println!("screenshot failed: {e}"),
                    });
                    println!("url now: {:?}", page.url());
                }
            }
            Event::WindowEvent { event: WindowEvent::CloseRequested, .. } => *flow = ControlFlow::Exit,
            Event::LoopDestroyed => {
                let began = Instant::now();
                engine::shutdown();
                println!("engine stopped in {} ms", began.elapsed().as_millis());
            }
            _ => {}
        }
    });
}
