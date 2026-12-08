//! The symbols of the remote's header and footer that McHarmony draws as simple shapes: the battery,
//! the button that flips to the devices, the gesture tab and the menu button. Each is a few polygons in the size
//! and place of the symbol firmware 4.15.330 shows, and nothing here draws them.
//!
//! A point is `(x, y)` in pixels of the remote's screen, measured from the top left corner of the
//! symbol's box.

/// How a [`Shape`] is painted.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Paint {
    /// The closed polygon is filled.
    Fill,
    /// The line through the points is stroked at this width, closed back to its first point
    /// when `closed` is true.
    Stroke {
        /// Width of the line.
        width: f32,
        /// Whether the line runs from the last point back to the first.
        closed: bool,
    },
}

/// One polygon or line of a [`Symbol`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shape {
    /// The corners, in the symbol's box.
    pub points: &'static [(f32, f32)],
    /// How the shape is painted.
    pub paint: Paint,
}

/// A symbol of the remote's header or footer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Symbol {
    /// The battery while it charges, in the header: an outline with a nub on the right and a
    /// bolt inside.
    Battery,
    /// The button in the footer that flips to the devices: a panel seen at an angle, its near
    /// edge filled and its far side outlined.
    Flip,
    /// The tab in the middle of the footer while an activity runs: a shape rising to a rounded
    /// point, which the owner pulls up for the gestures.
    Gesture,
    /// The menu button in the footer: three bars one above the other.
    Menu,
}

/// Width of the line of an outline.
const OUTLINE_WIDTH: f32 = 1.0;

/// The battery's outline.
const BATTERY_BODY: &[(f32, f32)] = &[(1.5, 5.5), (17.5, 5.5), (17.5, 15.5), (1.5, 15.5)];

/// The nub on the battery's right side.
const BATTERY_NUB: &[(f32, f32)] = &[(18.0, 8.0), (20.0, 8.0), (20.0, 13.0), (18.0, 13.0)];

/// The bolt inside the battery, lying on its side.
const BATTERY_BOLT: &[(f32, f32)] = &[
    (4.8, 12.0),
    (8.2, 9.0),
    (9.8, 9.8),
    (13.8, 9.0),
    (10.4, 12.0),
    (8.8, 11.2),
];

/// The far side of the flip button's panel, an outline from its top to its bottom.
const FLIP_FAR_SIDE: &[(f32, f32)] = &[(14.0, 0.5), (6.5, 5.0), (6.5, 19.0), (14.0, 23.5)];

/// The near edge of the flip button's panel, filled.
const FLIP_NEAR_EDGE: &[(f32, f32)] = &[
    (14.0, 0.2),
    (15.5, 0.6),
    (19.0, 4.2),
    (19.0, 19.8),
    (15.5, 23.4),
    (14.0, 23.8),
];

/// The gesture tab: straight flanks up to a rounded point, and a flat foot.
const GESTURE_TAB: &[(f32, f32)] = &[
    (0.7, 11.2),
    (0.7, 8.3),
    (10.6, 1.6),
    (11.5, 0.9),
    (12.5, 0.6),
    (13.5, 0.9),
    (14.4, 1.6),
    (24.3, 8.3),
    (24.3, 11.2),
];

/// The menu button's bars, from top to bottom.
const MENU_BARS: [&[(f32, f32)]; 3] = [
    &[(3.0, 4.0), (23.0, 4.0), (23.0, 6.0), (3.0, 6.0)],
    &[(3.0, 11.0), (23.0, 11.0), (23.0, 13.0), (3.0, 13.0)],
    &[(3.0, 18.0), (23.0, 18.0), (23.0, 20.0), (3.0, 20.0)],
];

impl Symbol {
    /// Returns the width and height of the symbol's box, the size of the firmware's picture.
    #[must_use]
    pub const fn size(self) -> (f32, f32) {
        match self {
            Self::Battery => (22.0, 22.0),
            Self::Flip => (24.0, 24.0),
            Self::Gesture => (25.0, 17.0),
            Self::Menu => (32.0, 24.0),
        }
    }

    /// Returns the shapes of the symbol, in the order they are painted.
    #[must_use]
    pub const fn shapes(self) -> &'static [Shape] {
        match self {
            Self::Battery => &[
                Shape {
                    points: BATTERY_BODY,
                    paint: Paint::Stroke {
                        width: OUTLINE_WIDTH,
                        closed: true,
                    },
                },
                Shape {
                    points: BATTERY_NUB,
                    paint: Paint::Fill,
                },
                Shape {
                    points: BATTERY_BOLT,
                    paint: Paint::Fill,
                },
            ],
            Self::Flip => &[
                Shape {
                    points: FLIP_FAR_SIDE,
                    paint: Paint::Stroke {
                        width: OUTLINE_WIDTH,
                        closed: false,
                    },
                },
                Shape {
                    points: FLIP_NEAR_EDGE,
                    paint: Paint::Fill,
                },
            ],
            Self::Gesture => &[Shape {
                points: GESTURE_TAB,
                paint: Paint::Fill,
            }],
            Self::Menu => &[
                Shape {
                    points: MENU_BARS[0],
                    paint: Paint::Fill,
                },
                Shape {
                    points: MENU_BARS[1],
                    paint: Paint::Fill,
                },
                Shape {
                    points: MENU_BARS[2],
                    paint: Paint::Fill,
                },
            ],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every symbol.
    const SYMBOLS: [Symbol; 4] = [Symbol::Battery, Symbol::Flip, Symbol::Gesture, Symbol::Menu];

    /// Every point of every shape lies inside its symbol's box, so nothing spills over its
    /// neighbors.
    #[test]
    fn keeps_every_shape_inside_its_box() {
        for symbol in SYMBOLS {
            let (width, height) = symbol.size();
            for shape in symbol.shapes() {
                for &(x, y) in shape.points {
                    assert!(
                        (0.0..=width).contains(&x) && (0.0..=height).contains(&y),
                        "{symbol:?} has ({x}, {y}) outside {width} x {height}"
                    );
                }
            }
        }
    }
}
