//! The picture of the connected remote, rendered from its 3D model in `model/touch`.
//!
//! The base render exists in several scales, which `model/touch/README.md` describes. The GPU
//! renderer samples an image without mipmaps, so a picture drawn at a fraction of its pixel size
//! flickers along sharp edges. [`Pictures::handle`] therefore picks the smallest scale whose pixels
//! still cover every device pixel the picture is drawn on.
//!
//! The render's size, its scales and its display area come from
//! `model/touch/renders/buttons.json`, which `build.rs` turns into the constants below.

use iced::widget::image::Handle;
use iced::{Rectangle, Size};
use mcharmony_protocol::Model;

include!(concat!(env!("OUT_DIR"), "/touch_render.rs"));

/// The pictures the window can show, one per supported remote model.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Picture {
    /// The Harmony Touch seen from straight above.
    HarmonyTouch,
}

/// Where a picture and its display sit when the picture is fitted into a slot.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement {
    /// Size of the picture in logical pixels. It keeps the render's proportions and fills the
    /// slot's height or its width, whichever is reached first.
    pub size: Size,
    /// The display area in logical pixels from the picture's top left corner. The render is
    /// transparent there, so the window draws the screen behind it.
    pub display: Rectangle,
}

impl Picture {
    /// Returns the picture of `model`. This is the one place that maps a model to its picture.
    ///
    /// # Parameters
    ///
    /// - `model`: the model of the connected remote.
    ///
    /// # Returns
    ///
    /// The model's picture, or `None` for a model that has no render yet, which is every model but
    /// the Harmony Touch.
    #[must_use]
    pub const fn of(model: Model) -> Option<Self> {
        match model {
            Model::HarmonyTouch => Some(Self::HarmonyTouch),
            Model::HarmonyUltimate
            | Model::HarmonyUltimateOne
            | Model::HarmonyUltimateHome
            | Model::HarmonyElite
            | Model::Harmony950 => None,
        }
    }

    /// Returns where the picture and its display sit when the picture is fitted into `slot`.
    #[must_use]
    pub fn placement(self, slot: Size) -> Placement {
        match self {
            Self::HarmonyTouch => {
                let zoom = touch_zoom(slot);
                Placement {
                    size: Size::new(
                        f32::from(TOUCH_WIDTH_AT_SCALE_ONE) * zoom,
                        f32::from(TOUCH_HEIGHT_AT_SCALE_ONE) * zoom,
                    ),
                    display: Rectangle {
                        x: TOUCH_DISPLAY.x * zoom,
                        y: TOUCH_DISPLAY.y * zoom,
                        width: TOUCH_DISPLAY.width * zoom,
                        height: TOUCH_DISPLAY.height * zoom,
                    },
                }
            }
        }
    }
}

/// The image handles of every picture in every scale.
///
/// iced gives each new handle its own id and caches decoded images by that id, so the handles are
/// created once, when the window opens, and reused on every redraw.
#[derive(Debug)]
pub struct Pictures {
    /// The Touch's base render, one handle per entry of [`TOUCH_SCALES`] in the same order.
    touch: [Handle; TOUCH_SCALES.len()],
}

impl Pictures {
    /// Creates a handle for every embedded render. Nothing is decoded until a handle is drawn.
    #[must_use]
    pub fn new() -> Self {
        Self {
            touch: TOUCH_RENDERS.map(Handle::from_bytes),
        }
    }

    /// Returns the handle of `picture` in the scale that suits a slot of `slot` logical pixels on
    /// a screen with `scale_factor` device pixels per logical pixel.
    #[must_use]
    pub fn handle(&self, picture: Picture, slot: Size, scale_factor: f32) -> &Handle {
        match picture {
            Picture::HarmonyTouch => &self.touch[touch_scale_index(slot, scale_factor)],
        }
    }
}

/// Returns how many logical pixels one pixel of the scale 1 render takes up when the Touch is
/// fitted into `slot` with its proportions kept.
fn touch_zoom(slot: Size) -> f32 {
    (slot.width / f32::from(TOUCH_WIDTH_AT_SCALE_ONE))
        .min(slot.height / f32::from(TOUCH_HEIGHT_AT_SCALE_ONE))
}

/// Returns the index into [`TOUCH_SCALES`] of the smallest scale whose height covers the device
/// pixels the Touch is drawn on in `slot`, or the largest scale when none does.
fn touch_scale_index(slot: Size, scale_factor: f32) -> usize {
    let device_height = f32::from(TOUCH_HEIGHT_AT_SCALE_ONE) * touch_zoom(slot) * scale_factor;
    TOUCH_SCALES
        .iter()
        .position(|scale| f32::from(TOUCH_HEIGHT_AT_SCALE_ONE * scale) >= device_height)
        .unwrap_or(TOUCH_SCALES.len() - 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The eight bytes every PNG file starts with.
    const PNG_SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";

    /// Where a PNG file holds its width in pixels: the first field of the `IHDR` chunk, which
    /// follows the signature, the chunk length and the chunk type.
    const PNG_WIDTH_BYTES: std::ops::Range<usize> = 16..20;

    /// Where a PNG file holds its height in pixels: the field after the width.
    const PNG_HEIGHT_BYTES: std::ops::Range<usize> = 20..24;

    /// Width of a slot wide enough that only its height limits the picture.
    const WIDE_SLOT: f32 = 10_000.0;

    /// Largest difference in logical pixels at which two lengths count as equal.
    const LENGTH_TOLERANCE: f32 = 1e-3;

    /// Device pixels per logical pixel of a screen with twice the density of a plain one.
    const DOUBLE_DENSITY: f32 = 2.0;

    /// Zooms of the picture against its scale 1 render that the display placement is checked at.
    const ZOOMS: [f32; 2] = [1.0, 2.5];

    /// Reads the big-endian `u32` at `range` of `bytes`.
    fn read_u32(bytes: &[u8], range: std::ops::Range<usize>) -> u32 {
        u32::from_be_bytes(bytes[range].try_into().expect("four bytes"))
    }

    /// Returns the height in logical pixels of the Touch's render at `scale`.
    fn render_height(scale: u16) -> f32 {
        f32::from(TOUCH_HEIGHT_AT_SCALE_ONE * scale)
    }

    /// Tells whether two lengths in logical pixels agree within a thousandth of a pixel.
    fn close(first: f32, second: f32) -> bool {
        (first - second).abs() < LENGTH_TOLERANCE
    }

    /// A slot exactly as tall as a render on a screen with one pixel per point takes that render,
    /// and a pixel more takes the next.
    #[test]
    fn takes_the_smallest_scale_that_covers_the_slot() {
        let first = TOUCH_SCALES[0];
        assert_eq!(
            touch_scale_index(Size::new(WIDE_SLOT, render_height(first)), 1.0),
            0
        );
        assert_eq!(
            touch_scale_index(Size::new(WIDE_SLOT, render_height(first) + 1.0), 1.0),
            1
        );
    }

    /// Two device pixels per point double the height the render has to cover.
    #[test]
    fn counts_device_pixels() {
        let points = render_height(TOUCH_SCALES[1]) / DOUBLE_DENSITY;
        assert_eq!(
            touch_scale_index(Size::new(WIDE_SLOT, points), DOUBLE_DENSITY),
            1
        );
        assert_eq!(
            touch_scale_index(Size::new(WIDE_SLOT, points + 1.0), DOUBLE_DENSITY),
            2
        );
    }

    /// A slot taller than the largest render covers takes the largest one.
    #[test]
    fn takes_the_largest_scale_for_a_huge_slot() {
        let largest = TOUCH_SCALES[TOUCH_SCALES.len() - 1];
        let slot = Size::new(WIDE_SLOT, render_height(largest) + 1.0);
        assert_eq!(touch_scale_index(slot, 1.0), TOUCH_SCALES.len() - 1);
    }

    /// A narrow slot limits the picture through the Touch's proportions.
    #[test]
    fn follows_the_width_of_a_narrow_slot() {
        let width = f32::from(TOUCH_WIDTH_AT_SCALE_ONE);
        let placement = Picture::HarmonyTouch.placement(Size::new(width, WIDE_SLOT));
        assert!(close(placement.size.width, width));
        assert!(close(placement.size.height, render_height(1)));
        assert_eq!(touch_scale_index(Size::new(width, WIDE_SLOT), 1.0), 0);
    }

    /// At the render's own size the display sits where `buttons.json` puts it, and it grows with
    /// the picture.
    #[test]
    fn places_the_display_from_buttons_json() {
        for zoom in ZOOMS {
            let slot = Size::new(WIDE_SLOT, render_height(1) * zoom);
            let placement = Picture::HarmonyTouch.placement(slot);
            assert!(close(placement.size.height, slot.height));
            assert!(close(placement.display.x, TOUCH_DISPLAY.x * zoom));
            assert!(close(placement.display.y, TOUCH_DISPLAY.y * zoom));
            assert!(close(placement.display.width, TOUCH_DISPLAY.width * zoom));
            assert!(close(placement.display.height, TOUCH_DISPLAY.height * zoom));
        }
    }

    /// The display lies inside the picture.
    #[test]
    fn keeps_the_display_inside_the_picture() {
        let placement = Picture::HarmonyTouch.placement(Size::new(WIDE_SLOT, render_height(1)));
        assert!(placement.display.x > 0.0 && placement.display.y > 0.0);
        assert!(placement.display.x + placement.display.width < placement.size.width);
        assert!(placement.display.y + placement.display.height < placement.size.height);
    }

    /// Every embedded render is a PNG whose size is its scale times the scale 1 size.
    #[test]
    fn embeds_every_scale_at_its_size() {
        for (bytes, scale) in TOUCH_RENDERS.iter().zip(TOUCH_SCALES) {
            assert!(bytes.starts_with(PNG_SIGNATURE));
            assert_eq!(
                read_u32(bytes, PNG_WIDTH_BYTES),
                u32::from(TOUCH_WIDTH_AT_SCALE_ONE * scale)
            );
            assert_eq!(
                read_u32(bytes, PNG_HEIGHT_BYTES),
                u32::from(TOUCH_HEIGHT_AT_SCALE_ONE * scale)
            );
        }
    }
}
