//! Generates the names of the Touch's physical keys from `model/touch/renders/buttons.json`.
//!
//! The render pipeline writes every key of the Touch into `buttons.json` with the name the
//! remote's configuration gives it in `ButtonKey`. The app's build script reads the same file for
//! the picture of the remote, so the keys an edit accepts and the keys the window shows cannot
//! disagree.

use std::env;
use std::fs;
use std::path::PathBuf;

use serde_json::Value;

/// The outline JSON of the renders, relative to this crate's manifest.
const BUTTONS_FILE: &str = "../../model/touch/renders/buttons.json";

/// The file the generated constant goes to, inside Cargo's `OUT_DIR`.
const GENERATED_FILE: &str = "touch_keys.rs";

/// Reads `buttons.json` and writes the key names for `src/key.rs`.
fn main() {
    let manifest =
        PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("Cargo sets CARGO_MANIFEST_DIR"));
    let buttons_path = manifest.join(BUTTONS_FILE);
    println!("cargo::rerun-if-changed={}", buttons_path.display());
    let buttons: Value = serde_json::from_str(
        &fs::read_to_string(&buttons_path).expect("model/touch/renders/buttons.json is readable"),
    )
    .expect("buttons.json is valid JSON");
    let names: Vec<String> = buttons["buttons"]
        .as_array()
        .expect("buttons.json lists the buttons")
        .iter()
        .map(|key| format!("{:?}", key["name"].as_str().expect("a button has a name")))
        .collect();
    let source = format!(
        "/// The `ButtonKey` of every physical key of the Touch, in the order of `buttons` in \
         `buttons.json`.\nconst TOUCH_KEY_NAMES: [&str; {}] = [{}];\n",
        names.len(),
        names.join(", ")
    );
    let out = PathBuf::from(env::var("OUT_DIR").expect("Cargo sets OUT_DIR"));
    fs::write(out.join(GENERATED_FILE), source).expect("OUT_DIR is writable");
}
