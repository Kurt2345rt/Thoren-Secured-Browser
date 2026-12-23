//! The address of the link under the mouse, at the bottom-left of its page, as other browsers show
//! it. It is a small window of Thoren's own over the page, so no page can draw it or change it, and
//! clicks go through it.

use crate::{pages, App};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HWND, POINT, RECT, SIZE};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::WindowsAndMessaging::{CreateWindowExW, DestroyWindow, ShowWindow, UpdateLayeredWindow, SW_HIDE, SW_SHOWNOACTIVATE, ULW_OPAQUE, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT, WS_POPUP};

/// The longest address drawn; the rest would not fit on any screen.
const LONGEST: usize = 600;

impl App {
    /// The mouse came onto a link in a tab's page (`url`), or left it (empty).
    pub(crate) fn link_address(&mut self, tab: u32, url: &str) {
        let showing = self.tab_index(tab).is_some()
            && (tab == self.active || self.split_shown().is_some_and(|s| s.left == tab || s.right == tab) || self.glance_shown().is_some_and(|(g, _)| g == tab));
        if url.is_empty() || !showing {
            return self.hide_link();
        }
        if self.bubble.is_none() {
            self.bubble = Bubble::new(crate::hwnd_of(&self.window));
        }
        let Ok(corner) = self.window.inner_position() else { return };
        let scale = self.window.scale_factor();
        let page = self.page_rect(tab);
        let (at, size) = (page.position.to_physical::<i32>(scale), page.size.to_physical::<i32>(scale));
        let theme = self.settings.s("theme");
        if let Some(bubble) = &self.bubble {
            bubble.show(url, (corner.x + at.x, corner.y + at.y + size.height), size.width * 2 / 3, scale, pages::theme_bg(theme), pages::is_light(theme));
        }
    }

    pub(crate) fn hide_link(&mut self) {
        if let Some(bubble) = &self.bubble {
            bubble.hide();
        }
    }
}

pub(crate) struct Bubble {
    window: HWND,
}

fn colour((r, g, b): (u8, u8, u8)) -> COLORREF {
    COLORREF(u32::from(r) | u32::from(g) << 8 | u32::from(b) << 16)
}

/// `of` parts in a hundred of the way from one colour to another.
fn mix(from: (u8, u8, u8), to: (u8, u8, u8), of: u32) -> (u8, u8, u8) {
    let part = |a: u8, b: u8| ((u32::from(a) * (100 - of) + u32::from(b) * of) / 100) as u8;
    (part(from.0, to.0), part(from.1, to.1), part(from.2, to.2))
}

impl Bubble {
    /// A hidden one over the program window `owner`.
    pub fn new(owner: HWND) -> Option<Bubble> {
        let style = WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        let window = unsafe { CreateWindowExW(style, w!("STATIC"), PCWSTR::null(), WS_POPUP, 0, 0, 1, 1, Some(owner), None, None, None) }.ok()?;
        Some(Bubble { window })
    }

    /// Shows `text` with its bottom-left corner at `at` (screen pixels), no wider than `widest`.
    pub fn show(&self, text: &str, at: (i32, i32), widest: i32, scale: f64, background: (u8, u8, u8), light: bool) {
        let px = |n: f64| (n * scale).round() as i32;
        let mut text: Vec<u16> = text.encode_utf16().take(LONGEST).collect();
        let ink = if light { (32, 33, 36) } else { (232, 232, 235) };
        unsafe {
            let dc = CreateCompatibleDC(None);
            let font = CreateFontW(-px(12.0), 0, 0, 0, 400, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, CLEARTYPE_QUALITY, 0, w!("Segoe UI"));
            let old_font = SelectObject(dc, font.into());
            let mut measured = RECT::default();
            DrawTextW(dc, &mut text, &mut measured, DT_CALCRECT | DT_SINGLELINE | DT_NOPREFIX);
            let (pad_x, pad_y) = (px(8.0), px(4.0));
            let size = SIZE { cx: (measured.right + 2 * pad_x).min(widest).max(1), cy: (measured.bottom + 2 * pad_y).max(1) };
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER { biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32, biWidth: size.cx, biHeight: -size.cy, biPlanes: 1, biBitCount: 32, ..Default::default() },
                ..Default::default()
            };
            let mut bits = std::ptr::null_mut();
            if let Ok(bitmap) = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0) {
                let old_bitmap = SelectObject(dc, bitmap.into());
                let all = RECT { left: 0, top: 0, right: size.cx, bottom: size.cy };
                let fill = CreateSolidBrush(colour(background));
                let edge = CreateSolidBrush(colour(mix(background, ink, 24)));
                FillRect(dc, &all, fill);
                FrameRect(dc, &all, edge);
                SetBkMode(dc, TRANSPARENT);
                SetTextColor(dc, colour(ink));
                let mut inner = RECT { left: pad_x, top: 0, right: size.cx - pad_x, bottom: size.cy };
                DrawTextW(dc, &mut text, &mut inner, DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS | DT_NOPREFIX);
                let place = POINT { x: at.0, y: at.1 - size.cy };
                let from = POINT::default();
                let _ = UpdateLayeredWindow(self.window, None, Some(&place), Some(&size), Some(dc), Some(&from), COLORREF(0), None, ULW_OPAQUE);
                let _ = ShowWindow(self.window, SW_SHOWNOACTIVATE);
                SelectObject(dc, old_bitmap);
                let _ = DeleteObject(fill.into());
                let _ = DeleteObject(edge.into());
                let _ = DeleteObject(bitmap.into());
            }
            SelectObject(dc, old_font);
            let _ = DeleteObject(font.into());
            let _ = DeleteDC(dc);
        }
    }

    pub fn hide(&self) {
        unsafe {
            let _ = ShowWindow(self.window, SW_HIDE);
        }
    }
}

impl Drop for Bubble {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.window);
        }
    }
}
