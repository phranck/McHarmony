//! The picture of the connected remote, rendered from its 3D model in `model/touch`.
//!
//! The base render exists in several scales, which `model/touch/README.md` describes. The GPU
//! renderer samples an image without mipmaps, so a picture drawn at a fraction of its pixel size
//! flickers along sharp edges. [`Pictures::handle`] therefore picks the smallest scale whose pixels
//! still cover every device pixel the picture is drawn on.
//!
//! The render's size, its scales, its display area and the focus ring of every key come from
//! `model/touch/renders/buttons.json`, which `build.rs` turns into the constants below.

use iced::widget::image::Handle;
use iced::{Point, Rectangle, Size};
use mcharmony_config::KeyName;
use mcharmony_protocol::Model;

use crate::keys::TouchKey;

include!(concat!(env!("OUT_DIR"), "/touch_render.rs"));

/// One cubic Bézier segment of a focus ring's centerline. It starts where the segment before it
/// ends, or at the start of its path.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Curve {
    /// The control point the segment leaves its start toward.
    pub control_a: Point,
    /// The control point the segment arrives at its end from.
    pub control_b: Point,
    /// The point where the segment ends.
    pub end: Point,
}

impl Curve {
    /// Returns the segment with every point's distance from the picture's top left corner
    /// multiplied by `zoom`.
    fn scaled(self, zoom: f32) -> Self {
        Self {
            control_a: scaled(self.control_a, zoom),
            control_b: scaled(self.control_b, zoom),
            end: scaled(self.end, zoom),
        }
    }
}

/// One path of a key's focus ring at scale 1, an entry of the key's `ring` in `buttons.json`.
#[derive(Debug)]
struct RingPath {
    /// Whether the path ends at its start. A ring is open where another key comes too close.
    closed: bool,
    /// The first point of the path, in pixels from the render's top left corner.
    start: Point,
    /// The segments of the path, in pixels from the render's top left corner.
    curves: &'static [Curve],
}

impl RingPath {
    /// Returns the path as the window draws it when one pixel of the scale 1 render takes up
    /// `zoom` logical pixels.
    fn scaled(&self, zoom: f32) -> RingStroke {
        RingStroke {
            closed: self.closed,
            start: scaled(self.start, zoom),
            curves: self.curves.iter().map(|curve| curve.scaled(zoom)).collect(),
        }
    }
}

/// One key of the Touch's picture, an entry of [`TOUCH_KEYS`].
#[derive(Debug)]
struct PictureKey {
    /// The key, by its `id` in `buttons.json`.
    key: TouchKey,
    /// The `ButtonKey` the remote's configuration names the key by, `name` in `buttons.json`.
    name: &'static str,
    /// The paths of the centerline of the key's focus ring, `ring` in `buttons.json`.
    ring: &'static [RingPath],
}

impl PictureKey {
    /// Returns the smallest rectangle around every point of the key's ring at scale 1, the
    /// control points included, in pixels from the render's top left corner.
    fn area(&self) -> Rectangle {
        let points = self.ring.iter().flat_map(|path| {
            std::iter::once(path.start).chain(
                path.curves
                    .iter()
                    .flat_map(|curve| [curve.control_a, curve.control_b, curve.end]),
            )
        });
        let (low, high) = points.fold(
            (
                Point::new(f32::INFINITY, f32::INFINITY),
                Point::new(f32::NEG_INFINITY, f32::NEG_INFINITY),
            ),
            |(low, high), point| {
                (
                    Point::new(low.x.min(point.x), low.y.min(point.y)),
                    Point::new(high.x.max(point.x), high.y.max(point.y)),
                )
            },
        );
        Rectangle::new(low, Size::new(high.x - low.x, high.y - low.y))
    }
}

/// Returns the entry of [`TOUCH_KEYS`] for `key`, or `None` when the Touch has no such key.
fn touch_entry(key: TouchKey) -> Option<&'static PictureKey> {
    TOUCH_KEYS.iter().find(|entry| entry.key == key)
}

/// One path of the focus rings as the window strokes it, in logical pixels from the picture's
/// top left corner.
#[derive(Clone, Debug, PartialEq)]
pub struct RingStroke {
    /// Whether the path ends at its start.
    pub closed: bool,
    /// The first point of the path.
    pub start: Point,
    /// The segments of the path, each starting where the one before it ends.
    pub curves: Vec<Curve>,
}

/// The focus rings of the marked keys, fitted to the picture: the centerline of every ring as
/// paths, and the width their stroke has.
#[derive(Clone, Debug, PartialEq)]
pub struct FocusRings {
    /// Width of the stroke in logical pixels.
    pub width: f32,
    /// The paths of every ring, key after key.
    pub strokes: Vec<RingStroke>,
}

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
    /// Returns the picture of `model`.
    #[must_use]
    pub const fn of(model: Model) -> Self {
        match model {
            Model::HarmonyTouch => Self::HarmonyTouch,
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
                    display: TOUCH_DISPLAY * zoom,
                }
            }
        }
    }

    /// Returns the key of the picture that the remote's configuration names `name`, or `None`
    /// when the picture has no such key.
    #[must_use]
    pub fn key_named(self, name: &str) -> Option<TouchKey> {
        match self {
            Self::HarmonyTouch => TOUCH_KEYS
                .iter()
                .find(|entry| entry.name == name)
                .map(|entry| entry.key),
        }
    }

    /// Returns the name the remote's configuration gives `key`, its `ButtonKey`, or `None` when
    /// the picture has no such key. The configuration crate reads its key names from the same
    /// `buttons.json`, so every key of the picture has one.
    #[must_use]
    pub fn key_name(self, key: TouchKey) -> Option<KeyName> {
        match self {
            Self::HarmonyTouch => touch_entry(key).and_then(|entry| KeyName::of(entry.name)),
        }
    }

    /// Returns the area `key` takes up when the picture is fitted into `slot`, in logical pixels
    /// from the picture's top left corner: the smallest rectangle around its focus ring, or `None`
    /// when the picture has no such key. The ring runs along the key's edge, so the area covers the
    /// key.
    #[must_use]
    pub fn key_area(self, key: TouchKey, slot: Size) -> Option<Rectangle> {
        match self {
            Self::HarmonyTouch => touch_entry(key).map(|entry| entry.area() * touch_zoom(slot)),
        }
    }

    /// Returns the key under `point` when the picture is fitted into `slot`, with `point` in
    /// logical pixels from the picture's top left corner, or `None` when no key is there. Where
    /// the areas of two keys overlap, such as the OK key inside the ring of arrow keys, the
    /// smaller area wins.
    #[must_use]
    pub fn key_at(self, point: Point, slot: Size) -> Option<TouchKey> {
        match self {
            Self::HarmonyTouch => {
                let zoom = touch_zoom(slot);
                TOUCH_KEYS
                    .iter()
                    .map(|entry| (entry.key, entry.area() * zoom))
                    .filter(|(_, area)| area.contains(point))
                    .min_by(|(_, first), (_, second)| first.area().total_cmp(&second.area()))
                    .map(|(key, _)| key)
            }
        }
    }

    /// Returns the focus rings of `keys` when the picture is fitted into `slot`, in the order of
    /// `keys`. A key the picture does not have gets none. The rings grow with the picture, their
    /// stroke included.
    #[must_use]
    pub fn focus_rings(self, keys: &[TouchKey], slot: Size) -> FocusRings {
        match self {
            Self::HarmonyTouch => {
                let zoom = touch_zoom(slot);
                FocusRings {
                    width: TOUCH_RING_WIDTH * zoom,
                    strokes: keys
                        .iter()
                        .filter_map(|&key| touch_entry(key))
                        .flat_map(|entry| entry.ring)
                        .map(|path| path.scaled(zoom))
                        .collect(),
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

/// Returns `point` with its distance from the picture's top left corner multiplied by `zoom`.
fn scaled(point: Point, zoom: f32) -> Point {
    Point::new(point.x * zoom, point.y * zoom)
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

    /// The key `ok`, whose ring runs closed inside its edge.
    const OK: TouchKey = TouchKey("ok");

    /// The key `volumeUp`, the upper half of a rocker, whose ring is open toward the lower half.
    const VOLUME_UP: TouchKey = TouchKey("volumeUp");

    /// A key's ring starts where `buttons.json` puts it at the render's own size, and it grows
    /// with the picture, its stroke included.
    #[test]
    fn scales_a_focus_ring_with_the_picture() {
        let stored = TOUCH_KEYS
            .iter()
            .find(|entry| entry.key == OK)
            .expect("the Touch has an ok key")
            .ring[0]
            .start;
        for zoom in ZOOMS {
            let slot = Size::new(WIDE_SLOT, render_height(1) * zoom);
            let rings = Picture::HarmonyTouch.focus_rings(&[OK], slot);
            assert!(close(rings.width, TOUCH_RING_WIDTH * zoom));
            let [stroke] = rings.strokes.as_slice() else {
                panic!("OK has one ring path");
            };
            assert!(close(stroke.start.x, stored.x * zoom));
            assert!(close(stroke.start.y, stored.y * zoom));
        }
    }

    /// A ring is closed where no other key is near, and open where another key touches.
    #[test]
    fn opens_a_ring_only_toward_a_close_neighbor() {
        let slot = Size::new(WIDE_SLOT, render_height(1));
        let closed = |key| {
            Picture::HarmonyTouch
                .focus_rings(&[key], slot)
                .strokes
                .iter()
                .map(|stroke| stroke.closed)
                .collect::<Vec<_>>()
        };
        assert_eq!(closed(OK), [true]);
        assert_eq!(closed(VOLUME_UP), [false]);
    }

    /// Rings come in the order of the keys asked for, and a key the picture does not have gets
    /// none.
    #[test]
    fn draws_the_rings_of_the_known_keys_in_order() {
        let slot = Size::new(WIDE_SLOT, render_height(1));
        let both = Picture::HarmonyTouch.focus_rings(&[VOLUME_UP, TouchKey("keypad"), OK], slot);
        let volume = Picture::HarmonyTouch.focus_rings(&[VOLUME_UP], slot);
        let ok = Picture::HarmonyTouch.focus_rings(&[OK], slot);
        assert_eq!(both.strokes, [volume.strokes, ok.strokes].concat());
    }

    /// Every key has a ring, every path of it has segments, and a closed path ends at its start.
    #[test]
    fn gives_every_key_a_ring() {
        for entry in &TOUCH_KEYS {
            assert!(!entry.ring.is_empty(), "{:?}", entry.key);
            for path in entry.ring {
                let last = path.curves.last().expect("a path has segments");
                if path.closed {
                    assert!(close(last.end.x, path.start.x), "{:?}", entry.key);
                    assert!(close(last.end.y, path.start.y), "{:?}", entry.key);
                }
            }
        }
    }

    /// The configuration's name of a key finds that key, and a name the picture does not have
    /// finds none.
    #[test]
    fn finds_a_key_by_its_configuration_name() {
        assert_eq!(Picture::HarmonyTouch.key_named("Select"), Some(OK));
        assert_eq!(Picture::HarmonyTouch.key_named("NumberEnter"), None);
    }

    /// Returns the middle of `area`.
    fn middle(area: Rectangle) -> Point {
        Point::new(area.x + area.width / 2.0, area.y + area.height / 2.0)
    }

    /// The area of a key lies around its ring, at the render's own size and grown with the picture,
    /// and a key the picture does not have has none.
    #[test]
    fn places_the_area_of_a_key_around_its_ring() {
        for zoom in ZOOMS {
            let slot = Size::new(WIDE_SLOT, render_height(1) * zoom);
            let area = Picture::HarmonyTouch
                .key_area(OK, slot)
                .expect("the Touch has an ok key");
            let rings = Picture::HarmonyTouch.focus_rings(&[OK], slot);
            let start = rings.strokes[0].start;
            assert!(area.x <= start.x && start.x <= area.x + area.width);
            assert!(area.y <= start.y && start.y <= area.y + area.height);
            assert!(area.width > 0.0 && area.height > 0.0);
            assert!(area.x + area.width < Picture::HarmonyTouch.placement(slot).size.width);
        }
        let slot = Size::new(WIDE_SLOT, render_height(1));
        assert_eq!(
            Picture::HarmonyTouch.key_area(TouchKey("keypad"), slot),
            None
        );
    }

    /// A point in the middle of a key's area finds that key, for every key and at every zoom, and
    /// a point beside the remote finds none.
    #[test]
    fn finds_the_key_under_a_point() {
        for zoom in ZOOMS {
            let slot = Size::new(WIDE_SLOT, render_height(1) * zoom);
            for entry in &TOUCH_KEYS {
                let area = Picture::HarmonyTouch
                    .key_area(entry.key, slot)
                    .expect("every key has an area");
                assert_eq!(
                    Picture::HarmonyTouch.key_at(middle(area), slot),
                    Some(entry.key),
                    "{:?}",
                    entry.key
                );
            }
            assert_eq!(Picture::HarmonyTouch.key_at(Point::ORIGIN, slot), None);
        }
    }

    /// A key of the picture gives the name the configuration knows it by, the reverse of
    /// [`Picture::key_named`], and a key the picture does not have gives none.
    #[test]
    fn names_a_key_as_the_configuration_does() {
        assert_eq!(Picture::HarmonyTouch.key_name(OK), KeyName::of("Select"));
        for entry in &TOUCH_KEYS {
            let name = Picture::HarmonyTouch.key_name(entry.key).expect("a name");
            assert_eq!(
                Picture::HarmonyTouch.key_named(name.as_str()),
                Some(entry.key)
            );
        }
        assert_eq!(Picture::HarmonyTouch.key_name(TouchKey("keypad")), None);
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
