//! Pane geometry: n = 1..=3 side-by-side columns, n = 4 is a 2x2 grid, and two panes may also
//! sit one above the other.
//! Splitter positions are fractions of the client size, so resizing the window keeps proportions.

const MIN_FRAC: f32 = 0.05;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Hit {
    Col(usize),
    Row,
}

#[derive(Clone, Debug)]
pub struct Layout {
    pub n: usize,
    /// Vertical splitter positions, ascending, one fewer than the column count.
    cols: Vec<f32>,
    /// Horizontal splitter position (two rows only).
    row: f32,
    /// 1, or 2 for the 2x2 grid and two stacked panes
    rows: usize,
}

impl Layout {
    pub fn new(n: usize) -> Self {
        Self::grid(n, 0)
    }

    /// `rows` 2 only holds for 2 or 4 panes; anything else gets the usual rows for `n`.
    pub fn grid(n: usize, rows: usize) -> Self {
        let n = n.clamp(1, 4);
        let rows = if n == 4 || (n == 2 && rows == 2) { 2 } else { 1 };
        let c = n / rows;
        Self { n, cols: (1..c).map(|k| k as f32 / c as f32).collect(), row: 0.5, rows }
    }

    /// Restores saved splitter positions; falls back to equal sizes when they do not fit `n`.
    pub fn from_parts(n: usize, rows: usize, cols: &[f32], row: f32) -> Self {
        let mut l = Self::grid(n, rows);
        let ordered = cols.windows(2).all(|w| w[1] - w[0] >= MIN_FRAC);
        let inside = cols.iter().all(|c| (MIN_FRAC..=1.0 - MIN_FRAC).contains(c));
        if cols.len() == l.cols.len() && ordered && inside {
            l.cols = cols.to_vec();
        }
        if (MIN_FRAC..=1.0 - MIN_FRAC).contains(&row) {
            l.row = row;
        }
        l
    }

    pub fn cols(&self) -> &[f32] {
        &self.cols
    }

    pub fn row(&self) -> f32 {
        self.row
    }

    pub fn rows(&self) -> usize {
        self.rows
    }

    /// The layout after splitting one more pane off side by side (`vertical`) or one above
    /// the other, and which pane index each old pane moves to; None when it cannot split further.
    pub fn split(&self, vertical: bool) -> Option<(Layout, Vec<usize>)> {
        let (n, rows, moved) = match (vertical, self.n, self.rows) {
            (true, 1, _) => (2, 1, vec![0]),
            (true, 2, 1) => (3, 1, vec![0, 1]),
            // the lower pane goes to the lower left of the grid
            (true, 2, 2) => (4, 2, vec![0, 2]),
            (false, 1, _) => (2, 2, vec![0]),
            (false, 2, 1) => (4, 2, vec![0, 1]),
            _ => return None,
        };
        Some((Self::grid(n, rows), moved))
    }

    /// The nearest pane from pane `i` in direction (dx, dy), among those that overlap it across that direction.
    pub fn neighbor(&self, i: usize, dx: i32, dy: i32) -> Option<usize> {
        let r = self.rects(1000, 1000, 0);
        let (x, y, w, h) = *r.get(i)?;
        let (cx, cy) = (x + w / 2, y + h / 2);
        r.iter()
            .enumerate()
            .filter(|&(j, _)| j != i)
            .filter(|&(_, &(x2, y2, w2, h2))| {
                let (ox, oy) = (x2 + w2 / 2 - cx, y2 + h2 / 2 - cy);
                let across = if dx != 0 { y2 < y + h && y < y2 + h2 } else { x2 < x + w && x < x2 + w2 };
                across && ox * dx + oy * dy > 0
            })
            .min_by_key(|&(_, &(x2, y2, w2, h2))| (x2 + w2 / 2 - cx).abs() + (y2 + h2 / 2 - cy).abs())
            .map(|(j, _)| j)
    }

    /// Pixel spans of each cell along one axis. Fractions apply to the size minus the gaps,
    /// so equal fractions give equal cells.
    fn spans(splits: &[f32], size: i32, gap: i32) -> Vec<(i32, i32)> {
        let avail = (size - gap * splits.len() as i32).max(0) as f32;
        let mut f = vec![0.0];
        f.extend_from_slice(splits);
        f.push(1.0);
        f.windows(2)
            .enumerate()
            .map(|(i, e)| {
                let off = i as i32 * gap;
                ((e[0] * avail).round() as i32 + off, (e[1] * avail).round() as i32 + off)
            })
            .collect()
    }

    /// Centre pixel of splitter k.
    fn splitter_at(f: f32, k: usize, size: i32, gap: i32, count: usize) -> i32 {
        let avail = (size - gap * count as i32).max(0) as f32;
        (f * avail).round() as i32 + k as i32 * gap + gap / 2
    }

    fn frac_at(pos: i32, k: usize, size: i32, gap: i32, count: usize) -> f32 {
        let avail = (size - gap * count as i32).max(1) as f32;
        (pos - k as i32 * gap - gap / 2) as f32 / avail
    }

    /// (x, y, w, h) per pane, row-major.
    pub fn rects(&self, w: i32, h: i32, gap: i32) -> Vec<(i32, i32, i32, i32)> {
        let xs = Self::spans(&self.cols, w, gap);
        let row_splits: &[f32] = if self.rows == 2 { std::slice::from_ref(&self.row) } else { &[] };
        let ys = Self::spans(row_splits, h, gap);
        ys.iter()
            .flat_map(|&(y0, y1)| xs.iter().map(move |&(x0, x1)| (x0, y0, x1 - x0, y1 - y0)))
            .take(self.n)
            .collect()
    }

    pub fn hit(&self, x: i32, y: i32, w: i32, h: i32, gap: i32) -> Option<Hit> {
        let tol = gap / 2 + 2;
        for (k, f) in self.cols.iter().enumerate() {
            if (x - Self::splitter_at(*f, k, w, gap, self.cols.len())).abs() <= tol {
                return Some(Hit::Col(k));
            }
        }
        if self.rows == 2 && (y - Self::splitter_at(self.row, 0, h, gap, 1)).abs() <= tol {
            return Some(Hit::Row);
        }
        None
    }

    pub fn drag(&mut self, hit: Hit, x: i32, y: i32, w: i32, h: i32, gap: i32) {
        match hit {
            Hit::Col(k) => {
                let lo = if k == 0 { 0.0 } else { self.cols[k - 1] } + MIN_FRAC;
                let hi = self.cols.get(k + 1).copied().unwrap_or(1.0) - MIN_FRAC;
                self.cols[k] = Self::frac_at(x, k, w, gap, self.cols.len()).clamp(lo, hi);
            }
            Hit::Row => self.row = Self::frac_at(y, 0, h, gap, 1).clamp(MIN_FRAC, 1.0 - MIN_FRAC),
        }
    }
}

/// Tab strip: (x, width) of each tab. Tabs keep their wanted width while they fit in `avail`,
/// then all shrink by the same ratio.
pub fn tabs(want: &[i32], avail: i32) -> Vec<(i32, i32)> {
    let total: i32 = want.iter().sum();
    let scale = if total > avail && total > 0 { avail.max(0) as f32 / total as f32 } else { 1.0 };
    let mut x = 0;
    want.iter()
        .map(|w| {
            let cw = (*w as f32 * scale) as i32;
            x += cw;
            (x - cw, cw)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tabs_fit_or_shrink() {
        assert_eq!(tabs(&[100, 50], 500), vec![(0, 100), (100, 50)]);
        let t = tabs(&[200, 200, 200], 300);
        assert_eq!(t, vec![(0, 100), (100, 100), (200, 100)]);
        assert!(tabs(&[100], -5).iter().all(|(_, w)| *w == 0));
    }

    #[test]
    fn three_panes_are_equal_thirds() {
        let r = Layout::new(3).rects(1206, 800, 6);
        assert_eq!(r.len(), 3);
        let widths: Vec<i32> = r.iter().map(|c| c.2).collect();
        assert!(widths.iter().all(|&w| (w - widths[0]).abs() <= 1), "{widths:?}");
        assert_eq!(r[1].0 - (r[0].0 + r[0].2), 6, "gap between panes");
        assert_eq!(r[0].0, 0);
        assert_eq!(r[2].0 + r[2].2, 1206);
    }

    #[test]
    fn four_panes_make_a_grid() {
        let r = Layout::new(4).rects(1000, 800, 6);
        assert_eq!(r.len(), 4);
        assert_eq!(r[0].1, r[1].1);
        assert!(r[2].1 > r[0].1 + r[0].3);
        assert_eq!(r[3].0 + r[3].2, 1000);
        assert_eq!(r[3].1 + r[3].3, 800);
    }

    #[test]
    fn from_parts_rejects_bad_saved_values() {
        assert_eq!(Layout::from_parts(3, 0, &[0.2, 0.7], 0.5).cols(), &[0.2, 0.7]);
        assert_eq!(Layout::from_parts(3, 0, &[0.7, 0.2], 0.5).cols(), Layout::new(3).cols());
        assert_eq!(Layout::from_parts(3, 0, &[0.5], 0.5).cols(), Layout::new(3).cols());
        assert_eq!(Layout::from_parts(4, 0, &[0.4], 3.0).row(), 0.5);
        assert_eq!(Layout::from_parts(3, 2, &[], 0.5).rows(), 1, "three panes cannot stack");
    }

    #[test]
    fn split_and_move_between_panes() {
        let (l, _) = Layout::new(1).split(false).unwrap();
        let r = l.rects(1000, 800, 6);
        assert_eq!((r[0].0, r[1].0), (0, 0), "stacked");
        assert!(r[1].1 > r[0].1);
        assert_eq!(l.neighbor(0, 0, 1), Some(1));
        assert_eq!(l.neighbor(0, 1, 0), None);
        let (g, moved) = l.split(true).unwrap();
        assert_eq!((g.n, moved), (4, vec![0, 2]));
        assert!(g.split(true).is_none() && g.split(false).is_none());
        assert_eq!(g.neighbor(0, 1, 0), Some(1));
        assert_eq!(g.neighbor(1, 0, 1), Some(3));
        assert_eq!(g.neighbor(3, -1, 0), Some(2));
        let three = Layout::new(3);
        assert_eq!(three.neighbor(0, 1, 0), Some(1), "nearest, not farthest");
        assert_eq!(three.neighbor(2, -1, 0), Some(1));
        assert!(three.split(true).is_none());
    }

    #[test]
    fn hit_and_drag_keep_order() {
        let mut l = Layout::new(3);
        assert_eq!(l.hit(332, 10, 1000, 800, 6), Some(Hit::Col(0)));
        l.drag(Hit::Col(0), 400, 0, 1000, 800, 6);
        assert_eq!(l.hit(400, 10, 1000, 800, 6), Some(Hit::Col(0)), "splitter follows the cursor");
        assert_eq!(l.hit(500, 10, 1000, 800, 6), None);
        l.drag(Hit::Col(0), 900, 0, 1000, 800, 6); // past the second splitter
        assert!(l.cols[0] < l.cols[1]);
        let mut g = Layout::new(4);
        assert_eq!(g.hit(10, 400, 1000, 800, 6), Some(Hit::Row));
        g.drag(Hit::Row, 0, 5000, 1000, 800, 6);
        assert!(g.row <= 1.0 - MIN_FRAC);
    }
}
