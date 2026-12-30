//! Thoren Shields: blocks ads and trackers at the network level, upgrades connections to HTTPS,
//! sends Global Privacy Control and makes the browser harder to fingerprint.
//!
//! Requests are checked in WebView2's WebResourceRequested event, before they leave the PC: a
//! blocked request gets an empty 403 answer and is never sent.

use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use thoren_engine::{Filtered, ResourceKind, Verdict, View};
use std::sync::{Arc, LazyLock, RwLock};

use thoren_core::web;
use thoren_core::webcheck::AD_NETWORKS;

static BLOCKLIST: LazyLock<HashSet<&'static str>> = LazyLock::new(|| {
    let mut s: HashSet<&'static str> = AD_NETWORKS.iter().copied().collect();
    s.extend(web::TRACKERS.iter().copied());
    s.extend(web::TRACKER_ROOTS.iter().copied());
    s.extend(crate::guard::REDIRECT_NETWORKS.iter().copied());
    s
});

/// Number of entries in the blocklist.
pub fn list_size() -> usize {
    BLOCKLIST.len()
}

/// True when `host` or one of its parent domains is on the blocklist.
pub fn is_listed(host: &str) -> bool {
    let mut d = host;
    loop {
        if BLOCKLIST.contains(d) {
            return true;
        }
        match d.split_once('.') {
            Some((_, rest)) if rest.contains('.') => d = rest,
            _ => return false,
        }
    }
}

/// Should a request for `req_host`, made by a page on `page_host`, be blocked?
/// Only third-party requests are blocked, so visiting an ad company's own site still works.
pub fn should_block(req_host: &str, page_host: &str) -> bool {
    if req_host.is_empty() || page_host.is_empty() {
        return false;
    }
    let first_party = web::registrable(req_host) == web::registrable(page_host);
    !first_party && is_listed(req_host)
}

/// Is this a name or address on this PC or the network at home or work: `localhost`, `127.0.0.1`,
/// `192.168.x.x`, `10.x.x.x`, `172.16.x.x` to `172.31.x.x`, `169.254.x.x`, a `.local` name, or the
/// IPv6 equivalents? Such an address means something only to you, and a site on the internet has
/// no business asking it anything.
pub fn is_home_network_host(host: &str) -> bool {
    let host = host.trim_matches(['[', ']']).to_ascii_lowercase();
    if host == "localhost" || host.ends_with(".localhost") || host.ends_with(".local") || host.ends_with(".internal") || host.ends_with(".lan") || host.ends_with(".home.arpa") {
        return true;
    }
    match host.parse::<std::net::IpAddr>() {
        Ok(std::net::IpAddr::V4(a)) => a.is_loopback() || a.is_private() || a.is_link_local() || a.is_unspecified(),
        Ok(std::net::IpAddr::V6(a)) => {
            let first = a.segments()[0];
            a.is_loopback() || a.is_unspecified() || (first & 0xfe00) == 0xfc00 || (first & 0xffc0) == 0xfe80 || a.to_ipv4_mapped().is_some_and(|v4| v4.is_loopback() || v4.is_private() || v4.is_link_local())
        }
        Err(_) => false,
    }
}

/// This PC itself: what is sent to it crosses no network.
pub fn is_this_pc(host: &str) -> bool {
    let host = host.trim_matches(['[', ']']).to_ascii_lowercase();
    host == "localhost" || host.ends_with(".localhost") || host.parse::<std::net::IpAddr>().is_ok_and(|a| a.is_loopback())
}

/// A page on the internet asking for something on this PC or your home network.
pub fn reaches_inward(req_host: &str, page_host: &str) -> bool {
    !req_host.is_empty() && !page_host.is_empty() && is_home_network_host(req_host) && !is_home_network_host(page_host)
}

pub fn host_of(u: &str) -> String {
    url::Url::parse(u).ok().and_then(|u| u.host_str().map(|h| h.to_lowercase())).unwrap_or_default()
}

/// Shared between the request filter and the window.
pub struct Shared {
    pub enabled: AtomicBool,
    pub gpc: AtomicBool,
    pub dnt: AtomicBool,
    /// Pages on the internet may not ask for addresses on this PC or the home network.
    pub lan_guard: AtomicBool,
    pub site_off: RwLock<HashSet<String>>,
    /// Sites where ads are let through on purpose.
    pub ads_ok: RwLock<HashSet<String>>,
    /// Hosts whose pages run no scripts.
    pub no_scripts: RwLock<HashSet<String>>,
    /// Strict ad blocking is chosen.
    pub strict: AtomicBool,
    pub total_blocked: AtomicU64,
    pub guard: crate::guard::Guard,
    pub privacy: crate::privacy::Switches,
    /// "Skip and clean YouTube ads": off, YouTube gets none of the lists' page scripts either.
    pub youtube: AtomicBool,
}

impl Shared {
    pub fn new(enabled: bool, off: &[String]) -> Arc<Shared> {
        Arc::new(Shared { enabled: AtomicBool::new(enabled), gpc: AtomicBool::new(true), dnt: AtomicBool::new(false), lan_guard: AtomicBool::new(true), site_off: RwLock::new(off.iter().cloned().collect()), ads_ok: Default::default(), no_scripts: Default::default(), strict: AtomicBool::new(false), total_blocked: AtomicU64::new(0), guard: Default::default(), privacy: Default::default(), youtube: AtomicBool::new(true) })
    }

    /// Copies the Redirect Guard switch and site lists from the settings.
    pub fn set_guard(&self, s: &crate::store::Settings) {
        self.lan_guard.store(s.b("lan_guard"), Ordering::Relaxed);
        self.youtube.store(s.b("youtube_skip"), Ordering::Relaxed);
        self.guard.enabled.store(s.b("redirect_guard"), Ordering::Relaxed);
        self.guard.popups.store(s.b("popup_guard"), Ordering::Relaxed);
        *self.guard.always.write().unwrap() = s.redirect_block.iter().cloned().collect();
        *self.guard.never.write().unwrap() = s.redirect_allow.iter().cloned().collect();
    }

    /// The pop-up and redirect blocker, unless Shields are down for the page that is asking.
    pub fn stops(&self, from: &str, to: &str, how: crate::guard::Move) -> bool {
        !self.site_off.read().unwrap().contains(&host_of(from)) && self.guard.stops(from, to, how)
    }

    /// Should something the page at `page` loads be blocked? `kind` is what it is.
    fn blocks(&self, uri: &str, page: &str, kind: &str) -> bool {
        let (req_host, page_host) = (host_of(uri), host_of(page));
        // Works with the ad blocker off too: this is about your own network, not advertising.
        if self.lan_guard.load(Ordering::Relaxed) && !crate::pages::is_internal(page) && !self.site_off.read().unwrap().contains(&page_host) && reaches_inward(&req_host, &page_host) {
            return true;
        }
        self.enabled.load(Ordering::Relaxed)
            && !page_host.is_empty()
            && !crate::pages::is_internal(page)
            && !self.site_off.read().unwrap().contains(&page_host)
            && !self.ads_ok.read().unwrap().iter().any(|a| crate::web::is_within(&page_host, a))
            && (should_block(&req_host, &page_host) || crate::filters::blocks(uri, page, kind) || (self.strict.load(Ordering::Relaxed) && strict_blocks(uri, kind, &req_host, &page_host)))
    }

    /// The lists' page scripts for a page at `url`, unless Shields or its ad blocking are off there.
    pub fn page_fixes(&self, url: &str) -> String {
        let host = host_of(url);
        let youtube = host.ends_with("youtube.com") || host.ends_with("youtube-nocookie.com");
        if !self.enabled.load(Ordering::Relaxed)
            || !(url.starts_with("http://") || url.starts_with("https://"))
            || crate::pages::is_internal(url)
            || self.site_off.read().unwrap().contains(&host)
            || self.ads_ok.read().unwrap().iter().any(|a| crate::web::is_within(&host, a))
            || (youtube && !self.youtube.load(Ordering::Relaxed))
        {
            return String::new();
        }
        wrap_fixes(&host, &crate::filters::page_fixes(url))
    }

    /// Scripts for the engine to run before anything of a new view's pages: for its first page (the
    /// copy given at each navigation can come too late for that one) and for YouTube players in
    /// frames of other sites (which that copy never reaches).
    pub fn early_fixes(&self, url: &str) -> String {
        let first = self.page_fixes(url);
        let embedded: String = ["https://www.youtube.com/embed/", "https://www.youtube-nocookie.com/embed/"].iter().map(|u| self.page_fixes(u)).collect();
        let first_page = crate::guard::FIRST_PAGE;
        format!("if (window.top === window) {{\nif (history.length <= {first_page} && performance.navigation.type !== 1) {{\n{first}\n}}\n}} else {{\n{embedded}\n}}")
    }

    /// May this page be fetched before its link is clicked? Only one on the site you are on (a link
    /// can redirect to a tracker or worse, and only a click is checked for that), and only if the
    /// ad lists let it load.
    fn may_preload(&self, uri: &str, page: &str) -> bool {
        crate::guard::site(uri) == crate::guard::site(page) && !self.blocks(uri, page, "document")
    }

    fn count(&self, stats: &TabStats, uri: &str) {
        stats.blocked.fetch_add(1, Ordering::Relaxed);
        self.total_blocked.fetch_add(1, Ordering::Relaxed);
        let host = host_of(uri);
        let mut hosts = stats.blocked_hosts.write().unwrap();
        if !hosts.contains(&host) && hosts.len() < 200 {
            hosts.push(host);
        }
    }
}

/// The block lists' name for what the page is loading.
fn kind_of(kind: ResourceKind) -> &'static str {
    match kind {
        ResourceKind::Stylesheet => "stylesheet",
        ResourceKind::Image => "image",
        ResourceKind::Media => "media",
        ResourceKind::Font => "font",
        ResourceKind::Script => "script",
        ResourceKind::Xhr => "xmlhttprequest",
        ResourceKind::Ping => "ping",
        ResourceKind::CspReport => "csp_report",
        _ => "other",
    }
}

/// Hosts that serve video and music pieces and nothing else.
fn streaming_host(uri: &str) -> bool {
    let host = uri.split("://").nth(1).and_then(|r| r.split(['/', ':', '?']).next()).unwrap_or("");
    [".googlevideo.com", ".nflxvideo.net", ".ttvnw.net", ".twitchcdn.net", ".dmcdn.net", ".mux.com", ".fbcdn.net"].iter().any(|s| host.ends_with(s))
}

/// Per-tab counters the window reads.
#[derive(Default)]
pub struct TabStats {
    pub blocked: AtomicU64,
    pub blocked_hosts: RwLock<Vec<String>>,
}

/// Installs the request filter on one tab, and switches scripts off for the sites where you did.
pub fn attach(view: &View, shared: Arc<Shared>, stats: Arc<TabStats>) {
    // The lists' page scripts for where the tab is going, in place before that page runs.
    let fixes = shared.clone();
    let slot = crate::guard::ScriptSlot::default();
    view.on_navigation(move |view, n| {
        crate::guard::set_script(view, &slot, fixes.page_fixes(&n.url));
        true
    });
    // Scripts are switched on or off for each page as it starts, by the site's own setting.
    let scripts = shared.clone();
    view.on_navigation(move |view, n| {
        let blocked = scripts.no_scripts.read().unwrap().contains(&host_of(&n.url));
        let _ = view.set_site_scripts(&n.url, !blocked);
        true
    });
    // Asked on the engine's network thread, for the page and every frame in it.
    view.set_request_filter(move |request| judge(&shared, &stats, request));
}

/// The lists' scripts for one site, run once, and only in that site's pages.
fn wrap_fixes(host: &str, fixes: &str) -> String {
    if fixes.is_empty() {
        return String::new();
    }
    let host = serde_json::Value::String(host.to_string());
    // `scriptletGlobals`: the shared object uBlock Origin's scripts expect from whoever runs them.
    format!("(() => {{\nconst h = {host}, at = location.hostname;\nif ((at !== h && at !== 'www.' + h && 'www.' + at !== h) || window.__thorenFixed) return;\nObject.defineProperty(window, '__thorenFixed', {{ value: true }});\nconst scriptletGlobals = {{}};\n{fixes}\n}})();")
}

/// The same checks for the requests no page makes, a site's background scripts (service workers).
/// What they block is counted in the total only.
pub fn watch_background(shared: Arc<Shared>) {
    let stats = TabStats::default();
    thoren_engine::set_background_filter(move |request| judge(&shared, &stats, request));
}

/// Whether one request goes ahead, and the privacy headers it carries.
fn judge(shared: &Shared, stats: &TabStats, request: &mut Filtered) -> Verdict {
    let uri = request.url.clone();
    // Video and music arrive in thousands of pieces, each asking for a verdict. Those hosts only
    // serve media, so nothing is gained by judging every piece and buffering is lost.
    if crate::pages::is_internal(&uri) || request.kind == ResourceKind::Media || streaming_host(&uri) {
        return Verdict::Allow;
    }
    // Global Privacy Control (and Do Not Track): tell sites not to sell or share your data.
    if shared.gpc.load(Ordering::Relaxed) {
        request.set_header("Sec-GPC", "1");
    }
    if shared.dnt.load(Ordering::Relaxed) {
        request.set_header("DNT", "1");
    }
    if shared.privacy.language.load(Ordering::Relaxed) {
        request.set_header("Accept-Language", crate::privacy::ACCEPT_LANGUAGE.as_str());
    }
    let kind = match request.kind {
        // Pages are judged where they navigate (guard.rs). One fetched ahead of the click is not
        // navigating yet, so it is judged here.
        ResourceKind::Document if request.prefetch && !shared.may_preload(&uri, &request.page) => return Verdict::Block,
        // An allowed pop-up window has no tab to guard it: the lists decide where it may go.
        ResourceKind::Document if request.popup && (crate::filters::harmful(&uri) || shared.blocks(&uri, &request.page, "document")) => {
            shared.count(stats, &uri);
            return Verdict::Block;
        }
        ResourceKind::Document => return Verdict::Allow,
        // Ad frames are stopped before they load.
        ResourceKind::Subframe => "sub_frame",
        other => kind_of(other),
    };
    if !shared.blocks(&uri, &request.page, kind) {
        return Verdict::Allow;
    }
    shared.count(stats, &uri);
    // A page that loads a redirect network's script is a site to guard.
    if kind != "sub_frame"
        && crate::guard::is_redirect_network(&host_of(&uri))
        && shared.guard.found.write().unwrap().insert(crate::guard::site_of_host(&host_of(&request.page)))
    {
        return Verdict::BlockAndRun("window.__thorenStrict && __thorenStrict()".into());
    }
    // Where a list names a harmless stand-in for it, the page gets that instead of an error.
    if let Some((mime, body)) = crate::filters::stand_in(&uri, &request.page, kind) {
        return Verdict::Replace { mime, body };
    }
    Verdict::Block
}

/// Chromium switches for the engine, set once when it starts.
/// `--proxy-server=...` for an address like http://host:8080 or socks5://127.0.0.1:9050; None when
/// it is empty or not one of those. Nothing that could add another switch gets through.
pub fn proxy_arg(text: &str) -> Option<String> {
    let t = text.trim();
    let rest = ["http://", "https://", "socks5://", "socks4://"].iter().find_map(|p| t.strip_prefix(p))?;
    let ok = !rest.is_empty() && rest.len() <= 100 && rest.chars().all(|c| c.is_ascii_alphanumeric() || ".-:_[]".contains(c));
    ok.then(|| format!("--proxy-server={t}"))
}

/// Hides the mouse pointer while you type in a box on a page; moving the mouse brings it back.
pub const TYPING_SCRIPT: &str = r#"(() => {
  if (window.top !== window) return;
  // The page has no root element yet when this runs, so the rule is added the first time it is needed.
  let hidden = false, x = -1, y = -1, style = null;
  const editing = () => { const a = document.activeElement; return !!a && (a.isContentEditable || (a.tagName === 'TEXTAREA') || (a.tagName === 'INPUT' && !/^(checkbox|radio|button|submit|range|color|file|reset|image)$/i.test(a.type))); };
  const show = () => { if (hidden) { hidden = false; document.documentElement.classList.remove('__thoren_typing'); } };
  addEventListener('keydown', (e) => {
    if (hidden || e.ctrlKey || e.metaKey || e.altKey || e.key === 'Tab' || e.key === 'Escape' || (e.key.startsWith('F') && e.key.length > 1) || !editing()) return;
    if (!style) { style = document.createElement('style'); style.textContent = 'html.__thoren_typing, html.__thoren_typing * { cursor: none !important; }'; document.documentElement.appendChild(style); }
    hidden = true; document.documentElement.classList.add('__thoren_typing');
  }, true);
  addEventListener('mousemove', (e) => { if (hidden && (Math.abs(e.screenX - x) > 2 || Math.abs(e.screenY - y) > 2)) show(); x = e.screenX; y = e.screenY; }, true);
  addEventListener('mousedown', show, true);
  addEventListener('wheel', show, true);
  addEventListener('blur', show);
})();"#;

/// The last two parts of a host name, or three under names like example.co.uk.
fn site_of(host: &str) -> String {
    let parts: Vec<&str> = host.split('.').collect();
    let two = parts.len() >= 3 && parts[parts.len() - 1].len() == 2 && ["co", "com", "org", "net", "gov", "ac", "edu"].contains(&parts[parts.len() - 2]);
    let keep = if two { 3 } else { 2 };
    parts[parts.len().saturating_sub(keep)..].join(".")
}

/// Strict blocking: something another site loads whose address is made for measuring or advertising.
pub fn strict_blocks(uri: &str, kind: &str, req_host: &str, page_host: &str) -> bool {
    if req_host.is_empty() || page_host.is_empty() || site_of(req_host) == site_of(page_host) || matches!(kind, "document" | "main_frame") {
        return false;
    }
    let lower = uri.to_lowercase();
    let path = lower.split_once("://").map_or(lower.as_str(), |(_, rest)| rest.split_once('/').map_or("", |(_, p)| p));
    let path = format!("/{path}");
    ["/analytics", "/pixel", "/beacon", "/collect?", "/collect/", "/telemetry", "/adserver", "/ads/", "/adview", "/impression", "/pagead", "/gtag/", "/gtm.js", "/tracking", "/tracker", "/adsbygoogle"].iter().any(|p| path.contains(p))
}
pub fn browser_args(s: &crate::store::Settings) -> String {
    browser_switches(s).join(" ")
}

/// The same, one switch each (some have spaces in them).
pub fn browser_switches(s: &crate::store::Settings) -> Vec<String> {
    let mut args = vec!["--no-pings".to_string(), "--disable-domain-reliability".into()];
    // Every page goes through the proxy the user typed, so sites see the proxy's address, not this PC's.
    if let Some(p) = proxy_arg(s.s("proxy_server")) {
        args.push(p);
    }
    if s.b("webrtc_protect") {
        args.push("--force-webrtc-ip-handling-policy=default_public_interface_only".into());
    }
    // With acceleration on, the engine makes its own graphics choices, as Edge does: forcing extra
    // ones can upset video playback.
    if !s.b("hardware_accel") {
        args.push("--disable-gpu".into());
    }
    // Swiping back and forward with the touchpad.
    args.push(format!("--overscroll-history-navigation={}", u8::from(s.b("swipe_nav"))));
    if !s.b("smooth_scroll") {
        args.push("--disable-smooth-scrolling".into());
    }
    // Big files come down over several connections at once, as in Chrome and Edge.
    let mut features = vec!["ParallelDownloading"];
    // Thin scrollbars that float over the page, so the page corners stay clean.
    if s.b("thin_scrollbars") {
        features.extend(["OverlayScrollbar", "FluentOverlayScrollbar"]);
    }
    if s.b("force_dark_sites") {
        features.push("WebContentsForceDark");
    }
    args.push(format!("--enable-features={}", features.join(",")));
    if crate::tor::is_window() {
        args.extend(crate::tor::browser_args());
    }
    if s.b("autoplay_block") {
        args.push("--autoplay-policy=document-user-activation-required".into());
    }
    if s.b("disable_webgl") {
        args.push("--disable-3d-apis".into());
    }
    // Not a switch the engine knows. Secure DNS is written to the engine's own file at the start
    // (security.rs); naming it here makes a change ask for a restart like the others.
    if s.s("secure_dns") != "off" {
        args.push(format!("--thoren-dns={}", s.s("secure_dns")));
    }
    args
}
pub use crate::content::content_script;

pub use thoren_core::webcheck::is_local_host;

/// The HTTPS version of an http:// address, when it should be upgraded.
pub fn https_upgrade(u: &str) -> Option<String> {
    let parsed = url::Url::parse(u).ok()?;
    if parsed.scheme() != "http" || is_local_host(parsed.host_str()?) {
        return None;
    }
    let mut up = parsed.clone();
    up.set_scheme("https").ok()?;
    if up.port() == Some(80) {
        let _ = up.set_port(None);
    }
    Some(up.to_string())
}

#[cfg(test)]
mod tests {
    #[test]
    fn strict_blocking_stops_tracking_addresses_from_other_sites_only() {
        use super::strict_blocks;
        // Another site's measuring address is stopped, with no list needing to know it.
        assert!(strict_blocks("https://stats.unknown-cdn.net/analytics/v2.js", "script", "stats.unknown-cdn.net", "news.example.com"));
        assert!(strict_blocks("https://x.io/pixel?id=1", "image", "x.io", "shop.example.co.uk"));
        // The site's own address, a different part of the same site, and plain third-party files are left alone.
        assert!(!strict_blocks("https://www.example.com/analytics/page", "script", "www.example.com", "example.com"));
        assert!(!strict_blocks("https://cdn.example.com/ads/", "script", "cdn.example.com", "www.example.com"));
        assert!(!strict_blocks("https://fonts.example.net/css?family=Inter", "stylesheet", "fonts.example.net", "news.example.com"));
        assert!(!strict_blocks("https://x.io/analytics.js", "document", "x.io", "news.example.com"));
    }

    #[test]
    fn only_a_page_on_the_same_site_is_fetched_ahead() {
        let shared = super::Shared::new(true, &[]);
        let page = "https://news.example.com/today";
        assert!(shared.may_preload("https://news.example.com/next", page));
        assert!(shared.may_preload("https://www.example.com/next", page));
        // Where a link redirects to can be anywhere.
        assert!(!shared.may_preload("https://ads.tracker.net/landing", page));
        assert!(!shared.may_preload("https://news.example.com/next", ""));
    }

    #[test]
    fn every_placeholder_is_filled_and_private_tabs_get_their_own_secret() {
        let normal = super::content_script(true, true, true, true, false);
        assert!(!normal.contains("__THOREN_"), "a placeholder was left in");
        assert_eq!(normal, super::content_script(true, true, true, true, false), "one run, one secret");
        assert_ne!(super::content_script(true, true, true, true, true), super::content_script(true, true, true, true, true));
    }

    #[test]
    fn a_site_is_its_registered_name() {
        assert_eq!(super::site_of("a.b.example.com"), "example.com");
        assert_eq!(super::site_of("shop.example.co.uk"), "example.co.uk");
        assert_eq!(super::site_of("localhost"), "localhost");
    }
    #[test]
    fn only_a_clean_proxy_address_becomes_a_switch() {
        assert_eq!(super::proxy_arg(" socks5://127.0.0.1:9050 ").as_deref(), Some("--proxy-server=socks5://127.0.0.1:9050"));
        assert_eq!(super::proxy_arg("http://proxy.example.com:8080").as_deref(), Some("--proxy-server=http://proxy.example.com:8080"));
        for bad in ["", "127.0.0.1:80", "http://", "http://a b", "http://a --no-sandbox", "ftp://a", "http://a;b"] {
            assert!(super::proxy_arg(bad).is_none(), "{bad}");
        }
    }

    use super::*;

    #[test]
    fn addresses_at_home_are_told_from_the_internet() {
        for local in ["localhost", "app.localhost", "127.0.0.1", "192.168.1.1", "10.0.0.5", "172.16.4.2", "172.31.255.1", "169.254.1.1", "[::1]", "::1", "printer.local", "fd12:3456::1", "fe80::1"] {
            assert!(is_home_network_host(local), "{local}");
        }
        for public in ["example.com", "8.8.8.8", "172.32.0.1", "172.15.0.1", "192.169.1.1", "2606:4700::1111", "localhost.example.com"] {
            assert!(!is_home_network_host(public), "{public}");
        }
    }

    #[test]
    fn only_this_pc_needs_no_encryption() {
        for here in ["localhost", "app.localhost", "127.0.0.1", "127.8.8.8", "[::1]"] {
            assert!(super::is_this_pc(here), "{here}");
        }
        for there in ["192.168.1.1", "printer.local", "localhost.example.com", "example.com"] {
            assert!(!super::is_this_pc(there), "{there}");
        }
    }

    #[test]
    fn only_a_page_on_the_internet_is_kept_out() {
        assert!(reaches_inward("127.0.0.1", "shop.example.com"));
        assert!(reaches_inward("192.168.0.1", "news.test"));
        // A page you opened on your own network may talk to it.
        assert!(!reaches_inward("127.0.0.1", "localhost"));
        assert!(!reaches_inward("192.168.0.9", "192.168.0.1"));
        assert!(!reaches_inward("cdn.example.com", "shop.example.com"));
        assert!(!reaches_inward("", "shop.example.com"));
    }    #[test]
    fn blocking_rules() {
        assert!(should_block("securepubads.doubleclick.net", "news.example.com"));
        assert!(should_block("www.google-analytics.com", "shop.example.com"));
        assert!(!should_block("doubleclick.net", "doubleclick.net")); // first party
        assert!(!should_block("cdn.example.com", "example.com"));
        assert!(!should_block("fonts.gstatic.com", "example.com"));
    }
    #[test]
    fn https_rules() {
        assert_eq!(https_upgrade("http://example.com/a?b=1").as_deref(), Some("https://example.com/a?b=1"));
        assert_eq!(https_upgrade("http://localhost:3000/"), None);
        assert_eq!(https_upgrade("http://192.168.1.1/"), None);
        assert_eq!(https_upgrade("https://example.com/"), None);
        assert_eq!(https_upgrade("http://router/"), None);
    }
}
