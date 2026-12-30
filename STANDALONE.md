# Thoren Standalone

The same Thoren Browser, drawing pages with its own copy of Chromium (CEF 158, Chromium
158.0.8127.108) instead of Microsoft's WebView2. It keeps its own data folder
(`%LOCALAPPDATA%\ThorenStandalone`) and never touches the installed Thoren's. The official build
(`package.ps1 -Official`) is the next Thoren Browser itself: it takes the installed names and data
folder, and the WebView2 Thoren updates to it.

## The two editions (2026-12-30)

One browser, two engines underneath, so every feature and design change reaches both.

- **Standalone** (default): Thoren's own Chromium (CEF). `thoren-engine` feature `cef`.
- **Edge**: the Edge engine that comes with Windows (WebView2). Feature `edge`; the backend is
  `crates/thoren-engine/src/edge/` (built on `wry` 0.58). About 18 MB instead of 444 MB.
  `.\package.ps1 -Engine Edge` (add `-Debug`, `-Official`, `-Setup`); it builds in `target\edge`.
  Tests: add `--no-default-features --features edge` (also for `-p thoren-engine`).
- Anything new that touches the engine goes through the `thoren-engine` interface, in both backends.
- The Edge edition updates from `ThorenBrowserSetup-Edge.exe` with `update-edge.txt` and `.sig`
  (sign the Edge installer with FeedTool in `dist\release-<v>\edge`, then rename the two files).
- Both install to the same place under the same names: installing one replaces the other.
  Bookmarks, passwords and settings stay; website sign-ins are kept per engine.
- Differences: no Netflix card (Netflix plays there), SmartScreen instead of the Safe Browsing key,
  pop-up windows are the engine's own (the block lists do not run inside them), and the tab's
  camera and microphone badge is read from the page, not from the engine.
## Build

| What | Command |
|---|---|
| Release copy, pages sandboxed | `.\package.ps1`, then run `dist\Thoren-Standalone\thoren-browser.exe` |
| Test copy, pages sandboxed | `.\package.ps1 -Debug` |
| Into another folder, leaving a running copy alone | `.\package.ps1 -Name Thoren-Test` |
| The installer too (`dist\ThorenStandaloneSetup.exe`) | `.\package.ps1 -Name Thoren-Test -Setup` |
| A release (`dist\release-<version>\`) | `.\package.ps1 -Official -Setup` |
| Quick development run (**no sandbox**) | `cargo run -p thoren-browser` |

`package.ps1` uses Thoren's own engine build in `cef-codecs\` (with H.264 and AAC) when it is
there, else the official download in `cef\`. The engines, CMake and Ninja (`tools\`) are not part
of the source. Rust comes from the usual install.

**Only hand out what `package.ps1` builds.** It loads Thoren through CEF's starter program so that
pages run in Chromium's sandbox. A plain `cargo` build has none.

## Engine updates

Chromium's security fixes reach users only in a new Thoren. To update: change the `cef` version in
`crates\thoren-engine\Cargo.toml`, build, test, release. Check for a new CEF about every two weeks.

Thoren's own engine has to be built again for each new version: CEF's `automate-git.py`, with
`proprietary_codecs=true ffmpeg_branding=Chrome`, on a drive with about 200 GB free (the scripts
used are in `D:\cef\scripts`; `adopt.ps1` copies the result into `cef-codecs\`). On 16 GB of
memory it takes most of a day, and the last link runs out of memory unless `lldltojobs=all` in
`out\Release_GN_x64\obj\cef\libcef.ninja` is lowered to 6 first. H.264 and AAC carry patent
licences: check them before handing builds with them to others.

**Our own patch to the engine** (patches\): apply it to each new CEF version before building
(`git -C <cef> apply <file>`).

- `cef-shared-request-id.patch`: CEF keys its request interception by request number, and several of
  Chromium's own requests use 0. A second one under a taken number was deleted and then used, which
  crashed the whole browser (seen 2026-12-23). Engines built before this patch still have the crash.
  **Preload pages** (on by default) makes such requests, so do not build a copy to use or hand out
  on an engine without the patch. The official download in `cef\` does not have it.

**Preload pages** (Settings): pointing at a link fetches that page early. Only pages on the same
site are fetched early, the ad lists apply, and it is off in private and Tor windows. Chromium has
one setting for this and for connecting ahead, so while it is on, sites (and Chromium, from the
sites you visit) may also open empty connections early, ad servers included; the ad blocker sees
requests, not connections.

**Games and anti-cheat:** Thoren must not touch other programs, or players could be banned: no
hooks or injection, no reading their memory, nothing drawn over them, no keys sent to them, and a
program started for a link runs outside Thoren's job (`limits::outside`). Gaming mode only asks
Windows which window is in front and which programs are running.

## How it is put together

- `crates\thoren-engine`: our Chromium, behind a web-view interface like the one Thoren used
  before. The parts that called WebView2 directly were rewritten onto it. `engine-demo` checks the
  engine on its own: `cargo run -p thoren-engine --features demo -- --selftest`, or `-- --glass`
  for a see-through window to try by hand.
- `crates\thoren-browser`: Thoren itself.

## Starting

A click puts Thoren's splash window up at once (`splash.rs`), then the engine loads. Windows
Defender checks `libcef.dll` (about 300 MB, not code-signed) before it lets it load. The first
time, and again after Defender forgets its answer, that takes about 6 seconds (measured
2026-12-24); otherwise it costs nothing, and the browser window is up in about 0.2 seconds. So the
engine is delay-loaded (`build.rs`, `/DELAYLOAD:libcef.dll`) and loaded by its full path only
after the splash (`load_engine` in `lib.rs`). Nothing may call into CEF before that. Don't add a
Defender exclusion to get round the check.

## Windows

All the windows of a profile are one program, sharing the engine, the profile, the settings, the
downloads list and the ad blocking (`crates\thoren-browser\src\multiwindow.rs`). Starting Thoren
again opens a new window; a link opened from another app goes to the window you used last. A tab
dragged out, or moved to another window, keeps its page as it is (nothing loads again). All the
normal windows and their places are saved and come back; private windows are not saved, and the
private session ends when the last private tab or window closes. Tor windows are still a program
of their own.

## Extensions

Off until you turn them on in Settings (needs a restart). They are added as before (store page,
folder or file) and start working after a restart. Page scripts, background scripts and pop-ups
work, but **extensions cannot see Thoren's tabs**, so anything that asks "which page am I on"
from its pop-up will not work. They do not run in private windows or Tor.

## Google Safe Browsing

Off until you paste your own Google API key in Settings > Privacy and security (free for
non-commercial use only; commercial use needs Google's Web Risk), then restart. The key is locked to
your Windows account, handed to Chromium only as it starts, and never used in a Tor window. Warnings
are Chromium's own page: it says Chrome, and its "enhanced protection" link does nothing here.

Checked with a made-up key (2026-12-23): saving it, a warning for an address marked as phishing, and
Chromium asking Google for its list with the key. Not yet tried with a real key.

**If Thoren is ever sold or earns money, the key box has to go**: Google's free API does not allow
that. The free protection is the Phishing.Database list, the look-alike and fake-warning checks, and
Quad9 as secure DNS, on by default (strict, so its blocks cannot be skipped; where a network does
not allow it, the "can't reach" page says to turn it off).

## Protections of our own (2026-12-23)

Beyond Chromium's sandbox and the Shields:

- Only Thoren's own command-line switches reach Chromium (`own_switches`, `web_engine.rs`). Before,
  anyone could start Thoren with a debugging port (to read cookies and passwords), the sandbox off
  or their own program run in front of the page processes. Tested both ways on the old and new copy.
- Our own code is built with Control Flow Guard and shadow-stack (CET) support; setup loads DLLs only
  from System32. The browser refuses DLLs from the current folder, the network or low-integrity
  folders, and legacy injection (global hooks, AppInit), as Chrome does.
- Google's ad features (Topics, ad auctions, ad measurement, shared storage, fenced frames) and
  network error reports are off.
- Permission questions offer "Only this time". The engine keeps every answer by itself, for good,
  so Thoren undoes it: when the tab leaves the site, on Remove in Settings, and at start for anything
  Thoren does not remember (`permits.rs`). Thoren is the only memory. A second download from a page
  asks too (before, it was refused without a word).
- FedCM (Google's own "Sign in with" box) is off: the engine has no window for it, and a site
  asking for it closed the whole browser.

Not done, needs you: code-signing the programs (a paid certificate; CEF's starter then also refuses
a swapped `thoren-browser.dll`), and the engine update to CEF 160 once it is stable.

## Thoren Shields (2026-12-23)

`filters.rs` loads the lists Brave turns on by default, uBlock Origin's and URLhaus's malware sites
(downloaded while running) with Brave's `adblock` library. The page scripts those lists call are
built in: `third_party/` holds uBlock Origin's sources and Brave's bundle, and
`node third_party/make-shields-scripts.mjs` packs them into `third_party/shields-scripts.json`
(`build.rs` compresses it in). After updating either folder, run the script again; a node comes with
the Chromium source (`cef/code/chromium/src/third_party/node/win/node.exe`). Only uBlock Origin's and
Brave's lists may use the scripts marked as trusted.

A page's scripts are added for each navigation; the first page of a new view and YouTube players in
other sites' frames get theirs from the engine itself (`shields.rs`, `early_fixes`), as the copy
added for a navigation can arrive too late there. Frames get Thoren's page script (click traps,
link reporting) the same way, as the developer tools' copy never reaches a frame of another site.

Where a list names a stand-in for a blocked request (`$redirect`), it is served instead of an error:
uBlock Origin's `web_accessible_resources` (empty scripts, clear pictures, pretend ad kits such as
Google's video-ad kit) and a few from Brave's bundle.

A window another site may open needs a clicked link to it (or a sign-in, payment or share
address). Allowed pop-up windows go through the same block filter (`handlers.rs`, `PopupClient`).

## Installer and updates

`package.ps1 -Setup` attaches the packaged folder to a setup program (`crates\thoren-browser-setup`).
It installs for one user into `%LOCALAPPDATA%\Programs\Thoren Standalone`, with names of its own so
it sits beside the other Thoren, and its uninstaller removes only what it put there. That build does
not update itself.

`package.ps1 -Official -Setup` makes a release in `dist\release-<version>\`:

| File | What it is |
|---|---|
| `ThorenBrowserSetup.exe` | Small setup: downloads the browser from the same release and checks it is exactly the file it was built for. The WebView2 Thoren installs it as its next update |
| `thoren-browser-<version>.tar.gz` | The browser |
| `ThorenBrowserSetup-offline.exe` | Setup with the browser inside |

Sign it with FeedTool (the command `package.ps1` prints), then upload these three, `update.txt` and
`update.txt.sig` to a release tagged `Thoren-Browser-(<version>)`. The tag matters: the small setup
downloads from it.

The official build uses the installed Thoren's names and data folder, so an update replaces it in
place. On a profile's first start it copies sign-ins and site storage over from WebView2's folder
(`migrate.rs`); bookmarks, history, passwords and settings are read where they already are. The old
folder stays until browsing data is cleared.

## See-through themes

The engine cannot make its ordinary windows see-through, so while see-through is on, Thoren's own
screens (toolbar, tabs, new tab page, sidebars, panels, menus, and Settings or History opened in
their own tab) are drawn off-screen and laid over Windows' glass (`crates\thoren-engine\src\osr.rs`).
Websites are drawn as usual. Switching see-through on or off makes those screens again, keeping the
new tab's Customize panel and Settings where they were. Windows 11 only; on Windows 10 the themes
look solid.

These screens draw at the screen's refresh rate. Each frame stays on the graphics card: Chromium
hands over a shared texture and DirectComposition lays it over the glass
(`crates\thoren-engine\src\picture.rs`). Before, every frame was copied through the processor into a
layered window. Two other things kept scrolling from being smooth: the engine's message loop waited
with a timer that cannot go below 10 ms (`pump.rs` now uses a high-resolution one), and Settings and
History restyled their whole page at every scroll step (see `--cut` in `common.css`). On a 1080p,
180 Hz screen, wheel scrolling in Settings went from 70 to 105 frames a second to about 170.

While see-through is on:

- Files and links cannot be dragged onto Thoren's own screens.
- Typing with an input method (Chinese, Japanese) has not been tried; its suggestion box will
  likely show in the wrong place.
- A scroll can pause for a moment when the screen itself is busy working.
- Settings typed into a website's tab (`thoren://settings`) shows solid, so Back still works there.
- Leaving Settings or History for a website starts that tab's page history again; Back still
  returns to the page you left.

## Tested and working

Toolbar, tabs, new tab page, session restore, private tabs, history, settings, downloads, the
right-click menu, permission questions (remembered per site), ad and tracker blocking, Thoren's
error page, view page source, keyboard shortcuts and zoom (keys and mouse wheel), opening a link
from another program, the welcome screen, the sandbox.

Several windows (on a hidden desktop): new window and new private window, a tab moved to its own
window and dragged onto another window's tab bar with its page kept, closing one window while the
others stay, the close question, starting again with and without a link, restart and crash
recovery bringing back every window, the private session ending, see-through in every window, and
clearing data (Delete now, or clear on exit) from a private window clearing the normal data too.

See-through: toolbar, tabs along the top and down the side, new tab page, the main menu, the tab
hover card, the downloads panel, the sidebar and gaming sidebar with a panel open, Settings in a
tab and typed into a website's tab, History in a tab, switching off and on from Settings and from
Customize, and a website opened from Settings or History with Back. In the engine demo: clicks, typing, tooltips, drop-down lists and the right-click menu.

Also, sandboxed: link address on hover, ad blocking in site background scripts, screen sharing and
its tab indicator, an added extension (page script and pop-up, turning it off), private downloads
kept off the list, the last-tab card. The installer's unpacking has a test.

With Thoren's own engine (2026-12-23): H.264 video with AAC sound plays on a website, decoded on
the graphics card; clicks, see-through drawing and the panel slides behave as before.

The move from WebView2 (2026-12-23, in a sandbox with test registry entries): a sign-in, site
storage and a bookmark saved in the WebView2 Thoren were there after updating with the small setup,
both quietly and with its progress window; quiet uninstall kept the data.

Save picture, video or sound as: Windows' Save As window; Cancel saves nothing.

Casting a tab with no TV: the tab's own frames reach the casting page, follow tab switches and the
new tab page, and the recording some devices ask for starts.

Preload pages (2026-12-23, patched engine, hidden desktop, a local server's log): pointing at a
link fetches it before the click, and the click uses it. Nothing is fetched with the switch off,
after turning it off while running, or in a private window. A redirect to another site is not
fetched, links with a `?` or log-out links are left alone, and six at once do not crash. Tor windows
have only the unit test.

## Not there yet

- **Google's signature for protected video.** Netflix and the like will probably not play: the
  protection add-on downloads itself and loads, but such services usually also want the browser
  signed under a Widevine licence, which only Google (or castLabs, for a fee) can give. Not tried.
- **SmartScreen for web pages** is Microsoft's own and other browsers cannot use it. Downloads are
  marked as from the internet, so Windows checks them when you open them.

Compared with the WebView2 Thoren (2026-12-23; every screen and source file of it is here):

- **Casting** a tab sends that tab's own frames, so windows over Thoren are never sent; casting the
  screen captures the whole screen. Neither has been tried with a TV, and screen casting not at all.
- **Background tabs** that stay awake are not asked to hand memory back (WebView2 could be);
  sleeping tabs still work.
- Netflix-style protected video: Widevine and PlayReady are both unavailable (tested). Passkeys, the
  PDF viewer and HEVC and AV1 video are available.

## Not tested yet

The installer on a real PC (it has only run in a sandbox), adding an extension from a store (that
downloads it), and the browser's own update check against a real release. Then saving and filling
passwords, website notifications, casting to a TV,
sidebar apps and gaming limits, screen text (OCR), Tor windows, kids profiles, the secure DNS
choices, the certificate viewer, page translation, the companion, printing and PDF.

Do not rely on the Tor window until it has been tested.

With see-through on, not tried yet: the other side panels, the companion's card, Tor windows,
focus mode, full screen, and a second screen with different scaling.

The see-through list above was checked before frames moved to the graphics card. Since then these
were checked on a hidden desktop that Windows does not draw on a screen: frames arriving, clicks
reaching the pages, a drop-down list opening and resizing the window. On a real screen, scrolling
and the sliding panels are confirmed smooth (2026-12-23). The rest of the list has not been checked
again there.

With several windows, not tried yet: dragging with a real mouse (the test desktop cannot move the
pointer), a second screen, switching between windows on the real desktop, downloads and casting
while a window closes, gaming mode, kids profiles, and Tor windows.

## Seen once, not explained

Gaming mode switched itself on during one test run; repeating the same steps did not do it again.
