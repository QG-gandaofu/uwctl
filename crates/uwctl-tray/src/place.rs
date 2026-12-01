//! Geometry of the popup: where the panel goes when it opens.

/// A rectangle in screen points.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

/// The top-left corner of a panel of `size` opened at `cursor`, inside
/// `work_area`: to the lower right of the pointer like a context menu, and
/// flipped to the other side of the pointer wherever that would leave the
/// work area (a click on the tray at the bottom edge opens it upwards).
#[must_use]
pub fn panel_origin(cursor: (f64, f64), size: (f64, f64), work_area: Rect) -> (f64, f64) {
    const GAP: f64 = 12.0;
    let right = work_area.x + work_area.w;
    let bottom = work_area.y + work_area.h;
    let mut x = cursor.0 + GAP;
    let mut y = cursor.1 + GAP;
    if x + size.0 > right {
        x = cursor.0 - size.0 - GAP;
    }
    if y + size.1 > bottom {
        y = cursor.1 - size.1 - GAP;
    }
    // a panel larger than the work area starts at its origin rather than beyond it
    let max_x = (right - size.0).max(work_area.x);
    let max_y = (bottom - size.1).max(work_area.y);
    (x.clamp(work_area.x, max_x), y.clamp(work_area.y, max_y))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: Rect = Rect { x: 0.0, y: 0.0, w: 1920.0, h: 1040.0 };
    const PANEL: (f64, f64) = (300.0, 220.0);

    #[test]
    fn in_the_middle_it_opens_to_the_lower_right() {
        assert_eq!(panel_origin((500.0, 300.0), PANEL, SCREEN), (512.0, 312.0));
    }

    #[test]
    fn a_click_on_the_tray_opens_it_upwards_and_leftwards() {
        // the tray icon sits in the bottom-right corner of the work area
        assert_eq!(panel_origin((1890.0, 1020.0), PANEL, SCREEN), (1890.0 - 300.0 - 12.0, 1020.0 - 220.0 - 12.0));
        assert_eq!(panel_origin((1890.0, 1020.0), PANEL, SCREEN), (1578.0, 788.0));
    }

    #[test]
    fn it_never_leaves_the_work_area() {
        for cursor in [(0.0, 0.0), (1919.0, 1039.0), (1919.0, 0.0), (0.0, 1039.0), (960.0, 520.0), (290.0, 210.0)] {
            let (x, y) = panel_origin(cursor, PANEL, SCREEN);
            assert!((0.0..=SCREEN.w - PANEL.0).contains(&x), "{cursor:?} -> {x}");
            assert!((0.0..=SCREEN.h - PANEL.1).contains(&y), "{cursor:?} -> {y}");
        }
    }

    #[test]
    fn a_work_area_not_starting_at_the_origin_is_respected() {
        let monitor = Rect { x: 1920.0, y: 100.0, w: 1280.0, h: 940.0 };
        let (x, y) = panel_origin((3199.0, 1039.0), PANEL, monitor);
        // flipped to the upper left of the pointer, a gap away from it on both sides
        assert_eq!((x, y), (3199.0 - PANEL.0 - 12.0, 1039.0 - PANEL.1 - 12.0));
        let (x, y) = panel_origin((1920.0, 100.0), PANEL, monitor);
        assert_eq!((x, y), (1920.0 + 12.0, 100.0 + 12.0), "the monitor's own origin counts, not the desktop's");
    }

    #[test]
    fn a_panel_taller_than_the_work_area_starts_at_its_top() {
        let small = Rect { x: 0.0, y: 0.0, w: 300.0, h: 100.0 };
        assert_eq!(panel_origin((150.0, 50.0), (300.0, 220.0), small), (0.0, 0.0));
    }
}
