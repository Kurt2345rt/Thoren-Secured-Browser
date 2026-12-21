//! Thoren OCR: "Screenshot to text". Press the shortcut (Ctrl+Shift+X unless you chose another
//! letter), the page dims, drag a box around the words, and the words are copied. They can then
//! be selected right on the picture, or translated there. A QR code in the box is read instead,
//! and a web address it holds is safety checked before anything opens.
//!
//! The reading is done by the text recogniser that comes with Windows, on this PC: no picture
//! and no text is sent anywhere, there is no quota, and it works without internet. What Thoren
//! adds is the picking box, a second try on inverted colours for light writing on a dark
//! background, and tidying of the result. It reads the languages installed in Windows (Settings,
//! Time and language, Language and region).

use std::sync::atomic::{AtomicU32, Ordering};

use serde_json::{json, Value};
use webview2_com::CapturePreviewCompletedHandler;
use webview2_com::Microsoft::Web::WebView2::Win32::*;
use windows::core::{Interface, HSTRING};
use windows::Globalization::Language;
use windows::Graphics::Imaging::{BitmapAlphaMode, BitmapBounds, BitmapBufferAccessMode, BitmapDecoder, BitmapPixelFormat, BitmapTransform, ColorManagementMode, ExifOrientationMode, SoftwareBitmap};
use windows::Media::Ocr::OcrEngine;
use windows::Storage::Streams::{DataWriter, IOutputStream, IRandomAccessStream, InMemoryRandomAccessStream};
use windows::Win32::Foundation::HGLOBAL;
use windows::Win32::System::Com::StructuredStorage::CreateStreamOnHGlobal;
use windows::Win32::System::Com::{CoInitializeEx, IStream, COINIT_MULTITHREADED, STATFLAG_NONAME, STATSTG, STREAM_SEEK_SET};
use windows::Win32::System::WinRT::IMemoryBufferByteAccess;

use crate::{pages, App, Ev, Mode};

/// The letter that goes with Ctrl+Shift, as a key code. Set from the settings.
static KEY: AtomicU32 = AtomicU32::new('X' as u32);

pub fn set_key(letter: &str) {
    if let Some(c) = letter.chars().next().filter(|c| c.is_ascii_uppercase()) {
        KEY.store(c as u32, Ordering::Relaxed);
    }
}

pub fn is_key(code: u32) -> bool {
    code == KEY.load(Ordering::Relaxed)
}

/// Width and height of a PNG, from its header.
pub fn png_size(b: &[u8]) -> Option<(u32, u32)> {
    if b.len() < 24 || &b[1..4] != b"PNG" {
        return None;
    }
    let n = |i: usize| u32::from_be_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
    Some((n(16), n(20)))
}

/// The box picked on the overlay (in its own pixels) as a box of the picture (in the picture's
/// pixels), kept inside the picture. None when it is too small to hold any writing.
pub fn map_region(sel: (f64, f64, f64, f64), view: (f64, f64), image: (u32, u32)) -> Option<(u32, u32, u32, u32)> {
    let (sx, sy, sw, sh) = sel;
    if view.0 < 1.0 || view.1 < 1.0 || sw < 0.0 || sh < 0.0 {
        return None;
    }
    let (kx, ky) = (f64::from(image.0) / view.0, f64::from(image.1) / view.1);
    let x0 = (sx * kx).floor().clamp(0.0, f64::from(image.0));
    let y0 = (sy * ky).floor().clamp(0.0, f64::from(image.1));
    let x1 = ((sx + sw) * kx).ceil().clamp(0.0, f64::from(image.0));
    let y1 = ((sy + sh) * ky).ceil().clamp(0.0, f64::from(image.1));
    let (w, h) = (x1 - x0, y1 - y0);
    (w >= 6.0 && h >= 6.0).then_some((x0 as u32, y0 as u32, w as u32, h as u32))
}

/// How much of a text is real writing: letters and digits.
fn solid(text: &str) -> usize {
    text.chars().filter(|c| c.is_alphanumeric()).count()
}

/// Lines as the recogniser gave them, without stray blanks at the ends.
pub fn tidy(lines: &[String]) -> String {
    let kept: Vec<String> = lines.iter().map(|l| l.trim().to_string()).collect();
    let (a, b) = (kept.iter().position(|l| !l.is_empty()), kept.iter().rposition(|l| !l.is_empty()));
    match (a, b) {
        (Some(a), Some(b)) => kept[a..=b].join("\n"),
        _ => String::new(),
    }
}

/// One line of writing and where it is: left, top, width, height.
pub type Line = (String, [f64; 4]);

/// What was found in a box of a picture.
#[derive(Default)]
pub struct Seen {
    pub text: String,
    /// Each line, placed as parts (0 to 1) of the whole picture.
    pub lines: Vec<Line>,
    /// What a QR code in the box says.
    pub qr: Option<String>,
}

fn read(engine: &OcrEngine, bitmap: &SoftwareBitmap) -> windows::core::Result<Vec<Line>> {
    let result = engine.RecognizeAsync(bitmap)?.join()?;
    let mut lines = Vec::new();
    for line in result.Lines()? {
        let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, 0.0f64, 0.0f64);
        for word in line.Words()? {
            let r = word.BoundingRect()?;
            x0 = x0.min(f64::from(r.X));
            y0 = y0.min(f64::from(r.Y));
            x1 = x1.max(f64::from(r.X + r.Width));
            y1 = y1.max(f64::from(r.Y + r.Height));
        }
        let text = line.Text()?.to_string().trim().to_string();
        if !text.is_empty() && x1 > x0 && y1 > y0 {
            lines.push((text, [x0, y0, x1 - x0, y1 - y0]));
        }
    }
    Ok(lines)
}

fn joined(lines: &[Line]) -> String {
    tidy(&lines.iter().map(|l| l.0.clone()).collect::<Vec<_>>())
}

/// One brightness per pixel, for the QR reader.
fn grays(bitmap: &SoftwareBitmap) -> windows::core::Result<(Vec<u8>, usize, usize)> {
    let buffer = bitmap.LockBuffer(BitmapBufferAccessMode::Read)?;
    let plane = buffer.GetPlaneDescription(0)?;
    let reference = buffer.CreateReference()?;
    let access: IMemoryBufferByteAccess = reference.cast()?;
    let (mut data, mut length) = (std::ptr::null_mut(), 0u32);
    let (w, h) = (plane.Width.max(0) as usize, plane.Height.max(0) as usize);
    let (start, stride) = (plane.StartIndex.max(0) as usize, plane.Stride.max(0) as usize);
    let mut out = Vec::with_capacity(w * h);
    unsafe {
        access.GetBuffer(&mut data, &mut length)?;
        if data.is_null() {
            return Ok((out, 0, 0));
        }
        let bytes = std::slice::from_raw_parts(data, length as usize);
        for y in 0..h {
            let Some(row) = bytes.get(start + y * stride..start + y * stride + w * 4) else { break };
            out.extend(row.chunks_exact(4).map(|p| ((u32::from(p[0]) * 29 + u32::from(p[1]) * 150 + u32::from(p[2]) * 77) >> 8) as u8));
        }
    }
    let h = out.len().checked_div(w).unwrap_or(0);
    Ok((out, w, h))
}
/// The average brightness of the picture, 0 to 255, and then every colour turned round.
fn flip(bitmap: &SoftwareBitmap, change: bool) -> windows::core::Result<f64> {
    let buffer = bitmap.LockBuffer(BitmapBufferAccessMode::ReadWrite)?;
    let reference = buffer.CreateReference()?;
    let access: IMemoryBufferByteAccess = reference.cast()?;
    let (mut data, mut length) = (std::ptr::null_mut(), 0u32);
    unsafe {
        access.GetBuffer(&mut data, &mut length)?;
        if data.is_null() {
            return Ok(255.0);
        }
        let bytes = std::slice::from_raw_parts_mut(data, length as usize);
        let (mut sum, mut count) = (0u64, 0u64);
        for px in bytes.chunks_exact_mut(4) {
            sum += (u64::from(px[0]) + u64::from(px[1]) + u64::from(px[2])) / 3;
            count += 1;
            if change {
                px[0] = 255 - px[0];
                px[1] = 255 - px[1];
                px[2] = 255 - px[2];
            }
        }
        Ok(if count == 0 { 255.0 } else { sum as f64 / count as f64 })
    }
}

/// Asked of the page after a right-click: where the thing that was clicked is, inside the visible page.
const PICTURE_JS: &str = r#"(() => {
  const e = window.__thorenCtx;
  if (!e || !e.isConnected) return null;
  const r = e.getBoundingClientRect();
  const x0 = Math.max(0, r.left), y0 = Math.max(0, r.top), x1 = Math.min(innerWidth, r.right), y1 = Math.min(innerHeight, r.bottom);
  if (x1 - x0 < 8 || y1 - y0 < 8) return null;
  return { x: x0, y: y0, w: x1 - x0, h: y1 - y0, vw: innerWidth, vh: innerHeight };
})()"#;

/// Reads the words in a box of a PNG picture. Blocks, so it runs on a thread of its own.
pub fn recognise(png: &[u8], (x, y, w, h): (u32, u32, u32, u32)) -> Result<Seen, String> {
    const SORRY: &str = "Windows has no text-reading language installed. Add one in Settings, Time and language, Language and region.";
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
    let engine = OcrEngine::TryCreateFromUserProfileLanguages()
        .or_else(|_| Language::CreateLanguage(&HSTRING::from("en-US")).and_then(|l| OcrEngine::TryCreateFromLanguage(&l)))
        .map_err(|_| SORRY.to_string())?;
    let limit = OcrEngine::MaxImageDimension().unwrap_or(10_000);
    if w > limit || h > limit {
        return Err("That box is too big. Pick a smaller part of the page.".into());
    }
    let bad = |_| "The picture could not be read.".to_string();
    let stream = InMemoryRandomAccessStream::new().map_err(bad)?;
    let out: IOutputStream = stream.cast().map_err(bad)?;
    let writer = DataWriter::CreateDataWriter(&out).map_err(bad)?;
    writer.WriteBytes(png).map_err(bad)?;
    writer.StoreAsync().and_then(|o| o.join()).map_err(bad)?;
    let _ = writer.DetachStream();
    stream.Seek(0).map_err(bad)?;
    let random: IRandomAccessStream = stream.cast().map_err(bad)?;
    let decoder = BitmapDecoder::CreateAsync(&random).and_then(|o| o.join()).map_err(bad)?;
    let transform = BitmapTransform::new().map_err(bad)?;
    transform.SetBounds(BitmapBounds { X: x, Y: y, Width: w, Height: h }).map_err(bad)?;
    let bitmap = decoder
        .GetSoftwareBitmapTransformedAsync(BitmapPixelFormat::Bgra8, BitmapAlphaMode::Premultiplied, &transform, ExifOrientationMode::IgnoreExifOrientation, ColorManagementMode::DoNotColorManage)
        .and_then(|o| o.join())
        .map_err(bad)?;
    if let Some(qr) = grays(&bitmap).ok().and_then(|(g, w, h)| crate::qr::read(&g, w, h)) {
        return Ok(Seen { qr: Some(qr), ..Seen::default() });
    }
    let brightness = flip(&bitmap, false).unwrap_or(255.0);
    let mut lines = read(&engine, &bitmap).unwrap_or_default();
    // Light writing on a dark page is read badly as it is: try it turned round, and keep the better.
    if (brightness < 110.0 || solid(&joined(&lines)) < 8) && flip(&bitmap, true).is_ok() {
        let second = read(&engine, &bitmap).unwrap_or_default();
        if solid(&joined(&second)) > solid(&joined(&lines)) {
            lines = second;
        }
    }
    let text = joined(&lines);
    if let Some((full_w, full_h)) = png_size(png) {
        for (_, at) in &mut lines {
            *at = [(f64::from(x) + at[0]) / f64::from(full_w), (f64::from(y) + at[1]) / f64::from(full_h), at[2] / f64::from(full_w), at[3] / f64::from(full_h)];
        }
    }
    Ok(Seen { text, lines, qr: None })
}
impl App {
    /// The shortcut, the menu item: take a picture of the page and let you pick.
    pub(crate) fn start_ocr(&mut self) {
        if self.mode != Mode::None {
            self.hide_overlay(false);
        }
        let Some(t) = self.active_tab() else { return };
        if t.asleep || pages::is_internal(&t.url) && !t.url.starts_with(crate::NEWTAB) && !t.url.starts_with(crate::TASKS) && !t.url.starts_with("https://thoren.player") {
            crate::message_box("Open a website or a picture first, then use Screenshot to text.");
            return;
        }
        let (tab, proxy) = (t.id, self.proxy.clone());
        let Some(core) = t.view.webview() else { return };
        unsafe {
            let Ok(stream) = CreateStreamOnHGlobal(HGLOBAL::default(), true) else { return };
            let keep: IStream = stream.clone();
            let handler = CapturePreviewCompletedHandler::create(Box::new(move |result| {
                if result.is_ok() {
                    let mut stat = STATSTG::default();
                    if keep.Stat(&mut stat, STATFLAG_NONAME).is_ok() {
                        let mut bytes = vec![0u8; stat.cbSize as usize];
                        let (mut done, mut read) = (0usize, 0u32);
                        let _ = keep.Seek(0, STREAM_SEEK_SET, None);
                        while done < bytes.len() {
                            let chunk = (bytes.len() - done).min(1 << 20) as u32;
                            if keep.Read(bytes[done..].as_mut_ptr().cast(), chunk, Some(&mut read)).is_err() || read == 0 {
                                break;
                            }
                            done += read as usize;
                        }
                        bytes.truncate(done);
                        let _ = proxy.send_event(Ev::OcrShot(tab, bytes));
                    }
                }
                Ok(())
            }));
            let _ = core.CapturePreview(COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_PNG, &stream, &handler);
        }
    }

    /// Right-click on a picture, "photo to text": finds the picture's box on the page, then reads it.
    pub(crate) fn ocr_picture(&mut self, tab: u32) {
        let Some(i) = self.tab_index(tab) else { return };
        let proxy = self.proxy.clone();
        let _ = self.tabs[i].view.evaluate_script_with_callback(PICTURE_JS, move |answer| {
            let _ = proxy.send_event(Ev::OcrRect(tab, answer));
        });
    }

    pub(crate) fn ocr_rect(&mut self, tab: u32, answer: &str) {
        let v: Value = serde_json::from_str(answer).unwrap_or(Value::Null);
        let n = |k: &str| v.get(k).and_then(Value::as_f64);
        let (Some(x), Some(y), Some(w), Some(h), Some(vw), Some(vh)) = (n("x"), n("y"), n("w"), n("h"), n("vw"), n("vh")) else {
            self.ask_bar("Could not find the picture", "Right-click right on the picture and try again, or use Screenshot to text to draw a box.", &[("close", "OK")]);
            return;
        };
        self.ocr_direct = Some((x, y, w, h, vw, vh));
        self.start_ocr();
    }

    /// The picture arrived: dim the page and let the box be drawn (or, for a right-clicked picture, read it).
    pub(crate) fn ocr_shot(&mut self, tab: u32, png: Vec<u8>) {
        if tab != self.active || png_size(&png).is_none() {
            return;
        }
        let direct = self.ocr_direct.take();
        let region = direct.and_then(|(x, y, w, h, vw, vh)| png_size(&png).and_then(|size| map_region((x, y, w, h), (vw, vh), size)));
        if direct.is_some() && region.is_none() {
            self.ask_bar("Could not read the picture", "It is too small or off the page. Scroll it into view and try again.", &[("close", "OK")]);
            return;
        }
        self.ocr_png = Some(png.clone());
        *self.assets.ocr.write().unwrap() = png.clone();
        self.ocr_version += 1;
        self.ocr_lines.clear();
        let (x, y, w, h) = self.content_area();
        // A right-click says what it wants; the shortcut uses the mode last chosen.
        let asked = self.ocr_as.take().filter(|_| direct.is_some());
        self.ocr_now = asked.map_or_else(|| self.settings.s("ocr_mode").to_string(), str::to_string);
        let mut o = json!({"v": self.ocr_version, "mode": self.ocr_now});
        // A right-clicked picture: its box is already known.
        if let Some((bx, by, bw, bh, vw, vh)) = direct {
            o["box"] = json!([bx / vw, by / vh, bw / vw, bh / vh]);
        }
        self.show_overlay(Mode::Ocr, x, y, w, h, format!("showOcr({o})"));
        if let Some(region) = region {
            self.ocr_read(png, region);
        }
    }

    fn ocr_read(&mut self, png: Vec<u8>, region: (u32, u32, u32, u32)) {
        let (proxy, version) = (self.proxy.clone(), self.ocr_version);
        std::thread::spawn(move || {
            let _ = proxy.send_event(Ev::OcrDone(version, recognise(&png, region)));
        });
    }

    /// A box was drawn: `x y w h` in the overlay's pixels, with the overlay's size.
    pub(crate) fn ocr_pick(&mut self, v: &Value) {
        let n = |k: &str| v.get(k).and_then(Value::as_f64).unwrap_or(0.0);
        let Some(png) = self.ocr_png.clone() else { return };
        let region = png_size(&png).and_then(|size| map_region((n("x"), n("y"), n("w"), n("h")), (n("vw"), n("vh")), size));
        match region {
            Some(region) => self.ocr_read(png, region),
            None => self.finish_ocr(),
        }
    }

    pub(crate) fn ocr_done(&mut self, version: u32, result: Result<Seen, String>) {
        // Closed with Escape in the meantime, or an older box.
        if self.mode != Mode::Ocr || version != self.ocr_version {
            return;
        }
        match result {
            Ok(Seen { qr: Some(code), .. }) => {
                self.finish_ocr();
                self.qr_found(code);
            }
            Ok(_) if self.ocr_now == "qr" => {
                self.finish_ocr();
                self.ask_bar("No QR code found", "Draw the box around the whole code, or make the page bigger first.", &[("ocr-again", "Try again"), ("close", "OK")]);
            }
            Ok(seen) if !seen.text.is_empty() && self.ocr_now == "copy" => {
                self.finish_ocr();
                crate::pagemenu::set_clipboard(&seen.text);
                let count = seen.text.chars().count();
                let shown: String = seen.text.chars().take(260).collect();
                let more = if count > 260 { "…" } else { "" };
                self.ask_bar(&format!("Copied {count} characters"), &format!("{shown}{more}"), &[("ocr-again", "Pick again"), ("close", "Done")]);
            }
            Ok(seen) if !seen.text.is_empty() => {
                self.ocr_lines = seen.lines.iter().map(|l| l.0.clone()).collect();
                let language = crate::pagemenu::language_name_of(self.settings.s("translate_to")).unwrap_or("English");
                let lines: Vec<Value> = seen.lines.iter().map(|(t, at)| json!({"t": t, "at": at})).collect();
                let o = json!({"lines": lines, "language": language});
                if let Some(overlay) = &self.overlay {
                    let _ = overlay.evaluate_script(&format!("ocrText({o})"));
                    let _ = overlay.focus();
                }
            }
            Ok(_) => {
                self.finish_ocr();
                self.ask_bar("No text found", "Try a tighter box around the words, or make the page bigger first.", &[("ocr-again", "Try again"), ("close", "OK")]);
            }
            Err(why) => {
                self.finish_ocr();
                self.ask_bar("Could not read the text", &why, &[("close", "OK")]);
            }
        }
    }

    /// A web address in a QR code is safety checked, with "Open" on the card. Anything else is
    /// only shown: nothing is ever opened just because a code says so.
    fn qr_found(&mut self, code: String) {
        if crate::store::is_web_url(&code) && !pages::is_internal(&code) {
            let tab = self.active;
            self.check_link(tab, &json!({"url": code, "asked": true, "qr": true}));
            return;
        }
        let shown: String = code.chars().take(300).collect();
        self.qr_text = code;
        self.ask_bar("This QR code is not a web address", &format!("It says: {shown}\nBe careful with codes asking you to pay, call, message or join a network."), &[("qr-copy", "Copy"), ("close", "Close")]);
    }

    /// The buttons under the words on the picture.
    pub(crate) fn ocr_command(&mut self, cmd: &str, v: &Value) {
        let text: String = v.get("text").and_then(Value::as_str).unwrap_or("").chars().take(20_000).collect();
        match cmd {
            "ocr-copy" => crate::pagemenu::set_clipboard(&text),
            "ocr-search" if !text.trim().is_empty() => {
                let url = self.settings.search_url(text.trim().chars().take(500).collect::<String>().as_str());
                let private = self.active_tab().is_some_and(|t| t.private);
                self.finish_ocr();
                self.open_tab(&url, private);
            }
            "ocr-link" => {
                let url = v.get("url").and_then(Value::as_str).unwrap_or("").to_string();
                self.finish_ocr();
                let tab = self.active;
                self.check_link(tab, &json!({"url": url, "asked": true}));
            }
            "ocr-translate" => self.ocr_translate(),
            "ocr-again" => {
                self.finish_ocr();
                self.ocr_direct = None;
                self.start_ocr();
            }
            _ => {}
        }
    }

    /// The lines on the picture, into the language chosen for translating. Only the words are sent.
    fn ocr_translate(&mut self) {
        if crate::tor::is_window() {
            return;
        }
        let (lines, to) = (self.ocr_lines.clone(), crate::translate::service_code(self.settings.s("translate_to")).to_string());
        let (proxy, version) = (self.proxy.clone(), self.ocr_version);
        std::thread::spawn(move || {
            let agent = ureq::AgentBuilder::new().timeout(std::time::Duration::from_secs(12)).user_agent("ThorenBrowser").build();
            let (mut used, mut changed, mut why) = (0usize, 0usize, "Could not translate this text.");
            let mut out = Vec::with_capacity(lines.len());
            for line in &lines {
                used += line.chars().count();
                let done = (used <= 4000).then(|| crate::translate::translate_one(&agent, line, "Autodetect", &to));
                match done {
                    Some(Ok(t)) => {
                        changed += 1;
                        out.push(t);
                    }
                    Some(Err(e)) if e == "limit" => {
                        why = "The free translation limit is used up for today.";
                        break;
                    }
                    // Already in that language, or too short to tell: left as it is.
                    _ => out.push(line.clone()),
                }
            }
            out.resize(lines.len(), String::new());
            for (t, line) in out.iter_mut().zip(&lines) {
                if t.is_empty() {
                    t.clone_from(line);
                }
            }
            let _ = proxy.send_event(Ev::OcrTranslated(version, if changed > 0 { Ok(out) } else { Err(why.to_string()) }));
        });
    }

    pub(crate) fn ocr_translated(&mut self, version: u32, result: Result<Vec<String>, String>) {
        if self.mode != Mode::Ocr || version != self.ocr_version {
            return;
        }
        let o = match result {
            Ok(lines) => json!({"lines": lines}),
            Err(why) => json!({"why": why}),
        };
        if let Some(overlay) = &self.overlay {
            let _ = overlay.evaluate_script(&format!("ocrTranslated({o})"));
        }
    }

    /// Lets go of the picture, which is kept only while it is being used.
    pub(crate) fn finish_ocr(&mut self) {
        self.ocr_png = None;
        self.ocr_lines.clear();
        self.assets.ocr.write().unwrap().clear();
        self.hide_overlay(true);
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_box_on_the_overlay_lands_on_the_right_part_of_the_picture() {
        // The picture is twice as sharp as the overlay.
        assert_eq!(map_region((10.0, 20.0, 100.0, 30.0), (800.0, 600.0), (1600, 1200)), Some((20, 40, 200, 60)));
        // Kept inside the picture.
        assert_eq!(map_region((790.0, 590.0, 100.0, 100.0), (800.0, 600.0), (800, 600)), Some((790, 590, 10, 10)));
        // Too small to hold writing, or nonsense.
        assert_eq!(map_region((5.0, 5.0, 2.0, 40.0), (800.0, 600.0), (800, 600)), None);
        assert_eq!(map_region((5.0, 5.0, 50.0, 40.0), (0.0, 0.0), (800, 600)), None);
        assert_eq!(map_region((900.0, 5.0, 50.0, 40.0), (800.0, 600.0), (800, 600)), None);
    }

    #[test]
    fn png_headers_are_read_and_the_result_is_tidied() {
        let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
        png.extend_from_slice(&1600u32.to_be_bytes());
        png.extend_from_slice(&900u32.to_be_bytes());
        assert_eq!(png_size(&png), Some((1600, 900)));
        assert_eq!(png_size(b"not a picture at all......."), None);
        assert_eq!(tidy(&["".into(), "  Hello ".into(), "world  ".into(), "".into()]), "Hello\nworld");
        assert_eq!(tidy(&["  ".into()]), "");
    }

    #[test]
    fn the_letter_comes_from_the_settings() {
        set_key("E");
        assert!(is_key('E' as u32) && !is_key('X' as u32));
        set_key("nonsense");
        assert!(is_key('E' as u32));
        set_key("X");
    }

    /// Reads a picture of writing with the real Windows recogniser:
    /// `THOREN_OCR_TEST_PNG=C:\a.png cargo test -p thoren-browser reads_real -- --ignored --nocapture`
    #[test]
    #[ignore = "needs a picture and the Windows text recogniser"]
    fn reads_real_pictures() {
        let path = std::env::var("THOREN_OCR_TEST_PNG").expect("set THOREN_OCR_TEST_PNG");
        let png = std::fs::read(path).unwrap();
        let (w, h) = png_size(&png).unwrap();
        let seen = recognise(&png, (0, 0, w, h)).unwrap();
        let text = seen.qr.unwrap_or(seen.text);
        for (line, at) in &seen.lines {
            println!("{at:?} {line}");
        }
        println!("READ: {text}");
        assert!(!text.is_empty());
    }
}