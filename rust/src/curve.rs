//! Fan curves: 16 bytes, temperatures (°C) in 0..8 and fan speeds (%) in 8..16, stored in config.json
//! as "3A-3D-...", the format of the C# build's BitConverter.ToString.

pub type Curve = [u8; 16];

pub const TEMP_MIN: f64 = 20.0;
pub const TEMP_MAX: f64 = 110.0;
pub const SPEED_MAX: f64 = 100.0;

pub fn to_string(curve: &Curve) -> String {
    curve.iter().map(|b| format!("{b:02X}")).collect::<Vec<_>>().join("-")
}

/// An empty result for a missing or malformed value, which counts as no curve.
pub fn from_string(text: &str) -> Vec<u8> {
    let bytes: Option<Vec<u8>> = text.split('-').map(|h| u8::from_str_radix(h.trim(), 16).ok()).collect();
    bytes.unwrap_or_default()
}

fn parse(text: &str) -> Curve {
    let mut curve = [0u8; 16];
    curve.copy_from_slice(&from_string(text));
    curve
}

/// Built-in curves per performance mode (0 平衡, 1 极速, 2 安静, 3 性能, 4 节能); Acer firmware does not report its own.
pub fn default_curve(mode: i32, gpu: bool) -> Curve {
    parse(match (mode, gpu) {
        (1, true) => "1E-3F-44-48-4C-50-54-62-16-1F-26-2D-39-47-55-5F",
        (1, false) => "1E-3F-44-48-4C-50-54-62-11-1A-22-29-34-43-51-5A",
        (2, true) => "1E-31-3B-42-47-50-5A-64-00-00-04-11-1B-23-28-2D",
        (2, false) => "1E-31-3B-42-47-50-5A-64-00-00-03-0C-14-1C-22-29",
        (_, true) => "3A-3D-40-44-48-4D-51-62-0C-16-1D-1F-26-2D-34-4A",
        (_, false) => "3A-3D-40-44-48-4D-51-62-08-11-16-1A-22-29-30-45",
    })
}

pub fn is_invalid(curve: &[u8]) -> bool {
    curve.len() != 16 || curve.iter().all(|&b| b == 0)
}

/// Spreads a built-in curve over the grid: adds a 30 °C point when the curve starts at 40 °C or above,
/// and keeps each point within its own 10 °C column.
pub fn fix(mut curve: Curve) -> Curve {
    // Distinct temperatures in ascending order; a repeated one keeps its last speed
    let mut points: Vec<(u8, u8)> = Vec::with_capacity(8);
    let mut old = 0u8;
    for i in 0..8 {
        if curve[i] <= old {
            curve[i] = (old as u16 + 6).min(100) as u8;
        }
        match points.iter_mut().find(|p| p.0 == curve[i]) {
            Some(p) => p.1 = curve[i + 8],
            None => points.push((curve[i], curve[i + 8])),
        }
        old = curve[i];
    }
    points.sort_by_key(|p| p.0);

    let mut fixed: Vec<(u8, u8)> = Vec::with_capacity(9);
    let mut add_start = false;
    for (count, &(temp, speed)) in points.iter().enumerate() {
        if count == 0 && temp >= 40 {
            add_start = true;
            fixed.push((30, 0));
        }
        if count != 3 || !add_start {
            fixed.push((temp, speed));
        }
    }
    fixed.sort_by_key(|p| p.0);

    for (count, &(temp, speed)) in fixed.iter().take(8).enumerate() {
        let min_x = 30 + count as u8 * 10;
        curve[count] = temp.clamp(min_x, min_x + 10);
        curve[count + 8] = speed;
    }
    curve
}

/// The curve the Fans window shows and saves: the saved one, or the fixed built-in one when it is missing,
/// all zero or `reset` is set; two points on the same temperature are pulled apart.
pub fn load(saved: &[u8], mode: i32, gpu: bool, reset: bool) -> Curve {
    let mut curve = if reset || is_invalid(saved) {
        fix(default_curve(mode, gpu))
    } else {
        let mut c = [0u8; 16];
        c.copy_from_slice(saved);
        c
    };
    let mut old = 0u8;
    for i in 0..8 {
        if curve[i] == old {
            curve[i] = curve[i].wrapping_add(1);
        }
        old = curve[i];
    }
    curve
}

/// Target fan speed (%) at `temp`, interpolated between the curve points.
pub fn interpolate(curve: &Curve, temp: f64) -> i32 {
    if temp <= curve[0] as f64 {
        return curve[8] as i32;
    }
    if temp >= curve[7] as f64 {
        return curve[15] as i32;
    }
    for i in 0..7 {
        let (t0, t1) = (curve[i] as f64, curve[i + 1] as f64);
        if temp >= t0 && temp < t1 {
            let range = t1 - t0;
            if range <= 0.0 {
                continue;
            }
            let t = (temp - t0) / range;
            let (s0, s1) = (curve[i + 8] as f64, curve[i + 9] as f64);
            // Math.Round in the C# build rounds halves to even
            return (s0 + t * (s1 - s0)).round_ties_even() as i32;
        }
    }
    curve[15] as i32
}

/// A curve being edited in the Fans window; points hold fractional values while dragged.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Points {
    pub x: [f64; 8],
    pub y: [f64; 8],
}

impl Points {
    pub fn from_curve(curve: &Curve) -> Points {
        let mut p = Points { x: [0.0; 8], y: [0.0; 8] };
        for i in 0..8 {
            p.x[i] = curve[i] as f64;
            p.y[i] = curve[i + 8] as f64;
        }
        p
    }

    /// Truncated to whole degrees and percent, as the C# build saved them.
    pub fn to_curve(&self) -> Curve {
        let mut c = [0u8; 16];
        for i in 0..8 {
            c[i] = self.x[i].clamp(0.0, 255.0) as u8;
            c[i + 8] = self.y[i].clamp(0.0, 255.0) as u8;
        }
        c
    }

    /// Temperature column of point `index`: 30–39 °C for the first, up to 100–109 °C for the last.
    pub fn column(index: usize) -> (f64, f64) {
        let min = 30.0 + index as f64 * 10.0;
        (min, min + 9.0)
    }

    /// Lowest speed allowed at a temperature: hot points may not be set too low.
    pub fn min_speed(x: f64) -> f64 {
        (x - 70.0) * 1.2
    }

    /// Moves point `index` to the chart position (x, y) under the mouse; with `all`, shifts every point's
    /// speed by the vertical movement instead.
    pub fn drag(&mut self, index: usize, x: f64, y: f64, all: bool) {
        let x = x.clamp(TEMP_MIN, TEMP_MAX);
        let mut y = y.clamp(0.0, SPEED_MAX);
        y = y.max(Self::min_speed(x));
        let delta_y = y - self.y[index];

        let (lo, hi) = Self::column(index);
        let x = x.clamp(lo, hi);
        self.x[index] = x;

        if all {
            for i in 0..8 {
                self.y[i] = (self.y[i] + delta_y).clamp(0.0, SPEED_MAX);
            }
        } else {
            self.y[index] = y;
            self.adjust_levels(index, x, y);
        }
    }

    /// Moves point `index` by whole steps (keyboard).
    pub fn nudge(&mut self, index: usize, dx: f64, dy: f64) {
        let (lo, hi) = Self::column(index);
        let x = (self.x[index] + dx).clamp(lo, hi);
        let mut y = (self.y[index] + dy).clamp(0.0, SPEED_MAX);
        y = y.max(Self::min_speed(x));
        self.x[index] = x;
        self.y[index] = y;
        self.adjust_levels(index, x, y);
    }

    /// Keeps the curve rising: raises the points after `index` that are now below it, and lowers the ones before it that are above.
    fn adjust_levels(&mut self, index: usize, x: f64, y: f64) {
        if index < 7 {
            if y > self.y[index + 1] {
                for i in index + 1..8 {
                    if self.y[i] >= y {
                        break;
                    }
                    self.y[i] = y;
                }
            }
            if x > self.x[index + 1] {
                for i in index + 1..8 {
                    if self.x[i] >= x {
                        break;
                    }
                    self.x[i] = x;
                }
            }
        }
        if index > 0 {
            if y <= self.y[index - 1].floor() {
                for i in (0..index).rev() {
                    if self.y[i] < y {
                        break;
                    }
                    self.y[i] = y.floor();
                }
            }
            if x < self.x[index - 1] {
                for i in (0..index).rev() {
                    if self.x[i] <= x {
                        break;
                    }
                    self.x[i] = x;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn string_round_trip() {
        let c = default_curve(0, false);
        assert_eq!(to_string(&c), "3A-3D-40-44-48-4D-51-62-08-11-16-1A-22-29-30-45");
        assert_eq!(from_string(&to_string(&c)), c.to_vec());
        assert_eq!(from_string("0a-0B"), vec![10, 11]);
        assert!(from_string("zz-01").is_empty());
        assert!(from_string("").is_empty());
    }

    #[test]
    fn fixes_balanced_default_like_the_csharp_build() {
        let c = fix(default_curve(0, false));
        assert_eq!(&c[..8], &[30, 50, 60, 64, 72, 80, 90, 100]);
        assert_eq!(&c[8..], &[0, 8, 17, 22, 34, 41, 48, 69]);
    }

    #[test]
    fn fixes_turbo_default_without_extra_point() {
        // Starts at 30 °C, so no point is added or dropped
        let c = fix(default_curve(1, true));
        assert_eq!(&c[..8], &[30, 50, 60, 70, 76, 80, 90, 100]);
        assert_eq!(&c[8..], &default_curve(1, true)[8..]);
    }

    #[test]
    fn load_uses_saved_or_default() {
        let saved = default_curve(2, false);
        assert_eq!(load(&saved, 2, false, false), saved);
        assert_eq!(load(&[], 2, false, false), fix(default_curve(2, false)));
        assert_eq!(load(&[0; 16], 3, true, false), fix(default_curve(3, true)));
        assert_eq!(load(&saved, 2, false, true), fix(default_curve(2, false)));
        let mut dup = saved;
        dup[1] = dup[0];
        assert_eq!(load(&dup, 2, false, false)[1], dup[0] + 1);
    }

    #[test]
    fn interpolates() {
        let c: Curve = [30, 40, 50, 60, 70, 80, 90, 100, 0, 10, 20, 30, 40, 50, 60, 70];
        assert_eq!(interpolate(&c, 20.0), 0);
        assert_eq!(interpolate(&c, 45.0), 15);
        assert_eq!(interpolate(&c, 100.0), 70);
        assert_eq!(interpolate(&c, 120.0), 70);
        // 12.5 rounds to 12, 13.5 to 14
        let h: Curve = [30, 40, 50, 60, 70, 80, 90, 100, 10, 15, 20, 30, 40, 50, 60, 70];
        assert_eq!(interpolate(&h, 35.0), 12);
        let h2: Curve = [30, 40, 50, 60, 70, 80, 90, 100, 11, 16, 20, 30, 40, 50, 60, 70];
        assert_eq!(interpolate(&h2, 35.0), 14);
    }

    #[test]
    fn drag_keeps_curve_rising() {
        let c: Curve = [30, 40, 50, 60, 70, 80, 90, 100, 0, 10, 20, 30, 40, 50, 60, 70];
        let mut p = Points::from_curve(&c);
        p.drag(2, 55.0, 45.0, false);
        assert_eq!(p.x[2], 55.0);
        assert_eq!(&p.y[..6], &[0.0, 10.0, 45.0, 45.0, 45.0, 50.0]);
        p.drag(5, 85.0, 5.0, false);
        // (85 - 70) * 1.2 = 18 is the lowest speed at 85 °C; x stays in its column
        assert_eq!(p.x[5], 85.0);
        assert_eq!(p.y[5], 18.0);
        assert_eq!(&p.y[..5], &[0.0, 10.0, 18.0, 18.0, 18.0]);
        p.drag(0, 200.0, 0.0, false);
        assert_eq!(p.x[0], 39.0);
    }

    #[test]
    fn drag_all_shifts_speeds() {
        let c: Curve = [30, 40, 50, 60, 70, 80, 90, 100, 0, 10, 20, 30, 40, 50, 60, 95];
        let mut p = Points::from_curve(&c);
        p.drag(1, 40.0, 20.0, true);
        assert_eq!(&p.y, &[10.0, 20.0, 30.0, 40.0, 50.0, 60.0, 70.0, 100.0]);
        assert_eq!(p.to_curve()[15], 100);
    }
}
