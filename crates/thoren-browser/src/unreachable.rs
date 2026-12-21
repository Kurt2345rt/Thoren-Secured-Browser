//! "Can't reach this site", drawn by Thoren. The engine's own error page is switched off, which
//! leaves a blank page at the address that failed, and ours is drawn into it: the address bar,
//! reload and the back button all behave as before.

use serde_json::json;
use webview2_com::Microsoft::Web::WebView2::Win32::*;

use crate::shields;

const SCRIPT: &str = include_str!("../ui/unreachable.js");
/// What the page says. "{host}" in the sentence stands for the site's name.
struct Words {
    title: &'static str,
    why: &'static str,
    tips: &'static [&'static str],
    code: String,
}

const CHECK_NET: &str = "Checking your internet connection";
const CHECK_WALL: &str = "Checking your firewall or VPN";

fn words(status: COREWEBVIEW2_WEB_ERROR_STATUS, http: i32) -> Words {
    let say = |title, why, tips, code: &str| Words { title, why, tips, code: code.into() };
    match status {
        COREWEBVIEW2_WEB_ERROR_STATUS_HOST_NAME_NOT_RESOLVED => say("This site can\u{2019}t be reached", "We couldn\u{2019}t find the server for {host}.", &["Checking the address for typos", CHECK_NET], "ERR_NAME_NOT_RESOLVED"),
        COREWEBVIEW2_WEB_ERROR_STATUS_CANNOT_CONNECT | COREWEBVIEW2_WEB_ERROR_STATUS_SERVER_UNREACHABLE => say("This site can\u{2019}t be reached", "{host} did not respond. The site may be down.", &[CHECK_NET, CHECK_WALL], "ERR_CONNECTION_FAILED"),
        COREWEBVIEW2_WEB_ERROR_STATUS_TIMEOUT => say("This site can\u{2019}t be reached", "{host} took too long to respond.", &[CHECK_NET, CHECK_WALL], "ERR_TIMED_OUT"),
        COREWEBVIEW2_WEB_ERROR_STATUS_CONNECTION_ABORTED | COREWEBVIEW2_WEB_ERROR_STATUS_CONNECTION_RESET | COREWEBVIEW2_WEB_ERROR_STATUS_DISCONNECTED => say("Your connection was interrupted", "The connection to {host} was lost.", &[CHECK_NET, CHECK_WALL], "ERR_CONNECTION_CLOSED"),
        COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_COMMON_NAME_IS_INCORRECT
        | COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_EXPIRED
        | COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_IS_INVALID
        | COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_REVOKED => say("Your connection is not private", "{host} has a security certificate that isn\u{2019}t valid, so Thoren did not load the page. Someone on your network could be pretending to be this site.", &["Checking that your PC\u{2019}s date and time are right"], "ERR_CERT_INVALID"),
        _ if http >= 400 => Words { title: "This page isn\u{2019}t working", why: "{host} answered with an error and no page to show.", tips: &[], code: format!("HTTP ERROR {http}") },
        _ => say("This site can\u{2019}t be reached", "{host} could not be loaded.", &["Reloading the page", CHECK_NET], "ERR_FAILED"),
    }
}

/// The script that draws the page for one failure.
fn script(url: &str, status: COREWEBVIEW2_WEB_ERROR_STATUS, http: i32) -> String {
    let w = words(status, http);
    let data = json!({"host": shields::host_of(url), "title": w.title, "why": w.why, "tips": w.tips, "code": w.code});
    SCRIPT.replace("__DATA__", &data.to_string())
}

/// Draws the page into a view whose load failed.
pub fn show(core: &ICoreWebView2, url: &str, status: COREWEBVIEW2_WEB_ERROR_STATUS, http: i32) {
    let done = webview2_com::ExecuteScriptCompletedHandler::create(Box::new(|_, _| Ok(())));
    unsafe {
        let _ = core.ExecuteScript(&windows::core::HSTRING::from(script(url, status, http)), &done);
    }
}

/// With the engine's error page off, a page whose process died would stay blank, so it is loaded
/// again. Not twice in half a minute: a page that keeps crashing is left alone. When the main engine
/// process itself is gone every page is grey and only starting Thoren again helps.
pub fn watch_crashes(core: &ICoreWebView2, proxy: tao::event_loop::EventLoopProxy<crate::Ev>) {
    let mut last: Option<std::time::Instant> = None;
    let handler = webview2_com::ProcessFailedEventHandler::create(Box::new(move |sender: Option<ICoreWebView2>, args: Option<ICoreWebView2ProcessFailedEventArgs>| {
        let (Some(sender), Some(args)) = (sender, args) else { return Ok(()) };
        let mut kind = COREWEBVIEW2_PROCESS_FAILED_KIND::default();
        unsafe { args.ProcessFailedKind(&mut kind)? };
        thoren_core::log::write(format!("Thoren Browser: a part of the page engine stopped (kind {})", kind.0));
        if kind == COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED {
            let _ = proxy.send_event(crate::Ev::EngineDied);
        } else if (kind == COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED || kind == COREWEBVIEW2_PROCESS_FAILED_KIND_GPU_PROCESS_EXITED) && last.is_none_or(|t| t.elapsed().as_secs() > 15) {
            last = Some(std::time::Instant::now());
            unsafe { sender.Reload()? };
        }
        Ok(())
    }));
    let mut token = 0i64;
    unsafe {
        let _ = core.add_ProcessFailed(&handler, &mut token);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_failure_is_explained() {
        assert_eq!(words(COREWEBVIEW2_WEB_ERROR_STATUS_HOST_NAME_NOT_RESOLVED, 0).code, "ERR_NAME_NOT_RESOLVED");
        assert_eq!(words(COREWEBVIEW2_WEB_ERROR_STATUS_UNKNOWN, 503).code, "HTTP ERROR 503");
        assert_eq!(words(COREWEBVIEW2_WEB_ERROR_STATUS_UNKNOWN, 0).code, "ERR_FAILED");
        // An address cannot break out of the script it is written into.
        let made = script("https://a.test/\"});alert(1)//", COREWEBVIEW2_WEB_ERROR_STATUS_TIMEOUT, 0);
        assert!(!made.contains("\"});alert") && !made.contains("__DATA__"));
    }
}
