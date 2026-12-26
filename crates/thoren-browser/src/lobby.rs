//! The window before the browser: the welcome on a new install, "who is browsing?" when there are
//! several profiles, and where they are added, renamed and removed. It is a window and a page of
//! its own; choosing someone starts the browser for them and closes it.

use std::borrow::Cow;
use std::sync::Arc;

use serde_json::{json, Value};
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder};
use tao::window::WindowBuilder;
use thoren_engine::http::Response;
use thoren_engine::{WebContext, WebViewBuilder};

use crate::family::{self, Family, Rules};
use crate::profiles::{self, People};
use crate::{pages, store, tearoff, windows_host};

pub(crate) const PAGE: &str = include_str!("../ui/lobby.html");

#[derive(Clone, Copy, PartialEq)]
pub enum Screen {
    Welcome,
    Pick,
    Manage,
    /// What an update changed.
    News,
}

/// Everything the profile screen itself can ask for.
pub(crate) const PAGE_CMDS: &[&str] = &["ask", "close", "code-kept", "continue", "delete", "drag", "finish", "hello", "history", "minimize", "new-password", "pick", "ready", "recover", "save", "time", "unlock"];

/// A link or a file this start was asked to open.
fn asked_for(argument: &str) -> bool {
    store::is_web_url(argument) || std::path::Path::new(argument).is_absolute() && std::path::Path::new(argument).is_file()
}

/// A value given after a switch, such as the profile after "--profile".
pub(crate) fn after(name: &str) -> Option<String> {
    std::env::args().skip(1).take_while(|a| a != "--").skip_while(|a| a != name).nth(1)
}

/// Decides who this start is for. False when the lobby was shown instead and there is nothing
/// more for this process to do.
pub fn choose() -> bool {
    let root = store::root_dir();
    let mut people = People::load(&root);
    let mut family = Family::load(&root);
    if crate::switch("--profiles") {
        run(Screen::Manage);
        return false;
    }
    // While a kids profile has the browser, every start is theirs.
    if let Some(kid) = family.holder(&people) {
        profiles::use_profile(&kid);
    } else if let Some(id) = after("--profile") {
        let id = if people.get(&id).is_some() { id } else { profiles::FIRST.to_string() };
        profiles::use_profile(&id);
    } else {
        // Started with something to do: that is not the moment to ask who.
        let busy = crate::switch("--new-window") || crate::switch("--private-window") || crate::switch("--tor-window") || std::env::args().skip(1).any(|a| asked_for(&a));
        let new_here = !people.welcomed && !root.join("browser.json").exists() && !root.join("history.log").exists();
        if !busy && new_here {
            run(Screen::Welcome);
            return false;
        }
        if !busy && people.seen != crate::updates::VERSION {
            run(Screen::News);
            return false;
        }
        if !busy && people.ask && people.list.len() > 1 {
            run(Screen::Pick);
            return false;
        }
        profiles::use_profile(&people.last);
    }
    let me = profiles::current();
    if people.last != me {
        people.last = me.to_string();
        people.save(&root);
    }
    if family.has_password() && family.is_kid(me) {
        family::set_window(me);
        if family.locked != me {
            family.locked = me.to_string();
            family.save(&root);
        }
        // A grown-up's windows do not stay open beside it. The one being replaced goes by itself.
        let replaced: Option<usize> = after("--replace").and_then(|w| w.parse().ok());
        for other in people.list.iter().filter(|p| p.id != me) {
            for window in tearoff::windows_of(&other.id).into_iter().filter(|w| Some(*w) != replaced) {
                tearoff::leave(window);
            }
        }
    }
    true
}

/// Starts the browser for a profile, passing on what this start was given. `instead_of` is the
/// window it takes the place of.
fn start_browser(id: &str, instead_of: Option<usize>) -> bool {
    start_with(id, instead_of, std::env::args().skip(1).filter(|a| asked_for(a)).collect())
}

fn start_with(id: &str, instead_of: Option<usize>, passed: Vec<String>) -> bool {
    let Ok(exe) = std::env::current_exe() else { return false };
    let replace = instead_of.map(|w| ["--replace".to_string(), w.to_string()]);
    std::process::Command::new(exe).args(["--profile", id]).args(replace.into_iter().flatten()).args(passed).spawn().is_ok()
}

/// Changing profile from a window leaves one window, not two.
fn switch_to(id: &str, from: Option<usize>, passed: Vec<String>) -> bool {
    match from {
        Some(from) => change_from(id, from, passed),
        None => start_browser(id, None),
    }
}

/// The profile whose window was last asked for, and when.
static ASKED: std::sync::Mutex<Option<(String, std::time::Instant)>> = std::sync::Mutex::new(None);

/// The browser window `from` gives its place to `id`: the window that profile already has, or a new
/// one.
pub(crate) fn change_from(id: &str, from: usize, passed: Vec<String>) -> bool {
    let root = store::root_dir();
    let mut family = Family::load(&root);
    if family.is_kid(id) && family.locked != id {
        family.locked = id.to_string();
        family.save(&root);
    }
    if tearoff::is_of(from, id) {
        tearoff::show(from);
        return true;
    }
    match tearoff::window_of(id) {
        Some(open) => {
            tearoff::show(open);
            tearoff::leave(from);
        }
        // A new window takes a moment to appear: pressing again in that time starts no second one.
        None => {
            let mut asked = ASKED.lock().unwrap_or_else(|e| e.into_inner());
            if !asked.as_ref().is_some_and(|(who, at)| who == id && at.elapsed().as_secs() < 8) {
                if !start_with(id, Some(from), passed) {
                    return false;
                }
                *asked = Some((id.to_string(), std::time::Instant::now()));
            }
        }
    }
    true
}

/// What the page shows.
/// What this lobby has been told. It is forgotten when the window closes.
#[derive(Default)]
pub(crate) struct Session {
    /// The family password was given.
    pub(crate) unlocked: bool,
    /// Windows Hello said yes, so a new password may be set.
    pub(crate) hello_ok: bool,
    /// A new recovery code, to be shown once.
    code: String,
    /// The kid whose history is being looked at.
    history_of: String,
}

pub(crate) fn state(screen: Screen, session: &Session) -> Value {
    let root = store::root_dir();
    let people = People::load(&root);
    let family = Family::load(&root);
    let (day, _) = family::today();
    let list: Vec<Value> = people
        .list
        .iter()
        .map(|p| {
            let picture = if p.picture.is_empty() { String::new() } else { format!("face/{}", p.picture) };
            json!({"id": p.id, "name": p.name, "colour": p.colour, "picture": picture, "first": p.id == profiles::FIRST, "open": windows_host::profile_open(&p.id), "kid": family.kids.get(&p.id).map(|k| json!({"rules": k.rules.to_json(), "used": if k.day == day { k.used / 60 } else { 0 }, "extra": if k.day == day { k.extra / 60 } else { 0 }, "off": k.off == day}))})
        })
        .collect();
    let screen = match screen {
        Screen::Welcome => "welcome",
        Screen::Pick => "pick",
        Screen::Manage => "manage",
        Screen::News => "news",
    };
    let pc = if screen == "welcome" { crate::pc::report() } else { Value::Null };
    let history = people.get(&session.history_of).map(|p| json!({"name": p.name, "visits": crate::history::newest_of(&profiles::folder(&root, &p.id), 500)}));
    let family = json!({"password": family.has_password(), "unlocked": session.unlocked, "locked": family.holder(&people).is_some(), "hello": family.hello, "helloOk": session.hello_ok, "code": session.code, "history": history, "least": family::PASSWORD_LEAST});
    json!({"family": family, "pc": pc, "notes": crate::whatsnew::NOTES, "screen": screen, "people": list, "last": people.last, "ask": people.ask, "colours": profiles::COLOURS, "most": profiles::MOST, "themes": store::THEMES, "version": crate::updates::VERSION})
}

/// The picture the page sent, as a list of bytes: None keeps the one there is, empty removes it.
fn picture(v: &Value) -> Option<Vec<u8>> {
    let list = v.get("picture")?.as_array()?;
    Some(list.iter().take(700_000).filter_map(|b| b.as_u64().and_then(|b| u8::try_from(b).ok())).collect())
}

/// What the welcome, or the form for a new profile, chose: written into that profile's own settings.
fn keep_choices(root: &std::path::Path, id: &str, v: &Value) {
    let file = profiles::folder(root, id).join("browser.json");
    let mut settings = store::Settings::load_from(&file);
    for (key, from) in [("theme", "theme"), ("accent", "accent"), ("gaming_mode", "gaming"), ("thoren_ai", "ai"), ("ai_setup_due", "ai")] {
        if let Some(value) = v.get(from) {
            settings.set_any(key, value);
        }
    }
    if v.get("theme").is_some() {
        settings.glass_follows_theme();
    }
    settings.save_to(&file);
}

/// Returns true when the page is done with.
pub(crate) fn command(body: &str, screen: &mut Screen, session: &mut Session, from: Option<usize>, passed: Vec<String>) -> (bool, Option<String>) {
    let v: Value = serde_json::from_str(body).unwrap_or(Value::Null);
    let text = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    let root = store::root_dir();
    let mut people = People::load(&root);
    let mut said = None;
    let mut family = Family::load(&root);
    let guarded = family.has_password() && !session.unlocked;
    let cmd = text("cmd");
    // Once there is a kids profile, only the grown-up changes profiles or leaves a kid's.
    if guarded && (matches!(cmd.as_str(), "save" | "delete" | "ask" | "history" | "time") || (cmd == "pick" && !family.is_kid(&text("id")))) {
        return (false, Some("Enter the family password first.".to_string()));
    }
    match cmd.as_str() {
        "unlock" => {
            match family.check_password(&text("password"), family::now_secs()) {
                Ok(()) => session.unlocked = true,
                Err(why) => said = Some(why),
            }
            family.save(&root);
        }
        "recover" => {
            let password = text("password");
            if password.chars().count() < family::PASSWORD_LEAST {
                said = Some("Use at least 4 letters or numbers for the new password.".to_string());
            } else {
                match family.check_code(&text("code"), family::now_secs()) {
                    Ok(()) => match family.set_password(&password) {
                        Ok(code) => (session.code, session.unlocked) = (code, true),
                        Err(why) => said = Some(why.to_string()),
                    },
                    Err(why) => said = Some(why),
                }
                family.save(&root);
            }
        }
        "new-password" if session.hello_ok || session.unlocked => match family.set_password(&text("password")) {
            Ok(code) => {
                (session.code, session.unlocked, session.hello_ok) = (code, true, false);
                family.save(&root);
            }
            Err(why) => said = Some(why.to_string()),
        },
        "code-kept" => session.code.clear(),
        // More time today, no limits today, or back to the usual rules.
        "time" => {
            if let Some(kid) = family.kids.get_mut(&text("id")) {
                let (day, _) = family::today();
                match text("do").as_str() {
                    "add" => kid.give(&day, family::now_secs(), v.get("minutes").and_then(Value::as_u64).unwrap_or(0).min(720) * 60),
                    "off" => kid.free_today(&day),
                    "usual" => kid.take_back(),
                    _ => {}
                }
                family.save(&root);
            }
        }
        "history" => session.history_of = text("id"),
        "pick" => {
            let id = text("id");
            if people.get(&id).is_some() {
                // Who holds the browser from now on.
                family.locked = if family.is_kid(&id) { id.clone() } else { String::new() };
                if family.has_password() {
                    family.save(&root);
                }
                people.last = id.clone();
                people.save(&root);
                // The screen only goes once their window is on its way.
                if !switch_to(&id, from, passed) {
                    return (false, Some("Thoren could not open that profile. Try again in a moment.".to_string()));
                }
                return (true, None);
            }
        }
        "save" => {
            let (id, name, colour, bytes) = (text("id"), text("name"), text("colour"), picture(&v));
            // The first profile is the grown-up's own and cannot be a kid's.
            let kid = id != profiles::FIRST && v.get("kid").and_then(Value::as_bool).unwrap_or(false);
            if kid && !family.has_password() {
                match family.set_password(&text("password")) {
                    Ok(code) => (session.code, session.unlocked) = (code, true),
                    Err(why) => return (false, Some(why.to_string())),
                }
            }
            let id = if id.is_empty() {
                let Some(new) = people.add(&root, &name, &colour, bytes.as_deref()) else {
                    return (false, Some("There cannot be more profiles than this.".to_string()));
                };
                keep_choices(&root, &new, &v);
                new
            } else {
                people.change(&root, &id, &name, &colour, bytes.as_deref());
                id
            };
            people.save(&root);
            if kid {
                let rules = Rules::from_json(v.get("rules").unwrap_or(&Value::Null));
                family.kids.entry(id).or_default().rules = rules;
                family.hello = v.get("hello").and_then(Value::as_bool).unwrap_or(family.hello);
                family.save(&root);
            } else if family.is_kid(&id) {
                family.forget(&id);
                family.save(&root);
            }
        }
        "delete" => {
            let id = text("id");
            if windows_host::profile_open(&id) {
                said = Some("Close this profile's windows first.".to_string());
            } else if let Err(why) = people.remove(&root, &id) {
                said = Some(why.to_string());
            } else if family.is_kid(&id) {
                family.forget(&id);
                family.save(&root);
            }
            people.save(&root);
        }
        "ask" => {
            people.ask = v.get("on").and_then(Value::as_bool).unwrap_or(true);
            people.save(&root);
        }
        "continue" if *screen == Screen::News => {
            people.seen = crate::updates::VERSION.into();
            people.welcomed = true;
            people.save(&root);
            if people.ask && people.list.len() > 1 {
                *screen = Screen::Pick;
            } else {
                start_browser(&people.last, None);
                return (true, None);
            }
        }
        "finish" if *screen == Screen::Welcome => {
            people.change(&root, profiles::FIRST, &text("name"), &text("colour"), picture(&v).as_deref());
            people.welcomed = true;
            people.seen = crate::updates::VERSION.into();
            people.last = profiles::FIRST.into();
            people.save(&root);
            keep_choices(&root, profiles::FIRST, &v);
            start_browser(profiles::FIRST, None);
            return (true, None);
        }
        _ => {}
    }
    (false, said)
}

fn serve(path: &str, assets: &pages::Assets, request: &thoren_engine::http::Request<Vec<u8>>) -> Response<Cow<'static, [u8]>> {
    let reply = |mime: &str, body: Cow<'static, [u8]>| Response::builder().header("Content-Type", mime).header("Cache-Control", "no-store").header("X-Content-Type-Options", "nosniff").header("Content-Security-Policy", "default-src 'self'; script-src 'self' 'unsafe-inline'; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob:; frame-ancestors 'none'").body(body).unwrap();
    if path.is_empty() {
        return reply("text/html; charset=utf-8", Cow::Borrowed(PAGE.as_bytes()));
    }
    if let Some(name) = path.strip_prefix("face/") {
        let bytes = profiles::picture_file(&store::root_dir(), name).and_then(|f| std::fs::read(f).ok()).unwrap_or_default();
        return reply("image/png", Cow::Owned(bytes));
    }
    // The logo, the shared style and the theme's colours.
    pages::serve(request, assets)
}

enum LobbyEv {
    Page(String),
    /// What Windows Hello said.
    Hello(bool),
}

pub fn run(screen: Screen) {
    let Some(_only) = windows_host::Lobby::alone() else { return };
    let event_loop = EventLoopBuilder::<LobbyEv>::with_user_event().build();
    let proxy = event_loop.create_proxy();
    let hello_proxy = event_loop.create_proxy();
    let window = WindowBuilder::new()
        .with_title("Thoren Browser")
        .with_decorations(false)
        .with_inner_size(tao::dpi::LogicalSize::new(1000.0, 680.0))
        .with_min_inner_size(tao::dpi::LogicalSize::new(720.0, 560.0))
        .with_visible(false)
        .build(&event_loop)
        .expect("window");
    crate::set_logo(crate::hwnd_of(&window));
    if let Some(screen) = window.current_monitor() {
        let (area, size, at) = (screen.size(), window.outer_size(), screen.position());
        window.set_outer_position(tao::dpi::PhysicalPosition::new(at.x + (area.width.saturating_sub(size.width) / 2) as i32, at.y + (area.height.saturating_sub(size.height) / 2) as i32));
    }
    crate::pane::style(crate::hwnd_of(&window), &crate::pane::Look { solid: pages::theme_bg("graphite"), ..Default::default() });

    let settings = {
        // The colours of whoever was here last.
        let root = store::root_dir();
        let last = People::load(&root).last;
        store::Settings::load_from(&profiles::folder(&root, &last).join("browser.json"))
    };
    let assets = Arc::new(pages::Assets::new());
    *assets.theme.write().unwrap() = pages::theme_css(settings.s("theme"), settings.s("accent"), true, 232);
    let engine_dir = store::root_dir().join("Lobby").join("Engine");
    match crate::web_engine::start(&engine_dir, &settings, None) {
        Ok(()) => {}
        Err(thoren_engine::Error::AlreadyRunning) => return,
        Err(e) => return crate::message_box(&format!("Thoren Browser's page engine could not start.\n\n({e})")),
    }
    let mut context = WebContext::new(Some(engine_dir.join("Default")));
    let (br, bg, bb) = pages::theme_bg(settings.s("theme"));
    let served = assets.clone();
    let built = WebViewBuilder::new_with_web_context(&mut context)
        .with_url("https://thoren.lobby/")
        .with_custom_protocol("thoren".into(), move |_, request| {
            let uri = request.uri().to_string();
            let rest = uri.strip_prefix("thoren://").or_else(|| uri.strip_prefix("https://thoren.")).unwrap_or("");
            let path = rest.split_once('/').map_or("", |(_, p)| p).split(['?', '#']).next().unwrap_or("").to_string();
            serve(&path, &served, &request)
        })
        .with_ipc_handler(move |request: thoren_engine::http::Request<String>| {
            let _ = proxy.send_event(LobbyEv::Page(request.into_body()));
        })
        .with_navigation_handler(|u| u.starts_with("https://thoren.lobby/"))
        .with_new_window_req_handler(|_, _| thoren_engine::NewWindowResponse::Deny)
        .with_background_color((br, bg, bb, 255))
        .with_https_scheme(true)
        .with_browser_accelerator_keys(false)
        .with_hotkeys_zoom(false)
        .with_devtools(cfg!(debug_assertions))
        .build(&window);
    let view = match built {
        Ok(view) => view,
        Err(e) => {
            crate::message_box(&format!("Thoren Browser could not open its window.\n\n({e})"));
            thoren_engine::shutdown();
            return;
        }
    };
    window.set_visible(true);
    window.set_maximized(true);
    crate::splash::hand_over(crate::hwnd_of(&window));

    let mut screen = screen;
    let mut session = Session::default();
    let hwnd = crate::hwnd_of(&window).0 as isize;
    event_loop.run(move |event, _, flow| {
        *flow = ControlFlow::Wait;
        match event {
            Event::WindowEvent { event: WindowEvent::CloseRequested, .. } => *flow = ControlFlow::Exit,
            Event::LoopDestroyed => {
                // Off the screen first, so it does not stand there while the engine stops.
                window.set_visible(false);
                thoren_engine::shutdown()
            }
            Event::UserEvent(LobbyEv::Hello(yes)) => {
                session.hello_ok = yes && Family::load(&store::root_dir()).hello;
                let said = (!session.hello_ok).then_some("Windows Hello did not say yes.");
                let _ = view.evaluate_script(&format!("window.lobby && lobby({}, {})", state(screen, &session), json!(said)));
            }
            Event::UserEvent(LobbyEv::Page(body)) => {
                let cmd = serde_json::from_str::<Value>(&body).ok().and_then(|v| v.get("cmd")?.as_str().map(str::to_string)).unwrap_or_default();
                match cmd.as_str() {
                    "close" => *flow = ControlFlow::Exit,
                    "minimize" => window.set_minimized(true),
                    "drag" if !window.is_maximized() => {
                        let _ = window.drag_window();
                    }
                    "hello" if Family::load(&store::root_dir()).hello => {
                        let proxy = hello_proxy.clone();
                        std::thread::spawn(move || {
                            let yes = crate::hello::answer(hwnd, "Set a new family password for Thoren Browser") == crate::hello::Answer::Yes;
                            let _ = proxy.send_event(LobbyEv::Hello(yes));
                        });
                    }
                    _ => {
                        let from = after("--from").and_then(|w| w.parse().ok());
                        let passed = std::env::args().skip(1).filter(|a| asked_for(a)).collect();
                        let (done, said) = command(&body, &mut screen, &mut session, from, passed);
                        if done {
                            *flow = ControlFlow::Exit;
                            window.set_visible(false);
                        } else {
                            let _ = view.evaluate_script(&format!("window.lobby && lobby({}, {})", state(screen, &session), json!(said)));
                        }
                    }
                }
            }
            _ => {}
        }
    });
}

#[cfg(test)]
mod screen_tests {
    #[test]
    fn every_button_on_the_profile_screen_is_listened_to() {
        for part in include_str!("../ui/lobby.html").split("cmd: '").skip(1) {
            let cmd = part.split('\'').next().unwrap();
            assert!(super::PAGE_CMDS.contains(&cmd), "{cmd} would be dropped");
        }
    }
}
