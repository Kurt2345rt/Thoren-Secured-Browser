//! Where the browser's own rows go. The tab strip, the address bar and the bookmarks bar can each
//! sit at the top or the bottom of the window, in either order; the window buttons are always in
//! the top row, on a slim title row of their own when nothing else is up there.
//! The Linux browser builds this file too, so the rows fall the same way on both.

#[cfg(windows)]
use windows::Win32::Graphics::Gdi::{CombineRgn, CreateRectRgn, DeleteObject, SetWindowRgn, RGN_OR};
#[cfg(windows)]
use thoren_engine::{WebView};

/// The slim row that holds the window buttons when no other row is at the top.
pub const TITLE_H: f64 = 32.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Row {
    Title,
    Tabs,
    Bar,
    Marks,
}

impl Row {
    pub fn name(self) -> &'static str {
        match self {
            Row::Title => "title",
            Row::Tabs => "tabs",
            Row::Bar => "bar",
            Row::Marks => "marks",
        }
    }
}

/// What was asked for.
#[derive(Clone, Copy, Debug)]
pub struct Wish {
    /// The tabs are down a side, so there is no tab strip.
    pub vertical: bool,
    pub tabs_bottom: bool,
    pub bar_bottom: bool,
    /// The address bar is at the window's edge, with the tabs on the page side of it.
    pub bar_edge: bool,
    /// The bookmarks bar: None when hidden, Some(None) beside the address bar, Some(Some(bottom))
    /// at the top or bottom by itself.
    pub marks: Option<Option<bool>>,
    pub tabs_h: f64,
    pub bar_h: f64,
    pub marks_h: f64,
}

/// The rows as they are laid out, each list from the top of the window downwards.
#[derive(Clone, Debug, PartialEq)]
pub struct Frame {
    pub top: Vec<(Row, f64)>,
    pub bottom: Vec<(Row, f64)>,
}

pub fn frame(w: &Wish) -> Frame {
    let strip = !w.vertical;
    let mut top = Vec::new();
    if strip && !w.tabs_bottom {
        top.push((Row::Tabs, w.tabs_h));
    }
    if !w.bar_bottom {
        top.push((Row::Bar, w.bar_h));
    }
    let mut bottom = Vec::new();
    if w.bar_bottom {
        bottom.push((Row::Bar, w.bar_h));
    }
    if strip && w.tabs_bottom {
        bottom.push((Row::Tabs, w.tabs_h));
    }
    // "At the edge": the address bar above the tabs at the top, below them at the bottom.
    if w.bar_edge {
        if top.len() == 2 {
            top.swap(0, 1);
        }
        if bottom.len() == 2 {
            bottom.swap(0, 1);
        }
    }
    let marks = |list: &[(Row, f64)], at: usize| list.iter().position(|r| r.0 == Row::Bar).map_or(at, |i| i);
    match w.marks {
        // Beside the address bar, on the page's side of it.
        Some(None) if !w.bar_bottom => {
            let at = marks(&top, top.len());
            top.insert((at + 1).min(top.len()), (Row::Marks, w.marks_h));
        }
        Some(None) => {
            let at = marks(&bottom, 0);
            bottom.insert(at, (Row::Marks, w.marks_h));
        }
        Some(Some(false)) => top.push((Row::Marks, w.marks_h)),
        Some(Some(true)) => bottom.insert(0, (Row::Marks, w.marks_h)),
        None => {}
    }
    if !top.iter().any(|r| matches!(r.0, Row::Tabs | Row::Bar)) {
        top.insert(0, (Row::Title, TITLE_H));
    }
    Frame { top, bottom }
}

impl Frame {
    pub fn top_h(&self) -> f64 {
        self.top.iter().map(|r| r.1).sum()
    }

    pub fn bottom_h(&self) -> f64 {
        self.bottom.iter().map(|r| r.1).sum()
    }

    /// The row that holds the window buttons: the one at the very top.
    pub fn buttons(&self) -> Row {
        self.top.first().map_or(Row::Title, |r| r.0)
    }

    /// Everything at the top in the usual order, which the toolbar page draws as it always has.
    pub fn classic(&self) -> bool {
        let order: Vec<Row> = self.top.iter().map(|r| r.0).collect();
        self.bottom.is_empty() && matches!(order.as_slice(), [Row::Tabs, Row::Bar] | [Row::Tabs, Row::Bar, Row::Marks] | [Row::Bar] | [Row::Bar, Row::Marks])
    }

    /// Where a row is, from the top of a window `height` tall: its start and its height.
    pub fn span(&self, row: Row, height: f64) -> Option<(f64, f64)> {
        let mut y = 0.0;
        for &(r, h) in &self.top {
            if r == row {
                return Some((y, h));
            }
            y += h;
        }
        let mut y = height - self.bottom_h();
        for &(r, h) in &self.bottom {
            if r == row {
                return Some((y, h));
            }
            y += h;
        }
        None
    }

    pub fn at_bottom(&self, row: Row) -> bool {
        self.bottom.iter().any(|r| r.0 == row)
    }

    /// Tabs at the very bottom of the window hang from the row above, not stand on the one below.
    pub fn flipped(&self) -> bool {
        self.bottom.last().is_some_and(|r| r.0 == Row::Tabs)
    }
}

/// Cuts the toolbar page's window to its rows: the top and bottom pixels of a window `width` by
/// `height`, given as [width, height, top, bottom]. None gives the whole window back.
#[cfg(windows)]
pub fn clip(view: &WebView, rows: Option<[i32; 4]>) {
    unsafe {
        let h = view.window();
        if h.is_invalid() {
            return;
        }
        let region = rows.map(|[width, height, top, bottom]| {
            let region = CreateRectRgn(0, 0, width, top);
            let low = CreateRectRgn(0, height - bottom, width, height);
            CombineRgn(Some(region), Some(region), Some(low), RGN_OR);
            let _ = DeleteObject(low.into());
            region
        });
        // The window owns the region from now on.
        SetWindowRgn(h, region, true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WISH: Wish = Wish { vertical: false, tabs_bottom: false, bar_bottom: false, bar_edge: false, marks: Some(None), tabs_h: 40.0, bar_h: 44.0, marks_h: 32.0 };

    fn names(rows: &[(Row, f64)]) -> String {
        rows.iter().map(|r| r.0.name()).collect::<Vec<_>>().join(" ")
    }

    fn laid(w: Wish) -> (String, String) {
        let f = frame(&w);
        (names(&f.top), names(&f.bottom))
    }

    #[test]
    fn the_usual_order_is_classic() {
        let f = frame(&WISH);
        assert_eq!((names(&f.top), f.top_h(), f.bottom_h()), ("tabs bar marks".into(), 116.0, 0.0));
        assert!(f.classic() && f.buttons() == Row::Tabs);
        assert!(frame(&Wish { vertical: true, ..WISH }).classic());
        assert!(frame(&Wish { marks: None, ..WISH }).classic());
    }

    #[test]
    fn rows_move_to_the_bottom_and_the_buttons_stay_at_the_top() {
        assert_eq!(laid(Wish { bar_bottom: true, ..WISH }), ("tabs".into(), "marks bar".into()));
        assert_eq!(laid(Wish { tabs_bottom: true, ..WISH }), ("bar marks".into(), "tabs".into()));
        assert_eq!(laid(Wish { tabs_bottom: true, bar_bottom: true, ..WISH }), ("title".into(), "marks bar tabs".into()));
        assert_eq!(laid(Wish { vertical: true, bar_bottom: true, ..WISH }), ("title".into(), "marks bar".into()));
        let both = frame(&Wish { tabs_bottom: true, bar_bottom: true, ..WISH });
        assert!(both.buttons() == Row::Title && both.flipped() && !both.classic());
        assert_eq!(both.span(Row::Tabs, 1000.0), Some((960.0, 40.0)));
        assert_eq!(both.span(Row::Bar, 1000.0), Some((916.0, 44.0)));
        assert_eq!(both.span(Row::Title, 1000.0), Some((0.0, 32.0)));
    }

    #[test]
    fn the_address_bar_can_take_the_edge_and_the_bookmarks_go_their_own_way() {
        assert_eq!(laid(Wish { bar_edge: true, ..WISH }), ("bar marks tabs".into(), "".into()));
        assert!(!frame(&Wish { bar_edge: true, ..WISH }).classic());
        let low = frame(&Wish { tabs_bottom: true, bar_bottom: true, bar_edge: true, ..WISH });
        assert_eq!(names(&low.bottom), "tabs marks bar"); // the bookmarks stay with the address bar
        assert!(!low.flipped());
        assert_eq!(laid(Wish { marks: Some(Some(true)), ..WISH }), ("tabs bar".into(), "marks".into()));
        assert_eq!(laid(Wish { bar_bottom: true, marks: Some(Some(false)), ..WISH }), ("tabs marks".into(), "bar".into()));
        assert_eq!(laid(Wish { vertical: true, bar_bottom: true, marks: Some(Some(false)), ..WISH }), ("title marks".into(), "bar".into()));
    }
}
