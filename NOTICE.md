# Ownership and licence

**Thoren Antivirus** and **Thoren Browser**
Copyright (C) 2026 Kurt Eronn Martin.

This program is free software: you can redistribute it and/or modify it under the terms of the
GNU General Public License, version 3, as published by the Free Software Foundation (see
[LICENSE](LICENSE)). It is distributed in the hope that it will be useful, but WITHOUT ANY
WARRANTY; without even the implied warranty of MERCHANTABILITY or FITNESS FOR A PARTICULAR
PURPOSE.

## Additional terms (section 7 of the GPL)

1. **Keep the author's name.** Copies and changed versions must keep the copyright notice and
   the author's name, Kurt Eronn Martin, including in any about screen or legal notices they show.
2. **Do not pass yourself off as the original.** A changed version must be clearly marked as
   changed and must not claim to be the original, or to come from or be approved by the author.
3. **No advertising with the author's name.** The author's name may not be used to promote a
   changed version.
4. **The names and the logo are not licensed.** No right is given to use the names "Thoren
   Antivirus" or "Thoren Browser", or the Thoren logo, as the name or mark of your own product.
   A changed version that you share must use a different name and a different logo.

The logo files (`assets/logo.svg`, `assets/logo.png`, `assets/thoren.ico`) may be passed on
only as part of unchanged copies of this program.

## The engine (standalone edition)

The standalone edition ships with Chromium and the Chromium Embedded Framework (CEF), which are
not Thoren's. CEF is under the BSD licence (`LICENSE-CEF.txt`); everything Chromium includes,
with each licence, is listed in `CREDITS-Chromium.html` beside the program.

## The Edge edition

The Edge edition draws pages with the Microsoft Edge WebView2 Runtime, which is Microsoft's and
comes with Windows; it is not part of this program. It is reached through
[wry](https://github.com/tauri-apps/wry) by the Tauri Programme (MIT or Apache-2.0) and
[webview2-com](https://github.com/wravery/webview2-rs) (MIT), with Microsoft's WebView2 loader.

## Thoren Shields (ad, tracker and malware blocking)

Thoren Shields is built on other people's open work, used under their licences:

- The matching engine is [adblock-rust](https://github.com/brave/adblock-rust) by Brave (MPL-2.0).
- The page scripts and stand-in files are from [uBlock Origin](https://github.com/gorhill/uBlock),
  Copyright (C) Raymond Hill and contributors (GPL-3.0), and from
  [Brave's ad-block resources](https://github.com/brave/adblock-resources) (MPL-2.0). Their
  source and licences are in `third_party/`; `third_party/make-shields-scripts.mjs` packs them.
- The block lists are downloaded from their publishers: [EasyList and EasyPrivacy](https://easylist.to/)
  (GPL-3.0 or CC BY-SA 3.0), [uBlock Origin's lists](https://github.com/uBlockOrigin/uAssets)
  (GPL-3.0), [Brave's lists](https://github.com/brave/adblock-lists) (MPL-2.0),
  [URLhaus](https://urlhaus.abuse.ch/) by abuse.ch through the
  [malware-filter](https://gitlab.com/malware-filter/urlhaus-filter) project, and, for cookie boxes,
  [EasyList Cookie](https://secure.fanboy.co.nz/) (CC BY 3.0).

## The phishing site list

Thoren downloads the list of the Phishing.Database project
(<https://github.com/Phishing-Database/Phishing.Database>), which is under the MIT License:

> Copyright (c) 2018-2025 Mitchell Krog - github.com/mitchellkrogza  
> Copyright (c) 2018-2025 Nissar Chababy - github.com/funilrys  
> Copyright (c) 2018-2025 Phishing.Database Contributors - github.com/Phishing-Database
>
> Permission is hereby granted, free of charge, to any person obtaining a copy of this software
> and associated documentation files (the "Software"), to deal in the Software without
> restriction, including without limitation the rights to use, copy, modify, merge, publish,
> distribute, sublicense, and/or sell copies of the Software, and to permit persons to whom the
> Software is furnished to do so, subject to the following conditions:
>
> The above copyright notice and this permission notice shall be included in all copies or
> substantial portions of the Software.
>
> THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING
> BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND
> NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM,
> DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
> OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.

## How to tell a real copy

The only official downloads are on the **Releases** pages under
<https://github.com/Kurt2345rt>. GitHub shows a SHA-256 fingerprint beside each file. To check
a file you downloaded, run this in PowerShell and compare the result:

    Get-FileHash .\ThorenBrowserSetup.exe

A different fingerprint, or a download from somewhere else, may be fake.
