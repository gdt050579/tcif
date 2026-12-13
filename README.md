# TCIF – Terminal Cell Image Format

[![crates.io](https://img.shields.io/crates/v/tcif.svg)](https://crates.io/crates/tcif)
[![docs.rs](https://docs.rs/tcif/badge.svg)](https://docs.rs/tcif)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

**TCIF** is a compact binary format for *character-cell images*: grids of
characters where every cell has its own foreground color, background color
and text attributes. Think of it as what PNG is for pixels, but for terminal
art, TUI sprites and screen captures. It plays a similar role to `.ans` files,
but is smaller and simpler to parse.

> ⚠️ **Work in progress.** The format specification and the implementation
> are under active development. This release only reserves the crate name.
> Do not rely on it yet.

## Goals

- **Compact**: run-length encoding, plus optional tables of styles or
  whole cells, chosen automatically by the encoder to produce the smallest file
- **Unicode-aware**: characters are stored as UTF-8 (box drawing, blocks,
  symbols, any script)
- **Full color**: 16 named colors, transparency, and 24-bit RGB
- **Text attributes**: bold, italic, underline and more
- **Easy to implement**: a short, documented spec with worked hex examples
  and test files, so you can write a decoder in any language
- **No dependencies**: a small, standalone Rust crate

## Planned

- `tcif` crate: encoder and decoder with its own simple types
- ANSI art (`.ans`) → TCIF converter, including CP437 and SAUCE support
- `tcif-tool` CLI: convert, inspect and print TCIF files in a terminal
- Native integration in [AppCUI-rs](https://github.com/gdt050579/AppCUI-rs),
  which is the reference user of the format

## Specification

The full format specification will be published in this repository
(`docs/spec.md`). The file extension is `.tcif`, and files start with the
magic bytes `TCIF`.

## License

MIT. See [LICENSE](LICENSE).