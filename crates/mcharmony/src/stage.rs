//! Lays out the middle column: the remote's picture with the screen behind its display area, the
//! focus rings of the marked keys and of the edited key, and the invisible layer that turns a
//! click on a key into [`Message::KeyClicked`]. Nothing here decides what is shown, only where.

use iced::widget::canvas::{Frame, Geometry, LineJoin, Path, Stroke};
use iced::widget::{Space, canvas, container, image, responsive, stack};
use iced::{Color, Element, Fill, Padding, Rectangle, Renderer, Size, Theme, mouse};

use crate::app::Message;
use crate::keys::TouchKey;
use crate::picture::{FocusRings, Picture, Pictures};
use crate::theme::{self, EDITED_KEY_COLOR};

/// How much wider than an assigned key's ring the ring of the edited key is drawn.
const EDITED_RING_WIDTH_FACTOR: f32 = 1.6;

/// The keys of the picture that the stage draws or lets be clicked.
pub struct Keys {
    /// The keys that get a focus ring in [`theme::ACCENT`].
    pub marked: Vec<TouchKey>,
    /// The key whose presses the editor shows, which gets a wider ring in [`EDITED_KEY_COLOR`],
    /// or `None`.
    pub edited: Option<TouchKey>,
    /// Whether a click on a key sends [`Message::KeyClicked`].
    pub editable: bool,
}

/// The middle column: the remote's picture, filling the column's height and scaling with the
/// window, with the screen drawn behind its display area, the focus ring of each marked key drawn
/// around it and the ring of the edited key over them, at the same scale as the picture. While
/// the keys are editable, a click on one sends [`Message::KeyClicked`]. Empty while there is no
/// picture.
pub fn stage(
    picture: Option<Picture>,
    keys: Keys,
    pictures: &Pictures,
    scale_factor: f32,
) -> Element<'_, Message> {
    let Some(picture) = picture else {
        return Space::new().into();
    };
    responsive(move |slot| {
        let placement = picture.placement(slot);
        let size = placement.size;
        let screen = at(
            container(
                Space::new()
                    .width(placement.display.width)
                    .height(placement.display.height),
            )
            .style(|_theme: &Theme| {
                container::Style::default().background(theme::SCREEN_OFF_COLOR)
            }),
            placement.display,
        );
        let remote = image(pictures.handle(picture, slot, scale_factor))
            .width(size.width)
            .height(size.height);
        let rings = canvas(picture.focus_rings(&keys.marked, slot))
            .width(size.width)
            .height(size.height);
        let mut layers = stack![screen, remote, rings];
        if let Some(edited) = keys.edited {
            layers = layers.push(
                canvas(EditedRing(picture.focus_rings(&[edited], slot)))
                    .width(size.width)
                    .height(size.height),
            );
        }
        if keys.editable {
            layers = layers.push(
                canvas(KeyPicker { picture, slot })
                    .width(size.width)
                    .height(size.height),
            );
        }
        container(layers.width(size.width).height(size.height))
            .center(Fill)
            .into()
    })
    .into()
}

/// Strokes the focus rings in [`theme::ACCENT`] over the picture, whose top left corner is the
/// canvas's.
impl canvas::Program<Message> for FocusRings {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        stroke_rings(self, renderer, bounds, theme::ACCENT, self.width)
    }
}

/// The ring of the key whose presses the editor shows.
struct EditedRing(FocusRings);

/// Strokes the ring in [`EDITED_KEY_COLOR`], [`EDITED_RING_WIDTH_FACTOR`] times as wide as an
/// assigned key's ring, over the picture, whose top left corner is the canvas's.
impl canvas::Program<Message> for EditedRing {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        stroke_rings(
            &self.0,
            renderer,
            bounds,
            EDITED_KEY_COLOR,
            self.0.width * EDITED_RING_WIDTH_FACTOR,
        )
    }
}

/// Strokes the paths of `rings` in `color` and `width` on a canvas of `bounds`. Round joins keep
/// the corner where two segments meet as smooth as the segments.
fn stroke_rings(
    rings: &FocusRings,
    renderer: &Renderer,
    bounds: Rectangle,
    color: Color,
    width: f32,
) -> Vec<Geometry> {
    let mut frame = Frame::new(renderer, bounds.size());
    let stroke = Stroke::default()
        .with_color(color)
        .with_width(width)
        .with_line_join(LineJoin::Round);
    for ring in &rings.strokes {
        let path = Path::new(|builder| {
            builder.move_to(ring.start);
            for curve in &ring.curves {
                builder.bezier_curve_to(curve.control_a, curve.control_b, curve.end);
            }
            if ring.closed {
                builder.close();
            }
        });
        frame.stroke(&path, stroke);
    }
    vec![frame.into_geometry()]
}

/// An invisible layer over the picture fitted into `slot` that turns a click on a key into
/// [`Message::KeyClicked`] and shows a pointing hand over every key.
struct KeyPicker {
    /// The picture under the layer.
    picture: Picture,
    /// The slot the picture is fitted into.
    slot: Size,
}

impl KeyPicker {
    /// Returns the key under the cursor, or `None` when the cursor is over no key or outside
    /// `bounds`, the layer's.
    fn key_under(&self, bounds: Rectangle, cursor: mouse::Cursor) -> Option<TouchKey> {
        let point = cursor.position_in(bounds)?;
        self.picture.key_at(point, self.slot)
    }
}

/// Sends [`Message::KeyClicked`] when the left button goes down over a key and draws nothing.
impl canvas::Program<Message> for KeyPicker {
    type State = ();

    fn update(
        &self,
        _state: &mut Self::State,
        event: &canvas::Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<canvas::Action<Message>> {
        let canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) = event else {
            return None;
        };
        let key = self.key_under(bounds, cursor)?;
        Some(canvas::Action::publish(Message::KeyClicked(key)).and_capture())
    }

    fn draw(
        &self,
        _state: &Self::State,
        _renderer: &Renderer,
        _theme: &Theme,
        _bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        Vec::new()
    }

    fn mouse_interaction(
        &self,
        _state: &Self::State,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        if self.key_under(bounds, cursor).is_some() {
            mouse::Interaction::Pointer
        } else {
            mouse::Interaction::default()
        }
    }
}

/// Places `content` in a stack so that its top left corner sits at the top left corner of
/// `area`, in logical pixels from the stack's top left corner.
fn at<'a>(content: impl Into<Element<'a, Message>>, area: Rectangle) -> Element<'a, Message> {
    container(content)
        .padding(Padding {
            top: area.y,
            left: area.x,
            ..Padding::ZERO
        })
        .into()
}
