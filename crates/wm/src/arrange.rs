//! "Arrange windows" (desktop right-click menu): tile every window on the
//! desktop into a grid, without ever making one smaller than its minimum
//! (blueprint, "Windows must never collapse", rule 4).

use crate::geometry::{Rect, Size};

/// Space between arranged windows and around the edge.
pub const GAP: i32 = 8;
/// How far each window moves in a cascade.
const CASCADE: i32 = 32;

/// Where `n` windows with these minimum sizes go in `area`: a grid with as
/// many columns as fit (fewest wasted cells first), or, if even one column
/// would break a minimum, a cascade of overlapping windows.
pub fn arrangement(mins: &[Size], area: Rect, gap: i32) -> Vec<Rect> {
    let n = mins.len() as i32;
    if n == 0 {
        return Vec::new();
    }
    let need_w = mins.iter().map(|m| m.w).max().unwrap_or(0);
    let need_h = mins.iter().map(|m| m.h).max().unwrap_or(0);
    // Start near a square grid, then try fewer columns (taller cells).
    let start = (f64::from(n).sqrt().ceil() as i32).max(1);
    for cols in (1..=start.min(n)).rev() {
        let rows = (n + cols - 1) / cols;
        let cell_h = (area.h - gap * (rows + 1)) / rows;
        if cell_h < need_h {
            continue;
        }
        // Every row, including a shorter last row, must fit its widths.
        let mut cells = Vec::with_capacity(n as usize);
        let mut fits = true;
        for row in 0..rows {
            let in_row = (n - row * cols).min(cols);
            let cell_w = (area.w - gap * (in_row + 1)) / in_row;
            if cell_w < need_w {
                fits = false;
                break;
            }
            for col in 0..in_row {
                cells.push(Rect::new(
                    area.x + gap + col * (cell_w + gap),
                    area.y + gap + row * (cell_h + gap),
                    cell_w,
                    cell_h,
                ));
            }
        }
        if fits {
            return cells;
        }
    }
    cascade(mins, area)
}

/// Overlapping windows, each at least its minimum, moving down and right,
/// starting again at the top when they would leave the area.
fn cascade(mins: &[Size], area: Rect) -> Vec<Rect> {
    let mut step = 0;
    mins.iter()
        .map(|min| {
            let w = min.w.max(area.w * 3 / 5).min(area.w.max(min.w));
            let h = min.h.max(area.h * 3 / 5).min(area.h.max(min.h));
            let mut x = area.x + step * CASCADE;
            let mut y = area.y + step * CASCADE;
            if x + w > area.right() || y + h > area.bottom() {
                step = 0;
                x = area.x;
                y = area.y;
            }
            step += 1;
            Rect::new(x, y, w, h)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const AREA: Rect = Rect::new(0, 32, 1366, 736);

    fn mins(n: usize, w: i32, h: i32) -> Vec<Size> {
        vec![Size::new(w, h); n]
    }

    fn check(cells: &[Rect], mins: &[Size]) {
        assert_eq!(cells.len(), mins.len());
        for (cell, min) in cells.iter().zip(mins) {
            assert!(cell.w >= min.w && cell.h >= min.h, "{cell:?} below {min:?}");
        }
    }

    fn inside(cells: &[Rect]) {
        for c in cells {
            assert!(AREA.contains_rect(*c), "{c:?} leaves the area");
        }
    }

    #[test]
    fn grids_for_common_counts() {
        for n in [1, 2, 3, 4, 7] {
            let m = mins(n, 240, 140);
            let cells = arrangement(&m, AREA, GAP);
            check(&cells, &m);
            inside(&cells);
            // No two cells overlap.
            for (i, a) in cells.iter().enumerate() {
                for b in &cells[i + 1..] {
                    let apart = a.right() <= b.x
                        || b.right() <= a.x
                        || a.bottom() <= b.y
                        || b.bottom() <= a.y;
                    assert!(apart, "{a:?} overlaps {b:?}");
                }
            }
        }
        // Two windows side by side, each about half the width.
        let two = arrangement(&mins(2, 240, 140), AREA, GAP);
        assert_eq!(two[0].y, two[1].y);
        assert!(two[0].w > 600);
    }

    #[test]
    fn wide_minimums_use_fewer_columns() {
        // 700 px minimum width: two cannot sit side by side on 1366.
        let m = mins(2, 700, 140);
        let cells = arrangement(&m, AREA, GAP);
        check(&cells, &m);
        inside(&cells);
        assert_eq!(cells[0].x, cells[1].x, "stacked in one column");
    }

    #[test]
    fn minimums_too_big_for_any_grid_cascade() {
        let m = mins(3, 900, 600);
        let cells = arrangement(&m, AREA, GAP);
        check(&cells, &m);
        inside(&cells);
        assert!(cells[1].x > cells[0].x && cells[1].y > cells[0].y);
    }

    #[test]
    fn nothing_to_arrange() {
        assert!(arrangement(&[], AREA, GAP).is_empty());
    }
}
