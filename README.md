<div align="center">

<img src="assets/final-banner.png" alt="Notepad++++ — a chameleon riding a rocket pencil over the product name" width="720" />

# Notepad++++

**A native Rust text and source-code editor.**

Built for Windows 10 and Windows 11, with a cross-platform foundation.

[![CI](https://github.com/notepad-plus-plus-plus-plus/notepad-plus-plus-plus-plus/actions/workflows/ci.yml/badge.svg?branch=develop)](https://github.com/notepad-plus-plus-plus-plus/notepad-plus-plus-plus-plus/actions/workflows/ci.yml)
[![Latest Release](https://img.shields.io/github/v/release/notepad-plus-plus-plus-plus/notepad-plus-plus-plus-plus?label=release)](https://github.com/notepad-plus-plus-plus-plus/notepad-plus-plus-plus-plus/releases/latest)
[![Pre-releases](https://img.shields.io/github/v/release/notepad-plus-plus-plus-plus/notepad-plus-plus-plus-plus?include_prereleases&label=development%20builds)](https://github.com/notepad-plus-plus-plus-plus/notepad-plus-plus-plus-plus/releases)

</div>

Notepad++++ is an independent, native text and source-code editor written in Rust. It takes inspiration from the practical workflows of Notepad++ while building its own application and architecture.

The project is in early development. Windows 10 and Windows 11 are the initial targets; Linux and macOS are architectural goals, not supported releases yet. Features are documented as they are implemented and verified. We would rather make opening a file uneventful than make users watch another progress bar.

## Project status

There is no stable release yet. Development builds are published as prereleases from `develop`; stable releases are published from `main` after maintainer review.

## Supported systems

| Platform | Status |
| --- | --- |
| Windows 10 x64 | Initial target; runtime support is being developed and verified |
| Windows 11 x64 | Initial target; runtime support is being developed and verified |
| Linux | Planned; not yet supported or tested |
| macOS | Planned; not yet supported or tested |

## Documentation

- **[User guide](https://github.com/notepad-plus-plus-plus-plus/notepad-plus-plus-plus-plus/wiki)** — installation, editing, search, settings, and troubleshooting.
- **[Build guide](BUILD.md)** — toolchain requirements and local build instructions.
- **[Development guide](AGENTS.md)** — architecture, engineering standards, branches, and parallel development.
- **[Releases](https://github.com/notepad-plus-plus-plus-plus/notepad-plus-plus-plus-plus/releases)** — development builds and stable releases.

## Building

See [BUILD.md](BUILD.md) for the required Windows toolchain and build commands. The application is written in Rust and uses GPUI Kit for its native interface and editor foundation.

## Contributing

Development takes place on `develop`. Pull requests should target `develop`; `main` is reserved for stable releases and is updated by the project maintainer. Read [AGENTS.md](AGENTS.md) before making changes.

## Project relationship

Notepad++++ is an independent project. Notepad++ is a product reference only; this repository is not affiliated with or endorsed by the Notepad++ project.
