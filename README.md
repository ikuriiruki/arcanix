# Arcanix

**English** · [Русский](README.ru.md)

> **Work in progress.** Arcanix is in early development. Nothing here is a
> release yet. Formats, APIs and file layouts may change at any time.

Arcanix is a desktop shell for customising your PC. Its goal is that everything
can be changed through **plugins** and **themes**: tray tools, popups, settings
pages, colours, materials, fonts, icons and languages.

It is written in Rust with [iced](https://iced.rs) 0.14.

## What is here now

- **Arcanix Gallery** (`iced-demo/src/bin/arcanix-gallery`): a showcase of the
  design system with foundations, controls, a radial menu, example screens,
  motion, a theme editor and a debug view.
- **Theme system**: JSON themes with inheritance, a built-in dark and light
  theme, colour, font, image and icon assets, and contrast checks.
- **Localisation**: Fluent-based strings, built-in Russian and English,
  language packs loaded from folders, and locale-aware numbers and durations.
- **Design documents** (`docs/superpowers`): specifications and plans for the
  design system, themes, localisation and declarative plugin UI.

Next up: declarative plugin UI (XML markup, `arcanix-check`, a standalone
preview), then the shell itself with tray, plugin host and multi-window
support.

## Running

You need a recent stable Rust toolchain (edition 2024). Run from `iced-demo`:

```sh
cargo run --release --bin arcanix-gallery
# software renderer, no GPU required:
cargo run --release --no-default-features --features software --bin arcanix-gallery
```

Tests:

```sh
cargo test --release
```

Arcanix is developed and tested mainly on Windows 11. Linux (X11 and Wayland)
is a target but has not been checked yet.

## Layout

```
docs/superpowers/   specifications, implementation plans, reports
iced-demo/          the Rust crate (gallery, theme system, localisation)
  vendor/           patched iced_wgpu, iced_tiny_skia and cryoglyph
  assets/           fonts (Medeo Sans, OFL) and icons (Lucide, ISC)
```

## Licence

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE)), or
- MIT licence ([LICENSE-MIT](LICENSE-MIT))

at your option.

Unless you explicitly state otherwise, any contribution intentionally submitted
for inclusion in the work by you, as defined in the Apache-2.0 licence, shall
be dual licensed as above, without any additional terms or conditions.

Third-party components keep their own licences: see `iced-demo/vendor/*`,
`iced-demo/assets/fonts/OFL.txt` and `iced-demo/assets/lucide/LICENSE`.
