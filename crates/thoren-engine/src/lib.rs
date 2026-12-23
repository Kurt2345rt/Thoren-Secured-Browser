//! Thoren on its own Chromium (CEF), behind the small web-view interface the browser already
//! uses. The names follow the `wry` library it replaces, so the browser code stays the same.
//!
//! Everything here runs on the program's main thread, which is also Chromium's UI thread.

mod devtools;
mod download;
mod events;
mod handlers;
mod osr;
mod picture;
mod protocol;
mod pump;
mod renderer;
mod runtime;
mod view;
mod window;

pub use cef;
pub use dpi;
pub use http;
pub use download::{answer_save, Download, DownloadState};
pub use events::{Edit, PermissionAsk, Crash, Filtered, LoadError, LoadResult, MenuMedia, MenuRow, MenuTarget, Navigation, ResourceKind, Verdict};
pub use protocol::set_background_filter;
pub use runtime::{init, run_helper_process, set_preload, shutdown, use_sandbox, Options};
pub use view::{closing_in, reset_permissions, KeyPress, View, WebContext, WebView, WebViewBuilder};

/// The name of a view, as handed to a custom protocol.
pub type WebViewId<'a> = &'a str;

/// Where a view sits inside its window, in logical pixels.
#[derive(Debug, Clone, Copy)]
pub struct Rect {
    pub position: dpi::Position,
    pub size: dpi::Size,
}

impl Default for Rect {
    fn default() -> Self {
        Rect { position: dpi::LogicalPosition::new(0.0, 0.0).into(), size: dpi::LogicalSize::new(0.0, 0.0).into() }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PageLoadEvent {
    Started,
    Finished,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NewWindowResponse {
    /// Let the engine open the window itself (sign-in pop-ups need their opener).
    Allow,
    Deny,
}

/// What the page asked for when it wanted a new window.
#[derive(Debug, Clone, Default)]
pub struct NewWindowFeatures {
    pub size: Option<dpi::LogicalSize<f64>>,
    pub position: Option<dpi::LogicalPosition<f64>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum PermissionKind {
    Microphone,
    Camera,
    Geolocation,
    Notifications,
    ClipboardRead,
    DisplayCapture,
    Midi,
    Sensors,
    MediaKeySystemAccess,
    LocalFonts,
    WindowManagement,
    PointerLock,
    AutomaticDownloads,
    FileSystemAccess,
    Autoplay,
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PermissionResponse {
    Allow,
    Deny,
    #[default]
    Default,
}

#[derive(Debug)]
pub enum Error {
    /// The engine is not running: `init` was not called, failed, or it was shut down.
    NotStarted,
    /// Another copy of Thoren already runs on the same folder; it was told to open the window.
    AlreadyRunning,
    /// The engine did not get ready in time.
    Timeout,
    Window(windows::core::Error),
    /// The engine refused to make the view.
    Browser,
    /// The view is closing and can no longer be used.
    Closed,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::NotStarted => write!(f, "the engine is not running"),
            Error::AlreadyRunning => write!(f, "Thoren is already running"),
            Error::Timeout => write!(f, "the engine did not start in time"),
            Error::Window(e) => write!(f, "Windows: {e}"),
            Error::Browser => write!(f, "the engine could not make the view"),
            Error::Closed => write!(f, "the view is closed"),
        }
    }
}

impl std::error::Error for Error {}

impl From<windows::core::Error> for Error {
    fn from(e: windows::core::Error) -> Self {
        Error::Window(e)
    }
}

pub type Result<T> = std::result::Result<T, Error>;
