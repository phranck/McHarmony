//! Lays out a [`Content`] as widgets. Nothing here decides what is shown, only where.
//!
//! The window has a header with the backup buttons on the left and the remote's state on the
//! right, and below it three columns: the sidebar with the devices and activities, the picture of
//! the remote in the middle, and the detail of the selection on the right. The areas are set
//! apart by their background and the space between them, without lines.

use iced::border::{self, Border};
use iced::widget::canvas::{Frame, Geometry, LineJoin, Path, Stroke};
use iced::widget::{
    Space, button, canvas, column, container, image, mouse_area, responsive, row, scrollable,
    stack, svg, text,
};
use iced::{Color, Element, Fill, Font, Padding, Rectangle, Renderer, Theme, mouse};

use crate::app::Message;
use crate::content::{
    Content, Detail, DetailRow, Disclosure, Section, SectionBody, Sidebar, SidebarRow, Status,
};
use crate::fonts;
use crate::icons::Icon;
use crate::keys::TouchKey;
use crate::picture::{FocusRings, Picture, Pictures};
use crate::screen::Screen;
use crate::screen_drawing::{Background, ScreenDrawing};
use crate::texts::Texts;
use crate::theme::{self, CONTROL_LABEL_COLOR, SECTION_TITLE_COLOR};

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
        screen,
        status,
        sidebar: sidebar_content,
        detail: detail_content,
    } = content;
    let columns = row![
        container(sidebar(sidebar_content))
            .width(SIDEBAR_WIDTH)
            .height(Fill),
        container(stage(picture, screen, marked_keys, pictures, scale_factor))
            .width(Fill)
            .height(Fill)
            .padding(PADDING),
        container(detail(detail_content))
            .width(DETAIL_WIDTH)
            .height(Fill),
    ];
    column![
        header(texts, can_save, backup_name, problem, status),
        columns
    ]
    .into()
}

/// The header, on a background darker than the window's: on the left the buttons that open and
/// save a backup, the name of the opened backup and why the last opening or saving failed, on
/// the right the remote's state.
fn header<'a>(
    texts: &'a Texts,
    can_save: bool,
    backup_name: Option<&'a str>,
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

/// The middle column: the remote's picture, filling the column's height and scaling with the
/// window, with `screen` drawn behind its display area, or a switched off screen while it is
/// `None`, and the focus ring of each of `marked_keys` drawn around its key, at the same scale as
/// the picture. Empty while there is no picture.
fn stage(
    picture: Option<Picture>,
    screen: Option<Screen>,
    marked_keys: Vec<TouchKey>,
    pictures: &Pictures,
    scale_factor: f32,
) -> Element<'_, Message> {
    let Some(picture) = picture else {
        return Space::new().into();
    };
    responsive(move |slot| {
        let placement = picture.placement(slot);
        let display: Element<'_, Message> = match &screen {
            Some(screen) => canvas(ScreenDrawing {
                screen: screen.clone(),
                background: Background::NightSky,
            })
            .width(placement.display.width)
            .height(placement.display.height)
            .into(),
            None => container(
                Space::new()
                    .width(placement.display.width)
                    .height(placement.display.height),
            )
            .style(|_theme: &Theme| container::Style::default().background(theme::SCREEN_OFF_COLOR))
            .into(),
        };
        let screen = at(display, placement.display);
        let remote = image(pictures.handle(picture, slot, scale_factor))
            .width(placement.size.width)
            .height(placement.size.height);
        let rings = canvas(picture.focus_rings(&marked_keys, slot))
            .width(placement.size.width)
            .height(placement.size.height);
        container(
            stack![screen, remote, rings]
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
        let mut frame = Frame::new(renderer, bounds.size());
        let stroke = Stroke::default()
            .with_color(theme::ACCENT)
            .with_width(self.width)
            .with_line_join(LineJoin::Round);
        for ring in &self.strokes {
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

/// The detail column: the name of the selection and its sections, or nothing.
fn detail(detail: Option<Detail<'_>>) -> Element<'_, Message> {
    let Some(detail) = detail else {
        return Space::new().into();
    };
    let sections = detail
        .sections
        .into_iter()
        .map(|section| section_card(section, detail_rows));
    scrollable(
        container(
            column![inset(
                text(detail.title)
                    .size(DETAIL_TITLE_SIZE)
                    .font(fonts::TITLE)
            )]
            .extend(sections)
            .spacing(PADDING),
        )
        .padding(PADDING)
        .width(Fill),
    )
    .height(Fill)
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
    let body = match section.body {
        SectionBody::Rows(list) => rows(list),
        SectionBody::Note(note) => inset(dimmed(note)),
        SectionBody::Collapsed => {
            return section_title(section.icon, section.title, section.disclosure, false);
        }
    };
    column![
        section_title(section.icon, section.title, section.disclosure, true),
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
/// joins it, and otherwise the rounded corners of a control there as well. A band with a
/// `disclosure` ends in its caret in the same color, and a click anywhere on it sends
/// [`Message::ToggleSection`] with the disclosure's kind.
fn section_title(
    icon: Icon,
    title: &str,
    disclosure: Option<Disclosure>,
    has_body: bool,
) -> Element<'_, Message> {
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
    if let Some(disclosure) = disclosure {
        band = band
            .push(Space::new().width(Fill))
            .push(icon_beside_text(disclosure.caret, color));
    }
    let band = container(band)
        .padding(label_padding(ROW_VERTICAL_PADDING))
        .width(Fill)
        .style(move |theme: &Theme| {
            container::Style::default()
                .background(theme::section_title_background(theme))
                .border(border::rounded(corners))
        });
    match disclosure {
        Some(disclosure) => mouse_area(band)
            .on_press(Message::ToggleSection(disclosure.kind))
            .into(),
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
