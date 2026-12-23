//! Holding Back or Forward (or right-clicking it) lists the pages this tab has been to, to go
//! straight to any of them instead of pressing again and again.

use serde_json::{json, Value};
use thoren_engine::View;

use crate::{pages, popups::GAP, App, Ev, Mode, NEWTAB, NEWTAB_PRIVATE};

/// The most pages the list shows; History has the rest.
const SHOWN: usize = 12;

/// How wide the list is: room for page titles.
pub(crate) const WIDTH: f64 = 300.0;

/// The pages behind (or ahead of) the one on screen, nearest first, from the engine's own answer:
/// each one's number, title and address.
fn entries(history: &str, back: bool) -> Vec<(i64, String, String)> {
    let Ok(v) = serde_json::from_str::<Value>(history) else { return Vec::new() };
    let (Some(now), Some(all)) = (v["currentIndex"].as_u64(), v["entries"].as_array()) else { return Vec::new() };
    let now = (now as usize).min(all.len());
    let read = |e: &Value| Some((e["id"].as_i64()?, e["title"].as_str().unwrap_or("").to_string(), e["url"].as_str()?.to_string()));
    if back {
        all[..now].iter().rev().filter_map(read).take(SHOWN).collect()
    } else {
        all.iter().skip(now + 1).filter_map(read).take(SHOWN).collect()
    }
}

/// What a row says: the page's title, or its address where it has none.
fn label(title: &str, url: &str) -> String {
    let title = title.trim();
    if !title.is_empty() {
        return title.chars().take(120).collect();
    }
    let short = url.split_once("://").map_or(url, |(_, rest)| rest).trim_end_matches('/');
    short.chars().take(80).collect()
}

/// Calls the engine about the page of a tab. Its answer, if wanted, comes back through `done`.
fn ask(view: &View, method: &str, with: Value, done: impl FnOnce(String) + 'static) {
    let _ = view.devtools(method, &with.to_string(), move |answer| done(answer.unwrap_or_default()));
}

impl App {
    /// Back or Forward was held: the page is asked where it has been. `left` is the button's left
    /// edge as the toolbar saw it.
    pub(crate) fn nav_list(&mut self, back: bool, left: f64) {
        let Some(t) = self.active_tab() else { return };
        let (id, left) = (t.id, self.edge() + left);
        // The new tab page is shared by every new tab, so a tab that is on it has no history.
        let Some(web) = t.view.handle() else { return };
        let proxy = self.proxy.clone();
        ask(&web, "Page.getNavigationHistory", json!({}), move |answer| {
            let _ = proxy.send_event(Ev::NavList(id, back, left, answer));
        });
    }

    /// Back or Forward is still held and the pointer is at `(x, y)` on the toolbar, which keeps the
    /// mouse until the button is let go: the row of the list under it is marked, or picked when the
    /// button has been let go there.
    pub(crate) fn nav_point(&mut self, x: f64, y: f64, pick: bool) {
        if !self.popup.starts_with("nav-") {
            return;
        }
        let Some(list) = &self.overlay else { return };
        let (Ok(bar), Ok(shown)) = (self.chrome.bounds(), list.bounds()) else { return };
        let scale = self.window.scale_factor();
        let (bar, shown) = (bar.position.to_logical::<f64>(scale), shown.position.to_logical::<f64>(scale));
        let _ = list.evaluate_script(&format!("window.dragPick && dragPick({}, {}, {pick})", bar.x + x - shown.x, bar.y + y - shown.y));
    }

    /// The answer is here: the list is shown under the button.
    pub(crate) fn show_nav_list(&mut self, tab: u32, back: bool, left: f64, history: &str) {
        let name = if back { "nav-back" } else { "nav-forward" };
        let Some(private) = self.tabs.iter().find(|t| t.id == tab && t.id == self.active).map(|t| t.private) else { return };
        if !self.button_opens(name) {
            return;
        }
        let mut items: Vec<Value> = entries(history, back)
            .into_iter()
            .map(|(entry, title, url)| {
                let pic = if pages::is_internal(&url) {
                    "/logo.png".to_string()
                } else {
                    Some(self.tab_icon(&url, private)).filter(|key| !key.is_empty()).map_or_else(String::new, |key| format!("/tab-icon/{key}"))
                };
                json!({"act": "nav-go", "arg": format!("{tab} {entry}"), "label": label(&title, &url), "url": url, "pic": pic, "hist": true})
            })
            .collect();
        // One that started on a see-through page of Thoren's can go back to that.
        if back && self.from_own.contains_key(&tab) && items.len() < SHOWN {
            items.push(json!({"act": "nav-own", "arg": tab.to_string(), "label": "Thoren's page", "url": "", "pic": "/logo.png", "hist": true}));
        }
        // A tab that started on the new tab page can go back to it, past its first website.
        if back && self.from_home.contains(&tab) && items.len() < SHOWN {
            items.push(json!({"act": "nav-home", "arg": tab.to_string(), "label": "New tab", "url": "", "pic": "/logo.png", "hist": true}));
        }
        if items.is_empty() {
            return;
        }
        items.push(json!({"sep": true}));
        items.push(json!({"label": "Show full history", "act": "nav-all", "arg": "", "icon": "history"}));
        let x = left.min(self.size().0 - WIDTH - GAP).max(GAP);
        let y = self.hang();
        self.show_menu_as(Mode::Menu, items, x, y);
        self.opened(name);
    }

    /// A row of the list was picked: straight to that page.
    pub(crate) fn nav_go(&mut self, arg: &str) {
        let Some((tab, entry)) = arg.split_once(' ').and_then(|(t, e)| Some((t.parse::<u32>().ok()?, e.parse::<i64>().ok()?))) else { return };
        if let Some(web) = self.tabs.iter().find(|t| t.id == tab).and_then(|t| t.view.handle()) {
            ask(&web, "Page.navigateToHistoryEntry", json!({"entryId": entry}), |_| {});
        }
    }

    /// Back past a tab's first website, to the new tab page it started on.
    pub(crate) fn back_to_new_tab(&mut self, id: u32) {
        self.from_home.remove(&id);
        let private = self.tabs.iter().any(|t| t.id == id && t.private);
        self.load_in(id, if private { NEWTAB_PRIVATE } else { NEWTAB });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_runs_from_the_nearest_page() {
        let history = r#"{"currentIndex":2,"entries":[{"id":1,"title":"A","url":"https://a.test/"},{"id":2,"title":"","url":"https://b.test/x/"},
            {"id":3,"title":"C","url":"https://c.test/"},{"id":4,"title":"D","url":"https://d.test/"}]}"#;
        let back: Vec<i64> = entries(history, true).iter().map(|e| e.0).collect();
        let forward: Vec<i64> = entries(history, false).iter().map(|e| e.0).collect();
        assert_eq!((back, forward), (vec![2, 1], vec![4]));
        assert_eq!(label("", "https://b.test/x/"), "b.test/x");
        assert!(entries("not json", true).is_empty());
    }
}
