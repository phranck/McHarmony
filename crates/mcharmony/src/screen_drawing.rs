//! Draws a [`Screen`] into the display area of the remote's picture, in the layout of the
//! remote's own screen. Nothing here decides what the screen shows, only how it looks.
//!
//! Every length below is in pixels of the remote's screen, 240 wide and 320 high, as the firmware
//! 4.15.330 lays it out. The drawing scales them so that the screen fills the display area's
//! height and stands centered in its width, so that its sides hide under the bezel as on the
//! remote.

use std::iter;

use iced::advanced::svg::Svg;
use iced::widget::canvas::{self, Frame, Geometry, Path, gradient};
use iced::widget::text::Alignment;
use iced::{Color, Font, Pixels, Point, Rectangle, Renderer, Size, Theme, alignment, mouse};

use crate::app::Message;
use crate::fonts;
use crate::icons::ScreenIcon;
use crate::screen::{HomeRow, NumpadKey, Page, Screen};
use crate::screen_symbols::{Paint, Symbol};

/// Width of the remote's screen.
const SCREEN_WIDTH: f32 = 240.0;

/// Height of the remote's screen.
const SCREEN_HEIGHT: f32 = 320.0;

/// Height of the header band.
const HEADER_HEIGHT: f32 = 22.0;

/// Shade of the header band over the background.
const HEADER_SHADE: Color = Color::from_rgba(0.0, 0.0, 0.0, 0.2);

/// Space between the screen's left edge and the title, and between the clock and the right edge.
const HEADER_INSET: f32 = 3.0;

/// Height of the middle of the title's line.
const TITLE_MIDDLE: f32 = 9.5;

/// Font size of the title.
const TITLE_SIZE: f32 = 12.0;

/// Color of the title, white at 80 %.
const TITLE_COLOR: Color = Color::from_rgba(1.0, 1.0, 1.0, 0.8);

/// Height of the middle of the clock's line.
const CLOCK_MIDDLE: f32 = 10.0;

/// Font size of the clock.
const CLOCK_SIZE: f32 = 14.0;

/// Width the clock takes, from its right edge to where the battery ends.
const CLOCK_WIDTH: f32 = 36.0;

/// Top of the battery symbol, a pixel above the screen, so that it sits on the clock's middle.
const BATTERY_TOP: f32 = -1.0;

/// Color of the battery, the flip button and the menu button, white as the firmware's pictures of
/// them.
const SYMBOL_COLOR: Color = Color::WHITE;

/// Color of the gesture tab, the light gray 226 of 255 of the firmware's picture
/// `footer/pullup_arrow.png`.
const GESTURE_COLOR: Color = Color::from_rgb(0.886, 0.886, 0.886);

/// Height of the middle of the page dots.
const DOT_MIDDLE: f32 = 25.0;

/// Radius of a page dot.
const DOT_RADIUS: f32 = 2.0;

/// Distance between the middles of two page dots.
const DOT_SPACING: f32 = 16.0;

/// Color of every page dot, white at 40 %. The dot of the shown page is filled twice, which makes
/// it brighter, as firmware 4.15.330 draws it in `drawDots` of `draws/widgets/carousel.lua`.
const DOT_COLOR: Color = Color::from_rgba(1.0, 1.0, 1.0, 0.4);

/// Where the content of a page starts, below the header and its dots.
const CONTENT_TOP: f32 = 32.0;

/// Height of the footer band.
const FOOTER_HEIGHT: f32 = 45.0;

/// Where the content of a page ends, at the footer's top.
const CONTENT_BOTTOM: f32 = SCREEN_HEIGHT - FOOTER_HEIGHT;

/// Shade of the footer band over the background.
const FOOTER_SHADE: Color = Color::from_rgba(0.0, 0.0, 0.0, 0.6);

/// Color of the line on top of the footer.
const FOOTER_LINE_COLOR: Color = Color::from_rgba(0.125, 0.125, 0.125, 0.7);

/// Height of every divider line.
const LINE_WIDTH: f32 = 1.0;

/// Where an icon stands: the left edge and the top of its square, and its size.
#[derive(Clone, Copy, Debug, PartialEq)]
struct IconPlace {
    /// Left edge of the icon's square.
    left: f32,
    /// Top of the icon's square.
    top: f32,
    /// Width and height of the icon's square.
    size: f32,
}

impl IconPlace {
    /// Returns the place moved down by `distance`.
    fn below(self, distance: f32) -> Self {
        Self {
            top: self.top + distance,
            ..self
        }
    }
}

/// The top left corner of the button that flips to the devices, its top below the footer's top.
/// `flipButton` in `juniper/style.lua:1052-1057` centers the picture of 24 by 24 in a button 66
/// wide and 44 high, under the footer's line of 1.
const FLIP_BUTTON: (f32, f32) = (21.0, 11.0);

/// The top left corner of the gesture tab, its top below the footer's top. `newGestureButton` in
/// `juniper/style.lua:3818-3826` sets the picture of 25 by 17 at the bottom of a button 76 wide
/// and 44 high, which `newFooter` (`:873-887`) centers in the footer under its line of 1.
const GESTURE_TAB: (f32, f32) = (107.5, 28.0);

/// The top left corner of the menu button, its top below the footer's top. `newMenuButton` in
/// `juniper/style.lua:3754-3760` centers the picture of 32 by 24 after a left padding of 10 in a
/// button 66 wide and 44 high, which `newFooter` (`:873-887`) sets at the footer's right edge
/// under its line of 1.
const MENU_BUTTON: (f32, f32) = (196.0, 11.0);

/// Height of a row of the home screen, without its divider.
const HOME_ROW_HEIGHT: f32 = 68.0;

/// Left edge of the remote's box for an activity's picture.
const HOME_PICTURE_BOX_LEFT: f32 = 5.0;

/// Width of the remote's box for an activity's picture.
const HOME_PICTURE_BOX_WIDTH: f32 = 45.0;

/// Width and height of the icon that stands in for an activity's picture.
const HOME_PICTURE_SIZE: f32 = 37.0;

/// An activity's picture, centered in the remote's picture box, its top below its row's top.
const HOME_PICTURE: IconPlace = IconPlace {
    left: HOME_PICTURE_BOX_LEFT + (HOME_PICTURE_BOX_WIDTH - HOME_PICTURE_SIZE) / 2.0,
    top: 16.0,
    size: HOME_PICTURE_SIZE,
};

/// Left edge of an activity's name.
const HOME_LABEL_LEFT: f32 = 70.0;

/// Font size of an activity's name.
const HOME_LABEL_SIZE: f32 = 17.0;

/// Color of the divider under a row of the home screen and the command list.
const ROW_LINE_COLOR: Color = Color::from_rgba(0.0, 0.0, 0.0, 0.12);

/// Space between the top of the content and the first command.
const COMMANDS_TOP_GAP: f32 = 6.0;

/// Height of a command's row, without its divider.
const COMMAND_ROW_HEIGHT: f32 = 65.0;

/// Left edge of a command's label: the command window's left padding of 3
/// (`juniper/activitycommands.lua:491`) plus the label's own left padding of 10 in
/// `newMenuItem` (`juniper/style.lua:2716`).
const COMMAND_LABEL_LEFT: f32 = 13.0;

/// Font size of a command's label, `FONT_300_9PT` of `juniper/style.lua:93`. `newMenuItem`
/// (`juniper/style.lua:2802-2806`) takes a font only from its argument `font`, so the
/// `fontType` that `newCommandButton` passes is never read.
const COMMAND_LABEL_SIZE: f32 = 16.0;

/// Space between the screen's sides and a command's divider.
const COMMAND_LINE_INSET: f32 = 3.0;

/// How many cells of the favorites and the numpad stand side by side.
const CELLS_PER_ROW: u8 = 3;

/// Width of a cell of the favorites and the numpad, the screen's width shared by
/// [`CELLS_PER_ROW`] cells.
const CELL_WIDTH: f32 = SCREEN_WIDTH / CELLS_PER_ROW as f32;

/// Height of a favorite's cell, without its divider.
const FAVORITE_HEIGHT: f32 = 81.0;

/// Middle of the place of a favorite's logo below its cell's top, where the dial number stands
/// large while there is no logo.
const FAVORITE_LOGO_MIDDLE: f32 = 33.0;

/// Font size of the dial number in the place of the logo.
const FAVORITE_LOGO_NUMBER_SIZE: f32 = 18.0;

/// Middle of the dial number under the logo below its cell's top.
const FAVORITE_NUMBER_MIDDLE: f32 = 70.0;

/// Font size of the dial number under the logo.
const FAVORITE_NUMBER_SIZE: f32 = 10.0;

/// Color of the lines between the cells of the favorites, white at 107 of 255, the opacity of the
/// firmware's pictures `favlinev.png` and `favlineh.png`.
const CELL_LINE_COLOR: Color = Color::from_rgba(1.0, 1.0, 1.0, 0.42);

/// Height of the remote's numpad, the height of its outline image in `juniper/numpad.lua`.
const NUMPAD_HEIGHT: f32 = 230.0;

/// Heights of the numpad's lines across the screen below its top, the rows of the outline picture
/// `numpad/numpad_outline.png` that `juniper/numpad.lua:123-128` lays under the keys.
const NUMPAD_LINE_ROWS: [f32; 5] = [0.0, 59.0, 117.0, 175.0, 229.0];

/// Color of the numpad's lines, white at 74 of 255, the opacity of the outline picture's lines.
const NUMPAD_LINE_COLOR: Color = Color::from_rgba(1.0, 1.0, 1.0, 0.29);

/// How many rows of keys the numpad has.
const NUMPAD_ROWS: u8 = 4;

/// Height of a row of the numpad, the numpad's height shared by its [`NUMPAD_ROWS`] rows.
const NUMPAD_ROW_HEIGHT: f32 = NUMPAD_HEIGHT / NUMPAD_ROWS as f32;

/// Middle of a key's digit below its row's top.
const NUMPAD_DIGIT_MIDDLE: f32 = 25.0;

/// Font size of a key's digit.
const NUMPAD_DIGIT_SIZE: f32 = 25.0;

/// Middle of a key's letters below its row's top.
const NUMPAD_LETTERS_MIDDLE: f32 = 45.0;

/// Font size of a key's letters.
const NUMPAD_LETTERS_SIZE: f32 = 8.0;

/// Distance between the lines of a text of two lines, as a share of its font size.
const LINE_SPACING: f32 = 1.1;

/// The color stops of the background, from the bottom left corner to the top right one, as
/// shares of the way and colors: a night sky running from violet to dark blue.
const BACKGROUND_STOPS: [(f32, Color); 4] = [
    (0.0, Color::from_rgb(0.478, 0.125, 0.627)),
    (0.45, Color::from_rgb(0.204, 0.141, 0.549)),
    (0.75, Color::from_rgb(0.094, 0.361, 0.745)),
    (1.0, Color::from_rgb(0.024, 0.039, 0.157)),
];

/// Fills the whole screen with the background. It stands in for the background picture the owner
/// chose on the remote, which is firmware artwork, and is the one place that paints it.
fn paint_background(painter: &mut Painter<'_>) {
    let fill = BACKGROUND_STOPS.iter().fold(
        gradient::Linear::new(
            painter.point(0.0, SCREEN_HEIGHT),
            painter.point(SCREEN_WIDTH, 0.0),
        ),
        |fill, (offset, color)| fill.add_stop(*offset, *color),
    );
    let path = Path::rectangle(
        painter.point(0.0, 0.0),
        painter.size(SCREEN_WIDTH, SCREEN_HEIGHT),
    );
    painter.frame.fill(&path, fill);
}

/// The remote's screen as the canvas draws it: a [`Screen`] on the background.
#[derive(Clone, Debug)]
pub struct ScreenDrawing {
    /// What the screen shows.
    pub screen: Screen,
}

/// Draws onto a frame in the remote's screen pixels.
struct Painter<'a> {
    /// The frame drawn on.
    frame: &'a mut Frame,
    /// Logical pixels per screen pixel.
    zoom: f32,
    /// Where the screen's left edge sits in the frame, in logical pixels.
    left: f32,
}

impl Painter<'_> {
    /// Returns the frame's point at `x` and `y` of the screen.
    fn point(&self, x: f32, y: f32) -> Point {
        Point::new(self.left + x * self.zoom, y * self.zoom)
    }

    /// Returns `width` and `height` of the screen in logical pixels.
    fn size(&self, width: f32, height: f32) -> Size {
        Size::new(width * self.zoom, height * self.zoom)
    }

    /// Fills the rectangle at `x` and `y` of `width` and `height` with `color`.
    fn rectangle(&mut self, x: f32, y: f32, width: f32, height: f32, color: Color) {
        let top_left = self.point(x, y);
        let size = self.size(width, height);
        self.frame.fill_rectangle(top_left, size, color);
    }

    /// Writes `text` in `font` at `size` and in `color`, its lines one under the other with their
    /// middles centered on `middle`, aligned to `x` as `align` says. Each line moves up by
    /// [`cap_lift`], so that its capitals sit where the remote's font sets them.
    fn text(
        &mut self,
        text: &str,
        (x, middle): (f32, f32),
        size: f32,
        font: Font,
        color: Color,
        align: Alignment,
    ) {
        let lines: Vec<&str> = text.lines().collect();
        let lift = cap_lift(font, size);
        for (line, offset) in lines.iter().zip(spread(lines.len(), size * LINE_SPACING)) {
            let line_middle = middle + offset - lift;
            self.frame.fill_text(canvas::Text {
                content: (*line).to_owned(),
                position: self.point(x, line_middle),
                color,
                size: Pixels(size * self.zoom),
                font,
                align_x: align,
                align_y: alignment::Vertical::Center,
                ..canvas::Text::default()
            });
        }
    }

    /// Draws `icon` tinted white at `place`.
    fn icon(&mut self, icon: ScreenIcon, place: IconPlace) {
        let bounds = Rectangle::new(
            self.point(place.left, place.top),
            self.size(place.size, place.size),
        );
        self.frame
            .draw_svg(bounds, Svg::new(icon.handle()).color(Color::WHITE));
    }

    /// Paints `symbol` in `color` with the top left corner of its box at `left` and `top`.
    fn symbol(&mut self, symbol: Symbol, (left, top): (f32, f32), color: Color) {
        for shape in symbol.shapes() {
            let path = Path::new(|builder| {
                let mut points = shape
                    .points
                    .iter()
                    .map(|(x, y)| self.point(left + x, top + y));
                if let Some(first) = points.next() {
                    builder.move_to(first);
                    points.for_each(|point| builder.line_to(point));
                }
                if !matches!(shape.paint, Paint::Stroke { closed: false, .. }) {
                    builder.close();
                }
            });
            match shape.paint {
                Paint::Fill => self.frame.fill(&path, color),
                Paint::Stroke { width, .. } => self.frame.stroke(
                    &path,
                    canvas::Stroke::default()
                        .with_color(color)
                        .with_width(width * self.zoom),
                ),
            }
        }
    }

    /// Fills a dot of `radius` around `x` and `y` with `color`.
    fn dot(&mut self, (x, y): (f32, f32), radius: f32, color: Color) {
        let path = Path::circle(self.point(x, y), radius * self.zoom);
        self.frame.fill(&path, color);
    }
}

impl canvas::Program<Message> for ScreenDrawing {
    type State = ();

    /// Draws the background, the page's content clipped above the footer, the header and the
    /// footer, in that order, so that the bands lie over the content.
    fn draw(
        &self,
        _state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let zoom = bounds.height / SCREEN_HEIGHT;
        let left = (bounds.width - SCREEN_WIDTH * zoom) / 2.0;
        let whole = Rectangle::new(Point::ORIGIN, bounds.size());
        frame.with_clip(whole, |clipped| {
            paint_background(&mut Painter {
                frame: clipped,
                zoom,
                left,
            });
        });
        let content = Rectangle::new(
            Point::ORIGIN,
            Size::new(bounds.width, CONTENT_BOTTOM * zoom),
        );
        frame.with_clip(content, |clipped| {
            let mut painter = Painter {
                frame: clipped,
                zoom,
                left,
            };
            match &self.screen.page {
                Page::Home(rows) => home(&mut painter, rows),
                Page::Commands(labels) => commands(&mut painter, labels),
                Page::Favorites(numbers) => favorites(&mut painter, numbers),
                Page::Numpad(keys) => numpad(&mut painter, keys),
            }
        });
        let mut painter = Painter {
            frame: &mut frame,
            zoom,
            left,
        };
        header(&mut painter, &self.screen);
        footer(&mut painter, self.screen.activity_running);
        vec![frame.into_geometry()]
    }
}

/// Draws the header: its band, the title, the clock and the battery on the right, and the page
/// dots while the carousel holds more than one page.
fn header(painter: &mut Painter<'_>, screen: &Screen) {
    painter.rectangle(0.0, 0.0, SCREEN_WIDTH, HEADER_HEIGHT, HEADER_SHADE);
    painter.text(
        &screen.title,
        (HEADER_INSET, TITLE_MIDDLE),
        TITLE_SIZE,
        fonts::SCREEN,
        TITLE_COLOR,
        Alignment::Left,
    );
    let mut right = SCREEN_WIDTH - HEADER_INSET;
    if let Some(clock) = &screen.clock {
        painter.text(
            clock,
            (right, CLOCK_MIDDLE),
            CLOCK_SIZE,
            fonts::SCREEN,
            Color::WHITE,
            Alignment::Right,
        );
        right -= CLOCK_WIDTH;
    }
    let (battery_width, _) = Symbol::Battery.size();
    painter.symbol(
        Symbol::Battery,
        (right - battery_width, BATTERY_TOP),
        SYMBOL_COLOR,
    );
    if screen.page_count > 1 {
        for (index, offset) in spread(screen.page_count, DOT_SPACING).enumerate() {
            let middle = (SCREEN_WIDTH / 2.0 + offset, DOT_MIDDLE);
            painter.dot(middle, DOT_RADIUS, DOT_COLOR);
            if index == screen.current_page {
                painter.dot(middle, DOT_RADIUS, DOT_COLOR);
            }
        }
    }
}

/// Returns the point `(left, top)` moved down by `distance`.
fn below((left, top): (f32, f32), distance: f32) -> (f32, f32) {
    (left, top + distance)
}

/// Draws the footer: its band with the line on top, the flip button, the gesture tab while an
/// activity runs, and the menu button.
fn footer(painter: &mut Painter<'_>, activity_running: bool) {
    let top = CONTENT_BOTTOM;
    painter.rectangle(0.0, top, SCREEN_WIDTH, FOOTER_HEIGHT, FOOTER_SHADE);
    painter.rectangle(0.0, top, SCREEN_WIDTH, LINE_WIDTH, FOOTER_LINE_COLOR);
    painter.symbol(Symbol::Flip, below(FLIP_BUTTON, top), SYMBOL_COLOR);
    if activity_running {
        painter.symbol(Symbol::Gesture, below(GESTURE_TAB, top), GESTURE_COLOR);
    }
    painter.symbol(Symbol::Menu, below(MENU_BUTTON, top), SYMBOL_COLOR);
}

/// Draws the rows of the home screen, each with its picture, its name and a divider below.
fn home(painter: &mut Painter<'_>, rows: &[HomeRow]) {
    let mut top = CONTENT_TOP;
    for row in rows {
        painter.icon(row.picture, HOME_PICTURE.below(top));
        painter.text(
            &row.label,
            (HOME_LABEL_LEFT, top + HOME_ROW_HEIGHT / 2.0),
            HOME_LABEL_SIZE,
            fonts::SCREEN,
            Color::WHITE,
            Alignment::Left,
        );
        painter.rectangle(
            0.0,
            top + HOME_ROW_HEIGHT,
            SCREEN_WIDTH,
            LINE_WIDTH,
            ROW_LINE_COLOR,
        );
        top += HOME_ROW_HEIGHT + LINE_WIDTH;
    }
}

/// Draws the command list, each label with a divider below.
fn commands(painter: &mut Painter<'_>, labels: &[String]) {
    let mut top = CONTENT_TOP + COMMANDS_TOP_GAP;
    for label in labels {
        painter.text(
            label,
            (COMMAND_LABEL_LEFT, top + COMMAND_ROW_HEIGHT / 2.0),
            COMMAND_LABEL_SIZE,
            fonts::SCREEN,
            Color::WHITE,
            Alignment::Left,
        );
        painter.rectangle(
            COMMAND_LINE_INSET,
            top + COMMAND_ROW_HEIGHT,
            SCREEN_WIDTH - 2.0 * COMMAND_LINE_INSET,
            LINE_WIDTH,
            ROW_LINE_COLOR,
        );
        top += COMMAND_ROW_HEIGHT + LINE_WIDTH;
    }
}

/// A line of the numpad, as a rectangle of the remote's screen.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Line {
    /// Left edge.
    x: f32,
    /// Top edge.
    y: f32,
    /// Width.
    width: f32,
    /// Height.
    height: f32,
}

/// Returns the lines of the numpad as the firmware's outline picture draws them: across the
/// screen at [`NUMPAD_LINE_ROWS`] below [`CONTENT_TOP`], and from top to bottom at the right edge
/// of every cell but the last of a row.
fn numpad_lines() -> impl Iterator<Item = Line> {
    let rows = NUMPAD_LINE_ROWS.into_iter().map(|row| Line {
        x: 0.0,
        y: CONTENT_TOP + row,
        width: SCREEN_WIDTH,
        height: LINE_WIDTH,
    });
    let columns = (1..CELLS_PER_ROW).map(|column| Line {
        x: f32::from(column) * CELL_WIDTH - LINE_WIDTH,
        y: CONTENT_TOP,
        width: LINE_WIDTH,
        height: NUMPAD_HEIGHT,
    });
    rows.chain(columns)
}

/// Where the middle of the capital letters of Museo Sans, the remote's font, sits below the middle
/// of its line, as a share of the font size. A negative value means above. Museo Sans 300 and 500
/// of firmware 4.15.330 both have an ascender of 940, a descender of 260 and a cap height of 700
/// in 1000 units, and iced lays out a line as [`fonts::SCREEN_CAP_CENTER_DROP`] says.
const REMOTE_CAP_CENTER_DROP: f32 = -0.01;

/// Returns how far a text in `font` at `size` moves up, so that the middle of its capitals sits
/// where the remote's font puts it: the distance between the two fonts' middles of the
/// capitals. `font` is [`fonts::SCREEN`] or [`fonts::SCREEN_MEDIUM`].
fn cap_lift(font: Font, size: f32) -> f32 {
    let drop = if font == fonts::SCREEN_MEDIUM {
        *fonts::SCREEN_MEDIUM_CAP_CENTER_DROP
    } else {
        *fonts::SCREEN_CAP_CENTER_DROP
    };
    (drop - REMOTE_CAP_CENTER_DROP) * size
}

/// Returns `count` positions `spacing` apart, first to last, whose middle is at 0.
fn spread(count: usize, spacing: f32) -> impl Iterator<Item = f32> {
    let extent: f32 = iter::repeat_n(spacing, count.saturating_sub(1)).sum();
    iter::successors(Some(-extent / 2.0), move |position| {
        Some(position + spacing)
    })
    .take(count)
}

/// Returns the cells of a grid of [`CELLS_PER_ROW`] columns from [`CONTENT_TOP`] down to
/// [`CONTENT_BOTTOM`], whose rows are `row_height` apart, row by row: the left edge and the top of
/// each, and whether it is the last of its row. The last row is the last that starts above the
/// footer, so a caller zips the grid with its items and draws no more than fit.
fn cells(row_height: f32) -> impl Iterator<Item = ((f32, f32), bool)> {
    let per_row = usize::from(CELLS_PER_ROW);
    let columns = iter::successors(Some(0.0), |left| Some(left + CELL_WIDTH)).take(per_row);
    iter::successors(Some(CONTENT_TOP), move |top| Some(top + row_height))
        .take_while(|top| *top < CONTENT_BOTTOM)
        .flat_map(move |top| {
            columns
                .clone()
                .enumerate()
                .map(move |(column, left)| ((left, top), column == per_row - 1))
        })
}

/// Draws the lines of a cell at `left` and `top` of `height`: on its right unless it `ends_row`,
/// and below it.
fn cell_lines(painter: &mut Painter<'_>, ends_row: bool, (left, top): (f32, f32), height: f32) {
    if !ends_row {
        painter.rectangle(
            left + CELL_WIDTH - LINE_WIDTH,
            top,
            LINE_WIDTH,
            height,
            CELL_LINE_COLOR,
        );
    }
    painter.rectangle(
        left,
        top + height - LINE_WIDTH,
        CELL_WIDTH,
        LINE_WIDTH,
        CELL_LINE_COLOR,
    );
}

/// Draws the favorites as a grid of cells. Without a logo the remote sets the dial number large
/// in the logo's place and keeps it small below, and so does the drawing.
fn favorites(painter: &mut Painter<'_>, numbers: &[String]) {
    let row_height = FAVORITE_HEIGHT + LINE_WIDTH;
    for (number, ((left, top), ends_row)) in numbers.iter().zip(cells(row_height)) {
        let center = left + CELL_WIDTH / 2.0;
        painter.text(
            number,
            (center, top + FAVORITE_LOGO_MIDDLE),
            FAVORITE_LOGO_NUMBER_SIZE,
            fonts::SCREEN,
            Color::WHITE,
            Alignment::Center,
        );
        painter.text(
            number,
            (center, top + FAVORITE_NUMBER_MIDDLE),
            FAVORITE_NUMBER_SIZE,
            fonts::SCREEN_MEDIUM,
            Color::WHITE,
            Alignment::Center,
        );
        cell_lines(painter, ends_row, (left, top), row_height);
    }
}

/// Draws the numpad: its lines, and each shown key with its digit and its letters below.
fn numpad(painter: &mut Painter<'_>, keys: &[NumpadKey]) {
    for line in numpad_lines() {
        painter.rectangle(line.x, line.y, line.width, line.height, NUMPAD_LINE_COLOR);
    }
    for (key, ((left, top), _)) in keys.iter().zip(cells(NUMPAD_ROW_HEIGHT)) {
        if !key.shown {
            continue;
        }
        let center = left + CELL_WIDTH / 2.0;
        painter.text(
            key.label,
            (center, top + NUMPAD_DIGIT_MIDDLE),
            NUMPAD_DIGIT_SIZE,
            fonts::SCREEN_MEDIUM,
            Color::WHITE,
            Alignment::Center,
        );
        if let Some(letters) = key.letters {
            painter.text(
                letters,
                (center, top + NUMPAD_LETTERS_MIDDLE),
                NUMPAD_LETTERS_SIZE,
                fonts::SCREEN_MEDIUM,
                Color::WHITE,
                Alignment::Center,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Height of the rows of the grid the tests lay out.
    const ROW_HEIGHT: f32 = 50.0;

    /// Height of rows of which three start above the footer, at 32, 132 and 232, and the fourth
    /// at 332 below it.
    const TALL_ROW_HEIGHT: f32 = 100.0;

    /// Distance between the positions the spreading test asks for.
    const SPACING: f32 = 16.0;

    /// The numpad's lines run across the screen at the heights of the firmware's outline picture,
    /// its top line included.
    #[test]
    fn draws_the_numpad_lines_where_the_remote_does() {
        let rows: Vec<f32> = numpad_lines()
            .filter(|line| line.width > line.height)
            .map(|line| line.y)
            .collect();
        assert_eq!(rows, [32.0, 91.0, 149.0, 207.0, 261.0]);
        let columns: Vec<f32> = numpad_lines()
            .filter(|line| line.height > line.width)
            .map(|line| line.x)
            .collect();
        assert_eq!(columns, [79.0, 159.0]);
    }

    /// Barlow's capitals move up by 0.06 of the font size, so that they sit where Museo Sans,
    /// whose capitals sit 0.01 above the middle of its line, puts them.
    #[test]
    fn lifts_the_capitals_to_where_the_remote_sets_them() {
        for font in [fonts::SCREEN, fonts::SCREEN_MEDIUM] {
            let lift = cap_lift(font, 16.0);
            assert!((lift - 0.96).abs() < 0.001, "{font:?} {lift}");
        }
    }

    /// Positions spread evenly around 0, and a single one sits on it.
    #[test]
    fn spreads_positions_around_the_middle() {
        assert_eq!(
            spread(3, SPACING).collect::<Vec<_>>(),
            [-SPACING, 0.0, SPACING]
        );
        assert_eq!(
            spread(2, SPACING).collect::<Vec<_>>(),
            [-SPACING / 2.0, SPACING / 2.0]
        );
        assert_eq!(spread(1, SPACING).collect::<Vec<_>>(), [0.0]);
        assert_eq!(spread(0, SPACING).count(), 0);
    }

    /// Cells run row by row below the header, three to a row, and the third ends its row.
    #[test]
    fn lays_out_cells_three_to_a_row() {
        let first_row = CONTENT_TOP;
        let second_row = CONTENT_TOP + ROW_HEIGHT;
        assert_eq!(
            cells(ROW_HEIGHT).take(4).collect::<Vec<_>>(),
            [
                ((0.0, first_row), false),
                ((CELL_WIDTH, first_row), false),
                ((2.0 * CELL_WIDTH, first_row), true),
                ((0.0, second_row), false),
            ]
        );
    }

    /// The grid ends with the last row that starts above the footer.
    #[test]
    fn ends_the_cells_above_the_footer() {
        let tops: Vec<f32> = cells(TALL_ROW_HEIGHT)
            .take(4 * usize::from(CELLS_PER_ROW))
            .map(|((_, top), _)| top)
            .collect();
        assert_eq!(
            tops,
            [CONTENT_TOP; 3]
                .into_iter()
                .chain([CONTENT_TOP + TALL_ROW_HEIGHT; 3])
                .chain([CONTENT_TOP + 2.0 * TALL_ROW_HEIGHT; 3])
                .collect::<Vec<_>>()
        );
    }
}
