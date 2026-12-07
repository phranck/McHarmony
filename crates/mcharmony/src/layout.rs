//! Lays out a [`Content`] as widgets. Nothing here decides what is shown, only where.
//!
//! The window has a top bar with the backup buttons, and below it three columns: the sidebar
//! with the devices and activities and the remote's state at its bottom, the picture of the
//! remote in the middle, and the detail of the selection on the right.

use iced::widget::{
    Space, button, column, container, image, responsive, row, rule, scrollable, stack, text,
};
use iced::{Color, Element, Fill, Font, Padding, Theme, font};

use crate::app::Message;
use crate::content::{
    Content, Detail, DetailRow, DetailSection, Sidebar, SidebarRow, SidebarSection, Status,
};
use crate::picture::{Picture, Pictures};
use crate::texts::Texts;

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

/// Width of the lines between the top bar and the columns and between two columns, in logical
/// pixels.
const LINE_WIDTH: f32 = 1.0;

/// Padding inside a sidebar row, in logical pixels, so that the highlight of a selected row
/// leaves room around its name.
const ROW_PADDING: f32 = 6.0;

/// Color the window draws behind the transparent display area of a remote's picture. It shows a
/// screen that is switched off, which is black and sits darker than the background of the theme.
const SCREEN_OFF_COLOR: Color = Color::BLACK;

/// The font of section titles: the default family in bold.
const TITLE_FONT: Font = Font {
    weight: font::Weight::Bold,
    ..Font::DEFAULT
};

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
        status,
        sidebar: sidebar_content,
        detail: detail_content,
    } = content;
    let columns = row![
        container(sidebar(sidebar_content, status))
            .width(SIDEBAR_WIDTH)
            .height(Fill),
        rule::vertical(LINE_WIDTH),
        container(stage(picture, pictures, scale_factor))
            .width(Fill)
            .height(Fill)
            .padding(PADDING),
        rule::vertical(LINE_WIDTH),
        container(detail(detail_content))
            .width(DETAIL_WIDTH)
            .height(Fill),
    ];
    column![
        top_bar(texts, can_save, backup_name, problem),
        rule::horizontal(LINE_WIDTH),
        columns,
    ]
    .into()
}

/// The top bar: the buttons that open and save a backup, the name of the opened backup, and
/// why the last opening or saving failed.
fn top_bar<'a>(
    texts: &'a Texts,
    can_save: bool,
    backup_name: Option<&'a str>,
    problem: Option<&'a str>,
) -> Element<'a, Message> {
    let mut bar = row![
        button(text(texts.open_backup).size(TEXT_SIZE))
            .on_press(Message::OpenBackup)
            .style(button::secondary),
        button(text(texts.save_backup).size(TEXT_SIZE))
            .on_press_maybe(can_save.then_some(Message::SaveBackup))
            .style(button::secondary),
    ]
    .spacing(SPACING)
    .align_y(iced::Center);
    if let Some(name) = backup_name {
        bar = bar.push(
            row![
                text(texts.backup_label)
                    .size(TEXT_SIZE)
                    .style(text::secondary),
                text(name).size(TEXT_SIZE),
            ]
            .spacing(SPACING),
        );
    }
    if let Some(problem) = problem {
        bar = bar.push(text(problem).size(TEXT_SIZE).style(text::danger));
    }
    container(bar.spacing(PADDING)).padding(SPACING).into()
}

/// The sidebar: the sections of devices and activities, or the note in their place, and the
/// remote's state at the bottom.
fn sidebar<'a>(sidebar: Sidebar<'a>, status: Status<'a>) -> Element<'a, Message> {
    let body: Element<'a, Message> = match sidebar {
        Sidebar::Note(note) => dimmed(note),
        Sidebar::Sections(sections) => column(sections.into_iter().map(sidebar_section))
            .spacing(PADDING)
            .into(),
    };
    column![
        scrollable(container(body).padding(PADDING).width(Fill)).height(Fill),
        rule::horizontal(LINE_WIDTH),
        container(remote_status(status)).padding(PADDING),
    ]
    .into()
}

/// One sidebar section: its title, then its rows or its note.
fn sidebar_section(section: SidebarSection<'_>) -> Element<'_, Message> {
    let rows: Element<'_, Message> = if section.rows.is_empty() {
        dimmed(section.empty_note)
    } else {
        column(section.rows.into_iter().map(sidebar_row)).into()
    };
    column![section_title(section.title), rows]
        .spacing(SPACING)
        .into()
}

/// One sidebar row: the name as a button that selects it, lit while it is the selection.
fn sidebar_row(row: SidebarRow<'_>) -> Element<'_, Message> {
    let style = if row.is_selected {
        button::primary
    } else {
        button::text
    };
    button(text(row.name).size(TEXT_SIZE))
        .on_press(Message::Select(row.selection))
        .style(style)
        .padding(ROW_PADDING)
        .width(Fill)
        .into()
}

/// The remote's state: a sentence, or rows of a label and a value.
fn remote_status(status: Status<'_>) -> Element<'_, Message> {
    match status {
        Status::Notice(notice) => dimmed(notice),
        Status::Remote(rows) => column(rows.into_iter().map(|(label, value)| {
            row![
                text(label).size(TEXT_SIZE).style(text::secondary),
                text(value).size(TEXT_SIZE),
            ]
            .spacing(SPACING)
            .into()
        }))
        .spacing(SPACING)
        .into(),
    }
}

/// The middle column: the remote's picture, filling the column's height and scaling with the
/// window, with the screen drawn behind its display area. Empty while there is no picture.
fn stage(picture: Option<Picture>, pictures: &Pictures, scale_factor: f32) -> Element<'_, Message> {
    let Some(picture) = picture else {
        return Space::new().into();
    };
    responsive(move |slot| {
        let placement = picture.placement(slot);
        let screen = container(
            Space::new()
                .width(placement.display.width)
                .height(placement.display.height),
        )
        .style(|_theme: &Theme| container::Style::default().background(SCREEN_OFF_COLOR));
        let screen = container(screen).padding(Padding {
            top: placement.display.y,
            left: placement.display.x,
            ..Padding::ZERO
        });
        let remote = image(pictures.handle(picture, slot, scale_factor))
            .width(placement.size.width)
            .height(placement.size.height);
        container(
            stack![screen, remote]
                .width(placement.size.width)
                .height(placement.size.height),
        )
        .center(Fill)
        .into()
    })
    .into()
}

/// The detail column: the name of the selection and its sections, or nothing.
fn detail(detail: Option<Detail<'_>>) -> Element<'_, Message> {
    let Some(detail) = detail else {
        return Space::new().into();
    };
    let sections = detail.sections.into_iter().map(detail_section);
    scrollable(
        container(
            column![text(detail.title).size(DETAIL_TITLE_SIZE).font(TITLE_FONT)]
                .extend(sections)
                .spacing(PADDING),
        )
        .padding(PADDING)
        .width(Fill),
    )
    .height(Fill)
    .into()
}

/// One detail section: its title, then its rows or its note.
fn detail_section(section: DetailSection<'_>) -> Element<'_, Message> {
    let body: Element<'_, Message> = match (section.rows.is_empty(), section.empty_note) {
        (true, Some(note)) => dimmed(note),
        _ => column(section.rows.into_iter().map(detail_row))
            .spacing(SPACING)
            .into(),
    };
    column![section_title(section.title), body]
        .spacing(SPACING)
        .into()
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

/// The dimmed, bold title of a section.
fn section_title(title: &str) -> Element<'_, Message> {
    text(title)
        .size(TEXT_SIZE)
        .font(TITLE_FONT)
        .style(text::secondary)
        .into()
}

/// A dimmed sentence, such as the note of an empty section.
fn dimmed(note: &str) -> Element<'_, Message> {
    text(note).size(TEXT_SIZE).style(text::secondary).into()
}
