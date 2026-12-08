//! Lays out a [`Content`] as widgets. Nothing here decides what is shown, only where.
//!
//! The window has a header with the backup buttons on the left and the remote's state on the
//! right, and below it three columns: the sidebar with the devices and activities, the picture of
//! the remote in the middle, and the detail of the selection on the right. The areas are set
//! apart by their background and the space between them, without lines.
//!
//! While a key's presses are edited, their editor lies over the columns to the right of the
//! remote's picture, at a height that follows the key's.

use iced::border::{self, Border};
use iced::widget::canvas::{Frame, Geometry, LineJoin, Path, Stroke};
use iced::widget::{
    Space, button, canvas, column, container, image, mouse_area, pick_list, responsive, row,
    scrollable, stack, svg, text, text_input,
};
use iced::{
    Color, Element, Fill, FillPortion, Font, Padding, Point, Rectangle, Renderer, Shadow, Size,
    Theme, Vector, mouse,
};

use crate::app::Message;
use crate::content::{
    Content, Detail, DetailRow, KeyEditor, NameDraft, PressChoice, Section, SectionBody, Sidebar,
    SidebarRow, Status,
};
use crate::fonts;
use crate::icons::Icon;
use crate::keys::TouchKey;
use crate::picture::{FocusRings, Picture, Pictures};
use crate::texts::Texts;
use crate::theme::{
    self, CONTROL_LABEL_COLOR, EDITED_KEY_COLOR, POPOVER_SHADOW_COLOR, SECTION_TITLE_COLOR,
};

/// The id of the field in which the selection gets a new name, which the app focuses when the
/// field opens.
pub const NAME_FIELD: &str = "name";

/// The style function of a button, such as iced's `button::text` or [`selected`].
type ButtonStyle = fn(&Theme, button::Status) -> button::Style;

/// Font size of ordinary text.
const TEXT_SIZE: f32 = 15.0;

/// Font size of the title of the detail column, the name of the selection.
const DETAIL_TITLE_SIZE: f32 = 22.0;

/// Space in logical pixels between two related elements, such as two rows.
const SPACING: f32 = 8.0;

/// Space in logical pixels between two sections, and between a column's edge and its content.
const PADDING: f32 = 20.0;

/// Width of the sidebar in logical pixels.
const SIDEBAR_WIDTH: f32 = 240.0;

/// Width of the detail column in logical pixels.
const DETAIL_WIDTH: f32 = 380.0;

/// Corner radius of every control, such as a button or a sidebar row, in logical pixels.
const CONTROL_RADIUS: f32 = 8.0;

/// Space in logical pixels between the left or right edge of a control and its label, the same
/// in a button and in a sidebar row, so that a row's name stays in place when it is selected.
const CONTROL_HORIZONTAL_PADDING: f32 = 14.0;

/// Space in logical pixels between the header's top and bottom edges and its tallest content,
/// the backup buttons.
const HEADER_VERTICAL_PADDING: f32 = 14.0;

/// Space in logical pixels above and below the label of a button in the header.
const BUTTON_VERTICAL_PADDING: f32 = 5.0;

/// Width and height of an icon in logical pixels, a little more than the cap height of ordinary
/// text, so that an icon beside a label looks as tall as its capitals.
const ICON_SIZE: f32 = 16.0;

/// Space in logical pixels between an icon and the text after it.
const ICON_GAP: f32 = 8.0;

/// Space in logical pixels above and below the name in a sidebar row, so that the highlight of a
/// selected row leaves room around it.
const ROW_VERTICAL_PADDING: f32 = 6.0;

/// Space in logical pixels around the icon of a button that shows only an icon.
const ICON_BUTTON_PADDING: f32 = 6.0;

/// Width in logical pixels of the border of a text field and of a choice list.
const FIELD_BORDER_WIDTH: f32 = 1.0;

/// Space in logical pixels between the text of the name field and its border.
const NAME_FIELD_PADDING: [f32; 2] = [4.0, 10.0];

/// Space in logical pixels between the name field and the hint below it.
const HINT_GAP: f32 = 4.0;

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

/// How much wider than an assigned key's ring the ring of the edited key is drawn.
const EDITED_RING_WIDTH_FACTOR: f32 = 1.6;

/// Lays out the whole window: the top bar above the three columns.
pub fn window<'a>(
    content: Content<'a>,
    texts: &'a Texts,
    pictures: &'a Pictures,
    scale_factor: f32,
) -> Element<'a, Message> {
    let Content {
        can_save,
        backup_name,
        problem,
        picture,
        marked_keys,
        status,
        sidebar: sidebar_content,
        detail: detail_content,
        unsaved,
        name_draft,
        editable_keys,
        key_editor,
    } = content;
    let edited_key = key_editor.as_ref().map(|editor| editor.key);
    let columns = row![
        container(sidebar(sidebar_content))
            .width(SIDEBAR_WIDTH)
            .height(Fill),
        container(stage(
            picture,
            Keys {
                marked: marked_keys,
                edited: edited_key,
                editable: editable_keys,
            },
            pictures,
            scale_factor
        ))
        .width(Fill)
        .height(Fill)
        .padding(PADDING),
        container(detail(detail_content, name_draft, texts))
            .width(DETAIL_WIDTH)
            .height(Fill),
    ];
    let columns: Element<'a, Message> = match (picture, key_editor) {
        (Some(picture), Some(editor)) => stack![columns, key_editor_beside(picture, editor)].into(),
        _ => columns.into(),
    };
    column![
        header(texts, can_save, backup_name, unsaved, problem, status),
        columns
    ]
    .into()
}

/// The header, on a background darker than the window's: on the left the buttons that open and
/// save a backup, the name of the opened backup, [`Texts::unsaved`] while `unsaved` is `true`,
/// and why the last opening or saving failed, on the right the remote's state.
fn header<'a>(
    texts: &'a Texts,
    can_save: bool,
    backup_name: Option<&'a str>,
    unsaved: bool,
    problem: Option<&'a str>,
    status: Status<'a>,
) -> Element<'a, Message> {
    let mut bar = row![
        control(
            texts.open_backup,
            BUTTON_VERTICAL_PADDING,
            header_button,
            fonts::CONTROL_LABEL
        )
        .on_press(Message::OpenBackup),
        control(
            texts.save_backup,
            BUTTON_VERTICAL_PADDING,
            header_button,
            fonts::CONTROL_LABEL
        )
        .on_press_maybe(can_save.then_some(Message::SaveBackup)),
    ]
    .spacing(SPACING)
    .align_y(iced::Center);
    if let Some(name) = backup_name {
        bar = bar.push(capitals_centered(
            row![
                text(texts.backup_label)
                    .size(TEXT_SIZE)
                    .style(text::secondary),
                text(name).size(TEXT_SIZE),
            ]
            .spacing(SPACING),
        ));
    }
    if unsaved {
        bar = bar.push(capitals_centered(
            text(texts.unsaved).size(TEXT_SIZE).style(text::warning),
        ));
    }
    if let Some(problem) = problem {
        bar = bar.push(capitals_centered(
            text(problem).size(TEXT_SIZE).style(text::danger),
        ));
    }
    let bar = bar
        .push(Space::new().width(Fill))
        .push(capitals_centered(remote_status(status)))
        .spacing(PADDING)
        .align_y(iced::Center);
    container(bar)
        .padding(Padding::from([HEADER_VERTICAL_PADDING, PADDING]))
        .width(Fill)
        .style(|theme: &Theme| {
            container::Style::default().background(theme::header_background(theme))
        })
        .into()
}

/// The sidebar: the sections of devices and activities, or the note in their place.
fn sidebar(sidebar: Sidebar<'_>) -> Element<'_, Message> {
    let body: Element<'_, Message> = match sidebar {
        Sidebar::Note(note) => dimmed(note),
        Sidebar::Sections(sections) => column(
            sections
                .into_iter()
                .map(|section| section_card(section, sidebar_rows)),
        )
        .spacing(PADDING)
        .into(),
    };
    scrollable(container(body).padding(PADDING).width(Fill))
        .height(Fill)
        .into()
}

/// The rows of a sidebar section, one under the other, each across the card.
fn sidebar_rows(rows: Vec<SidebarRow<'_>>) -> Element<'_, Message> {
    column(rows.into_iter().map(sidebar_row)).into()
}

/// One sidebar row: the name as a button that selects it, lit while it is the selection.
fn sidebar_row(row: SidebarRow<'_>) -> Element<'_, Message> {
    let (style, font) = if row.is_selected {
        (selected as ButtonStyle, fonts::CONTROL_LABEL)
    } else {
        (button::text as ButtonStyle, fonts::BODY)
    };
    control(row.name, ROW_VERTICAL_PADDING, style, font)
        .on_press(Message::Select(row.selection))
        .width(Fill)
        .into()
}

/// The remote's state in one line: a sentence, or pairs of a label and a value side by side.
fn remote_status(status: Status<'_>) -> Element<'_, Message> {
    match status {
        Status::Notice(notice) => dimmed(notice),
        Status::Remote(rows) => row(rows.into_iter().map(|(label, value)| {
            row![
                text(label).size(TEXT_SIZE).style(text::secondary),
                text(value).size(TEXT_SIZE),
            ]
            .spacing(SPACING)
            .into()
        }))
        .spacing(PADDING)
        .into(),
    }
}

/// The keys of the picture that the stage draws or lets be clicked.
struct Keys {
    /// The keys that get a focus ring in [`theme::ACCENT`].
    marked: Vec<TouchKey>,
    /// The key whose presses the editor shows, which gets a wider ring in [`EDITED_KEY_COLOR`],
    /// or `None`.
    edited: Option<TouchKey>,
    /// Whether a click on a key sends [`Message::KeyClicked`].
    editable: bool,
}

/// The middle column: the remote's picture, filling the column's height and scaling with the
/// window, with the screen drawn behind its display area, the focus ring of each marked key drawn
/// around it and the ring of the edited key over them, at the same scale as the picture. While
/// the keys are editable, a click on one sends [`Message::KeyClicked`]. Empty while there is no
/// picture.
fn stage(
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
            .width(placement.size.width)
            .height(placement.size.height);
        let rings = canvas(picture.focus_rings(&keys.marked, slot))
            .width(placement.size.width)
            .height(placement.size.height);
        let edited = canvas(EditedRing(
            picture.focus_rings(keys.edited.as_slice(), slot),
        ))
        .width(placement.size.width)
        .height(placement.size.height);
        let mut layers = stack![screen, remote, rings, edited];
        if keys.editable {
            layers = layers.push(
                canvas(KeyPicker { picture, slot })
                    .width(placement.size.width)
                    .height(placement.size.height),
            );
        }
        container(
            layers
                .width(placement.size.width)
                .height(placement.size.height),
        )
        .center(Fill)
        .into()
    })
    .into()
}

/// Strokes the focus rings in [`theme::ACCENT`] over the picture, whose top left corner is the
/// canvas's. Round joins keep the corner where two segments meet as smooth as the segments.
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

/// The editor of a key over the columns: to the right of the remote's picture, which the stage
/// fits into its padded column, and as near to the height of the key's middle as the column's
/// height allows. The space above and below the editor share the free height in the ratio of the
/// key's distance from the top and from the bottom of the column.
fn key_editor_beside(picture: Picture, editor: KeyEditor<'_>) -> Element<'_, Message> {
    responsive(move |columns| {
        let slot = Size::new(
            columns.width - SIDEBAR_WIDTH - DETAIL_WIDTH - 2.0 * PADDING,
            columns.height - 2.0 * PADDING,
        );
        let placement = picture.placement(slot);
        let picture_origin = Point::new(
            SIDEBAR_WIDTH + PADDING + (slot.width - placement.size.width) / 2.0,
            (slot.height - placement.size.height) / 2.0,
        );
        let key_middle = picture
            .key_area(editor.key, slot)
            .map_or(slot.height / 2.0, |area| {
                picture_origin.y + area.y + area.height / 2.0
            })
            .clamp(0.0, slot.height);
        let card = key_editor_card(editor.clone());
        container(
            column![
                Space::new().height(FillPortion(portion(key_middle))),
                card,
                Space::new().height(FillPortion(portion(slot.height - key_middle))),
            ]
            .height(Fill),
        )
        .padding(Padding {
            top: PADDING,
            bottom: PADDING,
            left: picture_origin.x + placement.size.width + KEY_EDITOR_GAP,
            right: 0.0,
        })
        .into()
    })
    .into()
}

/// Returns `length` in logical pixels as a share of [`FillPortion`], at least 1, so that a key at
/// the very top or bottom still leaves the space on that side a share.
fn portion(length: f32) -> u16 {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "the length is a window height, between 0 and far below u16::MAX"
    )]
    let share = length.round() as u16;
    share.max(1)
}

/// The card of the editor of a key: a title band with the keyboard icon, the editor's title and
/// a cross that closes it, and below it the choice of every press.
fn key_editor_card(editor: KeyEditor<'_>) -> Element<'_, Message> {
    let close = icon_button(Icon::Close, button::text, Some(Message::CancelEditing));
    let body = column(editor.presses.into_iter().map(press_choice))
        .spacing(SPACING)
        .padding(Padding::from([0.0, CONTROL_HORIZONTAL_PADDING]));
    container(column![
        section_title(Icon::Keyboard, editor.title, Some(close), None, true),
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
/// shows what it does now and sends [`Message::Assign`] with the chosen entry.
fn press_choice(choice: PressChoice<'_>) -> Element<'_, Message> {
    let press = choice.press;
    column![
        dimmed(choice.label),
        pick_list(choice.options, Some(choice.current), move |chosen| {
            Message::Assign(press, chosen)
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
        }),
    ]
    .spacing(CHOICE_LABEL_GAP)
    .into()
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

/// The detail column: the title of the selection and its sections, or nothing.
fn detail<'a>(
    detail: Option<Detail<'a>>,
    name_draft: Option<NameDraft<'a>>,
    texts: &'a Texts,
) -> Element<'a, Message> {
    let Some(detail) = detail else {
        return Space::new().into();
    };
    let sections = detail
        .sections
        .into_iter()
        .map(|section| section_card(section, detail_rows));
    let title = match name_draft {
        Some(draft) => name_field(draft, texts),
        None => row![
            text(detail.title)
                .size(DETAIL_TITLE_SIZE)
                .font(fonts::TITLE),
            icon_button(Icon::Pencil, button::text, Some(Message::StartRename)),
        ]
        .spacing(SPACING)
        .align_y(iced::Center)
        .into(),
    };
    scrollable(
        container(column![inset(title)].extend(sections).spacing(PADDING))
            .padding(PADDING)
            .width(Fill),
    )
    .height(Fill)
    .into()
}

/// The field of a new name in place of the detail's title, in the title's font: the typed text
/// in a field with an accent border, which sends [`Message::NameChanged`] on every change and
/// [`Message::KeepName`] on Return, a check mark that keeps the name while it can be kept, a
/// cross that discards it, and the hint below.
fn name_field<'a>(draft: NameDraft<'a>, texts: &'a Texts) -> Element<'a, Message> {
    let field = text_input("", draft.text)
        .id(NAME_FIELD)
        .on_input(Message::NameChanged)
        .on_submit(Message::KeepName)
        .size(DETAIL_TITLE_SIZE)
        .font(fonts::TITLE)
        .padding(Padding::from(NAME_FIELD_PADDING))
        .width(Fill)
        .style(|theme: &Theme, status| text_input::Style {
            background: theme::header_background(theme).into(),
            border: Border {
                radius: border::radius(CONTROL_RADIUS),
                width: FIELD_BORDER_WIDTH,
                color: theme::ACCENT,
            },
            ..text_input::default(theme, status)
        });
    column![
        row![
            field,
            icon_button(
                Icon::Check,
                selected,
                draft.can_keep.then_some(Message::KeepName)
            ),
            icon_button(Icon::Close, header_button, Some(Message::CancelEditing)),
        ]
        .spacing(SPACING)
        .align_y(iced::Center),
        dimmed(texts.rename_hint),
    ]
    .spacing(HINT_GAP)
    .into()
}

/// A button that shows only `icon`, [`ICON_SIZE`] square in [`CONTROL_LABEL_COLOR`], drawn in
/// `style` with the rounded corners of every control. It sends `message` when clicked, and is
/// disabled while `message` is `None`.
fn icon_button<'a>(
    icon: Icon,
    style: ButtonStyle,
    message: Option<Message>,
) -> Element<'a, Message> {
    button(svg(icon.handle()).width(ICON_SIZE).height(ICON_SIZE).style(
        |_theme: &Theme, _status| svg::Style {
            color: Some(CONTROL_LABEL_COLOR),
        },
    ))
    .padding(ICON_BUTTON_PADDING)
    .style(rounded(style))
    .on_press_maybe(message)
    .into()
}

/// The rows of a detail section, [`SPACING`] apart and moved in to where a section title's icon
/// starts.
fn detail_rows<'a>(rows: Vec<DetailRow>) -> Element<'a, Message> {
    inset(column(rows.into_iter().map(detail_row)).spacing(SPACING))
}

/// One detail row: the label, and its lines dimmed below it.
fn detail_row<'a>(row: DetailRow) -> Element<'a, Message> {
    column![text(row.label).size(TEXT_SIZE)]
        .extend(
            row.lines
                .into_iter()
                .map(|line| text(line).size(TEXT_SIZE).style(text::secondary).into()),
        )
        .into()
}

/// A section of the sidebar or the detail column as one card that stands out from the window: the
/// section's title band on top, and below it the body on [`theme::section_body_background`], with
/// square corners at the top and the rounded corners of a control at the bottom. The body holds
/// the section's rows laid out by `rows`, or its note, dimmed and moved in to where the title's
/// icon starts. It has [`SPACING`] above its content and the same below it. A collapsed section
/// is its title band alone.
fn section_card<'a, Row>(
    section: Section<'a, Row>,
    rows: fn(Vec<Row>) -> Element<'a, Message>,
) -> Element<'a, Message> {
    let color = *SECTION_TITLE_COLOR;
    let caret = section
        .disclosure
        .map(|disclosure| icon_beside_text(disclosure.caret, color));
    let toggle = section
        .disclosure
        .map(|disclosure| Message::ToggleSection(disclosure.kind));
    let body = match section.body {
        SectionBody::Rows(list) => rows(list),
        SectionBody::Note(note) => inset(dimmed(note)),
        SectionBody::Collapsed => {
            return section_title(section.icon, section.title, caret, toggle, false);
        }
    };
    column![
        section_title(section.icon, section.title, caret, toggle, true),
        container(body)
            .padding(Padding {
                top: SPACING,
                bottom: SPACING,
                ..Padding::ZERO
            })
            .width(Fill)
            .style(|theme: &Theme| {
                container::Style::default()
                    .background(theme::section_body_background(theme))
                    .border(border::rounded(border::bottom(CONTROL_RADIUS)))
            }),
    ]
    .into()
}

/// The title band of a section card: the section's icon and bold text, both in
/// [`SECTION_TITLE_COLOR`], on a band across the column in [`theme::section_title_background`],
/// with the rounded corners of a control at the top. Its icon starts where the text of a row
/// starts, its text follows after [`ICON_GAP`], and both sit centered on the band's middle.
///
/// While `has_body` is `true` the band has square corners at the bottom, where the card's body
/// joins it, and otherwise the rounded corners of a control there as well. The band ends in
/// `end` when there is one, such as the caret of a collapsible section, and a click anywhere on
/// it sends `on_press` when there is one.
fn section_title<'a>(
    icon: Icon,
    title: impl text::IntoFragment<'a>,
    end: Option<Element<'a, Message>>,
    on_press: Option<Message>,
    has_body: bool,
) -> Element<'a, Message> {
    let color = *SECTION_TITLE_COLOR;
    let corners = if has_body {
        border::top(CONTROL_RADIUS)
    } else {
        border::radius(CONTROL_RADIUS)
    };
    let mut band = row![
        icon_beside_text(icon, color),
        text(title).size(TEXT_SIZE).font(fonts::TITLE).color(color),
    ]
    .spacing(ICON_GAP)
    .align_y(iced::Center);
    if let Some(end) = end {
        band = band.push(Space::new().width(Fill)).push(end);
    }
    let band = container(band)
        .padding(label_padding(ROW_VERTICAL_PADDING))
        .width(Fill)
        .style(move |theme: &Theme| {
            container::Style::default()
                .background(theme::section_title_background(theme))
                .border(border::rounded(corners))
        });
    match on_press {
        Some(message) => mouse_area(band).on_press(message).into(),
        None => band.into(),
    }
}

/// An icon in front of ordinary text in a row that centers its items vertically: [`ICON_SIZE`]
/// square, tinted with `tint`, the color of the text beside it, so that it matches the text.
/// Every icon of the window goes through here.
///
/// The row centers the icon on the middle of the text's line box, above the middle of its
/// capitals by [`capital_lift`], so the icon is moved down by that much and its middle lands on
/// the capitals' middle. Its secondary layer keeps the opacity its file sets, so the tint keeps
/// Phosphor's duotone look.
fn icon_beside_text<'a>(icon: Icon, tint: Color) -> Element<'a, Message> {
    container(
        svg(icon.handle())
            .width(ICON_SIZE)
            .height(ICON_SIZE)
            .style(move |_theme: &Theme, _status| svg::Style { color: Some(tint) }),
    )
    .padding(Padding {
        top: padding_for_shift(capital_lift()),
        ..Padding::ZERO
    })
    .into()
}

/// Moves `content` right by [`CONTROL_HORIZONTAL_PADDING`], so that text outside a control or a
/// section title starts where a control's label and a section title's icon start.
fn inset<'a>(content: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    container(content)
        .padding(Padding {
            left: CONTROL_HORIZONTAL_PADDING,
            ..Padding::ZERO
        })
        .into()
}

/// A dimmed sentence, such as the note of an empty section.
fn dimmed(note: &str) -> Element<'_, Message> {
    text(note).size(TEXT_SIZE).style(text::secondary).into()
}

/// A control with a text label, such as a button or a sidebar row: the label in `font` at the
/// ordinary text size, [`CONTROL_HORIZONTAL_PADDING`] to its left and right and
/// `vertical_padding` above and below it, drawn in `style` with the rounded corners of every
/// control.
///
/// The label's capital letters sit centered between the top and the bottom of the control. iced
/// centers the label's line box, in which Barlow's capitals sit lower than the middle by
/// [`fonts::CAP_CENTER_DROP`], so the padding moves that share of the text size from the top to
/// the bottom. The control keeps its height.
fn control(
    label: &str,
    vertical_padding: f32,
    style: ButtonStyle,
    font: Font,
) -> button::Button<'_, Message> {
    button(text(label).size(TEXT_SIZE).font(font))
        .padding(label_padding(vertical_padding))
        .style(rounded(style))
}

/// The padding around a label on a filled band, such as a control's or a section title's:
/// [`CONTROL_HORIZONTAL_PADDING`] to the left and right, and `vertical_padding` above and below
/// with [`capital_lift`] moved from the top to the bottom, so that the label's capitals sit
/// centered and the band keeps its height.
fn label_padding(vertical_padding: f32) -> Padding {
    let lift = capital_lift();
    Padding {
        top: vertical_padding - lift,
        bottom: vertical_padding + lift,
        left: CONTROL_HORIZONTAL_PADDING,
        right: CONTROL_HORIZONTAL_PADDING,
    }
}

/// How far ordinary text moves up so that the middle of its capital letters, rather than the
/// middle of its line box, sits where iced centers it: [`fonts::CAP_CENTER_DROP`] of
/// [`TEXT_SIZE`], in logical pixels.
fn capital_lift() -> f32 {
    *fonts::CAP_CENTER_DROP * TEXT_SIZE
}

/// Wraps ordinary text that a row centers vertically, so that the middle of its capital letters
/// lands on the row's middle, as a control's label does. The wrapper holds the text at its top
/// and moves it up by [`capital_lift`] through [`padding_for_shift`].
fn capitals_centered<'a>(content: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    container(content)
        .padding(Padding {
            bottom: padding_for_shift(capital_lift()),
            ..Padding::ZERO
        })
        .into()
}

/// Returns the padding on one side of an element that a row centers vertically which moves the
/// element's content by `shift` toward the other side: twice `shift`, because the row centers
/// the padded element as a whole, so the content moves by only half of the padding.
fn padding_for_shift(shift: f32) -> f32 {
    2.0 * shift
}

/// The style of a button in the header: filled like iced's secondary button, with its label in
/// [`CONTROL_LABEL_COLOR`]. The button sets its label in [`fonts::CONTROL_LABEL`].
fn header_button(theme: &Theme, status: button::Status) -> button::Style {
    let mut style = button::secondary(theme, status);
    use_control_label_color(&mut style);
    style
}

/// The style of a selected sidebar row: filled with the accent like iced's primary button, with
/// its name in [`CONTROL_LABEL_COLOR`]. The row sets its name in [`fonts::CONTROL_LABEL`].
fn selected(theme: &Theme, status: button::Status) -> button::Style {
    let mut style = button::primary(theme, status);
    use_control_label_color(&mut style);
    style
}

/// Sets the label of `style` to [`CONTROL_LABEL_COLOR`] at the opacity `style` gives its label,
/// so that a disabled button, whose label iced fades, stays faded.
fn use_control_label_color(style: &mut button::Style) {
    style.text_color = CONTROL_LABEL_COLOR.scale_alpha(style.text_color.a);
}

/// Gives the buttons of `style` the rounded corners of every control.
fn rounded(style: ButtonStyle) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |theme, status| {
        let base = style(theme, status);
        button::Style {
            border: Border {
                radius: border::radius(CONTROL_RADIUS),
                ..base.border
            },
            ..base
        }
    }
}
