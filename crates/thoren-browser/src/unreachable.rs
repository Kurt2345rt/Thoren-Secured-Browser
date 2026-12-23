//! "Can't reach this site", drawn by Thoren over the engine's own error page, at the address that
//! failed: the address bar, reload and the back button all behave as before.

use serde_json::json;
use thoren_engine::View;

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

fn words(error: i32, name: &str, http: i32, secure_dns: bool) -> Words {
    let code = || if name.is_empty() { "ERR_FAILED".to_string() } else { name.to_string() };
    let say = |title, why, tips| Words { title, why, tips, code: code() };
    // Chromium's network error numbers.
    match error {
        // With secure DNS on (Quad9 by default), "no such site" can be its block, or a network
        // that does not allow secure look-ups, such as a hotel's sign-in page.
        -105 | -137 if secure_dns => say("This site can\u{2019}t be reached", "We couldn\u{2019}t find the server for {host}. Your secure DNS may block it as dangerous.", &["Checking the address for typos", "On hotel or school Wi-Fi: turning Secure DNS off in Settings, Privacy and security", CHECK_NET]),
        -105 | -137 => say("This site can\u{2019}t be reached", "We couldn\u{2019}t find the server for {host}.", &["Checking the address for typos", CHECK_NET]),
        -102 | -104 | -109 => say("This site can\u{2019}t be reached", "{host} did not respond. The site may be down.", &[CHECK_NET, CHECK_WALL]),
        -7 | -118 => say("This site can\u{2019}t be reached", "{host} took too long to respond.", &[CHECK_NET, CHECK_WALL]),
        -100 | -101 | -103 | -106 => say("Your connection was interrupted", "The connection to {host} was lost.", &[CHECK_NET, CHECK_WALL]),
        -299..=-200 => say("Your connection is not private", "{host} has a security certificate that isn\u{2019}t valid, so Thoren did not load the page. Someone on your network could be pretending to be this site.", &["Checking that your PC\u{2019}s date and time are right"]),
        _ if http >= 400 => Words { title: "This page isn\u{2019}t working", why: "{host} answered with an error and no page to show.", tips: &[], code: format!("HTTP ERROR {http}") },
        _ => say("This site can\u{2019}t be reached", "{host} could not be loaded.", &["Reloading the page", CHECK_NET]),
    }
}

/// The script that draws the page for one failure.
fn script(url: &str, error: i32, name: &str, http: i32) -> String {
    let w = words(error, name, http, crate::security::secure_dns_on());
    let data = json!({"host": shields::host_of(url), "title": w.title, "why": w.why, "tips": w.tips, "code": w.code});
    SCRIPT.replace("__DATA__", &data.to_string())
}

/// Draws the page into a view whose load failed, over the engine's own error page.
pub fn show(view: &View, url: &str, error: i32, name: &str, http: i32) {
    let _ = view.evaluate_script(&script(url, error, name, http));
}

/// A page whose process died would stay blank, so it is loaded again. Not twice in a quarter of a
/// minute: a page that keeps crashing is left alone.
pub fn watch_crashes(view: &View, _proxy: crate::Proxy) {
    let last = std::cell::Cell::new(None::<std::time::Instant>);
    view.on_crash(move |view, crash| {
        thoren_core::log::write(format!("Thoren Browser: a page's process stopped ({crash:?})"));
        if last.get().is_none_or(|t| t.elapsed().as_secs() > 15) {
            last.set(Some(std::time::Instant::now()));
            let _ = view.reload();
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_failure_is_explained() {
        assert_eq!(words(-105, "ERR_NAME_NOT_RESOLVED", 0, false).code, "ERR_NAME_NOT_RESOLVED");
        assert!(words(-105, "ERR_NAME_NOT_RESOLVED", 0, true).why.contains("secure DNS"));
        assert!(!words(-105, "ERR_NAME_NOT_RESOLVED", 0, false).why.contains("secure DNS"));
        assert_eq!(words(-379, "ERR_HTTP_RESPONSE_CODE_FAILURE", 503, false).code, "HTTP ERROR 503");
        assert_eq!(words(-2, "", 0, false).code, "ERR_FAILED");
        assert_eq!(words(-202, "ERR_CERT_AUTHORITY_INVALID", 0, false).title, "Your connection is not private");
        // An address cannot break out of the script it is written into.
        let made = script("https://a.test/\"});alert(1)//", -118, "ERR_CONNECTION_TIMED_OUT", 0);
        assert!(!made.contains("\"});alert") && !made.contains("__DATA__"));
    }
}
