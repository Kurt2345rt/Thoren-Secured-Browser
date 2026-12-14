//! Thoren OCR: "Screenshot to text". Press the shortcut (Ctrl+Shift+X unless you chose another
//! letter), the page dims, drag a box around the words, and the words are copied.
//!
//! The reading is done by the text recogniser that comes with Windows, on this PC: no picture
//! and no text is sent anywhere, there is no quota, and it works without internet. What Thoren
//! adds is the picking box, a second try on inverted colours for light writing on a dark
//! background, and tidying of the result. It reads the languages installed in Windows (Settings,
//! Time and language, Language and region).

use std::sync::atomic::{AtomicU32, Ordering};

use serde_json::Value;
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

fn read(engine: &OcrEngine, bitmap: &SoftwareBitmap) -> windows::core::Result<String> {
    let result = engine.RecognizeAsync(bitmap)?.join()?;
    let mut lines = Vec::new();
    for line in result.Lines()? {
        lines.push(line.Text()?.to_string());
    }
    Ok(tidy(&lines))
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
pub fn recognise(png: &[u8], (x, y, w, h): (u32, u32, u32, u32)) -> Result<String, String> {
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
    let brightness = flip(&bitmap, false).unwrap_or(255.0);
    let first = read(&engine, &bitmap).unwrap_or_default();
    // Light writing on a dark page is read badly as it is: try it turned round, and keep the better.
    if brightness < 110.0 || solid(&first) < 8 {
        if flip(&bitmap, true).is_ok() {
            let second = read(&engine, &bitmap).unwrap_or_default();
            if solid(&second) > solid(&first) {
                return Ok(second);
            }
        }
    }
    Ok(first)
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
        if let Some((x, y, w, h, vw, vh)) = self.ocr_direct.take() {
            let Some(region) = png_size(&png).and_then(|size| map_region((x, y, w, h), (vw, vh), size)) else {
                self.ask_bar("Could not read the picture", "It is too small or off the page. Scroll it into view and try again.", &[("close", "OK")]);
                return;
            };
            self.ocr_waiting = true;
            let proxy = self.proxy.clone();
            std::thread::spawn(move || {
                let _ = proxy.send_event(Ev::OcrDone(recognise(&png, region)));
            });
            return;
        }
        self.ocr_png = Some(png.clone());
        *self.assets.ocr.write().unwrap() = png;
        self.ocr_version += 1;
        let (x, y, w, h) = self.content_area();
        let js = format!("showOcr({{\"v\":{}}})", self.ocr_version);
        self.show_overlay(Mode::Ocr, x, y, w, h, js);
    }

    /// A box was drawn: `x y w h` in the overlay's pixels, with the overlay's size.
    pub(crate) fn ocr_pick(&mut self, v: &Value) {
        let n = |k: &str| v.get(k).and_then(Value::as_f64).unwrap_or(0.0);
        let Some(png) = self.ocr_png.clone() else { return };
        let region = png_size(&png).and_then(|size| map_region((n("x"), n("y"), n("w"), n("h")), (n("vw"), n("vh")), size));
        let Some(region) = region else {
            self.finish_ocr();
            return;
        };
        let proxy = self.proxy.clone();
        std::thread::spawn(move || {
            let _ = proxy.send_event(Ev::OcrDone(recognise(&png, region)));
        });
    }

    pub(crate) fn ocr_done(&mut self, result: Result<String, String>) {
        if self.mode != Mode::Ocr && !self.ocr_waiting {
            return;
        }
        self.ocr_waiting = false;
        if self.mode == Mode::Ocr {
            self.finish_ocr();
        }
        match result {
            Ok(text) if !text.is_empty() => {
                crate::pagemenu::set_clipboard(&text);
                let count = text.chars().count();
                let shown: String = text.chars().take(260).collect();
                let more = if count > 260 { "…" } else { "" };
                self.ask_bar(&format!("Copied {count} characters"), &format!("{shown}{more}"), &[("ocr-again", "Pick again"), ("close", "Done")]);
            }
            Ok(_) => self.ask_bar("No text found", "Try a tighter box around the words, or make the page bigger first.", &[("ocr-again", "Try again"), ("close", "OK")]),
            Err(why) => self.ask_bar("Could not read the text", &why, &[("close", "OK")]),
        }
    }

    /// Lets go of the picture, which is kept only while the box is being drawn.
    pub(crate) fn finish_ocr(&mut self) {
        self.ocr_png = None;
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
        let text = recognise(&png, (0, 0, w, h)).unwrap();
        println!("READ: {text}");
        assert!(!text.is_empty());
    }
}