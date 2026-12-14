//! Two choices for one site, from the Shields panel: block its scripts, and forget it when it is
//! closed (cookies and saved data are deleted, and again at the next start in case closing the
//! browser came first).

use webview2_com::Microsoft::Web::WebView2::Win32::*;
use webview2_com::{take_pwstr, CallDevToolsProtocolMethodCompletedHandler, GetCookiesCompletedHandler};
use windows::core::{Interface, HSTRING, PWSTR};
use wry::WebViewExtWindows;

use thoren_core::web;

use crate::{shields, store, App};

/// The name a choice to forget is kept under: "shop.example.com" belongs to "example.com".
pub fn site_of(host: &str) -> String {
    // An address made of numbers is its own site: it has no parts to cut off.
    if host.trim_start_matches('[').trim_end_matches(']').parse::<std::net::IpAddr>().is_ok() {
        return host.to_string();
    }
    web::registrable(host).to_string()
}

/// Where a site keeps data: its main addresses, and the one that was just open.
fn origins(site: &str, open: Option<&str>) -> Vec<String> {
    let mut all = vec![format!("https://{site}"), format!("https://www.{site}"), format!("http://{site}")];
    if let Some(origin) = open.and_then(|u| url::Url::parse(u).ok()).map(|u| u.origin().ascii_serialization()) {
        if origin != "null" && !all.contains(&origin) {
            all.push(origin);
        }
    }
    all
}

/// Does a cookie kept for `domain` belong to `site`?
fn belongs(domain: &str, site: &str) -> bool {
    let domain = domain.trim_start_matches('.').to_ascii_lowercase();
    domain == site || domain.ends_with(&format!(".{site}"))
}

fn forget(webview: &ICoreWebView2, site: &str, open: Option<&str>) -> windows::core::Result<()> {
    unsafe {
        for origin in origins(site, open) {
            let what = serde_json::json!({"origin": origin, "storageTypes": "all"}).to_string();
            let done = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(|_, _| Ok(())));
            webview.CallDevToolsProtocolMethod(&HSTRING::from("Storage.clearDataForOrigin"), &HSTRING::from(what), &done)?;
        }
        // Cookies are also kept for sub-domains, so every one is looked at.
        let jar = webview.cast::<ICoreWebView2_2>()?.CookieManager()?;
        let (keeper, site) = (jar.clone(), site.to_string());
        let found = GetCookiesCompletedHandler::create(Box::new(move |_, list: Option<ICoreWebView2CookieList>| {
            let Some(list) = list else { return Ok(()) };
            let mut count = 0u32;
            list.Count(&mut count)?;
            for i in 0..count {
                let cookie = list.GetValueAtIndex(i)?;
                let mut domain = PWSTR::null();
                cookie.Domain(&mut domain)?;
                if belongs(&take_pwstr(domain), &site) {
                    keeper.DeleteCookie(&cookie)?;
                }
            }
            Ok(())
        }));
        jar.GetCookies(&HSTRING::new(), &found)?;
    }
    Ok(())
}

impl App {
    /// A tab was closed: if it was the last one of a site to forget, forget it now.
    pub(crate) fn forget_if_closed(&self, url: &str, private: bool) {
        let host = shields::host_of(url);
        let site = site_of(&host);
        if private || host.is_empty() || !self.settings.forget_sites.contains(&site) {
            return;
        }
        if !self.tabs.iter().any(|t| !t.private && site_of(&shields::host_of(&t.url)) == site) {
            let _ = forget(&self.chrome.webview(), &site, Some(url));
        }
    }

    /// At the start and at the end: every site on the list.
    pub(crate) fn forget_chosen_sites(&self) {
        for site in &self.settings.forget_sites {
            let open = self.tabs.iter().find(|t| site_of(&shields::host_of(&t.url)) == *site).map(|t| t.url.as_str());
            let _ = forget(&self.chrome.webview(), site, open);
        }
    }

    fn active_web_host(&self) -> Option<String> {
        let url = &self.active_tab()?.url;
        (store::is_web_url(url) && !crate::pages::is_internal(url)).then(|| shields::host_of(url)).filter(|h| !h.is_empty())
    }

    /// Lets the ads of this site through (or blocks them again). The page reloads to show it.
    pub(crate) fn set_site_ads(&mut self, allowed: bool) {
        let Some(site) = self.active_web_host().map(|h| site_of(&h)) else { return };
        self.settings.ads_ok.retain(|s| *s != site);
        if allowed {
            self.settings.ads_ok.push(site);
        }
        self.apply_settings();
        if let Some(t) = self.active_tab() {
            let _ = t.view.reload();
        }
        self.last_state.clear();
        self.push_state();
    }

    pub(crate) fn set_site_scripts(&mut self, blocked: bool) {
        let Some(host) = self.active_web_host() else { return };
        self.settings.scripts_off.retain(|h| *h != host);
        if blocked {
            self.settings.scripts_off.push(host);
        }
        self.apply_settings();
        if let Some(t) = self.active_tab() {
            let _ = t.view.reload();
        }
    }

    pub(crate) fn set_site_forget(&mut self, on: bool) {
        let Some(site) = self.active_web_host().map(|h| site_of(&h)) else { return };
        self.settings.forget_sites.retain(|s| *s != site);
        if on {
            self.settings.forget_sites.push(site);
        }
        self.apply_settings();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_that_sites_cookies_are_forgotten() {
        for mine in ["example.com", ".example.com", "shop.Example.com"] {
            assert!(belongs(mine, "example.com"), "{mine}");
        }
        for other in ["notexample.com", "example.com.evil.test", "example.org", ""] {
            assert!(!belongs(other, "example.com"), "{other}");
        }
        assert_eq!(site_of("shop.example.co.uk"), "example.co.uk");
        assert_eq!(site_of("127.0.0.1"), "127.0.0.1");
        assert_eq!(site_of("[::1]"), "[::1]");
        assert!(origins("example.com", Some("https://shop.example.com:8443/a?b")).contains(&"https://shop.example.com:8443".to_string()));
    }
}
