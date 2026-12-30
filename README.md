# Thoren Browser

**Two editions from one source.** The **standalone** edition (the main one) draws pages with its own copy of Chromium. The **Edge** edition uses the Edge engine that comes with Windows (WebView2) and is much smaller. Read [STANDALONE.md](STANDALONE.md) first: how to build each, what works and what does not yet.

A private, secure browser for Windows, with ad and tracker blocking, protection against dangerous sites and a gaming mode with limiters and a sidebar. A test version for Android is in `android/`, and an early version for Linux is in `linux/` (both below). All of it is [open source](#licence).

The interface, tabs, Shields, HTTPS upgrades and Site Watch checks are Thoren's own code. Pages are drawn by Thoren's own copy of Chromium (through CEF), so Chromium's security fixes reach you only in a new version of Thoren: keep it up to date. Brave also ships its own Chromium: a new web engine written from scratch would be far less safe than one with Chromium's security team behind it.

## Install

From this repository's **Releases** page, download `ThorenBrowserSetup.exe` (standalone) or `ThorenBrowserSetup-Edge.exe` (Edge edition) and run it. Installing one replaces the other; bookmarks, passwords and settings stay, website sign-ins do not carry across. It can then be chosen as your default browser in Windows Settings. It installs for the current user, with no administrator rights, in `%LOCALAPPDATA%\Programs\Thoren Browser`, with Start menu and optional desktop shortcuts and an entry in Windows Settings, Apps. Uninstalling there lets you keep or delete your data. `--quiet` installs or uninstalls without a window.

The program is not code-signed, so Windows may warn before running it.

## Build it yourself

You need 64-bit Windows, [Rust](https://rustup.rs) (the MSVC toolchain) and the Visual Studio C++ Build Tools.

The engine and build tools are not part of the source: [STANDALONE.md](STANDALONE.md) says where
they go. Then:

```powershell
powershell -ExecutionPolicy Bypass -File package.ps1 -Setup
```

The browser and its installer are written to `dist\`.

| Folder | What is in it |
|---|---|
| `crates/thoren-browser` | the browser |
| `crates/thoren-core` | the engine shared with Thoren Antivirus: download and site checks |
| `crates/feedtool` | `FeedTool.exe`: makes the maker's release key and signs releases |
| `crates/thoren-browser-setup` | the installer and uninstaller |
| `crates/thoren-app/ui` | the look the installer shares with Thoren Antivirus |
| `assets` | logo and icon |

## Features

- **Tabs your way:** tabs along the top or in a column on the left (right-click an empty part of the tab bar, or Settings > Appearance). The column can shrink to icons.
- **Split view:** two pages side by side (right-click a tab). Drag the line between them to resize.
- **Focus mode** (Ctrl+Shift+F): hides the tabs and toolbar. Point at the top edge to get them back.
- **Name a window**, so you can tell your windows apart.
- **Reading list:** save a page or link to read later (the star, or right-click). It sits next to Bookmarks in the side panel.
- **Search tabs** (Ctrl+Shift+A): find an open or recently closed tab, and group your tabs by site in one click.
- **Saved passwords:** it asks before saving. They are encrypted by Windows for your account, filled only when you click the key, and only on the exact HTTPS site they were saved on. They can be locked with **Windows Hello** (face, finger or PIN) before one is filled or shown.
- **Safety check** (Settings > Privacy and security): shows which protections are off and counts weak or reused passwords.
- **Check links before you click:** pointing at a risky link warns you. Right-click any link and choose **Scan link with Thoren** (or highlight an address) for a safety card that says what was checked and why. The check runs on your PC.
- **Deep scan of a website's code:** press **Deep scan** on the safety card, or right-click a page and choose **Deep scan this page with Thoren**. It reads the page and its scripts, without running them, for copied sign-in pages, passwords sent elsewhere, paste-a-command traps, fake virus warnings, hidden coin miners and disguised code. Scanning a link downloads it from that site. These are written rules, not an AI model: they can miss new tricks.
- **No tracking detours:** links through Google, Facebook, YouTube and others go straight to the page, Google AMP copies open the publisher's page, and sites see only one language.
- **Windows Recall:** the browser asks Windows not to keep pictures of it. This needs the installer, and has not been tried on a PC with Recall.
- **Translate** a page or highlighted text with Google Translate (the address or text is sent to Google; it asks first).
- **Right-click tools:** QR code for a page, cast to a TV or speaker, hide an element, paste where a site blocks it, view source.
- **Cast** to a Google Cast TV or speaker on your Wi-Fi: the tab, the whole screen, or only the sound. It is sent live, so it follows what you do almost at once (a real TV needs to keep up; untick **Low delay** under Sources if it stutters, stays black or silent). While it plays there, this computer's speakers are muted. The sound is everything the computer is playing.
- **Trust a site** (Shields panel): **Trust once** stops blocking there until you leave; **Always trust** remembers it until you stop. Dangerous-site warnings stay on.
- **Drag a tab onto Add site** on the new tab page to save it. If you already have that site, it asks first.
- **Add to my sites:** right-click a link or a highlighted address to save it to the new tab page. A redirect link is saved as the page it leads to.
- **Passwords page behind Windows Hello:** see your saved emails and passwords only after your face, finger or PIN. Thoren asks to update a password when it changes, and tells you where else you use it.
- **Gaming performance mode:** pick 15, 24, 30 or 60 frames a second, and cap YouTube's resolution.
- **Scam warning before developer tools** (F12, Ctrl+Shift+I, J or C, the menu and Inspect), because scammers ask people to paste code there. It can be switched off, and on again, in Settings.
- **Asks before closing** with X or Alt+F4 (can be switched off).
- **Windows 11 layouts:** rest the pointer on the maximize button.
- **Extensions** (off by default): add an unzipped extension folder. The Chrome Web Store cannot install into Thoren, and some extensions will not work.
- **Signed updates (Windows):** when a newer version is out, an **Update** button appears. **Update automatically** is off unless you turn it on. Thoren installs only a file signed with the maker's release key, so a release put up by someone else is ignored. It works for copies installed with `ThorenBrowserSetup.exe`.
- **Cookie notices:** most cookie boxes are hidden, using the EasyList Cookie list with additions from uBlock Origin and Brave. They are hidden, not answered. Turn it off in Settings.
- **Per-site controls:** block a site's scripts, or have its cookies and data forgotten when you close it. Forgetting can miss data kept under some of a site's other addresses.
- **Copy Guard:** warns when a page tries to put a dangerous command on your clipboard.
- **Thoren Shields:** blocks ads, trackers, pop-ups, redirects and malware sites before they load. It uses the lists Brave turns on by default (EasyList, EasyPrivacy, uBlock Origin's and Brave's own, and URLhaus's malware sites) with Brave's open-source ad-block engine and uBlock Origin's page scripts, on top of Thoren's own list of about 260 networks and Edge tracking prevention. Ads that are part of a site itself, like YouTube's, are removed by those scripts, and a page listed as spreading malware shows a warning instead of loading. The lists are downloaded from their publishers and refreshed every few hours to days; until the first download only the built-in list is used. No blocker catches everything. Shields can be turned off per site.
- **Pop-up ads:** on every site, a page may open another site only for a link you click, or to sign in, pay or share. Anything else is stopped, with **Open it anyway** in the address bar. Sites that open their own pages in new windows still can.
- **Redirect Guard:** stops a page from sending your tab to advertising: to ad networks and listed ad addresses, to addresses that look like ad tracking, or right after it opened a window. A site seen using a redirect network, or one you choose, is *guarded*: nothing leaves it (redirect, server redirect or pop-up) without your say. A chip in the address bar shows what was stopped, with **Open it anyway** and **Allow pop-ups and redirects here**. Addresses you type, bookmarks and back/forward are never held.
- **Click-trap remover:** deletes invisible full-screen layers that turn any click into an ad, while leaving menus, dialogs, upload areas and games alone. It is a set of rules, not a guarantee: turn Shields off for a site if something there stops responding.
- **Gaming mode** (gamepad button, Ctrl+Shift+G or the main menu): limits what the browser takes from a game, with an animation when it switches and a sidebar on the left. The new tab page reads **Thoren Gaming Browser** while it is on. Pressing the grayed Gaming section in Settings asks whether to turn it on.
  - **Tab limit** (on by default): while the RAM or CPU limiter is on, only as many tabs open as they can carry. By memory: (limit in MB - 500) / 200. By processor, when under 100%: processor threads x share x 4. The smaller number counts, between 3 and 50 (the default 4 GB gives 17). These are rough planning figures, not a measurement of your pages. Settings, History and sidebar apps do not count, and tabs restored at startup are never dropped. Turn it off in the Limiters panel or Settings > Gaming.
  - **Sidebar:** a slim strip of icons in groups; the arrow at its top opens and closes the panel beside it. In **multitask** mode (the default) the page makes room for an open panel and you use both side by side; in **overlay** mode the panel floats over the page and closes when you click back on the page. In both, it stays open as you change, open or close tabs. Switch with the button in the panel's title row, the sidebar's right-click menu or Settings > Gaming. The arrow stays at the very top of the strip and History, Downloads, Settings and + at the very bottom. The app and tool icons between them stay together as one block that can sit at the top, middle or bottom. The icons come in small, medium (the default) or large: choose with +, the sidebar's right-click menu or Settings > Gaming.
  - **Apps in the sidebar:** it starts with Messenger, WhatsApp and Discord. Telegram, Facebook, Instagram, X, Twitch, YouTube, Spotify, TikTok, Reddit and Steam can be added by right-clicking the sidebar, with +, or in Settings > Gaming (locked while gaming mode is off). Up to 8 websites of your own can be added too: type an address or add the page you are on with +, or right-click an empty part of the sidebar. Right-click an app to open it in a tab, mute just that app, close it or remove it. A red number on an icon shows unread messages, for sites that put the count in their title, once the app has been opened. Each opens beside your page, with the same Shields and site checks as a tab, and keeps running until you close it, remove it or turn gaming mode off. Drag the panel edge to resize it; some sites need more width than others. The icons of the apps that come with the browser are drawn by it, so none of them is contacted until you open it. A website you add shows its own icon: it is taken from the page if that is the one you are on, otherwise fetched over HTTPS from the site itself (never through an icon service), and kept on this PC. A site that gives none shows a coloured globe until you open it.
  - **Sidebar tools:** limiters, tab list, cleaner (cache, cookies, history, download list: only what you tick), themes, notes (saved on this PC), screenshot of the page, pop out video, mini games, typing sounds, mute everything, history, downloads and settings.
  - **Themes:** twelve animated gaming backgrounds, plus your own picture, for new tabs while gaming mode is on. Tick several and each new tab shows the next one; tick none to keep your usual background. While gaming mode is on, **Customize** on the new tab page (and Settings > Appearance) offers these gaming backgrounds, and one click applies it.
  - **CPU limiter:** caps all of the browser together at a share of the processor (50% by default), using a Windows job object. Programs opened from the downloads list or the menu are not part of it. A very low cap also makes busy pages and the interface sluggish.
  - **RAM limiter** (4 GB by default): while the browser is over it, background tabs are put to sleep one at a time, longest unused first. Tabs playing sound are left alone, and the page in front is never shrunk, so a single heavy page can stay over the limit.
  - **Bandwidth limiter** (off by default): download and upload speed for each tab, including its embedded frames; background tabs get a quarter. It is per tab and per embedded site, not one total. Downloads share one limit and are held to it by pausing and resuming, so they arrive in bursts and a small file can finish early. It has not been tested on live calls (WebRTC) or WebSocket connections; assume they are not limited.
  - **Auto tune** (on by default): keeps the limiters from making video lag. While a video or music with sound plays, the processor limit is lifted (also while you are in a game), and the page playing it gets full network speed and is not put to sleep. While you are using the browser and it keeps running into the processor limit, the limit is raised in steps and lowered again once things are calm. Switch it off in the gaming sidebar or in Settings > Gaming to keep your limits exactly as set.
  - **Typing sounds:** a key sound while you type in a text box, only in gaming mode. Eight sounds made by Thoren, with a volume control; the keyboard button on the sidebar turns them off. Pages report only that a key was typed, never which one. Text boxes inside a site's frames click too, and holding Backspace or Delete keeps clicking.
  - Also: live CPU, RAM and network graphs, the busiest tabs with sleep and close buttons, **Free memory now**, quick links, limits only while you are in another program, turning on by itself when a game takes the full screen, and muting background tabs.
- **Pop out video** (main menu or gaming sidebar): the video on the page moves into a small window that stays on top, so you can watch it while you play a game or use another tab. Choose it again to put it back. Some sites do not allow it, and a video inside another site's frame is not found.
- **Mini games** (main menu, gaming sidebar, the **Games** link on the new tab page, or `thoren://arcade`): Snake, Block stack, Brick breaker, Paddle duel, Star defender, Mine finder, Merge tiles, Sky hopper, Memory match, Space rocks, Road crossing and Three in a row, plus two made by Thoren: **Wolf run** and **Virus buster**. Every game has a **? Rules** button, and its rules and tips open by themselves the first time you start it. They need no internet and keep your best scores on this PC.
- **Screenshot to text** (main menu, or **Ctrl+Shift+X**; the letter can be changed in Settings): the page dims with a short sweep, you drag a box around the words you want, the inside of the box stays clear, and the words are shown for you to select, copy, translate or search (or copied at once, if you choose that mode). It is read on this PC with the text reader built into Windows (no internet, no account), and light writing on a dark background is tried again upside down if the first read finds little. Which languages it reads depends on the languages installed in Windows.
- **Sound of each tab:** a tab that is playing sound shows moving bars. Pointing at them shows a speaker, and pressing it mutes the tab. Right-click a tab for its own volume slider. **Volume booster** (gaming sidebar, Sound) goes up to 300% for every tab; it cannot change sound that a site plays from another address.
- **Microphone and camera:** when a site asks, Thoren asks first and lets you pick which microphone and camera. The choice is kept for that site until Thoren closes.
- **Calm sounds and music** (gaming sidebar, Sound panel): rain, ocean waves, wind, a campfire, a summer night, a stream and deep calm, plus soft music that never repeats exactly: lo-fi chill, quiet piano, music box, dream synth, deep focus and soft pads. One sound and one tune can play together, each with its own volume. All of it is made on the PC, and it is off until you press one. A timer can stop it, and it keeps playing when the sidebar is hidden.
- **Tidier sidebar**: Limiters, Tabs and Cleaner share one icon with tabs at the top. The sound icon opens one Sound panel: Mute everything, Volume boost and Calm sounds. The screenshot button shows only on a web page.
- **Thoren OCR on the right-click menu**: right-click a picture for *Thoren OCR: select or translate text*, or *Scan QR code (safety checked)*.
- **Cast button on videos**: in YouTube's control bar, and floating over other players. Casting a tab that shows a YouTube video or a plain video file hands it to the TV to play by itself, so there is no delay; anything else is mirrored.
- **Text in pictures**: choose Select text, Copy at once or Scan QR; select just the words you want right on the picture, translate them there, search them, or check a web address in them.
- **QR scan with safety check**: a web address in a QR code is checked before you can open it; anything else is only shown.
- **Sums in the address bar**: type `12*(3+4)` and click the answer to copy it.
- **Mic button** in the address bar and on the new tab page: speak instead of typing. It starts Windows voice typing (Win+H), which sends your speech to Microsoft to turn it into text.
- **Shields warning**: switching protection off for a site, or trusting it, asks you first.
- **Show on Discord** (Settings, Privacy; off by default): friends see the site you are on and can click to open it. Video, music and public game pages show the title, a picture and open that page; other sites open only their front page. Adult pages show only a timer, private tabs show nothing, gambling, piracy and similar sites get no link, and drug words are blanked from titles. Thoren talks only to the Discord program on your PC.
- **YouTube starts playing** at once after its ads are cut out, like Brave, unless you paused it yourself.
- **Downloads:** when a file is checked and ready, a small notice offers Install (for setup files) or Open, or Show in folder. A finished download in the list can also be clicked to open it.
- **Translating a page** no longer uses Google. The words of the page (never its address) are translated in place by the free MyMemory service, nearest-to-the-top first, about 4,000 letters a page because of its daily limit; **Show original** puts it back. Highlighted text opens in Bing Translator.
- **YouTube ads:** removed by the block lists' own scripts, which their makers update when YouTube changes; ad boxes are hidden, and a leftover ad is skipped or sped through. **Skip and clean YouTube ads** can be turned off in Settings if YouTube misbehaves.
- **Restore tabs after a crash:** if Thoren was not closed properly (a crash, or it was ended from outside), the next start asks "Do you want your tabs back?". The tabs of that run are kept apart so they are not overwritten.
- **Arrange the sidebar apps:** in Gaming settings every app on the strip has up and down arrows (also your own sites). The order is what the sidebar shows.
- **Free tunnel addresses** (trycloudflare.com, ngrok, loca.lt and similar) stop with a page that explains why: anyone can make one in seconds, so they are often used for fake login pages. You can open it just this time, for 7 days or always (only that exact address), after ticking "I know what I am doing". Can be turned off in Settings, Privacy.
- **Allow ads on this site:** a switch in the Shields panel (the button next to the address bar). Ads and YouTube ad removal stop on that site; pop-up and dangerous-site protection stays on. Listed in Settings, Shields.
- **Total blocked, all time:** the Shields panel and the new tab page show everything ever blocked, saved between runs (stats.json).
- **Best scores** in the arcade are kept as they happen.
- **Privacy:** a proxy box (Settings, Privacy, Hide my internet address) sends everything through an http or socks5 proxy. This is honest: only a proxy or VPN changes the address sites see, and that proxy then sees your traffic. New switch to stop sites reading the clipboard. Private tabs always get fingerprint noise and Global Privacy Control.
- **Gaming limiters** are all off by default. When the PC sits near a limit you set, Thoren asks once, quietly, whether you forgot to raise it (not again for that session if you say it is fine). The green "limiter on" state shows only when a limiter really is on.
- **Casting a tab** sends only Thoren's own sound to the TV or speaker (not other programs). Windows cannot silence only Thoren while it is recorded, so by default this PC's speakers go quiet while casting; Settings, **While casting, this PC**, can keep them playing.
- **Animated new tab backgrounds:** northern lights, starfield, ocean waves, snowfall, fireflies, cherry blossom, deep sea and rainy night. They stop moving while you are in another program.
- **Tab memory:** rest the mouse on a tab to see its name, its site and the memory it uses.
- **Lower memory for tabs behind:** tabs you are not looking at get the engine's low-memory mode, with or without Memory Saver. They keep running (sound, calls and downloads carry on). In a test with 30 busy pages, Task Manager showed about half as much memory for them.
- **One new tab page for all new tabs:** like Brave, every new tab shows the same single new tab page, so 20 new tabs cost the same as 1 (in a test: 10 programs running for 1 and for 20). A new tab gets a page of its own only when you go somewhere from it, and Back still returns to the new tab page.
- **Memory Saver** (Settings, off by default): a tab left alone for 10 minutes goes to sleep, and after 30 minutes, or when more than 10 other tabs are loaded, it is unloaded and loads again when you click it. When the computer runs low on memory, the longest idle tabs go sooner, two at a time. Nothing is slept or unloaded with Memory Saver off. Tabs reopened at start load when you click them, as in other browsers. Left alone: the tab in front, pinned and private tabs, tabs with sound, a meeting, quiz or exam (by address), a call or camera, a live connection, and anything you typed in or clicked on a page. In a test with 30 busy pages, in-use memory fell from about 1,200 MB to about 430 MB.
- **Search box suggestions:** click the new tab search box for your history, bookmarks and sites in a list under it. **Search ideas** (Settings, Search engine, off by default) also asks your search engine for ideas as you type; never in private tabs.
- **New tab widgets:** weather with a moving picture of the sky (sun, night, clouds, fog, rain, snow, storm; type a city, or **Use my location**, which Windows asks you about first), a calendar with your country's public holidays and the latest news, with pictures, from sites you tick (BBC, Al Jazeera, NPR, The Guardian, The Verge, Ars Technica, BleepingComputer, IGN, PC Gamer, GameSpot, BBC Sport, ESPN). Hide all of them or only some with **Customize**. Holidays follow the city you pick, or the country you choose, and come from [Nager.Date](https://date.nager.at/). In Australia, Austria, Canada, Germany, New Zealand, Spain, Switzerland, the United Kingdom and the United States a city also gets its own state or region's days; anywhere else you can add your city's day (or a birthday) yourself, which stays on this PC. Nothing is contacted until you choose a city, a news site or a holiday country, and private tabs show no widgets. Weather comes from [Open-Meteo](https://open-meteo.com/), whose free service is for non-commercial use.
- **Look-alike addresses:** Site Watch also warns about misspelled copies of well-known sites, such as `rn` in place of `m` or `0` in place of `o`.
- **Unencrypted program downloads:** a program that arrived over plain `http://` is marked with a warning, even when the scan finds nothing.
- **HTTPS everywhere:** http:// addresses are upgraded. When a site has no secure version, a page asks before opening the insecure one.
- **Fingerprinting protection:** per-site, per-session noise in canvas, audio and WebGL readings, and fixed CPU and memory values.
- **Site Watch:** the same phishing checks as Thoren, plus the dangerous-site list and the sites you blocked, shown as a full warning page before anything loads. Thoren copies its lists to `%LOCALAPPDATA%\ThorenAntivirus\BrowserFeed` because the browser runs with normal rights.
- **Privacy:** Global Privacy Control (`Sec-GPC`), no hyperlink-auditing pings, WebRTC cannot leak your local IP address, history that stays on this PC and can be turned off, private tabs, optional clearing of all data at close, passwords saved only when you say yes, and links cannot silently start other programs (`mailto:`, app links). Microsoft SmartScreen stays on for sites and downloads.
- **Window:** no title bar. Tabs sit in the top row next to the minimize, maximize and close buttons; drag the empty part of the row to move the window, double-click it to maximize. Tabs and bookmarks can be dragged to reorder. Drag a tab down, or out of the window, and let go to give it a window of its own (or right-click it > **Move to new window**). While you hold it outside the tab bar, a small copy of the tab (its name and a picture of the page) floats with the mouse. The page is loaded again there, so anything typed but not sent is lost and Back starts over; it keeps its zoom, mute and pin, and a private tab stays private. Dragging the only tab moves the window. To put a tab back, drag it onto the tab bar of another Thoren window: a space opens where it will land and the tab drops into it (a private window takes private tabs only). As with any second window, its tabs are not restored the next time you start. **Tab groups:** right-click a tab > **Add tab to new group**, then name it. Click a group's label to collapse or expand it; right-click it for New tab in group, Rename, Colour, **Ungroup tabs** (the tabs stay) and **Delete group** (its tabs close; Ctrl+Shift+T brings them back). Drag a tab just after the label or between the group's tabs to add it, and away to take it out. Groups come back with **Continue where you left off**. A tab moved to another window leaves its group. Tabs can be pinned and muted, and tab, bookmark and tab-strip right-click menus are built in (bookmarks: open, new tab, private tab, edit, copy link, **Remove bookmark**).
- **Tab menu:** besides the usual tab actions, an Thoren section with a **Site safety check** (encryption, dangerous-site list, what Shields blocked), Shields on or off for that site, **Copy link without trackers**, and **Forget this site** (its cookies, stored data and history). Menus close on a click anywhere else.
- **Settings:** a full page (menu, then Settings, or Ctrl+,) with a left sidebar: Appearance (4 themes, accent colour, tab width and side panel width sliders, animations, home button, bookmarks bar), Shields, Privacy and security (WebRTC, clear on exit, camera, location and notification blocking), Search engine (plus a custom one), On startup (new tab, continue where you left off, or a page), Downloads folder, Bookmarks (import from Brave, Chrome or Edge), Performance (hardware acceleration, Memory Saver, smooth scrolling, dark mode for sites), Accessibility (default page zoom, 50% to 250%, for open and new web pages; Settings and History stay at 100%, and sidebar apps keep their own size), Shortcuts, Reset. Options that change Chromium's start-up flags show a **Restart now** banner.
- **Settings search:** a search box at the top of Settings finds any option by name, description or related words ("gpu", "dark", "cookies"). Press `/` to jump to it. More options: tab shape, close button, address bar style, toolbar buttons, new tab clock and background, pop-up blocking, autoplay blocking and turning off WebGL.
- **New tab page:** clock and greeting, and sites under the search box that you choose with **Customize**: your own list (starts empty; add, edit, remove, drag to reorder, up to 48), your bookmarks, recently visited, or none. The star button, tab menu and bookmark menu can add a page to your own list. "Recently visited" keeps up to 24 sites in `recent.json` only while it is chosen; private tabs are never listed.
- **Main menu** (three-line button): new tab, window, private tab and private window; Shields and Thoren Antivirus; history and recently closed tabs; bookmarks; downloads; delete browsing data; zoom and full screen; print, find, save as PDF, screenshot, developer tools and help. A new window shares your settings and bookmarks; only the first window's tabs are restored next time.
- **Address bar suggestions:** typing lists matching sites and pages from your history, bookmarks and quick access sites, plus well-known sites by their short names (`yt` is youtube.com, `fb` is facebook.com, `gh` is github.com). The highlighted row is what Enter opens; arrows or Tab move, Escape closes. Clicking the box shows the pages you visited last. Suggestions are worked out on your PC: nothing you type is sent anywhere before you open it.
- **History** (Ctrl+H): searchable, grouped by day, remove single pages or everything. Up to 5,000 visits in `history.log`; private tabs are never recorded.
- **Download checking:** every finished download is checked by the Thoren engine (known-malware list, disguised names, tampered signatures, program and script heuristics). Known malware is renamed to `.dangerous` so it cannot be run by accident; suspicious files ask before opening. With Thoren Antivirus installed the browser uses its full signature list. A download is followed to its end even if you close the tab that started it, and one that breaks off is marked failed after about half a minute. Closing the whole browser still stops it.
- Keyboard shortcuts come from the browser engine, so websites cannot send browser commands. Dangerous pop-up windows open as tabs with the warning page.
- **Panels:** the side panel slides in while the page glides over to make room, and its left edge can be dragged to resize it. Find on page (Ctrl+F) shows the match count.
- Search: Google by default; DuckDuckGo, Brave Search, Startpage, Bing or your own address in Settings.
- Shortcuts: Ctrl+T, Ctrl+N, Ctrl+Shift+N (private window), Ctrl+P, F11, Ctrl+Shift+Delete, Ctrl+W, Ctrl+Shift+T, Ctrl+L, Ctrl+Tab, Ctrl+1..9, Ctrl+D, Ctrl+H, Ctrl+J, Ctrl+F, Ctrl+Shift+G (gaming mode), Ctrl+,, F5, F12.
- Profile and settings: `%LOCALAPPDATA%\ThorenAntivirus\Browser`. The uninstaller removes them unless you keep your data.
- Needs 64-bit Windows 10 or 11. Chromium comes with it.

## Android (test version)

`android/` holds a browser for Android 10 and newer. Pages are drawn by Android's own WebView, and the dangerous-site checks and the ad-block engine are the same ones the Windows browser uses. There is no gaming mode.

- **Shields:** EasyList, EasyPrivacy and the built-in list, a switch for each site, HTTPS upgrades, tracking codes removed from links, other sites' cookies blocked, and a warning page for dangerous and look-alike addresses.
- **Private tabs:** run in a process of their own with separate cookies, site data and cache, which are erased when you close them.
- **App lock:** optional, using the phone's own fingerprint, face or PIN.
- **Saved passwords:** it asks before saving. They are encrypted with AES-256-GCM, with a key kept in the Android key store that needs your fingerprint or PIN. They are offered only on HTTPS sites, and filled only into the exact site they were saved on, after you tap.
- **Private tabs in one hold:** hold the new tab button. Private tabs have a striped tab square.
- **New in 1.5.0:** the same new tab page as Windows, address suggestions, Redirect Guard, fingerprinting protection, Global Privacy Control, a warning for downloads that pretend to be documents, pinned tabs and tab groups, recently closed tabs, a memory saver, themes, bookmark import, and page tools (zoom, print, screenshot, full screen, pop-out video, safety check).
- **New in 1.6.0:** smaller text and a tidier home page, the address bar at the bottom or top and hidden while you scroll, and a Downloads screen of its own (open, share, rename, delete, install).
- **New in 1.6.1:** a new logo, the Thoren Graphite theme as the default (the blue one is now called Thoren Blue), and the list of news sites stays where you scrolled it.
- Tabs shown as pictures, bookmarks, history, settings and find in page.

It has only been tried on an emulator. Saving and filling passwords with a real unlock, downloads, file uploads, full-screen video, the weather and news boxes, a custom search engine, dark mode for sites, click-trap removal, YouTube ad skipping and real phones have not been tested. The app file (`ThorenBrowser.apk`) is on the **Releases** page. Open it on your phone and allow the install.

To build it you need the Android SDK (platform 37, build tools 37.0.0, NDK 30.0.16248370), a JDK, and the Rust targets `aarch64-linux-android`, `armv7-linux-androideabi` and `x86_64-linux-android`:

```powershell
powershell -ExecutionPolicy Bypass -File android\build-apk.ps1
```

This writes `dist\ThorenBrowser-test.apk`, signed with a throwaway key for your own testing. `-Release` signs with your own key instead.

## Linux (early test, open source)

`linux/` holds the browser for Linux. It uses the same screens as the Windows browser, with ad and tracker blocking, warnings for dangerous and look-alike addresses, private windows and gaming mode. It is new, and people have used it very little so far.

To install it on Ubuntu 24.04 or newer, download the `.deb` file from the Linux release on the **Releases** page. What it does and does not have is in [linux/README.md](linux/README.md).

## Licence and ownership

Copyright (C) 2026 Kurt Eronn Martin.

Thoren Browser is free software under the [GNU General Public License, version 3](LICENSE), on Windows, Android and Linux: you may use, study, change and share it. A shared copy or changed version must stay open source under the same licence and keep the author's name.

**A changed version may not call itself Thoren or use the Thoren logo.** The full terms are in [NOTICE.md](NOTICE.md).

The only official downloads are on this project's **Releases** page. A copy from anywhere else may be fake.

Other people's work keeps its own licence, including Chromium and the Chromium Embedded Framework (CEF), [adblock-rust](https://github.com/brave/adblock-rust) by Brave (MPL 2.0), the page scripts of [uBlock Origin](https://github.com/gorhill/uBlock) (GPL 3.0) and [Brave](https://github.com/brave/adblock-resources) (MPL 2.0) in `third_party/`, the block lists (EasyList, EasyPrivacy, uBlock Origin's, Brave's, URLhaus and EasyList Cookie, downloaded while the browser runs, not part of this repository; see [NOTICE](NOTICE.md)), [Slint](https://slint.dev/) (used by the installer) and the other Rust libraries listed in `Cargo.lock`.
