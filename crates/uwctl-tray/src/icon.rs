//! The tray icon, drawn in code: a three-bladed fan in the colour of the
//! state, so no icon file has to be shipped or converted.

/// The icon's colour for a state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Colour(pub u8, pub u8, pub u8);

impl Colour {
    /// Office mode.
    pub const QUIET: Self = Self(0x3A, 0x8F, 0xE6);
    /// Gaming mode.
    pub const GAMING: Self = Self(0xF2, 0x8C, 0x28);
    /// Fan Boost running.
    pub const BOOST: Self = Self(0xE5, 0x48, 0x4D);
    /// Nothing read yet.
    pub const UNKNOWN: Self = Self(0x9A, 0x9A, 0x9A);
}

/// An RGBA icon of `size` × `size` pixels (rows top to bottom), transparent
/// around the fan.
#[must_use]
pub fn fan_icon(size: usize, colour: Colour) -> Vec<u8> {
    let mut rgba = Vec::with_capacity(size * size * 4);
    let c = (size as f64 - 1.0) / 2.0;
    let radius = size as f64 / 2.0;
    for y in 0..size {
        for x in 0..size {
            let dx = x as f64 - c;
            let dy = y as f64 - c;
            let rho = (dx * dx + dy * dy).sqrt() / radius;
            rgba.extend_from_slice(&[colour.0, colour.1, colour.2, if on_fan(rho, dx, dy) { 0xFF } else { 0x00 }]);
        }
    }
    rgba
}

/// Whether the point at relative radius `rho` (1 = the icon's edge) and
/// position `(dx, dy)` from the centre lies on the fan: a hub, and three
/// blades that curve with the radius like a pinwheel.
fn on_fan(rho: f64, dx: f64, dy: f64) -> bool {
    if rho > 0.94 {
        return false;
    }
    if rho < 0.14 {
        return true;
    }
    if rho < 0.22 {
        return false; // the gap between hub and blades
    }
    let theta = dy.atan2(dx) / std::f64::consts::TAU; // -0.5..0.5, 0 = pointing right
    let blade = (theta * 3.0 + 0.6 * rho).rem_euclid(1.0); // 0..1 within a third of the wheel
    (blade - 0.5).abs() < 0.34
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pixel(rgba: &[u8], size: usize, x: usize, y: usize) -> [u8; 4] {
        let i = (y * size + x) * 4;
        [rgba[i], rgba[i + 1], rgba[i + 2], rgba[i + 3]]
    }

    fn alpha(rgba: &[u8], size: usize, x: usize, y: usize) -> u8 {
        rgba[(y * size + x) * 4 + 3]
    }

    #[test]
    fn the_buffer_has_one_rgba_pixel_per_point() {
        let rgba = fan_icon(32, Colour::GAMING);
        assert_eq!(rgba.len(), 32 * 32 * 4);
        assert_eq!(pixel(&rgba, 32, 15, 15), [0xF2, 0x8C, 0x28, 0xFF], "the centre is the hub: solid, in the given colour");
    }

    #[test]
    fn the_hub_is_solid_and_the_corners_are_transparent() {
        let rgba = fan_icon(32, Colour::QUIET);
        for (x, y) in [(15, 15), (16, 16), (14, 15), (16, 17)] {
            assert_eq!(alpha(&rgba, 32, x, y), 0xFF, "{x},{y}");
        }
        for (x, y) in [(0, 0), (31, 0), (0, 31), (31, 31), (1, 15)] {
            assert_eq!(alpha(&rgba, 32, x, y), 0x00, "{x},{y}");
        }
    }

    #[test]
    fn the_fan_has_three_blades() {
        // walk around a circle through the blades and count the opaque arcs
        let size = 64;
        let rgba = fan_icon(size, Colour::BOOST);
        let (c, r) = (31.5, 24.0);
        let mut samples = Vec::new();
        for i in 0..720 {
            let a = std::f64::consts::TAU * i as f64 / 720.0;
            let (x, y) = ((c + r * a.cos()).round() as usize, (c + r * a.sin()).round() as usize);
            samples.push(alpha(&rgba, size, x, y) == 0xFF);
        }
        let arcs = samples.iter().zip(samples.iter().cycle().skip(1)).filter(|(a, b)| **a && !**b).count();
        assert_eq!(arcs, 3, "three blades end somewhere on the circle");
        let covered = samples.iter().filter(|s| **s).count();
        assert!((300..=500).contains(&covered), "{covered} of 720 samples on blades: a full-looking fan, not spokes");
    }

    #[test]
    fn the_colour_comes_through_and_other_sizes_work() {
        let rgba = fan_icon(16, Colour::UNKNOWN);
        assert_eq!(rgba.len(), 16 * 16 * 4);
        assert_eq!(pixel(&rgba, 16, 8, 8), [0x9A, 0x9A, 0x9A, 0xFF]);
    }
}
