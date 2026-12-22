//! The main menu (the three-line button) and what it does: new windows, full screen,
//! screenshots and clearing data.

use webview2_com::CallDevToolsProtocolMethodCompletedHandler;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;

use serde_json::{json, Value};
use tao::window::Fullscreen;
use webview2_com::CapturePreviewCompletedHandler;
use webview2_com::Microsoft::Web::WebView2::Win32::COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_PNG;
use windows::core::HSTRING;
use windows::Win32::System::Com::{STGM_CREATE, STGM_WRITE};
use windows::Win32::UI::Shell::SHCreateStreamOnFileEx;

use crate::{item, item_x, sep, shields, store, App, Ev, Mode, NEWTAB, SETTINGS};

const MENU_W: f64 = 292.0;

fn row(icon: &str, mut v: Value) -> Value {
    v["icon"] = json!(icon);
    v
}

fn sub(icon: &str, id: &str, label: &str, items: Vec<Value>) -> Value {
    json!({"icon": icon, "id": id, "label": label, "sub": items})
}

fn short(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        text.to_string()
    } else {
        format!("{}…", text.chars().take(max).collect::<String>())
    }
}

/// Thoren Antivirus, when it is installed (next to the browser, or wherever its setup put it).
fn antivirus_exe() -> Option<PathBuf> {
    let beside = std::env::current_exe().ok().and_then(|e| e.parent().map(|d| d.to_path_buf()));
    let installed = winreg::RegKey::predef(winreg::enums::HKEY_LOCAL_MACHINE)
        .open_subkey(thoren_core::installer::UNINSTALL_KEY)
        .and_then(|k| k.get_value::<String, _>("InstallLocation"))
        .ok()
        .map(PathBuf::from);
    beside.into_iter().chain(installed).map(|d| d.join(thoren_core::EXE_NAME)).find(|p| p.is_file())
}

impl App {
    /// Opens the main menu under its button; `open` jumps straight to one of its sub menus.
    pub(crate) fn app_menu(&mut self, open: &str) {
        let tab = self.active_tab();
        let url = tab.map(|t| t.url.clone()).unwrap_or_default();
        let zoom = tab.map(|t| (t.zoom * 100.0).round()).unwrap_or(100.0);
        let page = store::is_web_url(&url) && !crate::pages::is_internal(&url);

        let mut past = vec![item("history", "", "Show all history", "Ctrl+H"), sep()];
        if self.closed.is_empty() {
            past.push(json!({"note": "No recently closed tabs."}));
        } else {
            past.push(item("tab-reopen", "", "Reopen last closed tab", "Ctrl+Shift+T"));
            past.extend(self.closed.iter().rev().take(8).map(|(u, _)| item("closed-open", u, &short(u.trim_start_matches("https://").trim_end_matches('/'), 36), "")));
        }
        let marked = self.settings.is_bookmarked(&url);
        let mut marks = vec![
            item_x("bar-bookmark", "", if marked { "Remove this page" } else { "Bookmark this page" }, "Ctrl+D", false, !page),
            item("bar-toggle", "", if self.settings.b("show_bookmarks_bar") { "Hide bookmarks bar" } else { "Show bookmarks bar" }, ""),
            item("bar-manage", "", "Manage bookmarks", ""),
            item("settings", "bookmarks", "Import bookmarks…", ""),
            sep(),
            item_x("tab-later", &self.active.to_string(), if self.settings.in_reading(&url) { "Remove from reading list" } else { "Read this page later" }, "", false, !page),
            item("bar-reading", "", &match self.settings.reading.len() {
                0 => "Reading list".to_string(),
                n => format!("Reading list ({n} unread)"),
            }, ""),
        ];
        if !self.settings.bookmarks.is_empty() {
            marks.push(sep());
            marks.extend(self.settings.bookmarks.iter().take(10).map(|b| item("bm-open", &b.url, &short(&b.title, 34), "")));
        }

        let quick = self.settings.is_shortcut(&url);
        let share = vec![
            json!({"act": "copy-link", "arg": "", "label": "Copy link", "copy": url, "disabled": !page}),
            item_x("pdf", "", "Save page as PDF…", "", false, !page),
            item_x("screenshot", "", "Save a screenshot", "", false, tab.is_none()),
            item_x("ocr", "", "Screenshot to text", "Ctrl+Shift+X", false, tab.is_none()),
            item_x("star-quick", "", if quick { "Remove from new tab page" } else { "Add to new tab page" }, "", false, !page),
        ];
        let tools = vec![item("open-file", "", "Open a file…", "Ctrl+O"), item("devtools", "", "Developer tools", "F12"), item("fullscreen", "", "Full screen", "F11"), item("win-restart", "", "Restart browser", "")];
        let split = self.partner_of(self.active).is_some();
        let window = vec![
            item(if split { "split-end" } else { "split-new" }, "", if split { "Close split view" } else { "Split view (two pages)" }, ""),
            item("win-vertical", "", if self.vertical() { "Show tabs at the top" } else { "Show tabs vertically" }, ""),
            item("win-focus", "", if self.modes.focus { "Leave focus mode" } else { "Focus mode" }, "Ctrl+Shift+F"),
            item("win-name", "", "Name window…", ""),
        ];
        let help = vec![item("settings", "shortcuts", "Keyboard shortcuts", ""), item("settings", "about", "About Thoren Browser", "")];
        let clear = vec![
            json!({"note": "Deletes history, cookies, cache, site storage, saved logins and the recent lists. You will be signed out of websites. Bookmarks stay."}),
            item_x("clear-data", "", "Delete now", "", true, false),
        ];

        let mut items = vec![
            row("tab", item("tab-new", "", "New tab", "Ctrl+T")),
            row("window", item("win-new", "", "New window", "Ctrl+N")),
            row("mask", item("tab-newprivate", "", "New private tab", "")),
            row("maskwin", item("win-private", "", "New private window", "Ctrl+Shift+N")),
            row("tor", item("win-tor", "", "New Tor window", "")),
            sep(),
            row("shield", item("shields", "", "Thoren Shields", "")),
            row("game", item("gaming", "", if self.gaming_on() { "Turn off gaming mode" } else { "Turn on gaming mode" }, "Ctrl+Shift+G")),
            row("sidebar", item_x("gx-sidebar", "", if self.side_active() { "Hide sidebar" } else { "Show sidebar" }, "", false, false)),
        ];
        if !self.new_version.is_empty() {
            items.insert(0, row("download", item("update-get", "", &format!("Get version {}", self.new_version), "")));
        }
        if antivirus_exe().is_some() {
            items.push(row("av", item("antivirus", "", "Thoren Antivirus", "")));
        }
        items.extend([
            sep(),
            row("key", item("settings", "privacy", "Passwords and privacy", "")),
            sub("history", "history", "History", past),
            sub("bookmark", "bookmarks", "Bookmarks", marks),
            row("download", item("downloads", "", "Downloads", "Ctrl+J")),
            sub("trash", "clear", "Delete browsing data…", clear),
            sep(),
            json!({"zoom": zoom}),
            sep(),
            row("print", item_x("print", "", "Print…", "Ctrl+P", false, tab.is_none())),
            row("find", item("find", "", "Find on page", "Ctrl+F")),
            row("reader", item_x("reader", "", "Reader and read aloud", "F9", false, tab.is_none())),
            // Always clickable: while it is off, its panel is where it is switched on.
            row("spark", item("ai", "", "Thoren AI", if !self.settings.ai_may("assistant") { "Blocked" } else if self.settings.b("thoren_ai") { "" } else { "Off" })),
            row("video", item_x("popout", "", "Pop out video", "", false, tab.is_none())),
            row("game", item("arcade", "", "Mini games", "")),
            sub("split", "window", "Window and tabs", window),
            sub("share", "share", "Save and share", share),
            sub("tools", "tools", "More tools", tools),
            sep(),
            sub("help", "help", "Help", help),
            row("gear", item("settings", "", "Settings", "Ctrl+,")),
            row("exit", item("win-close", "", "Close window", "")),
        ]);

        if crate::family::window_is_kid() {
            crate::family::trim_menu(&mut items);
        }
        let (w, _) = self.size();
        // It hangs from the address bar row like the other popups, its right edge on the button's.
        let (y, up) = self.hang_line();
        let x = self.hang_x(w - self.menu_from_right, MENU_W);
        let rows: f64 = items.iter().map(|i| if i.get("sep").is_some() { 9.0 } else if i.get("zoom").is_some() { 36.0 } else { 30.0 }).sum();
        let js = format!("showMenu({}, {})", Value::Array(items), json!(open));
        self.menu_at = (x.max(0.0), y, MENU_W);
        self.hang_up = up;
        self.show_overlay(Mode::Menu, x, y, MENU_W, (rows + 14.0).min(self.hang_room()), js);
        self.app_menu_open = true;
    }

    /// The menu changed page (a sub menu), so its window grows or shrinks to fit.
    pub(crate) fn resize_menu(&mut self, wanted: f64) {
        if self.mode != Mode::Menu {
            return;
        }
        let (x, y, w) = self.menu_at;
        let (_, h) = self.size();
        // A sub menu opened low in the window moves up instead of being squeezed; one hanging upward
        // keeps its bottom edge where it is.
        let y = self.menu_bottom.map_or(y.min(h - wanted - 4.0), |bottom| bottom - wanted).max(0.0);
        if self.overlay.is_some() {
            let h = wanted.min(h - y - 4.0);
            self.place_overlay(x, y, w, h);
        }
    }

    /// Shows the article alone, with read aloud; a second time closes it (ui/reader.js).
    pub(crate) fn reader_view(&mut self, tab: u32) {
        self.tab_script(tab, include_str!("../ui/reader.js"));
    }

    /// Opens the reader, if it is not open, and starts reading. A page may only speak after a
    /// click; the click was in our own window, so the engine is told so.
    pub(crate) fn read_aloud(&mut self, tab: u32) {
        let Some(core) = self.tab_index(tab).and_then(|i| self.tabs[i].view.webview()) else { return };
        let script = format!("if(!window.__thorenReader){{{}}}\nwindow.__thorenRead&&window.__thorenRead()", include_str!("../ui/reader.js"));
        let args = json!({"expression": script, "userGesture": true}).to_string();
        let done = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(|_, _| Ok(())));
        unsafe {
            let _ = core.CallDevToolsProtocolMethod(&HSTRING::from("Runtime.evaluate"), &HSTRING::from(args), &done);
        }
    }

    /// Menu entries that are not part of the tab and bookmark menus. False when `act` is not one.
    pub(crate) fn app_menu_action(&mut self, act: &str, arg: &str) -> bool {
        if self.kid_refused(act) {
            return true;
        }
        match act {
            "win-new" => self.open_window(false),
            "gaming" => self.toggle_gaming(),
            "win-private" => self.open_window(true),
            "win-tor" => self.open_tor_window(),
            "tor-newid" => self.tor_new_identity(),
            "tor-about" => self.open_tab("https://support.torproject.org/", true),
            "win-restart" => self.restart(),
            "win-close" => self.quit(),
            "shields" => self.show_drawer("shields"),
            "downloads" => self.show_drawer("downloads"),
            "antivirus" => {
                if let Some(p) = antivirus_exe() {
                    // Through Explorer, so Windows can ask for the administrator approval it needs.
                    crate::limits::spawn_outside(std::process::Command::new("explorer.exe").raw_arg(format!("\"{}\"", p.display())));
                }
            }
            "settings" => self.open_settings(arg),
            "history" => self.open_history(),
            "open-file" => self.pick_media(),
            "ocr" => self.start_ocr(),
            "popout" => self.pop_out_video(),
            "arcade" => self.open_arcade(),
            "closed-open" => {
                if !self.room_for_tab() {
                    self.tab_limit_notice();
                } else if let Some(i) = self.closed.iter().rposition(|(u, _)| u == arg) {
                    let (u, pinned) = self.closed.remove(i);
                    self.open_tab_ex(&u, false, pinned, true);
                }
            }
            "clear-data" => self.clear_browsing_data(),
            "print" | "pdf" => {
                if let Some(t) = self.active_tab() {
                    let _ = t.view.print();
                }
            }
            "find" => self.open_find(),
            "reader" => self.reader_view(self.active),
            "ai" => self.set_drawer(Some("ai".into())),
            "devtools" => self.ask_devtools(),

            "fullscreen" => self.toggle_fullscreen(),
            "screenshot" => self.screenshot(),
            "copy-link" => {}
            _ => return false,
        }
        true
    }

    fn show_drawer(&mut self, name: &str) {
        if self.drawer_open.as_deref() != Some(name) {
            self.set_drawer(Some(name.into()));
        }
    }

    pub(crate) fn clear_browsing_data(&mut self) {
        self.clear_recent();
        crate::history::clear();
        self.closed.clear();
        if let Some(t) = self.tabs.iter().find(|t| t.view.loaded()) {
            let _ = t.view.clear_all_browsing_data();
        }
    }

    /// A new window is a second copy of the program that shares the profile and settings.
    pub(crate) fn open_window(&mut self, private: bool) {
        if self.restart_needed {
            self.notice("warn", "Restart needed", "Some settings need a restart first. Choose Restart now in Settings, then open the new window.");
            return;
        }
        // From a Tor window, every new window is a Tor window too: nobody leaves Tor by accident.
        if crate::tor::is_window() {
            return self.open_tor_window();
        }
        if let Ok(exe) = std::env::current_exe() {
            let _ = std::process::Command::new(exe).arg(if private && !crate::family::window_is_kid() { "--private-window" } else { "--new-window" }).args(crate::profiles::args()).spawn();
        }
    }

    /// A window where every page goes through the Tor network.
    pub(crate) fn open_tor_window(&mut self) {
        if crate::family::window_is_kid() {
            return;
        }
        if self.restart_needed {
            self.notice("warn", "Restart needed", "Some settings need a restart first. Choose Restart now in Settings, then open the new window.");
            return;
        }
        if let Ok(exe) = std::env::current_exe() {
            let _ = std::process::Command::new(exe).arg("--tor-window").args(crate::profiles::args()).spawn();
        }
    }

    /// New paths through the Tor network for what is opened from now on.
    pub(crate) fn tor_new_identity(&mut self) {
        let done = crate::tor::new_identity();
        let said = if done { "New Tor paths made. Sites you open from now on cannot be linked to the ones before." } else { "Tor is not ready yet." };
        if let Some(t) = self.active_tab() {
            let _ = t.view.evaluate_script(&format!("(()=>{{const d=document.createElement('div');d.textContent={};d.style.cssText='position:fixed;top:16px;left:50%;transform:translateX(-50%);z-index:2147483647;padding:10px 18px;border-radius:20px;background:#000c;color:#fff;font:600 13px Segoe UI,sans-serif;pointer-events:none';(document.fullscreenElement||document.documentElement).appendChild(d);setTimeout(()=>d.remove(),3200)}})()", json!(said)));
        }
    }

    pub(crate) fn toggle_fullscreen(&mut self) {
        // F11 while a video holds the screen takes both the video and the window out of it.
        if !self.leave_page_fullscreen() {
            self.set_fullscreen(!self.fullscreen, "Press F11 to leave full screen");
        }
    }

    /// A page (usually a video player) asked for the whole screen, or gave it back.
    pub(crate) fn page_fullscreen(&mut self, id: u32, on: bool) {
        if on {
            if id == self.active && !self.fullscreen {
                self.page_full = Some(id);
                self.set_fullscreen(true, "Press Esc to leave full screen");
            }
        } else if self.page_full == Some(id) {
            self.page_full = None;
            self.set_fullscreen(false, "");
        }
    }

    /// Ends a page's full screen. False when no page had it.
    pub(crate) fn leave_page_fullscreen(&mut self) -> bool {
        let Some(id) = self.page_full.take() else { return false };
        self.tab_script(id, "document.fullscreenElement && document.exitFullscreen()");
        self.set_fullscreen(false, "");
        true
    }

    fn set_fullscreen(&mut self, on: bool, hint: &str) {
        self.fullscreen = on;
        if on && self.drawer_open.is_some() {
            self.set_drawer(None);
        }
        self.window.set_fullscreen(on.then(|| Fullscreen::Borderless(None)));
        let _ = self.chrome.set_visible(!on);
        self.layout();
        self.focus_content();
        if on {
            if let Some(t) = self.active_tab() {
                let _ = t.view.evaluate_script(&format!(
                    "(()=>{{const d=document.createElement('div');d.textContent='{hint}';\
                     d.style.cssText='position:fixed;top:16px;left:50%;transform:translateX(-50%);z-index:2147483647;padding:10px 18px;border-radius:20px;background:#000c;color:#fff;font:600 13px Segoe UI,sans-serif;pointer-events:none';\
                     (document.fullscreenElement||document.documentElement).appendChild(d);setTimeout(()=>d.remove(),2600)}})()"
                ));
            }
        }
    }

    /// Saves the visible part of the page as a PNG in the downloads folder.
    pub(crate) fn screenshot(&mut self) {
        let Some(t) = self.active_tab() else { return };
        if t.url.starts_with(SETTINGS) || t.url.starts_with(NEWTAB) {
            self.notice("info", "Screenshot", "Open a website first, then save a screenshot of it.");
            return;
        }
        let mut dir = PathBuf::from(self.settings.s("download_dir"));
        if !dir.is_dir() {
            dir = PathBuf::from(std::env::var_os("USERPROFILE").unwrap_or_default()).join("Downloads");
        }
        let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
        let host: String = shields::host_of(&t.url).chars().filter(|c| c.is_ascii_alphanumeric() || *c == '.' || *c == '-').collect();
        let path = dir.join(format!("Screenshot {host} {stamp}.png"));
        let proxy = self.proxy.clone();
        let done = path.clone();
        unsafe {
            let Ok(stream) = SHCreateStreamOnFileEx(&HSTRING::from(path.as_os_str()), (STGM_CREATE | STGM_WRITE).0, 0x80, true, None) else {
                self.notice("warn", "Screenshot not saved", "The screenshot could not be saved in your downloads folder.");
                return;
            };
            let handler = CapturePreviewCompletedHandler::create(Box::new(move |result| {
                let _ = proxy.send_event(Ev::Screenshot(done.clone(), result.is_ok()));
                Ok(())
            }));
            let Some(core) = t.view.webview() else { return };
            let _ = core.CapturePreview(COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_PNG, &stream, &handler);
        }
    }
}
