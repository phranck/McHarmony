//! Generates the constants of the Touch's picture from `model/touch/renders/buttons.json`, and
//! the color of the Touch's green key from `model/touch/layout.py`.
//!
//! The render pipeline writes `buttons.json` with the canvas size, the scales and the display
//! area of the renders, and every key's configuration name and focus ring. This script turns them
//! into Rust constants and embeds every scale of the base render, so the app and the renders
//! cannot disagree about either. The model's layout holds the base color of every material, and
//! the window takes its accent color from the green key's.

use std::env;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;

/// The renders directory, relative to this crate's manifest.
const RENDERS_DIR: &str = "../../model/touch/renders";

/// The outline JSON inside [`RENDERS_DIR`], which `model/touch/pipeline.py` names `BUTTONS_FILE`.
const BUTTONS_FILE: &str = "buttons.json";

/// Name of the base image before its scale suffix, which `model/touch/pipeline.py` names
/// `BASE_IMAGE`.
const BASE_IMAGE: &str = "base";

/// The scale whose file name has no `@<scale>x` suffix.
const UNSUFFIXED_SCALE: u64 = 1;

/// The file the generated constants go to, inside Cargo's `OUT_DIR`.
const GENERATED_FILE: &str = "touch_render.rs";

/// The model's layout, relative to this crate's manifest, which holds the materials' colors.
const MODEL_LAYOUT: &str = "../../model/touch/layout.py";

/// The start of the line in [`MODEL_LAYOUT`] that defines the material of the green color key,
/// with its color as the first `#rrggbb` string after it.
const GREEN_KEY_DEFINITION: &str = "COLOR_GREEN = Material(";

/// The file the generated colors go to, inside Cargo's `OUT_DIR`.
const GENERATED_COLORS_FILE: &str = "touch_colors.rs";

/// Numbers in an entry of a path's `curves` in `buttons.json`: the x and y of the first control
/// point, of the second control point and of the end point.
const CURVE_NUMBERS: usize = 6;

/// Number of hexadecimal digits of one channel in a `#rrggbb` color.
const CHANNEL_DIGITS: usize = 2;

/// Number of channels in a `#rrggbb` color: red, green and blue.
const CHANNELS: usize = 3;

/// Base of the digits in a `#rrggbb` color, which are hexadecimal.
const HEX_RADIX: u32 = 16;

/// Reads `buttons.json` and writes the constants for `src/picture.rs`, then reads the model's
/// layout and writes the colors for `src/theme.rs`.
fn main() {
    let manifest =
        PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("Cargo sets CARGO_MANIFEST_DIR"));
    let renders = manifest.join(RENDERS_DIR);
    let buttons_path = renders.join(BUTTONS_FILE);
    println!("cargo::rerun-if-changed={}", buttons_path.display());
    let buttons: Value = serde_json::from_str(
        &fs::read_to_string(&buttons_path).expect("model/touch/renders/buttons.json is readable"),
    )
    .expect("buttons.json is valid JSON");
    let out = PathBuf::from(env::var("OUT_DIR").expect("Cargo sets OUT_DIR"));
    fs::write(out.join(GENERATED_FILE), constants(&buttons, &renders))
        .expect("OUT_DIR is writable");
    let layout_path = manifest.join(MODEL_LAYOUT);
    println!("cargo::rerun-if-changed={}", layout_path.display());
    let layout = fs::read_to_string(&layout_path).expect("model/touch/layout.py is readable");
    fs::write(out.join(GENERATED_COLORS_FILE), colors(&layout)).expect("OUT_DIR is writable");
}

/// Returns the Rust source of the colors read from the model's `layout`: the green key's base
/// color as an iced `Color`. A layout without that definition, or with a color that is not
/// `#rrggbb`, fails the build.
fn colors(layout: &str) -> String {
    let line = layout
        .lines()
        .find(|line| line.starts_with(GREEN_KEY_DEFINITION))
        .expect("model/touch/layout.py defines COLOR_GREEN");
    let hex = line
        .split('"')
        .find_map(|part| part.strip_prefix('#'))
        .expect("COLOR_GREEN names its color as #rrggbb");
    assert_eq!(
        hex.len(),
        CHANNEL_DIGITS * CHANNELS,
        "COLOR_GREEN names its color as #rrggbb"
    );
    let channels: Vec<String> = (0..CHANNELS)
        .map(|channel| {
            let digits = &hex[channel * CHANNEL_DIGITS..(channel + 1) * CHANNEL_DIGITS];
            u8::from_str_radix(digits, HEX_RADIX)
                .expect("COLOR_GREEN names its color in hexadecimal digits")
                .to_string()
        })
        .collect();
    format!(
        "/// Base color of the bar of the Touch's green color key, `COLOR_GREEN` in \
         `model/touch/layout.py` (`#{hex}`).\nconst GREEN_KEY_COLOR: Color = Color::from_rgb8({});\n",
        channels.join(", ")
    )
}

/// Returns the Rust source of the constants for the document `buttons`.
///
/// `renders` is the renders directory, whose base images [`include_bytes!`] embeds. A file
/// that is missing there fails the build.
fn constants(buttons: &Value, renders: &Path) -> String {
    let scales: Vec<u64> = buttons["scales"]
        .as_array()
        .expect("buttons.json lists the scales")
        .iter()
        .map(|scale| scale.as_u64().expect("a scale is a whole number"))
        .collect();
    let display = &buttons["display"];
    let mut source = String::new();
    let mut constant = |doc: &str, declaration: String| {
        writeln!(source, "/// {doc}\n{declaration}").expect("a String takes every write");
    };
    constant(
        "Width in pixels of the Touch's base render at scale 1, `imageSize.width` in `buttons.json`.",
        format!(
            "const TOUCH_WIDTH_AT_SCALE_ONE: u16 = {};",
            whole(&buttons["imageSize"]["width"])
        ),
    );
    constant(
        "Height in pixels of the Touch's base render at scale 1, `imageSize.height` in `buttons.json`.",
        format!(
            "const TOUCH_HEIGHT_AT_SCALE_ONE: u16 = {};",
            whole(&buttons["imageSize"]["height"])
        ),
    );
    constant(
        "The scales the Touch's base render exists in, smallest first, `scales` in `buttons.json`.",
        format!(
            "const TOUCH_SCALES: [u16; {}] = [{}];",
            scales.len(),
            scales
                .iter()
                .map(u64::to_string)
                .collect::<Vec<_>>()
                .join(", ")
        ),
    );
    constant(
        "The PNG files of the Touch's base render, one per entry of [`TOUCH_SCALES`] in the same order.",
        format!(
            "const TOUCH_RENDERS: [&[u8]; {}] = [{}];",
            scales.len(),
            embedded_scales(renders, BASE_IMAGE, &scales)
        ),
    );
    constant(
        "Width of the stroke of a focus ring at scale 1, in pixels, `ringWidth` in `buttons.json`.",
        format!(
            "const TOUCH_RING_WIDTH: f32 = {}_f32;",
            decimal(&buttons["ringWidth"])
        ),
    );
    let keys: Vec<String> = buttons["buttons"]
        .as_array()
        .expect("buttons.json lists the buttons")
        .iter()
        .map(|key| {
            let id = key["id"].as_str().expect("a button has an id");
            let name = key["name"].as_str().expect("a button has a name");
            let paths: Vec<String> = key["ring"]
                .as_array()
                .expect("a button has a ring")
                .iter()
                .map(ring_path)
                .collect();
            format!(
                "PictureKey {{ key: TouchKey({id:?}), name: {name:?}, ring: &[{}] }}",
                paths.join(", ")
            )
        })
        .collect();
    constant(
        "Every key of the Touch with the name the remote's configuration gives it and the centerline \
         of its focus ring at scale 1, in pixels from the render's top left corner, in the order of \
         `buttons` in `buttons.json`.",
        format!(
            "const TOUCH_KEYS: [PictureKey; {}] = [{}];",
            keys.len(),
            keys.join(", ")
        ),
    );
    constant(
        "The display area of the Touch at scale 1, in pixels from the render's top left corner, `display` in \
         `buttons.json`. The base render is transparent there.",
        format!(
            "const TOUCH_DISPLAY: Rectangle = Rectangle {{ x: {}_f32, y: {}_f32, width: {}_f32, height: {}_f32 }};",
            decimal(&display["x"]),
            decimal(&display["y"]),
            decimal(&display["width"]),
            decimal(&display["height"]),
        ),
    );
    source
}

/// Returns the Rust source of a `RingPath` for one path of a button's `ring` in `buttons.json`.
fn ring_path(path: &Value) -> String {
    let start = &path["start"];
    let curves: Vec<String> = path["curves"]
        .as_array()
        .expect("a path lists its curves")
        .iter()
        .map(|curve| {
            let numbers: Vec<f64> = curve
                .as_array()
                .expect("a curve is a list of numbers")
                .iter()
                .map(decimal)
                .collect();
            assert_eq!(
                numbers.len(),
                CURVE_NUMBERS,
                "a curve has two control points and an end point"
            );
            format!(
                "Curve {{ control_a: {}, control_b: {}, end: {} }}",
                point(numbers[0], numbers[1]),
                point(numbers[2], numbers[3]),
                point(numbers[4], numbers[5])
            )
        })
        .collect();
    format!(
        "RingPath {{ closed: {}, start: {}, curves: &[{}] }}",
        path["closed"]
            .as_bool()
            .expect("a path says whether it is closed"),
        point(decimal(&start[0]), decimal(&start[1])),
        curves.join(", ")
    )
}

/// Returns the Rust source of an iced `Point` at `x` and `y`.
fn point(x: f64, y: f64) -> String {
    format!("Point {{ x: {x}_f32, y: {y}_f32 }}")
}

/// Returns the Rust source of one [`include_bytes!`] per entry of `scales`, separated by commas,
/// each embedding the image `name` in `folder` at that scale.
fn embedded_scales(folder: &Path, name: &str, scales: &[u64]) -> String {
    scales
        .iter()
        .map(|&scale| {
            format!(
                "include_bytes!({:?})",
                folder.join(scaled_name(name, scale)).display().to_string()
            )
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// Returns the file name of the image `name` at `scale`: `<name>.png` at 1, `<name>@<scale>x.png`
/// above.
///
/// `scaled_name` in `model/touch/images.py` names the files the same way. The two live apart
/// because one runs in Blender and the other in Cargo, and [`include_bytes!`] fails the build when
/// they disagree.
fn scaled_name(name: &str, scale: u64) -> String {
    if scale == UNSUFFIXED_SCALE {
        format!("{name}.png")
    } else {
        format!("{name}@{scale}x.png")
    }
}

/// Returns a whole number of `buttons.json`, and fails the build for anything else.
fn whole(value: &Value) -> u64 {
    value
        .as_u64()
        .expect("a size in buttons.json is a whole number")
}

/// Returns a number of `buttons.json`, and fails the build for anything else. Its decimal text
/// becomes an `f32` literal in the generated source.
fn decimal(value: &Value) -> f64 {
    value
        .as_f64()
        .expect("a coordinate in buttons.json is a number")
}
