//! Lays out the editor of a key's presses, which lies over the columns to the right of the
//! remote's picture, at a height that follows the key's. [`placement`] decides where, from the
//! same layout values the window's columns use, and [`beside`] only lays the card out there.

use iced::border::{self, Border};
use iced::widget::{Space, button, column, container, pick_list, responsive, text_input};
use iced::{Element, Fill, FillPortion, Padding, Shadow, Size, Theme, Vector};

use crate::app::Message;
use crate::content::{KeyEditor, PressChoice};
use crate::icons::Icon;
use crate::keys::TouchKey;
use crate::layout::{
    self, CONTROL_HORIZONTAL_PADDING, CONTROL_RADIUS, FIELD_BORDER_WIDTH, PADDING, SIDEBAR_WIDTH,
    SPACING, TEXT_SIZE,
};
use crate::picture::Picture;
use crate::theme::{self, POPOVER_SHADOW_COLOR};

/// Width in logical pixels of the editor of a key.
const KEY_EDITOR_WIDTH: f32 = 300.0;

/// Space in logical pixels between the remote's picture and the editor of a key beside it.
const KEY_EDITOR_GAP: f32 = 12.0;

/// Space in logical pixels between the label of a press and its choice list.
const CHOICE_LABEL_GAP: f32 = 4.0;

/// Space in logical pixels between a choice list's text and its border.
const CHOICE_PADDING: [f32; 2] = [6.0, 10.0];

/// How far the shadow under the editor of a key falls below it, in logical pixels.
const POPOVER_SHADOW_OFFSET: f32 = 6.0;

/// How far the shadow under the editor of a key blurs, in logical pixels.
const POPOVER_SHADOW_BLUR: f32 = 22.0;

/// Where the editor of a key lies over the window's columns.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EditorPlacement {
    /// Distance in whole logical pixels of the editor's left edge from the columns' left edge:
    /// [`KEY_EDITOR_GAP`] to the right of the picture.
    pub left: u16,
    /// The share of the column's free height above the editor, at least 1.
    pub above: u16,
    /// The share of the column's free height below the editor, at least 1.
    pub below: u16,
}

/// Returns where the editor of `key` lies over columns of the size `columns`, beside `picture`
/// as the stage fits it into its slot, [`layout::stage_slot`]. The space above and below the
/// editor share the column's free height in the ratio of the key's middle's distance from the
/// top and from the bottom of the slot, so the editor sits as near to the key's height as the
/// column allows. A key the picture does not have counts as one in the slot's middle.
#[must_use]
pub fn placement(picture: Picture, key: TouchKey, columns: Size) -> EditorPlacement {
    let slot = layout::stage_slot(columns);
    let size = picture.placement(slot).size;
    let picture_left = SIDEBAR_WIDTH + PADDING + (slot.width - size.width) / 2.0;
    let picture_top = (slot.height - size.height) / 2.0;
    let key_middle = picture
        .key_area(key, slot)
        .map_or(slot.height / 2.0, |area| {
            picture_top + area.y + area.height / 2.0
        })
        .clamp(0.0, slot.height);
    EditorPlacement {
        left: whole_pixels(picture_left + size.width + KEY_EDITOR_GAP),
        above: whole_pixels(key_middle).max(1),
        below: whole_pixels(slot.height - key_middle).max(1),
    }
}

/// Returns `length` in logical pixels rounded to whole pixels, 0 for a negative length.
fn whole_pixels(length: f32) -> u16 {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "the length is a window length, between 0 and far below u16::MAX, and a \
                  negative one saturates at 0"
    )]
    let whole = length.round() as u16;
    whole
}

/// The editor of a key over the columns, where [`placement`] puts it.
pub fn beside(picture: Picture, editor: KeyEditor<'_>) -> Element<'_, Message> {
    responsive(move |columns| {
        let placement = placement(picture, editor.key.key, columns);
        container(
            column![
                Space::new().height(FillPortion(placement.above)),
                card(editor.clone()),
                Space::new().height(FillPortion(placement.below)),
            ]
            .height(Fill),
        )
        .padding(Padding {
            top: PADDING,
            bottom: PADDING,
            left: f32::from(placement.left),
            right: 0.0,
        })
        .into()
    })
    .into()
}

/// The card of the editor of a key: a title band with the keyboard icon, the editor's title and
/// a cross that closes it, and below it the choice of every press.
fn card(editor: KeyEditor<'_>) -> Element<'_, Message> {
    let close = layout::icon_button(Icon::Close, button::text, Some(Message::CancelEditing));
    let body = column(editor.presses.into_iter().map(press_choice))
        .spacing(SPACING)
        .padding(Padding::from([0.0, CONTROL_HORIZONTAL_PADDING]));
    container(column![
        layout::section_title(Icon::Keyboard, editor.title, Some(close), None, true),
        container(body)
            .padding(Padding {
                top: SPACING,
                bottom: PADDING,
                ..Padding::ZERO
            })
            .width(Fill),
    ])
    .width(KEY_EDITOR_WIDTH)
    .style(|theme: &Theme| {
        container::Style::default()
            .background(theme::section_body_background(theme))
            .border(border::rounded(CONTROL_RADIUS))
            .shadow(Shadow {
                color: POPOVER_SHADOW_COLOR,
                offset: Vector::new(0.0, POPOVER_SHADOW_OFFSET),
                blur_radius: POPOVER_SHADOW_BLUR,
            })
    })
    .into()
}

/// The choice of one press: its label, dimmed, above a list of what the press can do, which
/// shows what it does now and sends [`Message::Assign`] with the chosen command. A press that
/// cannot be chosen shows what it does now in a disabled field instead.
fn press_choice(choice: PressChoice<'_>) -> Element<'_, Message> {
    let press = choice.press;
    let field: Element<'_, Message> = if choice.enabled {
        pick_list(choice.options, Some(choice.current), move |chosen| {
            Message::Assign(press, chosen.command)
        })
        .text_size(TEXT_SIZE)
        .padding(Padding::from(CHOICE_PADDING))
        .width(Fill)
        .style(|theme: &Theme, status| {
            let base = pick_list::default(theme, status);
            pick_list::Style {
                background: theme::header_background(theme).into(),
                border: Border {
                    radius: border::radius(CONTROL_RADIUS),
                    width: FIELD_BORDER_WIDTH,
                    ..base.border
                },
                ..base
            }
        })
        .into()
    } else {
        text_input("", &choice.current.label)
            .size(TEXT_SIZE)
            .padding(Padding::from(CHOICE_PADDING))
            .width(Fill)
            .style(|theme: &Theme, status| {
                let base = text_input::default(theme, status);
                text_input::Style {
                    background: theme::header_background(theme).into(),
                    border: Border {
                        radius: border::radius(CONTROL_RADIUS),
                        width: FIELD_BORDER_WIDTH,
                        ..base.border
                    },
                    ..base
                }
            })
            .into()
    };
    column![layout::dimmed(choice.label), field]
        .spacing(CHOICE_LABEL_GAP)
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::DETAIL_WIDTH;

    /// The key at the top of the Touch, which switches the activity off.
    const TOP_KEY: TouchKey = TouchKey("off");

    /// A key of the bottom row of the Touch.
    const BOTTOM_KEY: TouchKey = TouchKey("green");

    /// Height in logical pixels of the slot the tests fit the picture into.
    const SLOT_HEIGHT: f32 = 600.0;

    /// Width in logical pixels of a slot wide enough that only its height limits the picture.
    const WIDE_SLOT: f32 = 10_000.0;

    /// How much wider than the picture the second window of a test is.
    const EXTRA_WIDTH: f32 = 200.0;

    /// Returns the size of the columns whose stage slot is `slot`: the slot with the sidebar, the
    /// detail column and the stage's padding around it.
    fn columns_around(slot: Size) -> Size {
        Size::new(
            slot.width + SIDEBAR_WIDTH + DETAIL_WIDTH + 2.0 * PADDING,
            slot.height + 2.0 * PADDING,
        )
    }

    /// Returns the size the Touch takes up in a slot [`SLOT_HEIGHT`] tall and wide enough.
    fn touch_size() -> Size {
        Picture::HarmonyTouch
            .placement(Size::new(WIDE_SLOT, SLOT_HEIGHT))
            .size
    }

    /// The editor starts [`KEY_EDITOR_GAP`] to the right of the picture, whose column centers it:
    /// in a slot as wide as the picture, right after the slot, and in a wider window by half the
    /// extra width further right.
    #[test]
    fn puts_the_editor_beside_the_picture() {
        let snug = columns_around(Size::new(touch_size().width, SLOT_HEIGHT));
        let left = placement(Picture::HarmonyTouch, TOP_KEY, snug).left;
        let expected = SIDEBAR_WIDTH + PADDING + touch_size().width + KEY_EDITOR_GAP;
        assert!(
            (f32::from(left) - expected).abs() <= 1.0,
            "{left} != {expected}"
        );
        let wide = Size::new(snug.width + EXTRA_WIDTH, snug.height);
        let moved = placement(Picture::HarmonyTouch, TOP_KEY, wide).left;
        assert!((f32::from(moved - left) - EXTRA_WIDTH / 2.0).abs() <= 1.0);
    }

    /// The free height above and below the editor follows the key's height: a key at the top
    /// leaves little above, a key at the bottom little below, and the shares split the slot at
    /// the key's middle.
    #[test]
    fn follows_the_height_of_the_key() {
        let columns = columns_around(Size::new(touch_size().width, SLOT_HEIGHT));
        let top = placement(Picture::HarmonyTouch, TOP_KEY, columns);
        let bottom = placement(Picture::HarmonyTouch, BOTTOM_KEY, columns);
        assert!(top.above < top.below);
        assert!(bottom.above > bottom.below);
        let slot = Size::new(touch_size().width, SLOT_HEIGHT);
        let area = Picture::HarmonyTouch
            .key_area(TOP_KEY, slot)
            .expect("the Touch has the key");
        let middle = area.y + area.height / 2.0;
        assert!((f32::from(top.above) - middle).abs() <= 1.0);
        assert!((f32::from(top.above + top.below) - SLOT_HEIGHT).abs() <= 1.0);
    }

    /// In a slot too narrow for the picture to fill its height, the column centers the picture
    /// vertically, and the key's middle moves down with it.
    #[test]
    fn follows_a_picture_centered_in_a_narrow_slot() {
        let narrow = Size::new(touch_size().width / 2.0, SLOT_HEIGHT);
        let picture_top = (SLOT_HEIGHT - Picture::HarmonyTouch.placement(narrow).size.height) / 2.0;
        let area = Picture::HarmonyTouch
            .key_area(TOP_KEY, narrow)
            .expect("the Touch has the key");
        let top = placement(Picture::HarmonyTouch, TOP_KEY, columns_around(narrow));
        let middle = picture_top + area.y + area.height / 2.0;
        assert!((f32::from(top.above) - middle).abs() <= 1.0, "{top:?}");
    }

    /// A key the picture does not have counts as one in the slot's middle.
    #[test]
    fn centers_the_editor_of_an_unknown_key() {
        let columns = columns_around(Size::new(touch_size().width, SLOT_HEIGHT));
        let unknown = placement(Picture::HarmonyTouch, TouchKey("keypad"), columns);
        assert_eq!(unknown.above, unknown.below);
    }
}
