//! Thoren on its own Chromium (CEF), behind the small web-view interface the browser already
//! uses. The names follow the `wry` library it replaces, so the browser code stays the same.
//!
//! Everything here runs on the program's main thread, which is also Chromium's UI thread.

#[cfg(all(feature = "cef", feature = "edge"))]
compile_error!("choose one engine: the features \"cef\" and \"edge\" cannot both be on");

mod events;

// The standalone edition: Thoren's own Chromium.
#[cfg(feature = "cef")]
mod devtools;
#[cfg(feature = "cef")]
mod download;
#[cfg(feature = "cef")]
mod handlers;
#[cfg(feature = "cef")]
mod osr;
#[cfg(feature = "cef")]
mod picture;
#[cfg(feature = "cef")]
mod protocol;
#[cfg(feature = "cef")]
mod pump;
#[cfg(feature = "cef")]
mod renderer;
#[cfg(feature = "cef")]
mod runtime;
#[cfg(feature = "cef")]
mod view;
#[cfg(feature = "cef")]
mod window;

// The Edge edition: the engine that comes with Windows.
#[cfg(feature = "edge")]
mod edge;

#[cfg(feature = "cef")]
pub use cef;
pub use dpi;
pub use http;
pub use events::{Edit, PermissionAsk, Crash, Filtered, LoadError, LoadResult, MenuMedia, MenuRow, MenuTarget, Navigation, ResourceKind, Verdict};

#[cfg(feature = "cef")]
pub use download::{answer_save, Download, DownloadState};
#[cfg(feature = "cef")]
pub use protocol::set_background_filter;
#[cfg(feature = "cef")]
pub use runtime::{init, run_helper_process, set_preload, shutdown, use_sandbox, Options};
#[cfg(feature = "cef")]
pub use view::{closing_in, reset_permissions, KeyPress, View, WebContext, WebView, WebViewBuilder};

#[cfg(feature = "edge")]
pub use edge::{
    answer_save, closing_in, init, reset_permissions, run_helper_process, set_background_filter, set_preload, shutdown, use_sandbox, Download, DownloadState, KeyPress,
    Options, View, WebContext, WebView, WebViewBuilder,
};

/// Whether a download's interrupt reason means the file was held back as unsafe.
pub fn held_as_unsafe(reason: i32) -> bool {
    #[cfg(feature = "cef")]
    {
        use cef::DownloadInterruptReason as Why;
        [Why::FILE_VIRUS_INFECTED, Why::FILE_BLOCKED, Why::FILE_SECURITY_CHECK_FAILED].iter().any(|w| w.get_raw() == reason)
    }
    #[cfg(feature = "edge")]
    {
        edge::UNSAFE_REASONS.contains(&reason)
    }
}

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
    /// The Edge edition on a PC without Microsoft's WebView2 runtime.
    NoEngine,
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
            Error::NoEngine => write!(f, "the Microsoft Edge WebView2 Runtime is missing: get it from https://go.microsoft.com/fwlink/p/?LinkId=2124703"),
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
