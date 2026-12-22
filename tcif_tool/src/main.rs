mod ansi_reader;
mod ansi_writer;
mod cp437;
mod sauce;

use std::io::Write;
use std::path::Path;
use std::process::ExitCode;

const HELP: &str = "\
tcif_tool - tools for TCIF (Terminal Cell Image Format) files

USAGE:
    tcif_tool print   <file.tcif> [--border]
    tcif_tool info    <file.tcif>
    tcif_tool convert <input> <file.tcif> [--input:<format>] [options]
    tcif_tool export  <file.tcif> <output> [--output:<format>] [options]
    tcif_tool help

COMMANDS:
    print      Show the image in the terminal (ANSI escape sequences)
    info       Show the size of the image and how the file is encoded
    convert    Convert another format into TCIF
    export     Convert a TCIF file into another format
    help       Show this help

FORMATS:
    ans        ANSI art (.ans). Used when --input / --output is missing and the
               file name ends with .ans
    tcif       TCIF image (.tcif). Used by export when --output is missing and
               the file name ends with .tcif

OPTIONS (print):
    --border                 Draw a border around the image

OPTIONS (convert, ans):
    --width:<n>              Width in columns (default: from SAUCE, else 80)
    --encoding:<enc>         cp437 | utf8 | auto (default: auto)
    --ice                    Blink means bright background (default: from SAUCE)

OPTIONS (export):
    --clip:<l,t,r,b>         Export only this rectangle (inclusive coordinates)

OPTIONS (export, ans):
    --encoding:<enc>         cp437 | utf8 (default: cp437)

Options can also be written as --name=value.
";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Format {
    Ans,
    Tcif,
}

fn parse_format(name: &str) -> Result<Format, String> {
    match name.to_ascii_lowercase().as_str() {
        "ans" | "ansi" => Ok(Format::Ans),
        "tcif" => Ok(Format::Tcif),
        _ => Err(format!("unknown format '{name}' (supported: ans, tcif)")),
    }
}

fn format_from_extension(path: &str) -> Option<Format> {
    let ext = Path::new(path).extension()?.to_str()?;
    parse_format(ext).ok()
}

/// Command line arguments split into positional values and `--name[:=.]value` options.
struct Args {
    positional: Vec<String>,
    options: Vec<(String, Option<String>)>,
}

impl Args {
    fn parse(args: &[String]) -> Args {
        let mut positional = Vec::new();
        let mut options = Vec::new();
        for a in args {
            if let Some(opt) = a.strip_prefix("--") {
                match opt.find([':', '=', '.']) {
                    Some(p) => options.push((opt[..p].to_ascii_lowercase(), Some(opt[p + 1..].to_string()))),
                    None => options.push((opt.to_ascii_lowercase(), None)),
                }
            } else {
                positional.push(a.clone());
            }
        }
        Args { positional, options }
    }

    /// Takes the value of an option (removing it from the list).
    fn take(&mut self, name: &str) -> Result<Option<String>, String> {
        match self.options.iter().position(|(n, _)| n == name) {
            Some(p) => match self.options.remove(p) {
                (_, Some(v)) => Ok(Some(v)),
                (n, None) => Err(format!("option --{n} needs a value (--{n}:<value>)")),
            },
            None => Ok(None),
        }
    }

    fn take_flag(&mut self, name: &str) -> Result<bool, String> {
        match self.options.iter().position(|(n, _)| n == name) {
            Some(p) => match self.options.remove(p) {
                (_, None) => Ok(true),
                (n, Some(_)) => Err(format!("option --{n} does not take a value")),
            },
            None => Ok(false),
        }
    }

    /// Fails if there are options or positional values that were not used.
    fn finish(&self, command: &str, positional: usize) -> Result<(), String> {
        if let Some((name, _)) = self.options.first() {
            return Err(format!("unknown option --{name} for '{command}'"));
        }
        if self.positional.len() != positional {
            return Err(format!(
                "'{command}' expects {positional} file name(s), got {} (see: tcif_tool help)",
                self.positional.len()
            ));
        }
        Ok(())
    }
}

fn read_file(path: &str) -> Result<Vec<u8>, String> {
    std::fs::read(path).map_err(|e| format!("can not read '{path}': {e}"))
}

fn write_file(path: &str, data: &[u8]) -> Result<(), String> {
    std::fs::write(path, data).map_err(|e| format!("can not write '{path}': {e}"))
}

fn load_tcif(path: &str) -> Result<(Vec<u8>, tcif::TCIFObject), String> {
    let data = read_file(path)?;
    let image = tcif::decode(&data).map_err(|e| format!("'{path}' is not a valid TCIF file: {e}"))?;
    Ok((data, image))
}

fn thousands(n: usize) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

// ----------------------------------------------------------------------------------------
// commands
// ----------------------------------------------------------------------------------------
fn with_border(image: &tcif::TCIFObject) -> Result<tcif::TCIFObject, String> {
    let width = image.width();
    let height = image.height();
    if width > u16::MAX - 2 || height > u16::MAX - 2 {
        return Err("image is too large to add a border".to_string());
    }
    let fg = tcif::CellColor::Index16(15);
    let bg = tcif::CellColor::Index16(0);
    let framed_w = width + 2;
    let framed_h = height + 2;
    let mut framed = tcif::TCIFObject::new(framed_w, framed_h, tcif::Cell::new(' ', fg, bg));
    for x in 0..framed_w {
        let top = if x == 0 {
            '┌'
        } else if x + 1 == framed_w {
            '┐'
        } else {
            '─'
        };
        let bottom = if x == 0 {
            '└'
        } else if x + 1 == framed_w {
            '┘'
        } else {
            '─'
        };
        *framed.cell_mut(x, 0).unwrap() = tcif::Cell::new(top, fg, bg);
        *framed.cell_mut(x, framed_h - 1).unwrap() = tcif::Cell::new(bottom, fg, bg);
    }
    for y in 0..height {
        *framed.cell_mut(0, y + 1).unwrap() = tcif::Cell::new('│', fg, bg);
        *framed.cell_mut(framed_w - 1, y + 1).unwrap() = tcif::Cell::new('│', fg, bg);
        for x in 0..width {
            *framed.cell_mut(x + 1, y + 1).unwrap() = *image.cell(x, y).unwrap();
        }
    }
    Ok(framed)
}

fn cmd_print(mut args: Args) -> Result<(), String> {
    let border = args.take_flag("border")?;
    args.finish("print", 1)?;
    let (_, image) = load_tcif(&args.positional[0])?;
    let image = if border { with_border(&image)? } else { image };
    let mut out = Vec::with_capacity(image.data().len() * 4);
    ansi_writer::write(&image, ansi_writer::Dialect::Terminal, ansi_writer::Encoding::Utf8, &mut out);
    terminal::enable_ansi();
    let stdout = std::io::stdout();
    let mut lock = stdout.lock();
    lock.write_all(&out).and_then(|_| lock.flush()).map_err(|e| format!("can not write to the terminal: {e}"))
}

fn cmd_info(args: Args) -> Result<(), String> {
    args.finish("info", 1)?;
    let path = &args.positional[0];
    let (data, image) = load_tcif(path)?;
    let cells = image.data().len();
    let (flags, table) = (data[10], data[11]);
    let colors = match (flags & 0x02 != 0, flags & 0x04 != 0) {
        (false, false) => "16 colors (fore/back packed in one byte)",
        (true, false) => "16 colors + RGB",
        (false, true) => "16 colors + transparent",
        (true, true) => "16 colors + RGB + transparent",
    };
    let table_kind = match flags & 0x38 {
        0x08 => format!("colors, {table} entries"),
        0x10 => format!("colors + attributes, {table} entries"),
        0x20 => format!("characters + colors + attributes, {table} entries"),
        _ => "none".to_string(),
    };
    println!("File        : {path}");
    println!("File size   : {} bytes", thousands(data.len()));
    println!("Size        : {} x {} ({} cells)", image.width(), image.height(), thousands(cells));
    if cells > 0 {
        println!("Bytes/cell  : {:.3}", data.len() as f64 / cells as f64);
    }
    println!("Colors      : {colors}");
    println!("Attributes  : {}", if flags & 0x01 != 0 { "yes" } else { "no" });
    println!("Table       : {table_kind}");
    Ok(())
}

fn input_encoding(value: Option<String>) -> Result<ansi_reader::InputEncoding, String> {
    match value.as_deref().map(str::to_ascii_lowercase).as_deref() {
        None | Some("auto") => Ok(ansi_reader::InputEncoding::Auto),
        Some("cp437") | Some("dos") => Ok(ansi_reader::InputEncoding::Cp437),
        Some("utf8") | Some("utf-8") => Ok(ansi_reader::InputEncoding::Utf8),
        Some(v) => Err(format!("unknown encoding '{v}' (use cp437, utf8 or auto)")),
    }
}

fn cmd_convert(mut args: Args) -> Result<(), String> {
    let format = args.take("input")?;
    let width = args.take("width")?;
    let encoding = input_encoding(args.take("encoding")?)?;
    let ice = args.take_flag("ice")?;
    args.finish("convert", 2)?;
    let (input, output) = (&args.positional[0], &args.positional[1]);
    let format = match format {
        Some(f) => parse_format(&f)?,
        None => format_from_extension(input).ok_or_else(|| format!("can not tell the format of '{input}': use --input:<format>"))?,
    };
    let width = match width {
        Some(w) => match w.parse::<u16>() {
            Ok(w) if w > 0 => Some(w),
            _ => return Err(format!("invalid width '{w}' (1..65535)")),
        },
        None => None,
    };

    match format {
        Format::Ans => {
            let data = read_file(input)?;
            let options = ansi_reader::Options {
                width,
                encoding,
                ice_colors: if ice { Some(true) } else { None },
            };
            let imported = ansi_reader::import(&data, &options)?;
            let image = imported.image;
            let bytes = tcif::encode(&image);
            write_file(output, &bytes)?;
            let enc = match imported.encoding {
                ansi_reader::InputEncoding::Utf8 => "UTF-8",
                _ => "CP437",
            };
            println!(
                "{input} ({} bytes, {enc}{}) -> {output} ({} bytes), {} x {}",
                thousands(data.len()),
                if imported.sauce.is_some() { ", SAUCE" } else { "" },
                thousands(bytes.len()),
                image.width(),
                image.height()
            );
        }
        Format::Tcif => return Err("convert expects another format as input (supported: ans)".to_string()),
    }
    Ok(())
}

fn parse_clip(value: &str) -> Result<(u16, u16, u16, u16), String> {
    let parts: Vec<&str> = value.split(',').map(str::trim).collect();
    let invalid = || format!("invalid clip '{value}' (use --clip:left,top,right,bottom)");
    if parts.len() != 4 {
        return Err(invalid());
    }
    let mut n = [0u16; 4];
    for (i, part) in parts.iter().enumerate() {
        n[i] = part.parse().map_err(|_| invalid())?;
    }
    Ok((n[0], n[1], n[2], n[3]))
}

fn clip_image(image: &tcif::TCIFObject, left: u16, top: u16, right: u16, bottom: u16) -> Result<tcif::TCIFObject, String> {
    if left > right || top > bottom {
        return Err(format!("invalid clip {left},{top},{right},{bottom} (left must be <= right and top must be <= bottom)"));
    }
    if right >= image.width() || bottom >= image.height() {
        return Err(format!(
            "clip {left},{top},{right},{bottom} is outside the image ({} x {})",
            image.width(),
            image.height()
        ));
    }
    let width = right - left + 1;
    let height = bottom - top + 1;
    let mut clipped = tcif::TCIFObject::new(width, height, tcif::Cell::default());
    for y in 0..height {
        for x in 0..width {
            *clipped.cell_mut(x, y).unwrap() = *image.cell(left + x, top + y).unwrap();
        }
    }
    Ok(clipped)
}

fn cmd_export(mut args: Args) -> Result<(), String> {
    let format = args.take("output")?;
    let encoding = args.take("encoding")?;
    let clip = args.take("clip")?;
    args.finish("export", 2)?;
    let (input, output) = (&args.positional[0], &args.positional[1]);
    let format = match format {
        Some(f) => parse_format(&f)?,
        None => format_from_extension(output).ok_or_else(|| format!("can not tell the format of '{output}': use --output:<format>"))?,
    };
    let (_, image) = load_tcif(input)?;
    let image = match clip {
        Some(value) => {
            let (left, top, right, bottom) = parse_clip(&value)?;
            clip_image(&image, left, top, right, bottom)?
        }
        None => image,
    };

    match format {
        Format::Ans => {
            let encoding = match encoding.as_deref().map(str::to_ascii_lowercase).as_deref() {
                None | Some("cp437") | Some("dos") => ansi_writer::Encoding::Cp437,
                Some("utf8") | Some("utf-8") => ansi_writer::Encoding::Utf8,
                Some(v) => return Err(format!("unknown encoding '{v}' (use cp437 or utf8)")),
            };
            let mut out = Vec::new();
            let stats = ansi_writer::write(&image, ansi_writer::Dialect::AnsiArt, encoding, &mut out);
            sauce::append(
                &mut out,
                &sauce::Sauce {
                    width: image.width(),
                    height: image.height(),
                    ice_colors: stats.uses_ice_colors,
                },
            );
            write_file(output, &out)?;
            println!("{input} -> {output} ({} bytes), {} x {}", thousands(out.len()), image.width(), image.height());
            if stats.unmappable > 0 {
                eprintln!(
                    "warning: {} character(s) do not exist in CP437 and were written as '?' (use --encoding:utf8 to keep them)",
                    thousands(stats.unmappable)
                );
            }
        }
        Format::Tcif => {
            if encoding.is_some() {
                return Err("option --encoding is only valid when exporting to ans".to_string());
            }
            let bytes = tcif::encode(&image);
            write_file(output, &bytes)?;
            println!("{input} -> {output} ({} bytes), {} x {}", thousands(bytes.len()), image.width(), image.height());
        }
    }
    Ok(())
}

fn run(argv: &[String]) -> Result<(), String> {
    let Some(command) = argv.first() else {
        print!("{HELP}");
        return Err(String::new());
    };
    let args = Args::parse(&argv[1..]);
    match command.to_ascii_lowercase().as_str() {
        "print" => cmd_print(args),
        "info" => cmd_info(args),
        "convert" => cmd_convert(args),
        "export" => cmd_export(args),
        "help" | "-h" | "--help" | "/?" => {
            print!("{HELP}");
            Ok(())
        }
        other => Err(format!("unknown command '{other}' (see: tcif_tool help)")),
    }
}

fn main() -> ExitCode {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    match run(&argv) {
        Ok(()) => ExitCode::SUCCESS,
        Err(msg) => {
            if !msg.is_empty() {
                eprintln!("error: {msg}");
            }
            ExitCode::FAILURE
        }
    }
}

/// Windows consoles need "virtual terminal processing" turned on to understand ANSI sequences.
mod terminal {
    #[cfg(windows)]
    pub fn enable_ansi() {
        use std::ffi::c_void;
        const STD_OUTPUT_HANDLE: u32 = -11i32 as u32;
        const ENABLE_VIRTUAL_TERMINAL_PROCESSING: u32 = 0x0004;
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GetStdHandle(handle: u32) -> *mut c_void;
            fn GetConsoleMode(console: *mut c_void, mode: *mut u32) -> i32;
            fn SetConsoleMode(console: *mut c_void, mode: u32) -> i32;
        }
        // SAFETY: plain Win32 calls on the process' own stdout handle; failures are ignored
        // (e.g. when the output is redirected to a file there is no console mode to change).
        unsafe {
            let handle = GetStdHandle(STD_OUTPUT_HANDLE);
            let mut mode = 0u32;
            if GetConsoleMode(handle, &mut mode) != 0 {
                SetConsoleMode(handle, mode | ENABLE_VIRTUAL_TERMINAL_PROCESSING);
            }
        }
    }

    #[cfg(not(windows))]
    pub fn enable_ansi() {}
}
