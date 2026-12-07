//! The picture of the connected remote, rendered from its 3D model in `model/touch`.
//!
//! The base render exists in several scales, which `model/touch/README.md` describes. The GPU
//! renderer samples an image without mipmaps, so a picture drawn at a fraction of its pixel size
//! flickers along sharp edges. [`Pictures::handle`] therefore picks the smallest scale whose pixels
//! still cover every device pixel the picture is drawn on.

use iced::Size;
use iced::widget::image::Handle;
use mcharmony_protocol::Model;

/// Width in pixels of the Touch's base render at scale 1, which `model/touch/renders/buttons.json`
/// gives as `imageSize.width`.
const TOUCH_WIDTH_AT_SCALE_ONE: u16 = 180;

/// Height in pixels of the Touch's base render at scale 1, which `model/touch/renders/buttons.json`
/// gives as `imageSize.height`.
const TOUCH_HEIGHT_AT_SCALE_ONE: u16 = 576;

/// The scales the Touch's base render exists in, smallest first, which
/// `model/touch/renders/buttons.json` lists as `scales`. [`TOUCH_RENDERS`] holds one PNG per scale
/// in the same order.
const TOUCH_SCALES: [u16; 4] = [1, 2, 3, 5];

/// The PNG files of the Touch's base render, one per entry of [`TOUCH_SCALES`] in the same order.
/// They are built into the binary, so the app needs no files beside it.
const TOUCH_RENDERS: [&[u8]; TOUCH_SCALES.len()] = [
    include_bytes!("../../../model/touch/renders/base.png"),
    include_bytes!("../../../model/touch/renders/base@2x.png"),
    include_bytes!("../../../model/touch/renders/base@3x.png"),
    include_bytes!("../../../model/touch/renders/base@5x.png"),
];

/// The pictures the window can show, one per supported remote model.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Picture {
    /// The Harmony Touch seen from straight above.
    HarmonyTouch,
}

impl Picture {
    /// Returns the picture of `model`.
    #[must_use]
    pub const fn of(model: Model) -> Self {
        match model {
            Model::HarmonyTouch => Self::HarmonyTouch,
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

/// Returns the height in logical pixels the Touch takes up when it is fitted into `slot` with its
/// proportions kept.
fn touch_drawn_height(slot: Size) -> f32 {
    slot.height.min(
        slot.width * f32::from(TOUCH_HEIGHT_AT_SCALE_ONE) / f32::from(TOUCH_WIDTH_AT_SCALE_ONE),
    )
}

/// Returns the index into [`TOUCH_SCALES`] of the smallest scale whose height covers the device
/// pixels the Touch is drawn on in `slot`, or the largest scale when none does.
fn touch_scale_index(slot: Size, scale_factor: f32) -> usize {
    let device_height = touch_drawn_height(slot) * scale_factor;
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

    /// Reads the big-endian `u32` at `range` of `bytes`.
    fn read_u32(bytes: &[u8], range: std::ops::Range<usize>) -> u32 {
        u32::from_be_bytes(bytes[range].try_into().expect("four bytes"))
    }

    /// A slot no taller than the scale 1 render on a screen with one pixel per point takes scale 1.
    #[test]
    fn takes_the_smallest_scale_that_covers_the_slot() {
        assert_eq!(touch_scale_index(Size::new(400.0, 576.0), 1.0), 0);
        assert_eq!(touch_scale_index(Size::new(400.0, 577.0), 1.0), 1);
    }

    /// Two device pixels per point double the height the render has to cover.
    #[test]
    fn counts_device_pixels() {
        assert_eq!(touch_scale_index(Size::new(400.0, 576.0), 2.0), 1);
        assert_eq!(touch_scale_index(Size::new(400.0, 700.0), 2.0), 2);
        assert_eq!(touch_scale_index(Size::new(400.0, 1440.0), 2.0), 3);
    }

    /// A slot taller than the largest render covers takes the largest one.
    #[test]
    fn takes_the_largest_scale_for_a_huge_slot() {
        assert_eq!(touch_scale_index(Size::new(2000.0, 4000.0), 2.0), 3);
    }

    /// A narrow slot limits the height through the Touch's proportions.
    #[test]
    fn follows_the_width_of_a_narrow_slot() {
        assert!((touch_drawn_height(Size::new(90.0, 1000.0)) - 288.0).abs() < f32::EPSILON);
        assert!((touch_drawn_height(Size::new(400.0, 500.0)) - 500.0).abs() < f32::EPSILON);
        assert_eq!(touch_scale_index(Size::new(90.0, 1000.0), 2.0), 0);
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
