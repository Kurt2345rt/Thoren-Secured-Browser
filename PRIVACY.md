# Thoren Privacy Policy

Updated 30 December 2026.

## The short version

Thoren has no accounts, no analytics and no server that collects anything. We do not receive your history, passwords, files or anything about your PC.

## What Thoren reads about your PC

To tell you whether your PC can run the AI, and to suggest a model and settings that suit it, Thoren reads:

- the processor's name and number of cores
- how much memory there is, and how much is in use
- the graphics card and its memory
- how much disk space is free

This is read on your PC and stays on your PC. It is not sent to us or to anyone else.

## What is kept on your PC

History, bookmarks, saved passwords (encrypted by Windows), sign-ins and cookies, the list of downloads, settings, and each profile's name and picture. The files you opened lately are listed too, and the video player remembers where you stopped in long videos. Right-clicking Thoren on the taskbar shows recent pages and files; private and Tor windows and kids profiles are left out, and clearing history empties it. AI chats are not saved after Thoren is closed, unless you turn on "Remember chats"; then they are kept on this PC until you delete them, and a chat used with a private tab in front is not saved. With "Remember chats" on, what you tell the basic AI about yourself (such as your name or what you like) is kept too, and "delete all" removes it. What you teach the AI is also kept on this PC. Notes you ask the AI to keep are saved on this PC until you delete them; timers and reminders last until Thoren closes.

## Downloads and files you open

Each download is checked on your PC, by Thoren and by the Microsoft Defender that comes with Windows. A harmful file is deleted. Thoren does not send your downloads to us or to anyone else; what Defender itself sends to Microsoft follows your Windows security settings.

A file you drop on Thoren or open with it is read on your PC only.

## Installing

The setup program collects nothing and sends nothing. It writes the program into the folder you choose, makes the shortcuts, and lists Thoren in Windows Settings so you can remove it.

## When something leaves your PC

Each service below sees your internet address, as any website does.

- Websites you visit, and your search engine (Google unless you change it).
- Updates: Thoren asks GitHub whether there is a newer version. You can turn this off.
- Thoren Shields' block lists (ads, trackers and malware sites): downloaded from EasyList, Fanboy, uBlock Origin's and Brave's lists on GitHub, and the URLhaus list on GitLab. You can turn list updates off.
- New tab widgets: the weather place you type goes to Open-Meteo, its country to date.nager.at, and news comes from the sites you pick.
- Translation, only when you ask: page text, and text read from the screen, goes to MyMemory; selected text goes to Bing Translator.
- Search suggestions (off unless you turn it on): what you type goes to your search engine as you type.
- Password leak check (off unless you turn it on): only the first 5 characters of a scrambled form of a password go to Have I Been Pwned.
- New website warning (off unless you turn it on): the site's name goes to rdap.org.
- Secure DNS (Quad9 unless you turn it off or pick another): the names of sites go to Quad9 or Cloudflare.
- Discord status (off unless you turn it on): what you are on is shown to Discord.
- Casting: what you cast goes to the device you pick on your network.
- "Open in Edge" on Netflix (standalone edition), only when you press it: the page opens in Microsoft Edge, which follows Microsoft's own privacy terms.
- Voice typing uses Windows voice typing, from Microsoft.
- Preload pages (on unless you turn it off): when you point at a link, the next page on the same site may start loading before you click. When you press the mouse on a link to another site, Thoren connects to it a moment early. While this is on, sites can also ask for early connections, ad servers included: nothing is downloaded from them, but they see your internet address.
- "Search this picture with Google Lens", only when you pick it: the picture's address goes to Google.
- Thoren Lens, only when you pick a search site: the part of the screen you boxed is pasted into Google Lens, Bing Visual Search, TinEye or Yandex Images, whichever you pick.

## Thoren AI

The AI is off unless you turn it on.

- The basic helper and the free models run on your PC. What you type is not sent anywhere, with one exception: when you ask the basic helper a question and it looks the answer up on the web, only that question is sent to DuckDuckGo and Wikipedia, and Thoren then reads a few of the pages they point to, as a browser would. This is on by default and can be turned off in Settings ("Let Thoren AI look things up on the web"). It is never done on a kids profile. A site is otherwise visited only when you ask the AI to open or search something.
- What you teach Thoren AI ("when I ask this, answer that", "remember that ...") is kept on your PC until you remove it.
- If you add your own Claude key, your question, your profile name and the text of pages you ask about go to Anthropic.
- Downloads: Thoren Engine comes from GitHub and models come from ollama.com.

## The engine that draws pages

Thoren comes in two editions. The standalone edition is the main one.

**Standalone edition.** Pages are drawn by Thoren's own copy of Chromium (through the Chromium Embedded Framework). On its own, that engine may contact:

- Google, to update parts of itself, such as the list of revoked certificates and the video protection module. No addresses you visit are sent.
- The provider of your DNS server, to look up site names over an encrypted connection, when that provider supports it.

Its other Google services, such as sync, suggestions, Safe Browsing, its own translation and its built-in Gemini add-on, are switched off.

**Edge edition.** Pages are drawn by the Edge engine that comes with Windows (Microsoft Edge WebView2). It is Microsoft's, Windows keeps it up to date, and on its own it may contact Microsoft:

- Microsoft Defender SmartScreen sends the addresses of pages you open, and details of files you download, to Microsoft to warn you about dangerous ones. This also happens in a Tor window, where it goes through Tor.
- The engine sends Microsoft some diagnostic data about itself. How much follows your Windows diagnostic data setting.

## Deleting your data

You can clear history in Settings, delete a profile, and remove the AI from its panel. AI models are kept in your user folder, so remove them in the AI panel before you uninstall Thoren.

## Changes and questions

When this policy changes, the "What's new" screen says so after the update. Questions can be asked at github.com/Kurt2345rt/Thoren-Secured-Browser.

## Security Center

What Thoren stopped (the time, the kind of thing and the site's name, never the full address) is listed in a file on this PC, at most 100 entries, and you can clear it. Private tabs are not listed. Scare page detection runs on this PC. "View certificate" writes the site's public certificate to a temporary file and opens Windows' own viewer. "Report this site" opens Google's Safe Browsing report form with the address filled in; nothing is sent until you send it there. Downloaded programs can be checked by the Microsoft Defender already on your PC.
