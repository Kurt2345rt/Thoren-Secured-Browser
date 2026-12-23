//! What a view reports about itself and asks, beyond the basics.

use std::rc::Rc;

/// A page (not a frame inside it) is about to go somewhere.
#[derive(Debug, Clone)]
pub struct Navigation {
    /// The same number for a navigation and its redirects, and for its `LoadResult`.
    pub id: u64,
    pub url: String,
    pub redirected: bool,
    /// Back, forward or reload: a return to a page already visited.
    pub history: bool,
    pub user_gesture: bool,
}

/// How a page's load ended.
#[derive(Debug, Clone)]
pub struct LoadResult {
    pub navigation: u64,
    pub url: String,
    pub error: Option<LoadError>,
    /// The server's answer, when there was one.
    pub http_status: i32,
}

#[derive(Debug, Clone)]
pub struct LoadError {
    /// Chromium's network error number (negative), e.g. -105 for a name that cannot be found.
    pub code: i32,
    /// Its name, e.g. "ERR_NAME_NOT_RESOLVED".
    pub name: String,
}

impl LoadError {
    /// Stopped on purpose (by a check, or another navigation): not a failure to show.
    pub const ABORTED: i32 = -3;
}

/// A page's process stopped.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Crash {
    Crashed,
    OutOfMemory,
    Killed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MenuMedia {
    #[default]
    None,
    Image,
    Video,
    Audio,
    Other,
}

/// What was right-clicked.
#[derive(Debug, Clone, Default)]
pub struct MenuTarget {
    pub page: String,
    pub frame: String,
    pub link: String,
    pub selection: String,
    pub editable: bool,
    pub media: MenuMedia,
    /// The picture, video or sound.
    pub source: String,
    pub title: String,
    pub x: i32,
    pub y: i32,
}

/// One row of the right-click menu.
#[derive(Clone)]
pub enum MenuRow {
    Line,
    Item { label: String, enabled: bool, action: Rc<dyn Fn()> },
}

impl MenuRow {
    pub fn item(label: impl Into<String>, action: impl Fn() + 'static) -> MenuRow {
        MenuRow::Item { label: label.into(), enabled: true, action: Rc::new(action) }
    }
}

/// A site asking for something its view's permission handler left open. Answer it with
/// `View::answer_permission` and its `id`.
#[derive(Debug, Clone)]
pub struct PermissionAsk {
    pub id: u64,
    pub origin: String,
    pub kinds: Vec<crate::PermissionKind>,
}

/// The editing commands of a right-click menu, carried out on the focused part of the page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Edit {
    Undo,
    Redo,
    Cut,
    Copy,
    Paste,
    SelectAll,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResourceKind {
    Document,
    Subframe,
    Stylesheet,
    Script,
    Image,
    Font,
    Media,
    Xhr,
    Ping,
    CspReport,
    Other,
}

/// A request a page makes, offered to the request filter before it is sent.
pub struct Filtered {
    pub url: String,
    /// The address of the page asking.
    pub page: String,
    pub kind: ResourceKind,
    /// Asked for ahead of time (preloading), not because anyone went there.
    pub prefetch: bool,
    /// Asked by an allowed pop-up window, which has no tab of its own.
    pub popup: bool,
    pub(crate) headers: Vec<(String, String)>,
}

impl Filtered {
    pub fn set_header(&mut self, name: &str, value: &str) {
        self.headers.push((name.to_string(), value.to_string()));
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    Allow,
    /// Blocked, but answered with a harmless stand-in: pages that wait for the real thing, or look
    /// for it to spot a blocker, carry on.
    Replace { mime: String, body: Vec<u8> },
    Block,
    /// Block it, and run this script in the page.
    BlockAndRun(String),
}
