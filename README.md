# TCIF – Terminal Cell Image Format

[![crates.io](https://img.shields.io/crates/v/tcif.svg)](https://crates.io/crates/tcif)
[![docs.rs](https://docs.rs/tcif/badge.svg)](https://docs.rs/tcif)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

**TCIF** is a compact binary format for *character-cell images*: grids of characters where
every cell has its own character, foreground color, background color and text attributes.
Think of it as PNG for terminal graphics: TUI sprites, screen captures and ANSI art.

It plays the same role as `.ans` files, but it is smaller, has a fixed size, supports
Unicode, RGB colors and transparency, and is much simpler to parse.

## Features

- **Compact** – run-length encoding plus optional lookup tables; the encoder tries every
  layout and keeps the smallest. A typical 80×25 TUI window takes a few hundred bytes.
- **Unicode** – characters are stored as UTF-8: box drawing, blocks, symbols, emoji, any script.
- **Colors** – the 16 standard console colors, 24-bit RGB and transparency (per cell, for
  foreground and background separately).
- **Attributes** – bold, italic, underline (single, double, curly, dotted) and strike-through.
- **Fast, allocation-free decoding** – `decode_into` reuses the memory of an existing image.
- **Safe** – the decoder validates everything and returns an error for malformed input; it
  never panics.
- **Simple** – the whole format fits on one page (see [Format](#format-version-1)), so a
  decoder in another language is a short afternoon of work.

## Repository

| Folder      | Content                                                  |
| ----------- | -------------------------------------------------------- |
| `tcif`      | The Rust library: encoder, decoder and image types       |
| `tcif_tool` | Command line tool: print, inspect and convert TCIF files |

## Using the library

```toml
[dependencies]
tcif = "0.1.0"
```

```rust
use tcif::{Cell, CellAttribute, CellColor, TCIFObject};

const BLUE: u8 = 1;
const YELLOW: u8 = 14;
const WHITE: u8 = 15;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // a 20x3 image: white on blue, with a bold yellow text in the middle
    let background = Cell::new(' ', CellColor::Index16(WHITE), CellColor::Index16(BLUE));
    let mut image = TCIFObject::new(20, 3, background);
    for (i, ch) in "Hello, TCIF!".chars().enumerate() {
        if let Some(cell) = image.cell_mut(4 + i as u16, 1) {
            *cell = Cell::new(ch, CellColor::Index16(YELLOW), CellColor::Index16(BLUE))
                .with_attribute(CellAttribute::Bold);
        }
    }

    // image -> bytes
    let bytes = tcif::encode(&image);
    std::fs::write("hello.tcif", &bytes)?;

    // bytes -> image
    let data = std::fs::read("hello.tcif")?;
    let loaded = tcif::decode(&data)?;
    assert!(loaded.data() == image.data());
    Ok(())
}
```

### API overview

| Item                                                       | Description                                                                                                                        |
| ---------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------- |
| `TCIFObject`                                               | An image: `new(width, height, fill)`, `width()`, `height()`, `cell(x, y)`, `cell_mut(x, y)`, `data()`, `reset(...)`, `clear(fill)` |
| `Cell`                                                     | One cell: optional character, optional foreground / background color, attributes. A missing color is transparent.                  |
| `CellColor`                                                | `Index16(0..=15)` or `RGB(r, g, b)`                                                                                                |
| `CellAttribute`                                            | Bit flags: `Bold`, `Italic`, `Underline`, `DoubleUnderline`, `CurlyUnderline`, `DottedUnderline`, `StrikeThrough`                  |
| `encode(&image) -> Vec<u8>`                                | Encodes an image                                                                                                                   |
| `encode_into(&image, &mut Vec<u8>)`                        | Encodes into an existing buffer (its previous content is replaced)                                                                 |
| `decode(&[u8]) -> Result<TCIFObject, Error>`               | Decodes into a new image                                                                                                           |
| `decode_into(&[u8], &mut TCIFObject) -> Result<(), Error>` | Decodes into an existing image, reusing its memory                                                                                 |
| `Error`                                                    | Why a file was rejected (implements `std::error::Error`)                                                                           |

When decoding many images (animation frames, sprites), `decode_into` avoids allocations:

```rust
let mut frame = TCIFObject::new(0, 0, Cell::default());
for data in &frames {
    tcif::decode_into(data, &mut frame)?;
    // draw `frame` ...
}
```

### The 16 colors

`CellColor::Index16` uses the classic console (CGA) order. The RGB values are a reference
for programs that need to render the colors themselves.

| Index | Name      | RGB       | Index | Name   | RGB       |
| ----: | --------- | --------- | ----: | ------ | --------- |
|     0 | Black     | `#000000` |     8 | Gray   | `#808080` |
|     1 | DarkBlue  | `#000080` |     9 | Blue   | `#0000FF` |
|     2 | DarkGreen | `#008000` |    10 | Green  | `#00FF00` |
|     3 | Teal      | `#008080` |    11 | Aqua   | `#00FFFF` |
|     4 | DarkRed   | `#800000` |    12 | Red    | `#FF0000` |
|     5 | Magenta   | `#800080` |    13 | Pink   | `#FF00FF` |
|     6 | Olive     | `#808000` |    14 | Yellow | `#FFFF00` |
|     7 | Silver    | `#C0C0C0` |    15 | White  | `#FFFFFF` |

## Command line tool

```text
tcif_tool print   <file.tcif> [--border]
tcif_tool info    <file.tcif>
tcif_tool convert <input> <file.tcif> [--input:<format>] [options]
tcif_tool export  <file.tcif> <output> [--output:<format>] [options]
tcif_tool help
```

| Command   | Description                                                                   |
| --------- | ----------------------------------------------------------------------------- |
| `print`   | Shows the image in the terminal using ANSI escape sequences (also on Windows) |
| `info`    | Size, file size, bytes per cell, color mode, attributes and table used        |
| `convert` | Converts another format into TCIF                                             |
| `export`  | Converts a TCIF file into another format                                      |

Supported formats: **`ans`** (ANSI art) and, for `export`, **`tcif`**. When `--input` / `--output`
is missing, the format is taken from the file extension.

| Option                   | Command | Description                                                    |
| ------------------------ | ------- | -------------------------------------------------------------- |
| `--border`               | print   | Draw a border around the image                                 |
| `--clip:<l,t,r,b>`       | export  | Export only this rectangle (inclusive coordinates)             |

Options for `.ans`:

| Option             | Command | Description                                                    |
| ------------------ | ------- | -------------------------------------------------------------- |
| `--width:<n>`      | convert | Width in columns (default: from the SAUCE record, else 80)     |
| `--encoding:<enc>` | convert | `cp437`, `utf8` or `auto` (default `auto`)                     |
| `--ice`            | convert | Blink means bright background (default: from the SAUCE record) |
| `--encoding:<enc>` | export  | `cp437` (default) or `utf8`                                    |

```text
> tcif_tool convert logo.ans logo.tcif
logo.ans (449 bytes, CP437, SAUCE) -> logo.tcif (249 bytes), 80 x 5

> tcif_tool info logo.tcif
File        : logo.tcif
File size   : 249 bytes
Size        : 80 x 5 (400 cells)
Bytes/cell  : 0.623
Colors      : 16 colors (fore/back packed in one byte)
Attributes  : no
Table       : characters + colors + attributes, 35 entries
```

The ANSI importer understands CP437 and UTF-8 text, SAUCE records (width, height, iCE colors),
16 / 256 / RGB colors, cursor movement, save / restore and erase sequences, and wraps at the
image width like DOS did. Because `.ans` files have no separate *bold* (bold means "bright
color"), the `Bold` attribute is not kept when exporting to `.ans`, transparent colors become
the default silver on black, and with CP437 encoding characters that do not exist in CP437 are
written as `?` (use `--encoding:utf8` to keep them).

## Format (version 1)

All numbers are little-endian. A file is: **header**, **table** (optional), **cells**.

### Header (12 bytes)

| Offset | Size | Content                                                     |
| -----: | ---: | ----------------------------------------------------------- |
|      0 |    4 | Magic `TCIF` (`54 43 49 46`)                                |
|      4 |    2 | Version (`1`)                                               |
|      6 |    2 | Width (1..65535)                                            |
|      8 |    2 | Height (1..65535)                                           |
|     10 |    1 | Flags                                                       |
|     11 |    1 | Table size: number of table entries (0 = no table, max 255) |

Flags:

| Bit    | Meaning                                                                                                                                                 |
| ------ | ------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `0x01` | Attributes are present: every cell / table entry that stores attributes has an attribute byte. Without this flag there are no attribute bytes anywhere. |
| `0x02` | At least one RGB color is used                                                                                                                          |
| `0x04` | At least one transparent color is used                                                                                                                  |
| `0x08` | Table type: colors                                                                                                                                      |
| `0x10` | Table type: colors + attributes                                                                                                                         |
| `0x20` | Table type: character + colors + attributes                                                                                                             |
| `0xC0` | Reserved, must be 0                                                                                                                                     |

At most one table bit may be set, and the table size must be non-zero exactly when one is.

### Values

- **Character** – UTF-8, 1 to 4 bytes. `U+0000` means "no character".
- **Colors** – if neither `0x02` nor `0x04` is set, foreground and background share **one
  byte**: foreground in the low 4 bits, background in the high 4 bits. Otherwise each color is
  written separately:
  - `0x00`–`0x0F`: one of the 16 colors
  - `0xFE` + 3 bytes: RGB
  - `0xFF`: transparent
  - any other value is invalid
- **Attribute** – one byte, only when flag `0x01` is set: `0x01` bold, `0x02` italic,
  `0x04` underline, `0x08` double underline, `0x10` curly underline, `0x20` dotted underline,
  `0x40` strike-through. Bit `0x80` is invalid.

### Table and cells

The table type decides what a table entry holds and what each cell holds:

| Table type                               | Table entry                  | Cell                              |
| ---------------------------------------- | ---------------------------- | --------------------------------- |
| none                                     | –                            | character, colors, attribute      |
| colors (`0x08`)                          | colors                       | character, table index, attribute |
| colors + attributes (`0x10`)             | colors, attribute            | character, table index            |
| character + colors + attributes (`0x20`) | character, colors, attribute | table index                       |

A table index is one byte and must be smaller than the table size. The encoder writes table
entries in sorted order, so the same image always produces the same file.

### Cells (RLE)

Cells are stored row by row (`width × height` cells) as a sequence of packets. Each packet
starts with a control byte:

| Control byte         | Meaning                                          |
| -------------------- | ------------------------------------------------ |
| `0ccccccc` (c < 127) | Literal: the next `c + 1` cells follow           |
| `1ccccccc` (c < 127) | Repeat: one cell follows, repeated `c + 1` times |
| `0x7F` + u16 `n`     | Literal of `n + 128` cells                       |
| `0xFF` + u16 `n`     | Repeat of `n + 128` cells                        |

So one packet holds 1 to 65 663 cells. A packet must not go past the last cell, and the file
must end right after the last cell.

### Examples

100 × `⤇` (U+2907), white on black – no table, one repeat packet:

```text
54 43 49 46  01 00  64 00  01 00  00  00     header: 100 x 1, no flags, no table
E3                                           repeat, 99 + 1 = 100 cells
E2 A4 87  0F                                 '⤇' (UTF-8), white on black (packed)
```

`abcc` – a literal of two cells, then a repeat of two:

```text
54 43 49 46  01 00  04 00  01 00  00  00
01  61 0F  62 0F                             literal, 2 cells: 'a', 'b'
81  63 0F                                    repeat, 2 cells: 'c'
```

`abc` repeated 4 times – a table of the 3 distinct cells, each cell becomes one index:

```text
54 43 49 46  01 00  0C 00  01 00  20  03     flags 0x20 = full table, 3 entries
61 0F  62 0F  63 0F                          table: 'a', 'b', 'c' (white on black)
0B  00 01 02 00 01 02 00 01 02 00 01 02      literal, 12 cells: table indices
```

## Building and testing

```text
cargo build --release
cargo test
```

The library tests check exact bytes for the format rules, decode every encoded image with an
independent reference decoder, and feed the decoder truncated, corrupted and random input.

## License

MIT. See [LICENSE](LICENSE).
