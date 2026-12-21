//! Thoren Shields: blocks ads and trackers at the network level, upgrades connections to HTTPS,
//! sends Global Privacy Control and makes the browser harder to fingerprint.
//!
//! Requests are checked in WebView2's WebResourceRequested event, before they leave the PC: a
//! blocked request gets an empty 403 answer and is never sent.

use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, RwLock};

use thoren_core::web;
use thoren_core::webcheck::AD_NETWORKS;
use webview2_com::Microsoft::Web::WebView2::Win32::*;
use webview2_com::{take_pwstr, NavigationStartingEventHandler, WebResourceRequestedEventHandler};
use windows::core::{Interface, HSTRING, PWSTR};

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
}

impl Shared {
    pub fn new(enabled: bool, off: &[String]) -> Arc<Shared> {
        Arc::new(Shared { enabled: AtomicBool::new(enabled), gpc: AtomicBool::new(true), dnt: AtomicBool::new(false), lan_guard: AtomicBool::new(true), site_off: RwLock::new(off.iter().cloned().collect()), ads_ok: Default::default(), no_scripts: Default::default(), strict: AtomicBool::new(false), total_blocked: AtomicU64::new(0), guard: Default::default(), privacy: Default::default() })
    }

    /// Copies the Redirect Guard switch and site lists from the settings.
    pub fn set_guard(&self, s: &crate::store::Settings) {
        self.lan_guard.store(s.b("lan_guard"), Ordering::Relaxed);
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

/// The block lists' name for what WebView2 is loading.
fn kind_of(ctx: COREWEBVIEW2_WEB_RESOURCE_CONTEXT) -> &'static str {
    match ctx {
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_STYLESHEET => "stylesheet",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_IMAGE => "image",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_MEDIA => "media",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FONT => "font",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_SCRIPT => "script",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_XML_HTTP_REQUEST | COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FETCH => "xmlhttprequest",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_WEBSOCKET => "websocket",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_PING => "ping",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_CSP_VIOLATION_REPORT => "csp_report",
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

/// Installs the request filter on one tab's webview, sets strict tracking prevention and turns
/// off password saving when the user wants that.
pub fn attach(webview: &ICoreWebView2, shared: Arc<Shared>, stats: Arc<TabStats>, save_passwords: bool) -> windows::core::Result<()> {
    unsafe {
        // Balanced tracking prevention (Edge's built-in list) underneath our own list. Strict would stop
        // requests before our filter sees them, so the Shields counter could not show what was blocked.
        if let Ok(w13) = webview.cast::<ICoreWebView2_13>() {
            if let Ok(p3) = w13.Profile().and_then(|p| p.cast::<ICoreWebView2Profile3>()) {
                let _ = p3.SetPreferredTrackingPreventionLevel(COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_BALANCED);
            }
        }
        if let Ok(s4) = webview.Settings().and_then(|s| s.cast::<ICoreWebView2Settings4>()) {
            // Thoren has its own saved passwords and its own list under the box. The engine's would sit
            // on top of it, and save every password a second time.
            let _ = (save_passwords, s4.SetIsPasswordAutosaveEnabled(false), s4.SetIsGeneralAutofillEnabled(false));
        }
        if let Ok(s) = webview.Settings() {
            let _ = s.SetIsStatusBarEnabled(true);
            // A load that fails leaves a blank page, and Thoren draws its own into it (unreachable.rs).
            let _ = s.SetIsBuiltInErrorPageEnabled(false);
        }

        // The newer filter also sees requests from frames (where most ads load) and service workers.
        match webview.cast::<ICoreWebView2_22>() {
            Ok(w22) => w22.AddWebResourceRequestedFilterWithRequestSourceKinds(&HSTRING::from("*"), COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL, COREWEBVIEW2_WEB_RESOURCE_REQUEST_SOURCE_KINDS_ALL)?,
            Err(_) => webview.AddWebResourceRequestedFilter(&HSTRING::from("*"), COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL)?,
        }
        let env = webview.cast::<ICoreWebView2_2>()?.Environment()?;
        let (shared_frames, stats_frames) = (shared.clone(), stats.clone());
        let handler = WebResourceRequestedEventHandler::create(Box::new(move |sender: Option<ICoreWebView2>, args: Option<ICoreWebView2WebResourceRequestedEventArgs>| {
            let (Some(sender), Some(args)) = (sender, args) else { return Ok(()) };
            let request = args.Request()?;
            let mut uri = PWSTR::null();
            request.Uri(&mut uri)?;
            let uri = take_pwstr(uri);
            if crate::pages::is_internal(&uri) || !(uri.starts_with("http://") || uri.starts_with("https://")) {
                return Ok(());
            }
            let mut ctx = COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL;
            args.ResourceContext(&mut ctx)?;
            // Video and music arrive in thousands of pieces, each asking this thread for a verdict. Those
            // hosts only serve media, so nothing is gained by judging every piece and buffering is lost.
            if ctx == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_MEDIA || streaming_host(&uri) {
                return Ok(());
            }
            // Global Privacy Control (and Do Not Track): tell sites not to sell or share your data.
            if let Ok(h) = request.Headers() {
                if shared.gpc.load(Ordering::Relaxed) {
                    let _ = h.SetHeader(&HSTRING::from("Sec-GPC"), &HSTRING::from("1"));
                }
                if shared.dnt.load(Ordering::Relaxed) {
                    let _ = h.SetHeader(&HSTRING::from("DNT"), &HSTRING::from("1"));
                }
                if shared.privacy.language.load(Ordering::Relaxed) {
                    let _ = h.SetHeader(&HSTRING::from("Accept-Language"), &HSTRING::from(crate::privacy::ACCEPT_LANGUAGE.as_str()));
                }
            }
            // Pages and frames are judged where they navigate (here and in guard.rs).
            if ctx == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT {
                return Ok(());
            }
            let mut src = PWSTR::null();
            sender.Source(&mut src)?;
            let page = take_pwstr(src);
            if shared.blocks(&uri, &page, kind_of(ctx)) {
                let resp = env.CreateWebResourceResponse(None, 403, &HSTRING::from("Blocked by Thoren Shields"), &HSTRING::from(""))?;
                args.SetResponse(&resp)?;
                shared.count(&stats, &uri);
                // A page that loads a redirect network's script is a site to guard.
                if crate::guard::is_redirect_network(&host_of(&uri)) && shared.guard.found.write().unwrap().insert(crate::guard::site_of_host(&host_of(&page))) {
                    let _ = sender.ExecuteScript(&HSTRING::from("window.__thorenStrict && __thorenStrict()"), None);
                }
            }
            Ok(())
        }));

        // Scripts are switched on or off for each page as it starts, by the site's own setting.
        let scripts = shared_frames.clone();
        let pages = NavigationStartingEventHandler::create(Box::new(move |sender: Option<ICoreWebView2>, args: Option<ICoreWebView2NavigationStartingEventArgs>| {
            let (Some(sender), Some(args)) = (sender, args) else { return Ok(()) };
            let mut uri = PWSTR::null();
            args.Uri(&mut uri)?;
            let blocked = scripts.no_scripts.read().unwrap().contains(&host_of(&take_pwstr(uri)));
            sender.Settings()?.SetIsScriptEnabled(!blocked)?;
            Ok(())
        }));
        let mut page_token = 0i64;
        webview.add_NavigationStarting(&pages, &mut page_token)?;

        // Ad frames are stopped before they load.
        let (frame_shared, frame_stats) = (shared_frames, stats_frames);
        let frames = NavigationStartingEventHandler::create(Box::new(move |sender: Option<ICoreWebView2>, args: Option<ICoreWebView2NavigationStartingEventArgs>| {
            let (Some(sender), Some(args)) = (sender, args) else { return Ok(()) };
            let mut uri = PWSTR::null();
            args.Uri(&mut uri)?;
            let uri = take_pwstr(uri);
            if !(uri.starts_with("http://") || uri.starts_with("https://")) {
                return Ok(());
            }
            let mut src = PWSTR::null();
            sender.Source(&mut src)?;
            if frame_shared.blocks(&uri, &take_pwstr(src), "sub_frame") {
                args.SetCancel(true)?;
                frame_shared.count(&frame_stats, &uri);
            }
            Ok(())
        }));
        let mut frame_token = 0i64;
        webview.add_FrameNavigationStarting(&frames, &mut frame_token)?;        let mut token = 0i64;
        webview.add_WebResourceRequested(&handler, &mut token)?;
    }
    Ok(())
}

/// Chromium switches for every webview. Unlike wry's defaults, SmartScreen stays ON so Microsoft's
/// malicious-site and download reputation checks keep working. All webviews must use the same text.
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
    let mut args = vec!["--disable-features=msWebOOUI,msPdfOOUI".to_string(), "--no-pings".into(), "--disable-domain-reliability".into()];
    // Cookies set by other companies inside a page are refused, as in Brave.
    if s.b("block_3p_cookies") {
        args.push("--test-third-party-cookie-phaseout".into());
    }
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
    if !s.b("smooth_scroll") {
        args.push("--disable-smooth-scrolling".into());
    }
    // Big files come down over several connections at once, as in Chrome and Edge.
    let mut features = vec!["ParallelDownloading"];
    // Thin scrollbars that float over the page, so the page corners stay clean.
    if s.b("thin_scrollbars") {
        features.extend(["OverlayScrollbar", "FluentOverlayScrollbar", "msOverlayScrollbarWinStyle", "msOverlayScrollbarWinStyleAnimation"]);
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
    args.join(" ")
}
/// Runs at the start of every page: Global Privacy Control, fingerprinting
/// protection and hiding of empty ad slots. `__THOREN_FP__` is replaced with true/false.
pub const CONTENT_JS: &str = r#"
(() => {
  if (window.__thoren) return; window.__thoren = true;
  const fp = __THOREN_FP__, cosmetic = __THOREN_ADS__, gpc = __THOREN_GPC__, preload = __THOREN_PRELOAD__;
  if (gpc) try { Object.defineProperty(Navigator.prototype, 'globalPrivacyControl', { get: () => true, configurable: true }); } catch (e) {}
  if (fp) {
    // Per-site, per-session noise, so trackers cannot build a stable fingerprint.
    // Sandboxed frames refuse sessionStorage; without the try the protection below would stop there.
    let salt; try { salt = sessionStorage.__ax || (sessionStorage.__ax = Math.random()); } catch (e) { salt = Math.random(); }
    const seed = (() => { let h = 2166136261; const s = location.host + salt; for (let i = 0; i < s.length; i++) { h ^= s.charCodeAt(i); h = Math.imul(h, 16777619); } return h >>> 0; })();
    const noise = (data) => { let x = seed; for (let i = 0; i < data.length; i += 97) { x ^= x << 13; x ^= x >>> 17; x ^= x << 5; data[i] = data[i] ^ (x & 1); } };
    const gid = CanvasRenderingContext2D.prototype.getImageData;
    CanvasRenderingContext2D.prototype.getImageData = function (...a) { const d = gid.apply(this, a); try { noise(d.data); } catch (e) {} return d; };
    const farble = (canvas) => { try { const ctx = canvas.getContext('2d'); if (ctx && canvas.width && canvas.height) { const d = gid.call(ctx, 0, 0, canvas.width, canvas.height); noise(d.data); ctx.putImageData(d, 0, 0); } } catch (e) {} };
    const tdu = HTMLCanvasElement.prototype.toDataURL;
    HTMLCanvasElement.prototype.toDataURL = function (...a) { farble(this); return tdu.apply(this, a); };
    const tb = HTMLCanvasElement.prototype.toBlob;
    HTMLCanvasElement.prototype.toBlob = function (...a) { farble(this); return tb.apply(this, a); };
    for (const P of [window.WebGLRenderingContext, window.WebGL2RenderingContext]) {
      if (!P) continue;
      const gp = P.prototype.getParameter;
      P.prototype.getParameter = function (p) { if (p === 37445) return 'Google Inc. (Intel)'; if (p === 37446) return 'ANGLE (Intel, Intel(R) UHD Graphics Direct3D11 vs_5_0 ps_5_0, D3D11)'; return gp.call(this, p); };
    }
    try { Object.defineProperty(Navigator.prototype, 'hardwareConcurrency', { get: () => 4, configurable: true }); } catch (e) {}
    try { Object.defineProperty(Navigator.prototype, 'deviceMemory', { get: () => 8, configurable: true }); } catch (e) {}
    try { delete Navigator.prototype.getBattery; } catch (e) {}
    const ab = window.AudioBuffer && AudioBuffer.prototype.getChannelData;
    if (ab) AudioBuffer.prototype.getChannelData = function (...a) { const d = ab.apply(this, a); for (let i = 0; i < d.length; i += 199) d[i] += ((seed >> (i % 31)) & 1 ? 1e-7 : -1e-7); return d; };
  }
  if (preload && window.top === window && /^https?:$/.test(location.protocol)) {
    // Links that could do something just by being opened are never loaded early.
    const skip = ['logout', 'log-out', 'signout', 'sign-out', 'delete', 'remove', 'unsubscribe', 'checkout', 'cart', 'download'].map((w) => ({ href_matches: '/*' + w + '*' }));
    const rules = () => {
      try {
        if (!document.head || !HTMLScriptElement.supports || !HTMLScriptElement.supports('speculationrules') || document.querySelector('script[type="speculationrules"]')) return;
        const s = document.createElement('script');
        s.type = 'speculationrules';
        s.textContent = JSON.stringify({ prefetch: [{ where: { and: [{ href_matches: '/*' }, { not: { href_matches: '/*\\?*' } }, { not: { or: skip } }, { not: { selector_matches: '[rel~="nofollow"], [download], [data-method]' } }] }, eagerness: 'moderate' }] });
        document.head.appendChild(s);
      } catch (e) {}
    };
    if (document.readyState === 'loading') addEventListener('DOMContentLoaded', rules, { once: true }); else rules();
    // Another site: only connect to it, and only once you press the mouse on the link.
    const joined = new Set();
    addEventListener('pointerdown', (e) => {
      const a = e.isTrusted && e.button === 0 && e.target && e.target.closest && e.target.closest('a[href]');
      if (!a || !/^https?:$/.test(a.protocol) || a.origin === location.origin || joined.has(a.origin) || joined.size > 8) return;
      joined.add(a.origin);
      const l = document.createElement('link');
      l.rel = 'preconnect'; l.href = a.origin;
      (document.head || document.documentElement).appendChild(l);
    }, { capture: true, passive: true });
  }
  if (cosmetic && window.top === window) {
    const css = `ins.adsbygoogle,[id^="google_ads_iframe"],[id^="div-gpt-ad"],iframe[src*="doubleclick.net"],iframe[src*="googlesyndication"],.ad-slot,.adslot,.ad-banner,.advertisement,.sponsored-ad,amp-ad,[data-ad-slot],[data-google-query-id]{display:none!important}`;
    const add = () => { const s = document.createElement('style'); s.id = '__thoren_cosmetic'; s.textContent = css; (document.head || document.documentElement).appendChild(s); };
    if (document.documentElement) add(); else addEventListener('DOMContentLoaded', add);
  }
})();
"#;

pub fn content_script(fingerprint: bool, ads: bool, gpc: bool, preload: bool) -> String {
    let b = |v: bool| if v { "true" } else { "false" };
    CONTENT_JS.replace("__THOREN_FP__", b(fingerprint)).replace("__THOREN_ADS__", b(ads)).replace("__THOREN_GPC__", b(gpc)).replace("__THOREN_PRELOAD__", b(preload))
}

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
