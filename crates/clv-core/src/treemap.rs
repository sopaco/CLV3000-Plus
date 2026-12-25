//! Squarified treemap layout for the space-analysis graphic view.
//!
//! Pure geometry: sizes in, rectangles out, no UI or file-system access, so
//! the layout can be unit-tested without a window. The view feeds the current
//! folder's direct children and paints the result on a single canvas.

/// One laid-out rectangle, in logical pixels relative to the canvas origin.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct TreemapRect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl TreemapRect {
    pub fn area(self) -> f32 {
        self.w.max(0.) * self.h.max(0.)
    }
}

/// Lay out `weights` (one per tile, in input order) over a `width` × `height`
/// canvas with the squarified treemap algorithm.
///
/// Zero weights are treated as one unit so a caller that forgets to floor them
/// still gets a visible tile instead of a division by zero. Degenerate can-
/// vases and empty input produce no rectangles.
pub fn squarify(weights: &[u64], width: f32, height: f32) -> Vec<TreemapRect> {
    if weights.is_empty()
        || !width.is_finite()
        || !height.is_finite()
        || width <= 0.
        || height <= 0.
    {
        return Vec::new();
    }
    let units: Vec<f64> = weights.iter().map(|&w| w.max(1) as f64).collect();
    let total: f64 = units.iter().sum();
    let mut rects = vec![TreemapRect::default(); units.len()];
    if total <= 0. {
        return rects;
    }
    let scale = (width as f64) * (height as f64) / total;
    let areas: Vec<f64> = units.iter().map(|w| w * scale).collect();
    let mut free = FreeRect {
        x: 0.,
        y: 0.,
        w: width as f64,
        h: height as f64,
    };

    let mut start = 0;
    while start < areas.len() {
        let side = free.w.min(free.h);
        if side <= 0. {
            break;
        }
        // Grow the row while it improves (lowers) the worst aspect ratio.
        let mut end = start + 1;
        let mut sum = areas[start];
        let mut max = areas[start];
        let mut min = areas[start];
        let mut best = worst_ratio(sum, side, max, min);
        while end < areas.len() {
            let next = areas[end];
            let next_sum = sum + next;
            let next_max = max.max(next);
            let next_min = min.min(next);
            let ratio = worst_ratio(next_sum, side, next_max, next_min);
            if ratio > best {
                break;
            }
            sum = next_sum;
            max = next_max;
            min = next_min;
            best = ratio;
            end += 1;
        }

        if free.w >= free.h {
            // Vertical strip along the free rect's left edge.
            let strip = (sum / free.h).min(free.w).max(0.);
            let mut y = free.y;
            for (offset, area) in areas[start..end].iter().enumerate() {
                let last = offset + 1 == end - start;
                let h = if last {
                    (free.y + free.h - y).max(0.)
                } else {
                    area / strip
                };
                rects[start + offset] = TreemapRect {
                    x: free.x as f32,
                    y: y as f32,
                    w: strip as f32,
                    h: h as f32,
                };
                y += h;
            }
            free.x += strip;
            free.w = (free.w - strip).max(0.);
        } else {
            // Horizontal strip along the free rect's top edge.
            let strip = (sum / free.w).min(free.h).max(0.);
            let mut x = free.x;
            for (offset, area) in areas[start..end].iter().enumerate() {
                let last = offset + 1 == end - start;
                let w = if last {
                    (free.x + free.w - x).max(0.)
                } else {
                    area / strip
                };
                rects[start + offset] = TreemapRect {
                    x: x as f32,
                    y: free.y as f32,
                    w: w as f32,
                    h: strip as f32,
                };
                x += w;
            }
            free.y += strip;
            free.h = (free.h - strip).max(0.);
        }
        start = end;
    }
    rects
}

/// Worst width/height ratio of a row whose areas sum to `sum`; `side` is the
/// free rect's short side. Lower is squarer.
fn worst_ratio(sum: f64, side: f64, max: f64, min: f64) -> f64 {
    if sum <= 0. || side <= 0. || min <= 0. {
        return f64::INFINITY;
    }
    let s2 = sum * sum;
    let side2 = side * side;
    (side2 * max / s2).max(s2 / (side2 * min))
}

struct FreeRect {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_close(actual: f32, expected: f32, tolerance: f32) {
        assert!(
            (actual - expected).abs() <= tolerance,
            "expected {expected} ± {tolerance}, got {actual}"
        );
    }

    #[test]
    fn one_tile_fills_the_canvas() {
        let rects = squarify(&[10], 400., 300.);
        assert_eq!(rects.len(), 1);
        assert_close(rects[0].x, 0., 0.001);
        assert_close(rects[0].y, 0., 0.001);
        assert_close(rects[0].w, 400., 0.001);
        assert_close(rects[0].h, 300., 0.001);
    }

    #[test]
    fn areas_follow_weights_in_input_order() {
        let rects = squarify(&[60, 30, 10], 400., 300.);
        assert_eq!(rects.len(), 3);
        let canvas = 400. * 300.;
        for (rect, weight) in rects.iter().zip([60., 30., 10.]) {
            assert_close(rect.area() / canvas, weight / 100., 0.01);
        }
    }

    #[test]
    fn tiles_stay_inside_the_canvas_and_cover_it() {
        let weights = [900, 400, 300, 200, 80, 40, 20, 9, 4, 1];
        let rects = squarify(&weights, 517., 331.);
        let mut covered = 0.;
        for rect in &rects {
            assert!(rect.x >= -0.01 && rect.y >= -0.01);
            assert!(rect.x + rect.w <= 517.01);
            assert!(rect.y + rect.h <= 331.01);
            assert!(rect.w >= 0. && rect.h >= 0.);
            covered += rect.area();
        }
        assert_close(covered, 517. * 331., 1.);
    }

    #[test]
    fn a_narrow_canvas_still_fits_every_tile() {
        let rects = squarify(&[5, 5, 5], 40., 900.);
        assert_eq!(rects.len(), 3);
        for rect in &rects {
            assert!(rect.x + rect.w <= 40.01);
            assert!(rect.y + rect.h <= 900.01);
        }
    }

    #[test]
    fn zero_weights_get_a_visible_share_not_an_empty_rect() {
        let rects = squarify(&[0, 100], 200., 100.);
        assert_eq!(rects.len(), 2);
        assert!(rects[0].area() > 0.);
        assert!(rects[1].area() > 0.);
    }

    #[test]
    fn degenerate_canvas_or_empty_input_produces_nothing() {
        assert!(squarify(&[], 100., 100.).is_empty());
        assert!(squarify(&[1, 2], 0., 100.).is_empty());
        assert!(squarify(&[1, 2], 100., -1.).is_empty());
        assert!(squarify(&[1, 2], f32::NAN, 100.).is_empty());
    }
}
