//! Size of the object in the document: points (the application's unit) to
//! HIMETRIC (0.01 mm, the unit of OLE), and the rule « same width ».

/// HIMETRIC units in one point: 2540 per inch, 72 points per inch.
const HIMETRIC_PER_POINT: f64 = 2540.0 / 72.0;
/// Largest side accepted, in points (200 inches).
const MAX_SIDE_POINTS: f64 = 14_400.0;
/// Largest ratio between the two sides accepted.
const MAX_RATIO: f64 = 100.0;

/// Size of the object, in HIMETRIC.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Extent {
    pub cx: i32,
    pub cy: i32,
}

impl Extent {
    /// What an object reports before anyone said otherwise: 240 x 150 points.
    pub const DEFAULT: Extent = Extent { cx: 8467, cy: 5292 };

    fn usable(self) -> bool {
        self.cx > 0 && self.cy > 0
    }
}

/// Points to HIMETRIC, rounded; `None` for a size that is not a positive finite number.
pub fn points_to_himetric(points: f64) -> Option<i32> {
    if !points.is_finite() || points <= 0.0 || points > MAX_SIDE_POINTS {
        return None;
    }
    Some((points * HIMETRIC_PER_POINT).round() as i32)
}

/// « Same width »: the new extent keeps the width of the object in the
/// document and takes the ratio of the new figure (`size` in points, width
/// then height). A zero, negative, non-finite or absurd size, or a previous
/// extent that is itself unusable, gives back `previous` (or the default).
pub fn same_width(previous: Extent, size: (f64, f64)) -> Extent {
    let previous = if previous.usable() {
        previous
    } else {
        Extent::DEFAULT
    };
    let (w, h) = size;
    if points_to_himetric(w).is_none() || points_to_himetric(h).is_none() {
        return previous;
    }
    let ratio = h / w;
    if !(1.0 / MAX_RATIO..=MAX_RATIO).contains(&ratio) {
        return previous;
    }
    let cy = (f64::from(previous.cx) * ratio).round();
    if cy < 1.0 || cy > f64::from(i32::MAX) {
        return previous;
    }
    Extent {
        cx: previous.cx,
        cy: cy as i32,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PREV: Extent = Extent {
        cx: 10_000,
        cy: 5_000,
    };

    #[test]
    fn points_convert_to_himetric() {
        assert_eq!(points_to_himetric(72.0), Some(2540));
        assert_eq!(points_to_himetric(0.0), None);
        assert_eq!(points_to_himetric(-3.0), None);
        assert_eq!(points_to_himetric(f64::NAN), None);
        assert_eq!(points_to_himetric(f64::INFINITY), None);
        assert_eq!(points_to_himetric(1.0e9), None);
    }

    #[test]
    fn same_width_keeps_the_width_and_takes_the_ratio() {
        assert_eq!(
            same_width(PREV, (300.0, 150.0)),
            Extent {
                cx: 10_000,
                cy: 5_000
            }
        );
        assert_eq!(
            same_width(PREV, (200.0, 300.0)),
            Extent {
                cx: 10_000,
                cy: 15_000
            }
        );
        assert_eq!(
            same_width(PREV, (400.0, 100.0)),
            Extent {
                cx: 10_000,
                cy: 2_500
            }
        );
    }

    #[test]
    fn zero_or_absurd_sizes_fall_back_to_the_previous_extent() {
        for size in [
            (0.0, 100.0),
            (100.0, 0.0),
            (-1.0, 100.0),
            (f64::NAN, 100.0),
            (100.0, f64::INFINITY),
            (100.0, 1.0e6),
            (1.0, 1000.0),
            (1000.0, 1.0),
        ] {
            assert_eq!(same_width(PREV, size), PREV, "{size:?}");
        }
    }

    #[test]
    fn an_unusable_previous_extent_gives_the_default() {
        let zero = Extent { cx: 0, cy: 0 };
        assert_eq!(same_width(zero, (0.0, 0.0)), Extent::DEFAULT);
        assert_eq!(same_width(zero, (240.0, 150.0)).cx, Extent::DEFAULT.cx);
    }
}
