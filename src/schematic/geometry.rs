//! Where components sit on the canvas, where their pins are, and how wires are routed.

pub(super) struct Placed {
    pub(super) cx: f64,
    pub(super) cy: f64,
    pub(super) half_w: f64,
    pub(super) half_h: f64,
    pub(super) rotate_deg: f64,
}

impl Placed {
    /// Pin position on the canvas. Pins are named in the component's own, unrotated frame:
    /// left/right are the middle of the left/right viewBox edges, top/bottom likewise.
    pub(super) fn pin(&self, name: &str) -> Option<(f64, f64)> {
        let (x, y) = match name {
            "left" => (-self.half_w, 0.0),
            "right" => (self.half_w, 0.0),
            "top" => (0.0, -self.half_h),
            "bottom" => (0.0, self.half_h),
            _ => return None,
        };
        let (s, c) = self.rotate_deg.to_radians().sin_cos();
        Some((self.cx + x * c - y * s, self.cy + x * s + y * c))
    }
}

pub(super) fn route(points: &[(f64, f64)]) -> String {
    let mut d = format!("M {:.2} {:.2}", points[0].0, points[0].1);
    let mut prev = points[0];
    for &p in &points[1..] {
        if (p.0 - prev.0).abs() > 0.01 && (p.1 - prev.1).abs() > 0.01 {
            d.push_str(&format!(" L {:.2} {:.2}", p.0, prev.1));
        }
        d.push_str(&format!(" L {:.2} {:.2}", p.0, p.1));
        prev = p;
    }
    d
}
