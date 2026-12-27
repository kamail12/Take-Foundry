// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

//! Where a picture lands on the canvas. Used by the compositor and by annotation regions.

use crate::model::{Crop, Fit, Region, Transform};

/// A picture as a flat card in space, seen by a camera straight in front of the canvas.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placed {
    pub cx: f64,
    pub cy: f64,
    pub w: f64,
    pub h: f64,
    pub sin: f64,
    pub cos: f64,
    /// Radians the card leans away: top, right side.
    pub tilt: [f64; 2],
    /// Distance of the camera in pixels.
    pub depth: f64,
}

pub type Matrix = [[f64; 3]; 3];

/// Rectangle of the cropped source on a `cw` x `ch` canvas, in pixels.
pub fn place(cw: f64, ch: f64, sw: f64, sh: f64, crop: &Crop, t: &Transform) -> Placed {
    let (vw, vh) = (sw * (1.0 - crop.left - crop.right), sh * (1.0 - crop.top - crop.bottom));
    let (kx, ky) = (cw / vw, ch / vh);
    let k = t.scale * if t.fit == Fit::Cover { kx.max(ky) } else { kx.min(ky) };
    let (sin, cos) = if t.rotation == 0.0 { (0.0, 1.0) } else { t.rotation.to_radians().sin_cos() };
    let tilt = [t.tilt_x.to_radians(), t.tilt_y.to_radians()];
    Placed { cx: cw * (0.5 + t.x), cy: ch * (0.5 + t.y), w: vw * k, h: vh * k, sin, cos, tilt, depth: 1.6 * cw.max(ch) }
}

pub fn inverse(m: &Matrix) -> Matrix {
    let c = |r: usize, k: usize| {
        let (a, b, x, y) = ((r + 1) % 3, (r + 2) % 3, (k + 1) % 3, (k + 2) % 3);
        m[a][x] * m[b][y] - m[a][y] * m[b][x]
    };
    let det = m[0][0] * c(0, 0) + m[0][1] * c(0, 1) + m[0][2] * c(0, 2);
    std::array::from_fn(|r| std::array::from_fn(|k| c(k, r) / det))
}

/// Third value is positive in front of the camera only.
fn through(m: &Matrix, x: f64, y: f64) -> [f64; 3] {
    std::array::from_fn(|r| m[r][0] * x + m[r][1] * y + m[r][2])
}

impl Placed {
    pub fn is_flat(&self) -> bool {
        self.tilt == [0.0; 2]
    }
    /// Takes 0..1 coordinates inside the card to canvas pixels, in homogeneous form.
    pub fn matrix(&self) -> Matrix {
        let ((sx, cx), (sy, cy)) = (self.tilt[0].sin_cos(), self.tilt[1].sin_cos());
        // Columns: one step along the width, one along the height.
        let axis = |a: f64, b: f64| {
            let (x, y, z) = (a * cy + b * sx * sy, b * cx, a * sy - b * sx * cy);
            (x * self.cos - y * self.sin, x * self.sin + y * self.cos, z / self.depth)
        };
        let (u, v) = (axis(self.w, 0.0), axis(0.0, self.h));
        let w = 1.0 - (u.2 + v.2) / 2.0;
        let row = |u: f64, v: f64, c: f64, zu: f64, zv: f64| [u + c * zu, v + c * zv, c * w - (u + v) / 2.0];
        [row(u.0, v.0, self.cx, u.2, v.2), row(u.1, v.1, self.cy, u.2, v.2), [u.2, v.2, w]]
    }
    /// Canvas pixel to 0..1 coordinates inside the placed rectangle.
    pub fn to_local(&self, x: f64, y: f64) -> (f64, f64) {
        if self.is_flat() {
            let (dx, dy) = (x - self.cx, y - self.cy);
            return ((dx * self.cos + dy * self.sin) / self.w + 0.5, (dy * self.cos - dx * self.sin) / self.h + 0.5);
        }
        let [u, v, w] = through(&inverse(&self.matrix()), x, y);
        if w <= 0.0 { (f64::INFINITY, f64::INFINITY) } else { (u / w, v / w) }
    }
    pub fn to_canvas(&self, u: f64, v: f64) -> (f64, f64) {
        if self.is_flat() {
            let (dx, dy) = ((u - 0.5) * self.w, (v - 0.5) * self.h);
            return (self.cx + dx * self.cos - dy * self.sin, self.cy + dx * self.sin + dy * self.cos);
        }
        let [x, y, w] = through(&self.matrix(), u, v);
        (x / w.max(1e-6), y / w.max(1e-6))
    }
    pub fn covers(&self, x: f64, y: f64) -> bool {
        let (u, v) = self.to_local(x, y);
        (0.0..=1.0).contains(&u) && (0.0..=1.0).contains(&v)
    }
}

fn bounds(points: [(f64, f64); 4]) -> Region {
    let min = |f: fn(&(f64, f64)) -> f64| points.iter().map(f).fold(f64::INFINITY, f64::min);
    let max = |f: fn(&(f64, f64)) -> f64| points.iter().map(f).fold(f64::NEG_INFINITY, f64::max);
    let (x, y) = (min(|p| p.0), min(|p| p.1));
    Region { x, y, w: max(|p| p.0) - x, h: max(|p| p.1) - y }
}

fn corners(r: &Region) -> [(f64, f64); 4] {
    [(r.x, r.y), (r.x + r.w, r.y), (r.x, r.y + r.h), (r.x + r.w, r.y + r.h)]
}

/// A canvas region expressed in coordinates of the uncropped source picture.
pub fn region_to_source(r: &Region, p: &Placed, cw: f64, ch: f64, crop: &Crop) -> Region {
    bounds(corners(r).map(|(x, y)| {
        let (u, v) = p.to_local(x * cw, y * ch);
        (crop.left + u * (1.0 - crop.left - crop.right), crop.top + v * (1.0 - crop.top - crop.bottom))
    }))
}

/// Inverse of [`region_to_source`] for the current placement, clipped to the canvas.
pub fn region_to_canvas(r: &Region, p: &Placed, cw: f64, ch: f64, crop: &Crop) -> Region {
    let b = bounds(corners(r).map(|(x, y)| {
        let (cx, cy) = p.to_canvas(
            (x - crop.left) / (1.0 - crop.left - crop.right),
            (y - crop.top) / (1.0 - crop.top - crop.bottom),
        );
        (cx / cw, cy / ch)
    }));
    let (x, y) = (b.x.clamp(0.0, 1.0), b.y.clamp(0.0, 1.0));
    Region { x, y, w: (b.x + b.w).clamp(0.0, 1.0) - x, h: (b.y + b.h).clamp(0.0, 1.0) - y }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contain_and_cover_reframe_a_wide_source_on_a_tall_canvas() {
        let t = Transform::default();
        let p = place(1080.0, 1920.0, 1920.0, 1080.0, &Crop::default(), &t);
        assert_eq!((p.w, p.h), (1080.0, 607.5));
        let p = place(1080.0, 1920.0, 1920.0, 1080.0, &Crop::default(), &Transform { fit: Fit::Cover, ..t });
        assert!((p.h - 1920.0).abs() < 1e-9 && (p.w - 3413.333).abs() < 0.01);
        // packages/editor-client/test asserts the same numbers for the handles drawn over the preview.
        let (crop, t) = (Crop { left: 0.25, right: 0.25, ..Default::default() }, Transform { fit: Fit::Cover, x: 0.1, scale: 0.5, rotation: 90.0, ..Default::default() });
        let p = place(1080.0, 1920.0, 1920.0, 1080.0, &crop, &t);
        assert_eq!([p.cx, p.cy, p.w, p.h].map(|v| (v * 100.0).round() / 100.0), [648.0, 960.0, 853.33, 960.0]);
    }

    #[test]
    fn a_leaning_picture_shrinks_on_the_far_side_and_finds_its_way_back() {
        let t = Transform { tilt_y: 40.0, tilt_x: 15.0, rotation: 10.0, x: 0.1, ..Default::default() };
        let p = place(1920.0, 1080.0, 1920.0, 1080.0, &Crop::default(), &t);
        for (u, v) in [(0.0, 0.0), (1.0, 0.0), (0.3, 0.8), (1.0, 1.0)] {
            let (x, y) = p.to_canvas(u, v);
            let back = p.to_local(x, y);
            assert!((back.0 - u).abs() < 1e-9 && (back.1 - v).abs() < 1e-9, "{u} {v} {back:?}");
        }
        let p = place(1920.0, 1080.0, 1920.0, 1080.0, &Crop::default(), &Transform { tilt_y: 40.0, ..Default::default() });
        let side = |u: f64| p.to_canvas(u, 1.0).1 - p.to_canvas(u, 0.0).1;
        // packages/editor-client/test asserts the same corner.
        let (x, y) = p.to_canvas(1.0, 1.0);
        assert_eq!([x, y].map(|v| (v * 100.0).round() / 100.0), [1572.39, 989.67]);
        assert!(side(1.0) < side(0.5) && side(0.5) < side(0.0), "the right side is further away");
        assert!((p.to_canvas(0.5, 0.5).0 - 960.0).abs() < 1e-9);
        // The two ways to compute a flat picture agree.
        let flat = place(1920.0, 1080.0, 1280.0, 720.0, &Crop::default(), &Transform { rotation: 30.0, scale: 0.7, ..Default::default() });
        let [x, y, w] = through(&flat.matrix(), 0.2, 0.9);
        let (a, b) = flat.to_canvas(0.2, 0.9);
        assert!((x / w - a).abs() < 1e-9 && (y / w - b).abs() < 1e-9);
    }

    #[test]
    fn regions_round_trip_through_crop_scale_and_rotation() {
        let crop = Crop { left: 0.1, top: 0.05, right: 0.2, bottom: 0.0 };
        for rotation in [0.0, 90.0, 180.0] {
            let t = Transform { x: 0.1, y: -0.05, scale: 0.8, rotation, ..Default::default() };
            let p = place(1920.0, 1080.0, 1280.0, 720.0, &crop, &t);
            let r = Region { x: 0.45, y: 0.4, w: 0.1, h: 0.12 };
            let back = region_to_canvas(&region_to_source(&r, &p, 1920.0, 1080.0, &crop), &p, 1920.0, 1080.0, &crop);
            for (a, b) in [(r.x, back.x), (r.y, back.y), (r.w, back.w), (r.h, back.h)] {
                assert!((a - b).abs() < 1e-9, "{r:?} {back:?} at {rotation}");
            }
        }
    }
}
