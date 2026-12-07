//! The command line: `typml 'a^2 + b^2 = c^2'`.

mod json;

use std::io::{BufRead, Read, Write};
use std::path::PathBuf;
use std::process::ExitCode;

use typml::{Config, Converter, Document, MathDisplay};

const HELP: &str = "\
Converts Typst math to MathML.

Usage: typml [options] [equation...]

Each equation is written without its dollar signs. Without an equation and
without --batch, one equation is read from standard input.

Options:
  -b, --block          Display the equations as blocks, as `$ x $` in Typst
      --extensions     Write what Typst's MathML leaves out
      --preamble FILE  Typst markup that comes before every equation
      --root DIR       The directory that `import` and `include` read from
      --packages DIR   A directory of packages for `import \"@ns/name:1.0.0\"`,
                       laid out as ns/name/1.0.0. Can be given more than once.
                       Typst's own package directories are searched after.
      --batch          Read JSON lines from standard input and write one per
                       equation (see below)
      --css            Print the stylesheet that MathML from typml needs
  -h, --help           Print this help
  -V, --version        Print the version

Batch: each line of input is a JSON string, the equation, or an object
{\"source\": \"...\", \"block\": true}. Each line of output is
{\"mathml\": \"...\", \"warnings\": [...]} or {\"error\": \"...\"}, with
\"number\" for a block equation the preamble numbers. The lines are the
equations of one document: numbers and `state` carry on from line to line.
";

struct Options {
    display: MathDisplay,
    config: Config,
    batch: bool,
    equations: Vec<String>,
}

fn main() -> ExitCode {
    match run() {
        Ok(code) => code,
        Err(message) => {
            eprintln!("typml: {message}");
            ExitCode::from(2)
        }
    }
}

fn run() -> Result<ExitCode, String> {
    let Some(options) = parse_options(std::env::args().skip(1))? else {
        return Ok(ExitCode::SUCCESS);
    };
    let converter = Converter::new(options.config).map_err(|error| error.to_string())?;
    if options.batch {
        return batch(&converter, options.display);
    }

    let mut equations = options.equations;
    if equations.is_empty() {
        let mut source = String::new();
        std::io::stdin()
            .read_to_string(&mut source)
            .map_err(|error| format!("cannot read standard input: {error}"))?;
        equations.push(source);
    }

    let mut failed = false;
    let mut stdout = std::io::stdout().lock();
    // The equations of a run are one document: numbers and states count on.
    let mut document = Document::default();
    for source in &equations {
        match converter.convert_in(source, options.display, &mut document) {
            Ok(output) => {
                for warning in &output.warnings {
                    eprintln!("warning: {warning}");
                }
                writeln!(stdout, "{}", output.mathml).map_err(|error| error.to_string())?;
            }
            Err(error) => {
                eprintln!("error: {error}");
                failed = true;
            }
        }
    }
    Ok(if failed {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    })
}

/// The options, or `None` when only help or the version was asked for.
fn parse_options(mut args: impl Iterator<Item = String>) -> Result<Option<Options>, String> {
    let mut options = Options {
        display: MathDisplay::Inline,
        config: Config::default(),
        batch: false,
        equations: Vec::new(),
    };
    let value = |args: &mut dyn Iterator<Item = String>, name: &str| {
        args.next().ok_or_else(|| format!("{name} needs a value"))
    };
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-b" | "--block" => options.display = MathDisplay::Block,
            "--extensions" => options.config.extensions = true,
            "--batch" => options.batch = true,
            "--preamble" => {
                let path = value(&mut args, "--preamble")?;
                options.config.preamble = std::fs::read_to_string(&path)
                    .map_err(|error| format!("cannot read {path}: {error}"))?;
            }
            "--root" => options.config.root = Some(PathBuf::from(value(&mut args, "--root")?)),
            "--packages" => options
                .config
                .packages
                .push(PathBuf::from(value(&mut args, "--packages")?)),
            "--css" => {
                print!("{}", typml::CSS);
                return Ok(None);
            }
            "-h" | "--help" => {
                print!("{HELP}");
                return Ok(None);
            }
            "-V" | "--version" => {
                println!("typml {}", env!("CARGO_PKG_VERSION"));
                return Ok(None);
            }
            "--" => {
                options.equations.extend(args);
                break;
            }
            // An equation can start with a minus sign, an option with two.
            flag if flag.starts_with("--") => {
                return Err(format!("unknown option {flag} (see --help)"));
            }
            _ => options.equations.push(arg),
        }
    }
    options.config.packages.extend(typst_package_directories());
    if options.batch && !options.equations.is_empty() {
        return Err("--batch reads the equations from standard input".into());
    }
    Ok(Some(options))
}

/// Where the Typst compiler keeps packages: its data directory for local
/// ones and its cache for downloaded ones, or the directories that
/// `TYPST_PACKAGE_PATH` and `TYPST_PACKAGE_CACHE_PATH` name.
fn typst_package_directories() -> Vec<PathBuf> {
    let env = |name: &str| {
        std::env::var_os(name)
            .filter(|value| !value.is_empty())
            .map(PathBuf::from)
    };
    let home = env("HOME");
    let (data, cache) = if cfg!(target_os = "macos") {
        let library = home.map(|home| home.join("Library"));
        (
            library
                .as_ref()
                .map(|library| library.join("Application Support")),
            library.map(|library| library.join("Caches")),
        )
    } else if cfg!(windows) {
        (env("APPDATA"), env("LOCALAPPDATA"))
    } else {
        (
            env("XDG_DATA_HOME").or_else(|| home.as_ref().map(|home| home.join(".local/share"))),
            env("XDG_CACHE_HOME").or_else(|| home.map(|home| home.join(".cache"))),
        )
    };
    let data = env("TYPST_PACKAGE_PATH").or_else(|| data.map(|dir| dir.join("typst/packages")));
    let cache =
        env("TYPST_PACKAGE_CACHE_PATH").or_else(|| cache.map(|dir| dir.join("typst/packages")));
    [data, cache]
        .into_iter()
        .flatten()
        .filter(|dir| dir.is_dir())
        .collect()
}

/// Converts the equations of JSON lines, one line of output for each.
fn batch(converter: &Converter, display: MathDisplay) -> Result<ExitCode, String> {
    let stdin = std::io::stdin().lock();
    let mut stdout = std::io::BufWriter::new(std::io::stdout().lock());
    let mut document = Document::default();
    for line in stdin.lines() {
        let line = line.map_err(|error| format!("cannot read standard input: {error}"))?;
        if line.trim().is_empty() {
            continue;
        }
        let reply = match json::request(&line, display) {
            Ok((source, display)) => match converter.convert_in(&source, display, &mut document) {
                Ok(output) => {
                    json::output(&output.mathml, &output.warnings, output.number.as_deref())
                }
                Err(error) => json::error(&error.to_string()),
            },
            Err(error) => json::error(&error),
        };
        writeln!(stdout, "{reply}").map_err(|error| error.to_string())?;
        // Each answer is sent at once, so that a program can wait for it.
        stdout.flush().map_err(|error| error.to_string())?;
    }
    Ok(ExitCode::SUCCESS)
}
