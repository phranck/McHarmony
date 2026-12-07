<div align="center">

[![license](https://img.shields.io/github/license/phranck/McHarmony?style=flat&color=b266e6&label=license)](https://layered.mit-license.org)
[![last commit](https://img.shields.io/github/last-commit/phranck/McHarmony?style=flat&color=6986ff&label=last%20commit)](https://github.com/phranck/McHarmony/commits/main)
[![open issues](https://img.shields.io/github/issues/phranck/McHarmony?style=flat&color=15c0ea&label=open%20issues)](https://github.com/phranck/McHarmony/issues)

<img src="docs/images/hero.png" alt="The Harmony Touch as McHarmony renders it" width="860">

</div>

# McHarmony

McHarmony programs a Logitech Harmony Touch remote from a desktop app on macOS and Linux. It needs no Logitech account and no internet connection. The remote talks to McHarmony over USB, and McHarmony answers every request the remote would otherwise send to Logitech's servers.

## Status

McHarmony is at its start. Its window shows a connected Harmony Touch as a picture rendered from a 3D model, with its model and firmware version beside it, or says that no remote is connected. The window only reads from the remote so far. The command line tool `mcharmony-capture` runs a reverse sync and stores every request the remote sends during it. The command line tool `mcharmony-read-config` reads the remote's configuration files into a directory. The protocol the remote speaks over USB is described in [docs/protocol/HARMONY-TOUCH-PROTOCOL.md](docs/protocol/HARMONY-TOUCH-PROTOCOL.md). The work is planned in the [issues](https://github.com/phranck/McHarmony/issues).

## Building

McHarmony needs the Rust release that `rust-toolchain.toml` names, which `rustup` installs on the first build. On Linux it also needs the udev headers, which Debian and Ubuntu ship as `libudev-dev`.

```bash
cargo run --release -p mcharmony
```

## Supported remotes

The Harmony Touch, USB id `046d:c12b`, is the first and for now the only remote McHarmony supports.

## Trademarks

Logitech and Harmony are trademarks of Logitech. McHarmony is not affiliated with or endorsed by Logitech.

## License

This repository has been published under the [MIT](https://layered.mit-license.org) license.
