//! Where the popups that hang from the toolbar go. One rule for all of them, so each keeps the same
//! gap from the address bar row, wherever that row is, and from the sides of the window.

use crate::{frame::Row, App};

/// The space between a popup and the address bar row, and between a popup and the window's side.
pub(crate) const GAP: f64 = 8.0;

/// How wide a toolbar menu is. The extensions panel is wider.
pub(crate) const MENU_WIDTH: f64 = 244.0;

impl App {
    /// The line popups hang from, in window coordinates, and whether they open upward from it.
    pub(crate) fn hang_line(&self) -> (f64, bool) {
        if self.fullscreen {
            return (GAP, false);
        }
        let (e, rows) = (self.edge(), self.rows());
        match rows.span(Row::Bar, self.size().1 - 2.0 * e) {
            Some((y, _)) if rows.at_bottom(Row::Bar) => (e + y - GAP, true),
            Some((y, tall)) => (e + y + tall + GAP, false),
            None => (e + rows.top_h() + GAP, false),
        }
    }

    /// The room a popup has between the line it hangs from and the far edge of the window.
    pub(crate) fn hang_room(&self) -> f64 {
        let (line, up) = self.hang_line();
        if up { line - GAP } else { self.size().1 - line - GAP }
    }

    /// The left edge of a popup `width` wide whose right side lines up with `right` (window
    /// coordinates), kept the same gap inside the window.
    pub(crate) fn hang_x(&self, right: f64, width: f64) -> f64 {
        (right - width).min(self.size().0 - width - GAP).max(GAP)
    }

    /// A button's right edge in window coordinates, from what the toolbar page said. Without one (a
    /// key press), the window's own corner.
    pub(crate) fn button_right(&self, said: f64) -> f64 {
        if said > 0.0 { self.edge() + said } else { self.size().0 - GAP }
    }

    /// Makes the next popup hang from the address bar row, and says at which height.
    pub(crate) fn hang(&mut self) -> f64 {
        let (line, up) = self.hang_line();
        self.hang_up = up;
        self.hung = Some(self.hang_room());
        line
    }
}
