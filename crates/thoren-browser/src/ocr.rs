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
use windows::Graphics::Imaging::{BitmapAlphaMode, BitmapBounds, BitmapBufferAccessMode, BitmapDecoder, BitmapEncoder, BitmapPixelFormat, BitmapTransform, ColorManagementMode, ExifOrientationMode, SoftwareBitmap};
use windows::Media::Ocr::OcrEngine;
use windows::Storage::Streams::{DataReader, DataWriter, IOutputStream, IRandomAccessStream, InMemoryRandomAccessStream};
use windows::Win32::Foundation::{HANDLE, HGLOBAL};
use windows::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, RegisterClipboardFormatW, SetClipboardData};
use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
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
    /// The language the words were read as, when it is not the first one Windows has for you.
    pub lang: Option<String>,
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

/// The picture `factor` times as big, smoothed between points. The recogniser reads letters about
/// 20 to 40 pixels high best; the small writing of a page or a phone screenshot is far under that.
fn enlarged(bitmap: &SoftwareBitmap, factor: u32) -> windows::core::Result<SoftwareBitmap> {
    let (w, h) = (bitmap.PixelWidth()?.max(1) as usize, bitmap.PixelHeight()?.max(1) as usize);
    let (nw, nh) = (w * factor as usize, h * factor as usize);
    let out = SoftwareBitmap::Create(BitmapPixelFormat::Bgra8, nw as i32, nh as i32)?;
    let from = bitmap.LockBuffer(BitmapBufferAccessMode::Read)?;
    let to = out.LockBuffer(BitmapBufferAccessMode::Write)?;
    let (from_plane, to_plane) = (from.GetPlaneDescription(0)?, to.GetPlaneDescription(0)?);
    let (from_ref, to_ref) = (from.CreateReference()?, to.CreateReference()?);
    let (from_access, to_access): (IMemoryBufferByteAccess, IMemoryBufferByteAccess) = (from_ref.cast()?, to_ref.cast()?);
    let ((mut a, mut a_len), (mut b, mut b_len)) = ((std::ptr::null_mut(), 0u32), (std::ptr::null_mut(), 0u32));
    unsafe {
        from_access.GetBuffer(&mut a, &mut a_len)?;
        to_access.GetBuffer(&mut b, &mut b_len)?;
        if a.is_null() || b.is_null() {
            return Ok(out);
        }
        let (src, dst) = (std::slice::from_raw_parts(a, a_len as usize), std::slice::from_raw_parts_mut(b, b_len as usize));
        let (s_at, s_row) = (from_plane.StartIndex.max(0) as usize, from_plane.Stride.max(0) as usize);
        let (d_at, d_row) = (to_plane.StartIndex.max(0) as usize, to_plane.Stride.max(0) as usize);
        let k = factor as f32;
        for y in 0..nh {
            let fy = ((y as f32 + 0.5) / k - 0.5).clamp(0.0, (h - 1) as f32);
            let (y0, ty) = (fy as usize, fy.fract());
            let y1 = (y0 + 1).min(h - 1);
            for x in 0..nw {
                let fx = ((x as f32 + 0.5) / k - 0.5).clamp(0.0, (w - 1) as f32);
                let (x0, tx) = (fx as usize, fx.fract());
                let x1 = (x0 + 1).min(w - 1);
                for c in 0..4 {
                    let at = |xx: usize, yy: usize| src.get(s_at + yy * s_row + xx * 4 + c).copied().map_or(0.0, f32::from);
                    let top = at(x0, y0) * (1.0 - tx) + at(x1, y0) * tx;
                    let bottom = at(x0, y1) * (1.0 - tx) + at(x1, y1) * tx;
                    if let Some(px) = dst.get_mut(d_at + y * d_row + x * 4 + c) {
                        *px = (top * (1.0 - ty) + bottom * ty).round() as u8;
                    }
                }
            }
        }
    }
    Ok(out)
}

/// How tall the writing is: the middle height of the lines found, in pixels. 0 when there are none.
fn typical_height(lines: &[Line]) -> f64 {
    let mut heights: Vec<f64> = lines.iter().map(|l| l.1[3]).collect();
    heights.sort_by(|a, b| a.total_cmp(b));
    heights.get(heights.len() / 2).copied().unwrap_or(0.0)
}

/// Reads a picture, and again turned round when it is light writing on a dark page, and keeps
/// the better. The picture is left as it was found.
fn read_best(engine: &OcrEngine, bitmap: &SoftwareBitmap) -> Vec<Line> {
    let brightness = flip(bitmap, false).unwrap_or(255.0);
    let mut lines = read(engine, bitmap).unwrap_or_default();
    if (brightness < 110.0 || solid(&joined(&lines)) < 8) && flip(bitmap, true).is_ok() {
        let second = read(engine, bitmap).unwrap_or_default();
        if solid(&joined(&second)) > solid(&joined(&lines)) {
            lines = second;
        }
        let _ = flip(bitmap, true);
    }
    lines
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

/// The box of a PNG picture, as pixels Windows can work on.
fn decode_region(png: &[u8], (x, y, w, h): (u32, u32, u32, u32)) -> Result<SoftwareBitmap, String> {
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
    decoder
        .GetSoftwareBitmapTransformedAsync(BitmapPixelFormat::Bgra8, BitmapAlphaMode::Premultiplied, &transform, ExifOrientationMode::IgnoreExifOrientation, ColorManagementMode::DoNotColorManage)
        .and_then(|o| o.join())
        .map_err(bad)
}

/// A picture as the rows Windows' own "picture" clipboard format wants: a small header, then the
/// pixels, bottom row first.
pub fn dib_of(width: u32, height: u32, bgra: &[u8], stride: usize) -> Vec<u8> {
    let (w, h) = (width as usize, height as usize);
    let mut out = Vec::with_capacity(40 + w * h * 4);
    for v in [40u32, width, height, 1 | 32 << 16, 0, (w * h * 4) as u32, 2835, 2835, 0, 0] {
        out.extend_from_slice(&v.to_le_bytes());
    }
    for y in (0..h).rev() {
        for px in bgra[y * stride..y * stride + w * 4].chunks_exact(4) {
            out.extend_from_slice(&[px[0], px[1], px[2], 255]);
        }
    }
    out
}

/// Puts a picture on the clipboard in the two formats programs look for, so it pastes into a web
/// page, a chat or a drawing program alike.
fn put_picture_on_clipboard(png: &[u8], dib: &[u8]) {
    unsafe {
        let hold = |bytes: &[u8]| -> Option<HANDLE> {
            let memory = GlobalAlloc(GMEM_MOVEABLE, bytes.len()).ok()?;
            let to = GlobalLock(memory) as *mut u8;
            if to.is_null() {
                return None;
            }
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), to, bytes.len());
            let _ = GlobalUnlock(memory);
            Some(HANDLE(memory.0))
        };
        if OpenClipboard(None).is_err() {
            return;
        }
        let _ = EmptyClipboard();
        if let Some(h) = hold(dib) {
            let _ = SetClipboardData(8, Some(h)); // the standard picture format
        }
        let named = RegisterClipboardFormatW(windows::core::w!("PNG"));
        if named != 0 {
            if let Some(h) = hold(png) {
                let _ = SetClipboardData(named, Some(h));
            }
        }
        let _ = CloseClipboard();
    }
}

/// Cuts a box out of a picture, and puts it on the clipboard as a picture. Gives its size.
pub fn copy_box_as_picture(png: &[u8], region: (u32, u32, u32, u32)) -> Result<(u32, u32), String> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
    let bad = |_| "The picture could not be copied.".to_string();
    let bitmap = decode_region(png, region)?;
    let flat = SoftwareBitmap::ConvertWithAlpha(&bitmap, BitmapPixelFormat::Bgra8, BitmapAlphaMode::Ignore).map_err(bad)?;
    let stream = InMemoryRandomAccessStream::new().map_err(bad)?;
    let random: IRandomAccessStream = stream.cast().map_err(bad)?;
    let encoder = BitmapEncoder::PngEncoderId().and_then(|id| BitmapEncoder::CreateAsync(id, &random)).and_then(|o| o.join()).map_err(bad)?;
    encoder.SetSoftwareBitmap(&flat).map_err(bad)?;
    encoder.FlushAsync().and_then(|o| o.join()).map_err(bad)?;
    let size = stream.Size().map_err(bad)? as u32;
    let reader = stream.GetInputStreamAt(0).and_then(|s| DataReader::CreateDataReader(&s)).map_err(bad)?;
    reader.LoadAsync(size).and_then(|o| o.join()).map_err(bad)?;
    let mut encoded = vec![0u8; size as usize];
    reader.ReadBytes(&mut encoded).map_err(bad)?;
    let (width, height) = (flat.PixelWidth().map_err(bad)? as u32, flat.PixelHeight().map_err(bad)? as u32);
    let buffer = flat.LockBuffer(BitmapBufferAccessMode::Read).map_err(bad)?;
    let plane = buffer.GetPlaneDescription(0).map_err(bad)?;
    let reference = buffer.CreateReference().map_err(bad)?;
    let access: IMemoryBufferByteAccess = reference.cast().map_err(bad)?;
    let (mut data, mut length) = (std::ptr::null_mut(), 0u32);
    let dib = unsafe {
        access.GetBuffer(&mut data, &mut length).map_err(bad)?;
        if data.is_null() {
            return Err("The picture could not be copied.".into());
        }
        let bytes = std::slice::from_raw_parts(data, length as usize);
        let start = plane.StartIndex.max(0) as usize;
        let stride = plane.Stride.max(0) as usize;
        if start + stride * (height as usize - 1) + width as usize * 4 > bytes.len() {
            return Err("The picture could not be copied.".into());
        }
        dib_of(width, height, &bytes[start..], stride)
    };
    put_picture_on_clipboard(&encoded, &dib);
    Ok((width, height))
}

/// Where each picture search can be opened, and its name on the button. Tried in this order.
pub const LENS_ENGINES: &[(&str, &str, &str)] = &[
    ("google", "Google Lens", "https://lens.google.com/"),
    ("bing", "Bing Visual Search", "https://www.bing.com/visualsearch"),
    ("tineye", "TinEye (exact copies)", "https://tineye.com/"),
    ("yandex", "Yandex Images", "https://yandex.com/images/"),
];

/// Reads the words in a box of a PNG picture, and any QR code in it (only the QR code when
/// `qr_only`, which is much quicker). Blocks, so it runs on a thread of its own.
///
/// The words are read as they are first. When that gives little, or the writing is small, the
/// picture is read again bigger; and when still little, in each other language Windows has.
pub fn recognise(png: &[u8], (x, y, w, h): (u32, u32, u32, u32), qr_only: bool) -> Result<Seen, String> {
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
    let bitmap = decode_region(png, (x, y, w, h))?;
    let qr = grays(&bitmap).ok().and_then(|(g, w, h)| crate::qr::read(&g, w, h));
    if qr_only {
        return Ok(Seen { qr, ..Seen::default() });
    }
    let mut lines = read_best(&engine, &bitmap);
    let mut lang = None;
    // The recogniser is at its best on letters about 40 pixels high, and the writing of a page is
    // about half that (twice as bad on 20: "anywhere" came back "anpvhere"). So anything smaller
    // than that is read again bigger, and the bigger reading is kept unless it finds clearly less.
    let tall = typical_height(&lines);
    if solid(&joined(&lines)) < 8 || (tall > 0.0 && tall < 28.0) {
        let factor: u32 = if tall > 0.0 { (40.0 / tall).round().clamp(2.0, 4.0) as u32 } else { 2 };
        let (bw, bh) = (w * factor, h * factor);
        if bw <= limit && bh <= limit && u64::from(bw) * u64::from(bh) <= 16_000_000 {
            if let Ok(big) = enlarged(&bitmap, factor) {
                let again = read_best(&engine, &big);
                let (before, after) = (solid(&joined(&lines)), solid(&joined(&again)));
                if after > 0 && after * 10 >= before * 8 {
                    let k = f64::from(factor);
                    lines = again.into_iter().map(|(t, at)| (t, [at[0] / k, at[1] / k, at[2] / k, at[3] / k])).collect();
                }
            }
        }
    }
    // Still little: the writing may be in another language than the first one Windows has for you.
    if solid(&joined(&lines)) < 8 {
        let first = engine.RecognizerLanguage().and_then(|l| l.LanguageTag()).map(|t| t.to_string()).unwrap_or_default();
        if let Ok(others) = OcrEngine::AvailableRecognizerLanguages() {
            for language in others.into_iter().filter(|l| l.LanguageTag().map(|t| t.to_string()).unwrap_or_default() != first).take(5) {
                let Ok(other) = OcrEngine::TryCreateFromLanguage(&language) else { continue };
                let again = read_best(&other, &bitmap);
                if solid(&joined(&again)) > solid(&joined(&lines)) {
                    lines = again;
                    lang = language.DisplayName().ok().map(|n| n.to_string());
                }
            }
        }
    }
    let text = joined(&lines);
    if let Some((full_w, full_h)) = png_size(png) {
        for (_, at) in &mut lines {
            *at = [(f64::from(x) + at[0]) / f64::from(full_w), (f64::from(y) + at[1]) / f64::from(full_h), at[2] / f64::from(full_w), at[3] / f64::from(full_h)];
        }
    }
    Ok(Seen { text, lines, qr, lang })
}
impl App {
    /// The shortcut, the menu item: take a picture of the page and let you pick.
    pub(crate) fn start_ocr(&mut self) {
        if self.mode != Mode::None {
            self.hide_overlay(false);
        }
        let Some(t) = self.active_tab() else { return };
        if t.asleep || pages::is_internal(&t.url) && !t.url.starts_with(crate::NEWTAB) && !t.url.starts_with(crate::TASKS) && !t.url.starts_with("https://thoren.player") {
            self.notice("info", "Screenshot to text", "Open a website or a picture first, then use Screenshot to text.");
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

    pub(crate) fn ocr_rect(&mut self, answer: &str) {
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
        let languages: Vec<Value> = crate::pagemenu::LANGUAGES.iter().map(|(c, n)| json!([c, n])).collect();
        let mut o = json!({"v": self.ocr_version, "mode": self.ocr_now, "languages": languages, "to": self.settings.s("translate_to"), "tor": crate::tor::is_window()});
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
        let (proxy, version, qr_only) = (self.proxy.clone(), self.ocr_version, self.ocr_now == "qr");
        std::thread::spawn(move || {
            let _ = proxy.send_event(Ev::OcrDone(version, recognise(&png, region, qr_only)));
        });
    }

    /// A box was drawn: `x y w h` in the overlay's pixels, with the overlay's size.
    pub(crate) fn ocr_pick(&mut self, v: &Value) {
        let n = |k: &str| v.get(k).and_then(Value::as_f64).unwrap_or(0.0);
        let Some(png) = self.ocr_png.clone() else { return };
        let region = png_size(&png).and_then(|size| map_region((n("x"), n("y"), n("w"), n("h")), (n("vw"), n("vh")), size));
        match region {
            // Thoren Lens: the box becomes a picture on the clipboard, and nothing is read.
            Some(region) if self.ocr_now == "lens" => {
                let (proxy, version) = (self.proxy.clone(), self.ocr_version);
                std::thread::spawn(move || {
                    let _ = proxy.send_event(Ev::OcrLens(version, copy_box_as_picture(&png, region)));
                });
            }
            Some(region) => self.ocr_read(png, region),
            None => self.finish_ocr(),
        }
    }

    /// The picture is on the clipboard: the panel offers the picture searches.
    pub(crate) fn ocr_lens_ready(&mut self, version: u32, result: Result<(u32, u32), String>) {
        if self.mode != Mode::Ocr || version != self.ocr_version {
            return;
        }
        match result {
            Ok((w, h)) => {
                let engines: Vec<Value> = LENS_ENGINES.iter().map(|(id, name, _)| json!([id, name])).collect();
                if let Some(overlay) = &self.overlay {
                    let _ = overlay.evaluate_script(&format!("ocrLens({})", json!({"w": w, "h": h, "engines": engines})));
                    let _ = overlay.focus();
                }
            }
            Err(why) => {
                self.finish_ocr();
                self.ask_bar("Could not copy the picture", &why, &[("ocr-again", "Try again"), ("close", "OK")]);
            }
        }
    }

    /// Thoren Lens opened a search page: once it has loaded, press Ctrl+V in it. This is the same
    /// as pressing the keys yourself, and it is only done after you chose that search.
    pub(crate) fn ocr_paste(&mut self, tab: u32) {
        let Some(t) = self.tabs.iter().find(|t| t.id == tab) else { return };
        let Some(core) = t.view.webview() else { return };
        let _ = t.view.focus();
        let ctrl_v = r#"{"type":"keyDown","modifiers":2,"key":"v","code":"KeyV","windowsVirtualKeyCode":86,"commands":["paste"]}"#;
        let up = r#"{"type":"keyUp","modifiers":2,"key":"v","code":"KeyV","windowsVirtualKeyCode":86}"#;
        unsafe {
            for message in [ctrl_v, up] {
                let _ = core.CallDevToolsProtocolMethod(&HSTRING::from("Input.dispatchKeyEvent"), &HSTRING::from(message), None::<&ICoreWebView2CallDevToolsProtocolMethodCompletedHandler>);
            }
        }
    }

    pub(crate) fn ocr_done(&mut self, version: u32, result: Result<Seen, String>) {
        // Closed with Escape in the meantime, or an older box.
        if self.mode != Mode::Ocr || version != self.ocr_version {
            return;
        }
        match result {
            // A code and hardly any writing: the code is what was picked.
            Ok(Seen { qr: Some(code), text, .. }) if self.ocr_now == "qr" || solid(&text) < 20 => {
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
                let mut o = json!({"lines": lines, "language": language});
                // Translate mode: the panel translates at once, over the picture.
                if self.ocr_now == "translate" {
                    o["auto"] = json!("translate");
                }
                if let Some(read_as) = &seen.lang {
                    o["lang"] = json!(read_as);
                }
                // A code is in the box as well as writing: the panel offers to check it.
                if let Some(code) = seen.qr {
                    self.qr_text = code;
                    o["qr"] = json!(true);
                }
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
        // An address, with or without its "https://".
        let address = if crate::store::is_web_url(&code) { Some(code.clone()) } else { crate::qr::as_address(&code) };
        if let Some(address) = address.filter(|a| !pages::is_internal(a)) {
            let tab = self.active;
            self.check_link(tab, &json!({"url": address, "asked": true, "qr": true}));
            return;
        }
        // Anything else is explained, never opened or joined.
        let said = crate::qr::describe(&code);
        let copies: Vec<(String, String)> = said.copies.into_iter().take(2).collect();
        let mut buttons: Vec<(String, String)> = copies.iter().enumerate().map(|(i, (label, _))| (if i == 0 { "qr-copy".to_string() } else { format!("qr-copy-{i}") }, label.clone())).collect();
        buttons.push(("close".into(), "Close".into()));
        self.qr_copies = copies.into_iter().map(|c| c.1).collect();
        let buttons: Vec<(&str, &str)> = buttons.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
        self.ask_bar(&said.title, &said.text, &buttons);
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
            // The language to translate into, chosen on the bar.
            "ocr-lang" => {
                let code = v.get("code").and_then(Value::as_str).unwrap_or("");
                if crate::pagemenu::LANGUAGE_CODES.contains(&code) {
                    self.change_setting("translate_to", &json!(code));
                    self.settings.save();
                }
            }
            // A picture search was chosen: open it, and paste the picture in once it has loaded.
            "ocr-lens" => {
                let id = v.get("engine").and_then(Value::as_str).unwrap_or("");
                let Some((_, _, address)) = LENS_ENGINES.iter().find(|(e, _, _)| *e == id) else { return };
                let private = self.active_tab().is_some_and(|t| t.private);
                self.finish_ocr();
                self.open_tab(address, private);
                let (tab, proxy) = (self.active, self.proxy.clone());
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_millis(3500));
                    let _ = proxy.send_event(Ev::OcrPaste(tab));
                });
            }
            // The panel found a code beside the writing, and was asked to check it.
            "ocr-qr" => {
                let code = std::mem::take(&mut self.qr_text);
                self.finish_ocr();
                if !code.is_empty() {
                    self.qr_found(code);
                }
            }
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
            // The words would go to a translation service, which a Tor window never does.
            let _ = self.proxy.send_event(Ev::OcrTranslated(self.ocr_version, Err("Translating sends the words to a translation service, so it is off in a Tor window.".into())));
            return;
        }
        let (lines, to) = (self.ocr_lines.clone(), crate::translate::service_code(self.settings.s("translate_to")).to_string());
        let (proxy, version) = (self.proxy.clone(), self.ocr_version);
        std::thread::spawn(move || {
            let agent = ureq::AgentBuilder::new().timeout(std::time::Duration::from_secs(12)).user_agent("ThorenBrowser").build();
            let (mut used, mut changed, mut why) = (0usize, 0usize, "Nothing to translate: it may already be in that language, or the service did not answer. Try another language below.");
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
        let seen = recognise(&png, (0, 0, w, h), false).unwrap();
        println!("LANGUAGE: {:?}", seen.lang);
        let text = seen.qr.clone().unwrap_or_else(|| seen.text.clone());
        if let Some(qr) = &seen.qr {
            println!("QR: {qr}");
        }
        for (line, at) in &seen.lines {
            println!("{at:?} {line}");
        }
        println!("READ: {text}");
        assert!(!text.is_empty());
    }
}