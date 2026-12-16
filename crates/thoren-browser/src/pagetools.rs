//! More tools on the right-click menu: sums and unit changes on highlighted text, links to a
//! video controls, saving a page as PDF, night mode, and forgetting a site.

use serde_json::json;
use tao::event_loop::EventLoopProxy;
use webview2_com::Microsoft::Web::WebView2::Win32::{ICoreWebView2, ICoreWebView2LaunchingExternalUriSchemeEventArgs, ICoreWebView2_18, ICoreWebView2_7};
use webview2_com::{take_pwstr, CallDevToolsProtocolMethodCompletedHandler, LaunchingExternalUriSchemeEventHandler, PrintToPdfCompletedHandler};
use windows::core::{Interface, HSTRING, PWSTR};

use crate::{helper, pagemenu, shields, App, Ev};

/// The unit a highlighted measure is usually wanted in.
const PAIRS: &[(&str, &str)] = &[
    ("km", "miles"), ("kilometers", "miles"), ("miles", "km"), ("mile", "km"), ("mi", "km"), ("m", "feet"), ("meters", "feet"), ("feet", "m"), ("ft", "m"), ("cm", "inches"), ("inches", "cm"), ("inch", "cm"),
    ("kg", "lb"), ("lb", "kg"), ("lbs", "kg"), ("pounds", "kg"), ("g", "oz"), ("oz", "g"), ("°c", "f"), ("c", "f"), ("celsius", "f"), ("°f", "c"), ("f", "c"), ("fahrenheit", "c"),
    ("km/h", "mph"), ("kmh", "mph"), ("kph", "mph"), ("mph", "km/h"),
];

/// "= 42" for a highlighted sum, or "= 6.2137 miles" for a highlighted measure.
pub fn worked_out(selection: &str) -> Option<String> {
    let text = selection.trim().to_lowercase();
    if text.len() < 2 || text.len() > 80 || !text.chars().any(|c| c.is_ascii_digit()) {
        return None;
    }
    // A measure: a number, then one of the units above.
    let split = text.find(|c: char| !(c.is_ascii_digit() || matches!(c, '.' | ',' | '-' | ' ')))?;
    let (amount, unit) = (text[..split].trim(), text[split..].trim());
    if !amount.is_empty() {
        if let Some((_, to)) = PAIRS.iter().find(|(from, _)| *from == unit) {
            return crate::ai::convert(&format!("{} {unit} to {to}", amount.replace(' ', ""))).and_then(|line| line.split_once(" = ").map(|(_, r)| format!("= {r}")));
        }
    }
    // A sum: it needs a sign, and a date or a phone number is not one.
    let signs = ['+', '*', '/', '^', '×', '÷'].iter().any(|s| text.contains(*s)) || [" - ", "% of ", "% off ", " plus ", " minus ", " times ", " divided by "].iter().any(|s| text.contains(s));
    let date = text.split('/').count() == 3 && text.chars().all(|c| c.is_ascii_digit() || c == '/');
    if !signs || date {
        return None;
    }
    helper::maths(&text.replace('×', "*").replace('÷', "/"))
}

/// One or a few words worth looking up in a dictionary.
pub fn worth_defining(selection: &str) -> bool {
    let words: Vec<&str> = selection.split_whitespace().collect();
    (1..=3).contains(&words.len()) && selection.len() <= 40 && words.iter().all(|w| w.trim_matches(['.', ',', '"', '(', ')', '!', '?']).chars().all(|c| c.is_alphabetic() || matches!(c, '-' | '\'')))
}

/// Picks the video that was right-clicked, or else the biggest one on the page.
const VIDEO: &str = "const v=(window.__thorenCtx&&window.__thorenCtx.closest&&window.__thorenCtx.closest('video'))||[...document.querySelectorAll('video')].sort((a,b)=>b.clientWidth*b.clientHeight-a.clientWidth*a.clientHeight)[0];if(!v)return;";

const NIGHT: &str = "(()=>{const old=document.getElementById('__thoren_night');if(old){old.remove();return}const s=document.createElement('style');s.id='__thoren_night';s.textContent='html{filter:invert(.9) hue-rotate(180deg)!important;background:#fff}img,video,iframe,canvas,picture,[style*=\"background-image\"]{filter:invert(1) hue-rotate(180deg)!important}';(document.head||document.documentElement).appendChild(s)})()";

impl App {
    /// Runs a script as if you had clicked: videos and speech only start then.
    fn run_as_click(&self, tab: u32, script: &str) {
        let Some(core) = self.tab_index(tab).and_then(|i| self.tabs[i].view.webview()) else { return };
        let args = json!({"expression": script, "userGesture": true}).to_string();
        let done = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(|_, _| Ok(())));
        unsafe {
            let _ = core.CallDevToolsProtocolMethod(&HSTRING::from("Runtime.evaluate"), &HSTRING::from(args), &done);
        }
    }

    /// The right-click rows of this file. False when `action` is not one of them.
    pub(crate) fn page_tool(&mut self, tab: u32, action: &str, arg: &str, private: bool) -> bool {
        match action {
            "copy-text" => pagemenu::set_clipboard(arg),
            "define" => {
                let url = self.settings.search_url(&format!("define {arg}"));
                self.open_tab_from(&url, private, false, true, None);
            }
            "say" => self.run_as_click(tab, &format!("(()=>{{if(speechSynthesis.speaking){{speechSynthesis.cancel();return}}speechSynthesis.speak(new SpeechSynthesisUtterance({}))}})()", json!(arg.chars().take(5000).collect::<String>()))),
            "pip" => self.run_as_click(tab, &format!("(()=>{{{VIDEO}if(document.pictureInPictureElement)document.exitPictureInPicture();else{{v.disablePictureInPicture=false;v.requestPictureInPicture()}}}})()")),
            "speed" => {
                let rate: f64 = arg.parse().unwrap_or(1.0);
                self.run_as_click(tab, &format!("(()=>{{{VIDEO}v.playbackRate={}}})()", rate.clamp(0.25, 4.0)));
            }
            "night" => self.tab_script(tab, NIGHT),
            "lens" if !self.settings.ai_may("picture_search") => {}
            "lens" => {
                let what: String = url::form_urlencoded::byte_serialize(arg.as_bytes()).collect();
                self.open_tab_from(&format!("https://lens.google.com/uploadbyurl?url={what}"), private, false, true, None);
            }
            "pdf" => self.save_as_pdf(tab),
            "forget" if crate::family::window_is_kid() => {}
            "forget" => {
                let host = shields::host_of(arg);
                self.forget_offer = Some((tab, arg.to_string()));
                self.ask_bar(&format!("Forget {host}?"), "Its cookies and saved data are deleted, so you will be signed out there.", &[("forget-yes", "Forget this site"), ("forget-no", "Cancel")]);
            }
            _ => return false,
        }
        true
    }

    fn save_as_pdf(&mut self, tab: u32) {
        let Some(i) = self.tab_index(tab) else { return };
        let title: String = self.tabs[i].title.chars().map(|c| if c.is_control() || "\\/:*?\"<>|".contains(c) { ' ' } else { c }).take(80).collect();
        let title = if title.trim().is_empty() { "Page".to_string() } else { title.trim().trim_end_matches('.').to_string() };
        let chosen = self.settings.s("download_dir");
        let dir = if !chosen.is_empty() && std::path::Path::new(chosen).is_dir() {
            std::path::PathBuf::from(chosen)
        } else {
            std::path::PathBuf::from(std::env::var_os("USERPROFILE").unwrap_or_default()).join("Downloads")
        };
        // Never over a file that is there.
        let mut path = dir.join(format!("{title}.pdf"));
        let mut n = 1;
        while path.exists() && n < 200 {
            path = dir.join(format!("{title} ({n}).pdf"));
            n += 1;
        }
        let Some(core) = self.tabs[i].view.webview().and_then(|c| c.cast::<ICoreWebView2_7>().ok()) else { return };
        let (proxy, name) = (self.proxy.clone(), path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default());
        let done = PrintToPdfCompletedHandler::create(Box::new(move |result, ok| {
            let _ = proxy.send_event(Ev::PdfSaved(name.clone(), result.is_ok() && ok));
            Ok(())
        }));
        unsafe {
            let _ = core.PrintToPdf(&HSTRING::from(path.as_os_str()), None, &done);
        }
    }

    pub(crate) fn pdf_saved(&mut self, name: &str, ok: bool) {
        if ok {
            self.ask_bar("Saved as PDF", &format!("{name} is in your downloads folder."), &[("forget-no", "OK")]);
        } else {
            self.ask_bar("Not saved", "The page could not be saved as a PDF.", &[("forget-no", "OK")]);
        }
    }

    /// The answer to "Forget this site?": history, cookies and everything it saved, as from the tab menu.
    pub(crate) fn forget_answer(&mut self, answer: &str) {
        self.hide_overlay(true);
        let Some((tab, page)) = self.forget_offer.take().filter(|_| answer == "forget-yes") else { return };
        // Only if the tab is still on that site.
        if self.tab_index(tab).is_some_and(|i| shields::host_of(&self.tabs[i].url) == shields::host_of(&page)) {
            self.forget_site(tab);
        }
    }
}
/// Windows links that attack pages use to open search windows, troubleshooters, installers or Office
/// files from another computer. Ordinary ones (mail, calls, games, chat apps) are left alone.
pub fn dangerous_app_link(uri: &str) -> bool {
    let scheme = uri.split(':').next().unwrap_or("").to_ascii_lowercase();
    ["search-ms", "search", "ms-search", "ms-msdt", "ms-officecmd", "ms-appinstaller", "ms-cxh", "ms-cxh-full", "ms-word", "ms-excel", "ms-powerpoint", "ms-visio", "ms-access", "ms-project", "ms-publisher", "ms-spd", "ms-infopath", "its", "mk", "vbscript", "shell"].contains(&scheme.as_str())
}

/// Stops those links before Windows sees them, and says so.
pub fn guard_app_links(core: &ICoreWebView2, proxy: EventLoopProxy<Ev>) {
    let Ok(core) = core.cast::<ICoreWebView2_18>() else { return };
    let handler = LaunchingExternalUriSchemeEventHandler::create(Box::new(move |_, args: Option<ICoreWebView2LaunchingExternalUriSchemeEventArgs>| {
        let Some(args) = args else { return Ok(()) };
        let mut uri = PWSTR::null();
        unsafe { args.Uri(&mut uri)? };
        let uri = take_pwstr(uri);
        if dangerous_app_link(&uri) {
            unsafe { args.SetCancel(true)? };
            let _ = proxy.send_event(Ev::AppBlocked(uri.split(':').next().unwrap_or("").to_string()));
        }
        Ok(())
    }));
    let mut token = 0i64;
    unsafe {
        let _ = core.add_LaunchingExternalUriScheme(&handler, &mut token);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn highlighted_sums_and_measures_are_worked_out() {
        assert_eq!(worked_out("12 * 9 + 4").as_deref(), Some("= 112"));
        assert_eq!(worked_out("10 km").as_deref(), Some("= 6.2137 miles"));
        assert_eq!(worked_out("100 °F").as_deref(), Some("= 37.7778 °C"));
        for not in ["2026", "12/25/2026", "0917-555-1234", "hello", "5 apples"] {
            assert_eq!(worked_out(not), None, "{not}");
        }
    }

    #[test]
    fn attack_links_are_told_from_ordinary_ones() {
        for bad in ["search-ms:query=x&crumb=location:\\\\evil\\share", "ms-msdt:/id PCWDiagnostic", "MS-WORD:ofe|u|https://evil.test/a.docx", "ms-appinstaller:?source=https://evil.test/a.msix"] {
            assert!(dangerous_app_link(bad), "{bad}");
        }
        for good in ["mailto:a@b.test", "tel:+63917", "discord://invite/x", "steam://run/10", "magnet:?xt=urn:btih:abc", "https://a.test/"] {
            assert!(!dangerous_app_link(good), "{good}");
        }
    }

    #[test]
    fn only_words_are_offered_a_definition() {
        assert!(worth_defining("serendipity") && worth_defining("ad hoc") && !worth_defining("this is a whole long sentence here") && !worth_defining("v2.0"));
    }
}
