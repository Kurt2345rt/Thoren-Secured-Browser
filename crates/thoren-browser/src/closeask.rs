//! Pressing X or Alt+F4 asks first, so the browser is not closed by accident. With other windows
//! open, only a window with several tabs asks.

use crate::{App, Mode};

/// Wide enough for "Do not ask again" and both buttons in one row.
const SIZE: (f64, f64) = (430.0, 162.0);

impl App {
    pub(crate) fn ask_close(&mut self) {
        self.ask_leave(false);
    }

    /// The last tab was closed: a new one, or leave Thoren.
    pub(crate) fn ask_last_tab(&mut self) {
        self.ask_leave(true);
    }

    /// "New tab" on that question: the fresh one takes the place of the one being closed.
    pub(crate) fn close_to_new_tab(&mut self) {
        if self.mode != Mode::CloseAsk {
            return;
        }
        self.hide_overlay(false);
        let old = self.tabs.first().filter(|_| self.tabs.len() == 1).map(|t| t.id);
        self.open_tab(crate::NEWTAB, false);
        if let Some(id) = old {
            self.close_tab(id);
        }
    }

    fn ask_leave(&mut self, last: bool) {
        // Asked already and still waiting: pressing again changes nothing.
        if self.mode == Mode::CloseAsk {
            return;
        }
        if !self.settings.b("ask_before_close") || (self.others > 0 && self.tabs.len() <= 1) {
            self.quit();
            return;
        }
        // Closed from the taskbar while minimised: the question must be seen.
        self.window.set_minimized(false);
        let (w, h) = self.size();
        let ask = format!("showClose({}, {last}, {})", self.tabs.len(), self.others > 0);
        self.show_overlay(Mode::CloseAsk, (w - SIZE.0) / 2.0, (h - SIZE.1) / 2.0, SIZE.0, SIZE.1, ask);
        // Closing must still work if the question cannot be shown.
        if self.overlay.is_none() {
            self.quit();
        }
    }

    /// The card says how tall its words and buttons really are: bigger text makes it taller, and a
    /// button must never be cut off.
    pub(crate) fn fit_close(&mut self, wanted: f64) {
        if self.mode != Mode::CloseAsk || self.overlay.is_none() {
            return;
        }
        let (w, h) = self.size();
        let tall = wanted.clamp(SIZE.1, 360.0);
        if (tall - self.overlay_at[3]).abs() < 1.0 {
            return;
        }
        let (x, y) = (((w - SIZE.0) / 2.0).max(0.0), ((h - tall) / 2.0).max(0.0));
        self.overlay_at = [x, y, SIZE.0, tall, w, h];
        self.place_overlay(x, y, SIZE.0, tall);
    }

    /// "Close" on the question.
    pub(crate) fn close_confirmed(&mut self, never: bool) {
        if self.mode != Mode::CloseAsk {
            return;
        }
        self.hide_overlay(false);
        if never {
            self.change_setting("ask_before_close", &serde_json::json!(false));
        }
        self.quit();
    }
}