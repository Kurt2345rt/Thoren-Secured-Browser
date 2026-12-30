# Builds Thoren and puts it, with its own Chromium, into dist\Thoren-Standalone.
# Pages there run inside Chromium's sandbox: CEF's bootstrap program (renamed thoren-browser.exe)
# loads Thoren as thoren-browser.dll. Running target\debug\thoren-browser.exe directly has no sandbox.
#   .\package.ps1          release build
#   .\package.ps1 -Debug   debug build (test profile folders allowed)
#   -Name Thoren-Test      another folder under dist, to leave a running copy alone
#   -Setup                 also makes the installer, dist\ThorenStandaloneSetup.exe
#   -Engine Edge           the Edge edition: the same browser on the Edge engine that comes with
#                          Windows (WebView2). One program file, no engine of its own to carry.
#   -Official              the release build: ThorenBrowser.exe with the installed Thoren's names and
#                          data (identity.rs). With -Setup it makes the files for a GitHub release in
#                          dist\release-<version>: the small setup (which the WebView2 Thoren can
#                          update itself with), the browser it downloads, and a full offline setup.
param([switch]$Debug, [switch]$Setup, [switch]$Official, [string]$Name, [ValidateSet('Chromium', 'Edge')][string]$Engine = 'Chromium')
$ErrorActionPreference = 'Stop'
$root = $PSScriptRoot
# The full installer is the setup program with the packaged folder on its end (see main.rs).
function Join-Payload($program, $packed, $installer) {
    Copy-Item $program $installer -Force
    $bytes = [IO.File]::ReadAllBytes($packed)
    $stream = [IO.File]::Open($installer, 'Append')
    try {
        $stream.Write($bytes, 0, $bytes.Length)
        $stream.Write([BitConverter]::GetBytes([uint64]$bytes.Length), 0, 8)
        $stream.Write([Text.Encoding]::ASCII.GetBytes('THRNSET1'), 0, 8)
    } finally { $stream.Close() }
}

if ($Engine -eq 'Edge') {
    if (-not $Name) { $Name = if ($Official) { 'Thoren-Edge-Official' } else { 'Thoren-Edge' } }
    $env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"
    $features = if ($Official) { 'official,edge' } else { 'edge' }
    # Its own build folder, so that switching editions does not rebuild everything each time.
    $target = "$root\target\edge"
    Push-Location $root
    try {
        $mode = @(if (-not $Debug) { '--release' })
        cargo build @mode -p thoren-browser --no-default-features --features $features --target-dir $target
        if ($LASTEXITCODE -ne 0) { throw "the build failed" }
    } finally { Pop-Location }
    $program = if ($Official) { 'ThorenBrowser' } else { 'thoren-browser' }
    $out = "$root\dist\$Name"
    if (Get-CimInstance Win32_Process -Filter "Name='$program.exe'" | Where-Object { $_.ExecutablePath -like "$out\*" }) {
        throw "Thoren is running from $out. Close it, or pick another folder with -Name."
    }
    if (Test-Path $out) { Remove-Item -Recurse -Force $out }
    New-Item -ItemType Directory -Force $out | Out-Null
    $built = "$target\$(if ($Debug) { 'debug' } else { 'release' })"
    Copy-Item "$built\thoren-browser.exe" "$out\$program.exe"
    Copy-Item "$root\LICENSE", "$root\NOTICE.md" $out
    $size = (Get-ChildItem -Recurse -File $out | Measure-Object Length -Sum).Sum / 1MB
    "Ready: $out  ({0:N0} MB)" -f $size
    if ($Setup) {
        # One installer that carries the whole browser: there is no engine to download.
        $env:THOREN_SIZE_MB = [int][math]::Ceiling($size / 10) * 10
        $env:THOREN_PAYLOAD_URL = $env:THOREN_PAYLOAD_SHA256 = ''
        $version = (Select-String -Path "$root\crates\thoren-browser\src\updates.rs" -Pattern 'pub const VERSION: &str = "([^"]+)"').Matches[0].Groups[1].Value
        $packed = "$target\setup-payload.tar.gz"
        & "$env:SystemRoot\System32\tar.exe" -czf $packed -C $out .
        if ($LASTEXITCODE -ne 0) { throw "packing failed" }
        $names = @(if ($Official) { '--features'; 'official' })
        Push-Location $root
        try {
            cargo build --release -p thoren-browser-setup --bin thoren-browser-uninstall @names --target-dir $target
            if ($LASTEXITCODE -ne 0) { throw "the uninstaller build failed" }
            cargo build --release -p thoren-browser-setup --bin thoren-browser-setup @names --target-dir $target
            if ($LASTEXITCODE -ne 0) { throw "the setup build failed" }
        } finally { Pop-Location }
        if ($Official) {
            $release = "$root\dist\release-$version\edge"
            New-Item -ItemType Directory -Force $release | Out-Null
            $installer = "$release\ThorenBrowserSetup-Edge.exe"
        } else {
            $installer = "$root\dist\ThorenStandaloneSetup-Edge.exe"
        }
        # The setup program must have the uninstaller inside it: a piece of one is looked for in the other.
        $latin = [Text.Encoding]::GetEncoding(28591)
        $inner = [IO.File]::ReadAllBytes("$target\release\thoren-browser-uninstall.exe")
        $piece = $latin.GetString($inner, [int]($inner.Length / 2), 4096)
        if ($latin.GetString([IO.File]::ReadAllBytes("$target\release\thoren-browser-setup.exe")).IndexOf($piece, [StringComparison]::Ordinal) -lt 0) { throw "the setup program does not carry its uninstaller" }
        Join-Payload "$target\release\thoren-browser-setup.exe" $packed $installer
        Remove-Item $packed
        "Installer: $installer  ({0:N0} MB)" -f ((Get-Item $installer).Length / 1MB)
        if ($Official) {
            "Sign it (asks for the key's password), then upload it with the two files renamed to update-edge.txt and update-edge.txt.sig:"
            "  FeedTool release `"$env:USERPROFILE\ThorenKeys\updates\private.key`" `"$installer`" $version"
        }
    }
    return
}
if (-not $Name) { $Name = if ($Official) { 'Thoren-Official' } else { 'Thoren-Standalone' } }
$features = if ($Official) { @('--features', 'official') } else { @() }
$program = if ($Official) { 'ThorenBrowser' } else { 'thoren-browser' }
# Thoren's own engine build (with H.264 and AAC) once it is there, else the official download.
$cefHome = if (Test-Path "$root\cef-codecs\*\cef_windows_x86_64\libcef.dll") { "$root\cef-codecs" } else { "$root\cef" }
$env:CEF_PATH = $cefHome
$env:CMAKE = "$root\tools\cmake\bin\cmake.exe"
$env:PATH = "$root\tools\cmake\bin;$env:USERPROFILE\.cargo\bin;$env:PATH"
$built = if ($Debug) { "$root\target\debug" } else { "$root\target\release" }
if ($Setup -and $Debug) { throw "the installer is made from a release build" }

Push-Location $root
try {
    if ($Debug) { cargo build -p thoren-browser @features } else { cargo build --release -p thoren-browser @features }
    if ($LASTEXITCODE -ne 0) { throw "the build failed" }
} finally { Pop-Location }

$cef = (Get-ChildItem $cefHome -Directory | Sort-Object Name -Descending | Select-Object -First 1).FullName + "\cef_windows_x86_64"
$out = "$root\dist\$Name"
# A folder in use is never touched: deleting it part way would break the copy that is running.
if (Get-CimInstance Win32_Process -Filter "Name='$program.exe'" | Where-Object { $_.ExecutablePath -like "$out\*" }) {
    throw "Thoren is running from $out. Close it, or pick another folder with -Name."
}
if (Test-Path $out) { Remove-Item -Recurse -Force $out }
New-Item -ItemType Directory -Force "$out\locales" | Out-Null
foreach ($f in 'libcef.dll', 'chrome_elf.dll', 'd3dcompiler_47.dll', 'dxcompiler.dll', 'vk_swiftshader.dll', 'vk_swiftshader_icd.json', 'vulkan-1.dll', 'icudtl.dat', 'v8_context_snapshot.bin', 'chrome_100_percent.pak', 'chrome_200_percent.pak', 'resources.pak') {
    Copy-Item "$cef\$f" $out
}
Copy-Item "$cef\locales\*.pak" "$out\locales"
Copy-Item "$built\thoren_browser.dll" "$out\$program.dll"
Copy-Item "$cef\bootstrap.exe" "$out\$program.exe"
# Licences: Thoren's, the engine's (CEF) and everything Chromium includes.
Copy-Item "$root\LICENSE", "$root\NOTICE.md", "$root\LICENSE-CEF.txt" $out
Copy-Item "$cef\CREDITS.html" "$out\CREDITS-Chromium.html"

# The starter program gets Thoren's icon and name, taken from the program cargo built.
Add-Type -TypeDefinition @"
using System; using System.Collections.Generic; using System.ComponentModel; using System.Runtime.InteropServices;
public static class Resources {
    delegate bool NameProc(IntPtr module, IntPtr type, IntPtr name, IntPtr extra);
    delegate bool LangProc(IntPtr module, IntPtr type, IntPtr name, ushort language, IntPtr extra);
    [DllImport("kernel32.dll", SetLastError = true, CharSet = CharSet.Unicode)] static extern IntPtr LoadLibraryEx(string file, IntPtr zero, uint flags);
    [DllImport("kernel32.dll")] static extern bool FreeLibrary(IntPtr module);
    [DllImport("kernel32.dll", SetLastError = true)] static extern bool EnumResourceNames(IntPtr module, IntPtr type, NameProc proc, IntPtr extra);
    [DllImport("kernel32.dll", SetLastError = true)] static extern bool EnumResourceLanguages(IntPtr module, IntPtr type, IntPtr name, LangProc proc, IntPtr extra);
    [DllImport("kernel32.dll", SetLastError = true)] static extern IntPtr FindResourceEx(IntPtr module, IntPtr type, IntPtr name, ushort language);
    [DllImport("kernel32.dll")] static extern IntPtr LoadResource(IntPtr module, IntPtr resource);
    [DllImport("kernel32.dll")] static extern IntPtr LockResource(IntPtr data);
    [DllImport("kernel32.dll")] static extern uint SizeofResource(IntPtr module, IntPtr resource);
    [DllImport("kernel32.dll", SetLastError = true, CharSet = CharSet.Unicode)] static extern IntPtr BeginUpdateResource(string file, bool deleteAll);
    [DllImport("kernel32.dll", SetLastError = true)] static extern bool UpdateResource(IntPtr update, IntPtr type, IntPtr name, ushort language, byte[] data, uint size);
    [DllImport("kernel32.dll", SetLastError = true)] static extern bool EndUpdateResource(IntPtr update, bool discard);

    // Icons and version information, as (type, numbered name, language, bytes).
    static List<Tuple<int, int, ushort, byte[]>> Read(string file) {
        var found = new List<Tuple<int, int, ushort, byte[]>>();
        IntPtr module = LoadLibraryEx(file, IntPtr.Zero, 0x22);
        if (module == IntPtr.Zero) throw new Win32Exception();
        foreach (int type in new[] { 3, 14, 16 }) {
            EnumResourceNames(module, (IntPtr)type, (m, t, name, e) => {
                if ((long)name > 0xffff) return true;
                EnumResourceLanguages(m, t, name, (m2, t2, n2, language, e2) => {
                    IntPtr r = FindResourceEx(m2, t2, n2, language);
                    byte[] bytes = new byte[SizeofResource(m2, r)];
                    Marshal.Copy(LockResource(LoadResource(m2, r)), bytes, 0, bytes.Length);
                    found.Add(Tuple.Create(type, (int)n2, language, bytes));
                    return true;
                }, IntPtr.Zero);
                return true;
            }, IntPtr.Zero);
        }
        FreeLibrary(module);
        return found;
    }

    public static int Copy(string from, string to) {
        var ours = Read(from); var theirs = Read(to);
        IntPtr update = BeginUpdateResource(to, false);
        if (update == IntPtr.Zero) throw new Win32Exception();
        foreach (var r in theirs) if (!UpdateResource(update, (IntPtr)r.Item1, (IntPtr)r.Item2, r.Item3, null, 0)) throw new Win32Exception();
        foreach (var r in ours) if (!UpdateResource(update, (IntPtr)r.Item1, (IntPtr)r.Item2, r.Item3, r.Item4, (uint)r.Item4.Length)) throw new Win32Exception();
        if (!EndUpdateResource(update, false)) throw new Win32Exception();
        return ours.Count;
    }
}
"@
$copied = [Resources]::Copy("$built\thoren-browser.exe", "$out\$program.exe")
$size = (Get-ChildItem -Recurse -File $out | Measure-Object Length -Sum).Sum / 1MB
"Ready: $out  ({0:N0} MB, {1} icon and version entries)" -f $size, $copied

if ($Setup) {
    # The setup wizard says how much room the browser needs.
    $env:THOREN_SIZE_MB = [int][math]::Ceiling($size / 10) * 10
    $version = (Select-String -Path "$root\crates\thoren-browser\src\updates.rs" -Pattern 'pub const VERSION: &str = "([^"]+)"').Matches[0].Groups[1].Value
    $packed = "$root\target\setup-payload.tar.gz"
    & "$env:SystemRoot\System32\tar.exe" -czf $packed -C $out .
    if ($LASTEXITCODE -ne 0) { throw "packing failed" }
    # A release: the small setup downloads the browser from the release's own files.
    $env:THOREN_PAYLOAD_URL = $env:THOREN_PAYLOAD_SHA256 = ''
    if ($Official) {
        $release = "$root\dist\release-$version"
        New-Item -ItemType Directory -Force $release | Out-Null
        $payload = "$release\thoren-browser-$version.tar.gz"
        Copy-Item $packed $payload -Force
        $env:THOREN_PAYLOAD_URL = "https://github.com/Kurt2345rt/Thoren-Secured-Browser/releases/download/Thoren-Browser-($version)/thoren-browser-$version.tar.gz"
        $env:THOREN_PAYLOAD_SHA256 = (Get-FileHash $payload -Algorithm SHA256).Hash.ToLower()
    }
    Push-Location $root
    try {
        # The uninstaller first: the setup program carries it.
        cargo build --release -p thoren-browser-setup --bin thoren-browser-uninstall @features
        if ($LASTEXITCODE -ne 0) { throw "the uninstaller build failed" }
        cargo build --release -p thoren-browser-setup --bin thoren-browser-setup @features
        if ($LASTEXITCODE -ne 0) { throw "the setup build failed" }
    } finally { Pop-Location }
    if ($Official) {
        Copy-Item "$built\thoren-browser-setup.exe" "$release\ThorenBrowserSetup.exe" -Force
        Join-Payload "$built\thoren-browser-setup.exe" $packed "$release\ThorenBrowserSetup-offline.exe"
        "Release files in $release"
        "Sign the small setup (asks for the key's password):"
        "  FeedTool release `"$env:USERPROFILE\ThorenKeys\updates\private.key`" `"$release\ThorenBrowserSetup.exe`" $version"
        "Then upload ThorenBrowserSetup.exe, update.txt, update.txt.sig, thoren-browser-$version.tar.gz and"
        "ThorenBrowserSetup-offline.exe to a release tagged Thoren-Browser-($version)."
    } else {
        $installer = "$root\dist\ThorenStandaloneSetup.exe"
        Join-Payload "$built\thoren-browser-setup.exe" $packed $installer
        "Installer: $installer  ({0:N0} MB)" -f ((Get-Item $installer).Length / 1MB)
    }
    Remove-Item $packed
}
