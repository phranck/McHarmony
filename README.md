<div align="center">

[![license](https://img.shields.io/github/license/phranck/McHarmony?style=flat&color=b266e6&label=license)](https://layered.mit-license.org)
[![last commit](https://img.shields.io/github/last-commit/phranck/McHarmony?style=flat&color=6986ff&label=last%20commit)](https://github.com/phranck/McHarmony/commits/main)
[![open issues](https://img.shields.io/github/issues/phranck/McHarmony?style=flat&color=15c0ea&label=open%20issues)](https://github.com/phranck/McHarmony/issues)

<img src="docs/images/hero.png" alt="The Harmony Touch as McHarmony renders it" width="860">

</div>

# McHarmony

McHarmony programs a Logitech Harmony Touch remote from a desktop app on macOS and Linux. It needs no Logitech account and no internet connection. The remote talks to McHarmony over USB, and McHarmony answers every request the remote would otherwise send to Logitech's servers.

## Status

McHarmony is at its start. Its window shows a connected Harmony Touch as a picture rendered from a 3D model, with its model and firmware version in the header, or says there that no remote is connected. It opens a McHarmony backup file and lists the devices and activities it holds in the sidebar. The detail column shows a device's commands, the devices an activity uses, and what every key, touch screen button and gesture does. A click on the title of a detail section collapses it to its title, and a second click opens it again. A collapsed kind of section stays collapsed for the next selection. The picture draws a focus ring around every key the selected device or activity gives something to do. The pencil beside a device's or an activity's name in the detail column turns the name into a field, where Return keeps a new name and Esc discards it. A click on a key of the picture opens an editor beside the picture, where each press, long press and double press of the key gets a command of the selection's devices or nothing. A long and a double press can be chosen only once the key has a press, and the press stays while either of them does something, because the remote turns a long press without a press into the press. Keys can be clicked only while the selection has a button map. An edit changes the configuration in the window only, and the header says so until it is saved. Nothing the window edits is sent to the remote. The window saves that configuration as a backup file again. When a Harmony Touch is plugged in, the window reads its configuration once. A Touch that is already connected at start is read the same way. The configuration it reads replaces whatever the window showed. The read turns on the remote's developer mode and turns it off again when it ends. It does so however McHarmony is quit during the read. The command line tool `mcharmony-capture` runs a reverse sync and stores every request the remote sends during it. The command line tool `mcharmony-read-config` reads the remote's configuration files into a directory. The command line tool `mcharmony-restore` checks a backup file and, with `--write`, restores it onto the remote after saving the remote's current configuration in a new backup file. The protocol the remote speaks over USB is described in [docs/protocol/HARMONY-TOUCH-PROTOCOL.md](docs/protocol/HARMONY-TOUCH-PROTOCOL.md). The work is planned in the [issues](https://github.com/phranck/McHarmony/issues).

## Building

McHarmony needs the Rust release that `rust-toolchain.toml` names, which `rustup` installs on the first build. On Linux it also needs the libusb headers, which Debian and Ubuntu ship as `libusb-1.0-0-dev`. The open and save panels on Linux come from the desktop portal, `xdg-desktop-portal`.

```bash
cargo run --release -p mcharmony
```

On Linux, McHarmony opens the remote through libusb, and a normal user may open it only when a udev rule allows it. This rule gives the person logged in at the computer access to the Harmony Touch. Its file name has to sort before `73-seat-late.rules`, where systemd grants that access.

```bash
echo 'SUBSYSTEM=="usb", ENV{DEVTYPE}=="usb_device", ATTR{idVendor}=="046d", ATTR{idProduct}=="c12b", TAG+="uaccess"' | sudo tee /etc/udev/rules.d/70-mcharmony.rules
```

```bash
sudo udevadm control --reload
```

Then unplug the remote and plug it in again.

## Supported remotes

The Harmony Touch, USB id `046d:c12b`, is the first and for now the only remote McHarmony supports.

## Third-party material

The window uses the typeface [Barlow](https://github.com/jpt/barlow) by The Barlow Project Authors, taken from [Google's font repository](https://github.com/google/fonts/tree/main/ofl/barlow). Barlow is licensed under the SIL Open Font License 1.1. Its files and the license text are in [crates/mcharmony/assets/fonts/barlow](crates/mcharmony/assets/fonts/barlow).

The icons are [Phosphor Icons](https://github.com/phosphor-icons/core) in the duotone weight, by Phosphor Icons. They are licensed under the MIT License. The icons the window uses and the license text are in [crates/mcharmony/assets/icons/phosphor](crates/mcharmony/assets/icons/phosphor).

## Trademarks

Logitech and Harmony are trademarks of Logitech. McHarmony is not affiliated with or endorsed by Logitech.

## License

This repository has been published under the [MIT](https://layered.mit-license.org) license.
