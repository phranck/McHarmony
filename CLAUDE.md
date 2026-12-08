# McHarmony

McHarmony programs a Logitech Harmony Touch from a desktop app on macOS and Linux, without a Logitech account and without the internet. It is written in Rust. These conventions apply to everyone who works on it, with or without a coding agent.

## Layout

| Path | What it holds |
|------|---------------|
| `crates/mcharmony-protocol` | The library crate: the MH frame codec, the USB HID transport, the handshake, file reads, `/sys/sysinfo`, the hlapi channel, the proxy loop of a sync, and the restore of a backup through a full sync. It has no user interface. Its binary `mcharmony-capture`, built with the feature `capture-tool`, stores a reverse sync in a file outside the repository. |
| `crates/mcharmony-read-config` | The tool `mcharmony-read-config`, which stores the configuration files in a directory outside the repository or only clears the developer flag. |
| `crates/mcharmony-cli` | The library crate the command line tools share: progress on standard output, the cancel that `ctrlc` makes of Ctrl-C, SIGTERM and SIGHUP, which the app's read of the remote uses as well, and the open of USB HID. It depends only on `hidapi` and `ctrlc`, so `mcharmony-capture` in the protocol crate can use it. |
| `crates/mcharmony-restore` | The tool `mcharmony-restore`, which checks a backup file and, only with `--write`, restores it onto the connected Touch after saving the Touch's current configuration in a new backup file. It refuses to go on when that save fails. |
| `crates/mcharmony-config` | The library crate for the configuration, without USB and without a screen: the configuration files as the Touch sends them, the model of devices, activities, commands and button assignments parsed from them, the edits that rename an activity or a device and assign a command to a key, the names of the Touch's keys that an edit accepts, which its build script reads from `model/touch/renders/buttons.json`, and the backup file format. Its `fixtures` feature holds an invented configuration for tests. |
| `crates/mcharmony` | The app binary: the iced window with the sidebar of devices and activities, the picture of the connected remote with a focus ring around every key of the selection, the detail column, renaming the selection in the detail's title and assigning commands to a clicked key in an editor beside the picture, which change the configuration in memory until a backup is saved, saving and opening backups, the watcher that follows plugging and unplugging, the read of a connected remote's configuration in a child process that clears the developer flag however the window's process ends, the English and German texts, the Barlow font it builds in from `assets/fonts/barlow`, and the Phosphor icons it builds in from `assets/icons/phosphor`. |
| `model/touch` | The 3D model of the Harmony Touch, the scripts that render it, and the renders the window shows. Its `README.md` describes the pipeline. |
| `docs/protocol/HARMONY-TOUCH-PROTOCOL.md` | The USB protocol as far as it is known. It is the reference for every frame the code sends. |
| `rust-toolchain.toml` | The exact Rust release that local builds and CI use. |

## Gates

Every change passes these three commands, locally and in CI on macOS and Linux.

```bash
cargo fmt --all --check
```

```bash
cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
```

```bash
cargo test --workspace --locked
```

Clippy runs with the pedantic group, and the workspace lints require a documentation comment on every item, private ones included. A gate is never weakened to let code through.

On Linux, `hidapi` builds its libusb backend and needs the libusb headers, which Debian and Ubuntu ship as `libusb-1.0-0-dev`.

## Rules for a real remote

A Harmony Touch is somebody's daily remote, so the code and every test run on hardware follow these rules. These rules govern what an agent or a test sends to a real Touch; what the app does while its owner runs it is the owner's choice. The app runs the same flag sequence as `read_configuration` once each time a Touch is plugged in, and once at start when one is already connected.

- Allowed without asking the owner: the handshake, file reads and read-only hlapi requests.
- Only with the owner's OK for that run: a reverse or full sync, which includes every run of `mcharmony-capture`, any configuration write, `configChanged`, a language change, every run of `mcharmony-read-config`, and every run of `mcharmony-restore` with `--write`.
- The developer flag `/tde/enable` is written only by `read_configuration` and `reset_developer_flag` in `crates/mcharmony-protocol/src/configuration.rs`, and by `restore_configuration`, which reads the current configuration through the same function before its sync, in exactly this sequence: read the flag, write `1`, request `index.json` and its JSON resources, then in a new session that first drops every waiting report, read the flag, write `0` and read back `0`. `mcharmony-read-config --clear-flag` runs only that last part.
- Never: a reboot (`FF FF <sequence> 01 01 00`), a factory reset, any other write to `/tde/enable`, a firmware update, binding the remote to an account.
- A backup is saved before every write.
- The remote's serial number and the account it is bound to (email, user name, account id, remote id) are masked in every log, test fixture, issue and commit.

Tests never need a remote. The protocol crate tests against a fake remote in `crates/mcharmony-protocol/src/fake.rs`, and the app tests its update function without a screen. What the measured Touch reported lives once in `crates/mcharmony-protocol/src/fixtures.rs`, which the app's tests reach through the `fixtures` feature.

The tests in `crates/mcharmony-protocol/src/session/hardware_tests.rs` talk to a real Touch and are ignored by default. They send only the handshake, file reads, and the read-only file request of the hlapi channel, and run while a Touch is plugged in:

```bash
cargo test -p mcharmony-protocol --locked -- --ignored --nocapture --test-threads=1
```

The tests behind the cargo feature `touch-write-tests` write requests in a form the Touch is not measured to take, so they are built only with that feature and need the owner's OK for each run. The one there writes a padded read-only `getprovisioninfo` request in two posted bursts within one open:

```bash
cargo test -p mcharmony-protocol --locked --features touch-write-tests -- --ignored --nocapture --test-threads=1 posted_write
```

## Conventions

- Everything written into the repository is in American English: code, comments, documentation, commit messages, issues and pull requests.
- Prose uses no em-dashes or en-dashes. Write complete sentences instead.
- Every text the window shows comes from `crates/mcharmony/src/texts.rs`. A new text is added to the English and the German table in the same change. Both tables are values of the `Texts` struct, so a table that lacks the text does not compile.
- Logic lives outside the view. `App::update` and `App::content` decide what the window shows, and `App::view` only lays it out.
- No magic numbers or strings. Every value with a meaning is a named constant with a documentation comment.
- Commit subjects start with `Feat:`, `Fix:`, `Refactor:`, `Test:`, `Docs:` or `Chore:`. Work happens on a branch named `issue/<number>-<description>` and reaches `main` through a pull request.
- The plan lives in the GitHub issues and the project board, not in files.

## Agent setup

`.claude/settings.json` holds the shared agent settings and is tracked. Personal and per-session files stay out of the repository: `.claude/settings.local.json` and `.claude/worktrees/` through `.gitignore`, and anything local to one machine through `.git/info/exclude`.
