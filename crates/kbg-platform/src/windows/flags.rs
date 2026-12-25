//! Country flags for the tray icon, simplified to what a few pixels can show
//! (assets/icon/drafts/tray-flag-*.svg). Countries without one here show their letters.

/// Width and height of the box flags are described in.
pub const WIDTH: f32 = 150.0;
pub const HEIGHT: f32 = 100.0;

type Color = u32;

const WHITE: Color = 0xffffff;
const BLACK: Color = 0x000000;

/// One painted shape, over the ones before it.
enum Paint {
    /// Left, top, right, bottom.
    Rect(f32, f32, f32, f32, Color),
    /// Center, radius.
    Disc(f32, f32, f32, Color),
    /// Center, outer radius, number of points; the first one up.
    Star(f32, f32, f32, u32, Color),
    /// From, to, half its width.
    Line(f32, f32, f32, f32, f32, Color),
    Triangle([(f32, f32); 3], Color),
    /// The British flag in the top left quarter.
    Canton,
}
use Paint::{Canton, Disc, Line, Rect, Star, Triangle};

pub struct Flag(&'static [Paint]);

/// Horizontal stripes of equal height, from the top.
macro_rules! rows {
    ($a:expr, $b:expr) => {
        &[
            Rect(0.0, 0.0, WIDTH, 50.0, $a),
            Rect(0.0, 50.0, WIDTH, HEIGHT, $b),
        ]
    };
    ($a:expr, $b:expr, $c:expr $(, $more:expr)*) => {
        &[
            Rect(0.0, 0.0, WIDTH, 33.33, $a),
            Rect(0.0, 33.33, WIDTH, 66.67, $b),
            Rect(0.0, 66.67, WIDTH, HEIGHT, $c),
            $($more),*
        ]
    };
}

/// Three vertical stripes of equal width, from the left.
macro_rules! columns {
    ($a:expr, $b:expr, $c:expr $(, $more:expr)*) => {
        &[
            Rect(0.0, 0.0, 50.0, HEIGHT, $a),
            Rect(50.0, 0.0, 100.0, HEIGHT, $b),
            Rect(100.0, 0.0, WIDTH, HEIGHT, $c),
            $($more),*
        ]
    };
}

/// A Nordic cross: the field, the cross, and a thinner one inside it.
macro_rules! nordic {
    ($field:expr, $cross:expr, $inner:expr) => {
        &[
            Rect(0.0, 0.0, WIDTH, HEIGHT, $field),
            Rect(42.0, 0.0, 66.0, HEIGHT, $cross),
            Rect(0.0, 38.0, WIDTH, 62.0, $cross),
            Rect(48.0, 0.0, 60.0, HEIGHT, $inner),
            Rect(0.0, 44.0, WIDTH, 56.0, $inner),
        ]
    };
}

const UK_RED: Color = 0xc8102e;
const UK_BLUE: Color = 0x012169;
const GB: &[Paint] = &[
    Rect(0.0, 0.0, WIDTH, HEIGHT, UK_BLUE),
    Line(0.0, 0.0, WIDTH, HEIGHT, 10.0, WHITE),
    Line(WIDTH, 0.0, 0.0, HEIGHT, 10.0, WHITE),
    Line(0.0, 0.0, WIDTH, HEIGHT, 3.5, UK_RED),
    Line(WIDTH, 0.0, 0.0, HEIGHT, 3.5, UK_RED),
    Rect(58.0, 0.0, 92.0, HEIGHT, WHITE),
    Rect(0.0, 33.0, WIDTH, 67.0, WHITE),
    Rect(65.0, 0.0, 85.0, HEIGHT, UK_RED),
    Rect(0.0, 40.0, WIDTH, 60.0, UK_RED),
];

const US_RED: Color = 0xb22234;
const US: &[Paint] = &[
    Rect(0.0, 0.0, WIDTH, HEIGHT, US_RED),
    Rect(0.0, 7.69, WIDTH, 15.38, WHITE),
    Rect(0.0, 23.08, WIDTH, 30.77, WHITE),
    Rect(0.0, 38.46, WIDTH, 46.15, WHITE),
    Rect(0.0, 53.85, WIDTH, 61.54, WHITE),
    Rect(0.0, 69.23, WIDTH, 76.92, WHITE),
    Rect(0.0, 84.62, WIDTH, 92.31, WHITE),
    Rect(0.0, 0.0, 60.0, 53.85, 0x3c3b6e),
    Disc(10.0, 9.0, 3.3, WHITE),
    Disc(23.3, 9.0, 3.3, WHITE),
    Disc(36.7, 9.0, 3.3, WHITE),
    Disc(50.0, 9.0, 3.3, WHITE),
    Disc(10.0, 21.0, 3.3, WHITE),
    Disc(23.3, 21.0, 3.3, WHITE),
    Disc(36.7, 21.0, 3.3, WHITE),
    Disc(50.0, 21.0, 3.3, WHITE),
    Disc(10.0, 33.0, 3.3, WHITE),
    Disc(23.3, 33.0, 3.3, WHITE),
    Disc(36.7, 33.0, 3.3, WHITE),
    Disc(50.0, 33.0, 3.3, WHITE),
    Disc(10.0, 45.0, 3.3, WHITE),
    Disc(23.3, 45.0, 3.3, WHITE),
    Disc(36.7, 45.0, 3.3, WHITE),
    Disc(50.0, 45.0, 3.3, WHITE),
];

const AU: &[Paint] = &[
    Rect(0.0, 0.0, WIDTH, HEIGHT, UK_BLUE),
    Canton,
    Star(37.5, 75.0, 15.0, 7, WHITE),
    Star(112.5, 17.0, 7.5, 7, WHITE),
    Star(93.0, 45.0, 7.5, 7, WHITE),
    Star(130.5, 38.0, 7.5, 7, WHITE),
    Star(112.5, 83.0, 7.5, 7, WHITE),
    Star(121.5, 55.0, 4.5, 5, WHITE),
];

const NZ: &[Paint] = &[
    Rect(0.0, 0.0, WIDTH, HEIGHT, UK_BLUE),
    Canton,
    Star(112.5, 20.0, 9.0, 5, WHITE),
    Star(95.0, 44.0, 9.0, 5, WHITE),
    Star(130.0, 40.0, 9.0, 5, WHITE),
    Star(112.5, 80.0, 10.0, 5, WHITE),
    Star(112.5, 20.0, 6.0, 5, UK_RED),
    Star(95.0, 44.0, 6.0, 5, UK_RED),
    Star(130.0, 40.0, 6.0, 5, UK_RED),
    Star(112.5, 80.0, 7.0, 5, UK_RED),
];

const CA: &[Paint] = &[
    Rect(0.0, 0.0, WIDTH, HEIGHT, 0xd80621),
    Rect(37.5, 0.0, 112.5, HEIGHT, WHITE),
    // The maple leaf: three lobes and the stem.
    Triangle([(75.0, 14.0), (90.0, 60.0), (60.0, 60.0)], 0xd80621),
    Triangle([(46.0, 38.0), (88.0, 56.0), (68.0, 74.0)], 0xd80621),
    Triangle([(104.0, 38.0), (62.0, 56.0), (82.0, 74.0)], 0xd80621),
    Rect(73.0, 60.0, 77.0, 88.0, 0xd80621),
];

/// The flag of a country by its two-letter code (`AU`).
pub fn find(country: &str) -> Option<Flag> {
    let shapes: &'static [Paint] = match country {
        "AM" => rows!(0xd90012, 0x0033a0, 0xf2a800),
        "AR" => rows!(0x74acdf, WHITE, 0x74acdf, Disc(75.0, 50.0, 11.0, 0xf6b40e)),
        "AT" => rows!(0xed2939, WHITE, 0xed2939),
        "AU" => AU,
        "BE" => columns!(BLACK, 0xfdda24, 0xef3340),
        "BG" => rows!(WHITE, 0x00966e, 0xd62612),
        "BR" => &[
            Rect(0.0, 0.0, WIDTH, HEIGHT, 0x009c3b),
            Triangle([(13.0, 50.0), (75.0, 10.0), (137.0, 50.0)], 0xffdf00),
            Triangle([(13.0, 50.0), (75.0, 90.0), (137.0, 50.0)], 0xffdf00),
            Disc(75.0, 50.0, 21.0, 0x002776),
        ],
        "BY" => &[
            Rect(0.0, 0.0, WIDTH, 66.67, 0xce1720),
            Rect(0.0, 66.67, WIDTH, HEIGHT, 0x007c30),
            Rect(0.0, 0.0, 17.0, HEIGHT, WHITE),
        ],
        "CA" => CA,
        "CH" => &[
            Rect(0.0, 0.0, WIDTH, HEIGHT, 0xda291c),
            Rect(65.0, 20.0, 85.0, 80.0, WHITE),
            Rect(45.0, 40.0, 105.0, 60.0, WHITE),
        ],
        "CN" => &[
            Rect(0.0, 0.0, WIDTH, HEIGHT, 0xee1c25),
            Star(27.0, 27.0, 17.0, 5, 0xffff00),
            Star(52.0, 10.0, 6.0, 5, 0xffff00),
            Star(61.0, 21.0, 6.0, 5, 0xffff00),
            Star(61.0, 36.0, 6.0, 5, 0xffff00),
            Star(52.0, 47.0, 6.0, 5, 0xffff00),
        ],
        "CO" => &[
            Rect(0.0, 0.0, WIDTH, 50.0, 0xfcd116),
            Rect(0.0, 50.0, WIDTH, 75.0, 0x003893),
            Rect(0.0, 75.0, WIDTH, HEIGHT, 0xce1126),
        ],
        "CZ" => &[
            Rect(0.0, 0.0, WIDTH, 50.0, WHITE),
            Rect(0.0, 50.0, WIDTH, HEIGHT, 0xd7141a),
            Triangle([(0.0, 0.0), (75.0, 50.0), (0.0, HEIGHT)], 0x11457e),
        ],
        "DE" => rows!(BLACK, 0xdd0000, 0xffce00),
        "DK" => nordic!(0xc8102e, WHITE, WHITE),
        "EE" => rows!(0x0072ce, BLACK, WHITE),
        "ES" => &[
            Rect(0.0, 0.0, WIDTH, HEIGHT, 0xaa151b),
            Rect(0.0, 25.0, WIDTH, 75.0, 0xf1bf00),
            Rect(38.0, 38.0, 54.0, 62.0, 0xaa151b),
        ],
        "FI" => nordic!(WHITE, 0x002f6c, 0x002f6c),
        "FR" => columns!(0x0055a4, WHITE, 0xef4135),
        "GB" => GB,
        "GE" => &[
            Rect(0.0, 0.0, WIDTH, HEIGHT, WHITE),
            Rect(65.0, 0.0, 85.0, HEIGHT, 0xff0000),
            Rect(0.0, 40.0, WIDTH, 60.0, 0xff0000),
            Disc(32.5, 20.0, 7.0, 0xff0000),
            Disc(117.5, 20.0, 7.0, 0xff0000),
            Disc(32.5, 80.0, 7.0, 0xff0000),
            Disc(117.5, 80.0, 7.0, 0xff0000),
        ],
        "GR" => &[
            Rect(0.0, 0.0, WIDTH, HEIGHT, 0x0d5eaf),
            Rect(0.0, 11.1, WIDTH, 22.2, WHITE),
            Rect(0.0, 33.3, WIDTH, 44.4, WHITE),
            Rect(0.0, 55.6, WIDTH, 66.7, WHITE),
            Rect(0.0, 77.8, WIDTH, 88.9, WHITE),
            Rect(0.0, 0.0, 55.6, 55.6, 0x0d5eaf),
            Rect(22.2, 0.0, 33.3, 55.6, WHITE),
            Rect(0.0, 22.2, 55.6, 33.3, WHITE),
        ],
        "HU" => rows!(0xce2939, WHITE, 0x477050),
        "ID" => rows!(0xff0000, WHITE),
        "IE" => columns!(0x169b62, WHITE, 0xff883e),
        "IN" => rows!(
            0xff9933,
            WHITE,
            0x138808,
            Disc(75.0, 50.0, 14.0, 0x000080),
            Disc(75.0, 50.0, 10.0, WHITE),
            Disc(75.0, 50.0, 3.0, 0x000080)
        ),
        "IS" => nordic!(0x02529c, WHITE, 0xdc1e35),
        "IT" => columns!(0x009246, WHITE, 0xce2b37),
        "JP" => &[
            Rect(0.0, 0.0, WIDTH, HEIGHT, WHITE),
            Disc(75.0, 50.0, 30.0, 0xbc002d),
        ],
        "KZ" => &[
            Rect(0.0, 0.0, WIDTH, HEIGHT, 0x00afca),
            Disc(75.0, 45.0, 21.0, 0xfec50c),
        ],
        "LT" => rows!(0xfdb913, 0x006a44, 0xc1272d),
        "LV" => &[
            Rect(0.0, 0.0, WIDTH, HEIGHT, 0x9e3039),
            Rect(0.0, 40.0, WIDTH, 60.0, WHITE),
        ],
        "MX" => columns!(0x006847, WHITE, 0xce1126, Disc(75.0, 50.0, 12.0, 0x8c6a3f)),
        "NL" => rows!(0xae1c28, WHITE, 0x21468b),
        "NO" => nordic!(0xba0c2f, WHITE, 0x00205b),
        "NZ" => NZ,
        "PL" => rows!(WHITE, 0xdc143c),
        "PT" => &[
            Rect(0.0, 0.0, WIDTH, HEIGHT, 0xff0000),
            Rect(0.0, 0.0, 60.0, HEIGHT, 0x006600),
            Disc(60.0, 50.0, 20.0, 0xffcc00),
            Disc(60.0, 50.0, 11.0, 0xff0000),
            Disc(60.0, 50.0, 7.0, WHITE),
        ],
        "RO" => columns!(0x002b7f, 0xfcd116, 0xce1126),
        "RU" => rows!(WHITE, 0x0039a6, 0xd52b1e),
        "SE" => nordic!(0x006aa7, 0xfecc02, 0xfecc02),
        "TR" => &[
            Rect(0.0, 0.0, WIDTH, HEIGHT, 0xe30a17),
            Disc(52.0, 50.0, 25.0, WHITE),
            Disc(58.0, 50.0, 20.0, 0xe30a17),
            Star(86.0, 50.0, 13.0, 5, WHITE),
        ],
        "UA" => rows!(0x0057b7, 0xffd700),
        "US" => US,
        "VN" => &[
            Rect(0.0, 0.0, WIDTH, HEIGHT, 0xda251d),
            Star(75.0, 53.0, 31.0, 5, 0xffff00),
        ],
        _ => return None,
    };
    Some(Flag(shapes))
}

impl Flag {
    /// Its colour (red, green, blue) at a point of the [`WIDTH`] x [`HEIGHT`] box.
    pub fn color(&self, x: f32, y: f32) -> (u8, u8, u8) {
        let [_, r, g, b] = color_at(self.0, x, y).to_be_bytes();
        (r, g, b)
    }
}

fn color_at(shapes: &[Paint], x: f32, y: f32) -> Color {
    shapes
        .iter()
        .rev()
        .find_map(|shape| shape.color(x, y))
        .unwrap_or(WHITE)
}

impl Paint {
    /// Its colour when it covers the point.
    fn color(&self, x: f32, y: f32) -> Option<Color> {
        let (inside, color) = match *self {
            Rect(left, top, right, bottom, c) => {
                ((left..right).contains(&x) && (top..bottom).contains(&y), c)
            }
            Disc(cx, cy, r, c) => ((x - cx).hypot(y - cy) <= r, c),
            Star(cx, cy, r, points, c) => (in_star(x - cx, y - cy, r, points), c),
            Line(x0, y0, x1, y1, half, c) => {
                let (dx, dy) = (x1 - x0, y1 - y0);
                let distance = ((x - x0) * dy - (y - y0) * dx).abs() / dx.hypot(dy);
                (distance <= half, c)
            }
            Triangle(p, c) => {
                let side = |a: (f32, f32), b: (f32, f32)| {
                    (b.0 - a.0) * (y - a.1) - (b.1 - a.1) * (x - a.0)
                };
                let sides = [side(p[0], p[1]), side(p[1], p[2]), side(p[2], p[0])];
                (
                    sides.iter().all(|s| *s >= 0.0) || sides.iter().all(|s| *s <= 0.0),
                    c,
                )
            }
            Canton => {
                let inside = x < WIDTH / 2.0 && y < HEIGHT / 2.0;
                return inside.then(|| color_at(GB, x * 2.0, y * 2.0));
            }
        };
        inside.then_some(color)
    }
}

/// Whether the point (from the center) is in a star of radius `r`.
fn in_star(x: f32, y: f32, r: f32, points: u32) -> bool {
    use std::f32::consts::{PI, TAU};
    /// Inner corners at this part of the radius.
    const INNER: f32 = 0.45;
    let half = PI / points as f32;
    // The angle from the nearest point, 0 at the point and `half` at the corner between two.
    let angle = x.atan2(-y).rem_euclid(TAU / points as f32);
    let angle = angle.min(2.0 * half - angle);
    // The edge from the point (r, 0) to the corner: its distance from the center at this angle.
    let inner = r * INNER;
    let edge = r * inner * half.sin() / (inner * (half - angle).sin() + r * angle.sin());
    x.hypot(y) <= edge
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flags_by_country() {
        let ru = find("RU").unwrap();
        assert_eq!(ru.color(75.0, 10.0), (0xff, 0xff, 0xff));
        assert_eq!(ru.color(75.0, 50.0), (0x00, 0x39, 0xa6));
        assert_eq!(ru.color(75.0, 90.0), (0xd5, 0x2b, 0x1e));
        // The canton's red cross, a star, the field.
        let au = find("AU").unwrap();
        assert_eq!(au.color(37.5, 25.0), (0xc8, 0x10, 0x2e));
        assert_eq!(au.color(37.5, 75.0), (0xff, 0xff, 0xff));
        assert_eq!(au.color(80.0, 90.0), (0x01, 0x21, 0x69));
        assert!(find("").is_none());
        assert!(find("XX").is_none());
    }

    #[test]
    fn stars_point_up() {
        assert!(in_star(0.0, 0.0, 10.0, 5));
        assert!(in_star(0.0, -9.5, 10.0, 5));
        assert!(!in_star(0.0, 9.5, 10.0, 5));
        assert!(!in_star(0.0, -10.5, 10.0, 5));
    }
}
