//! Converts equations given as arguments: `convert 'a^2 + b^2'`.
//! Surround an argument with spaces for display style. `--extensions`
//! before the equations turns the extensions on.

use typml::{Config, Converter, MathDisplay};

fn main() {
    let mut sources: Vec<String> = std::env::args().skip(1).collect();
    let extensions = sources.first().is_some_and(|flag| flag == "--extensions");
    if extensions {
        sources.remove(0);
    }
    let config = Config {
        extensions,
        ..Config::default()
    };
    let converter = Converter::new(config).expect("an empty preamble is valid");

    for source in sources {
        let spaced = source.starts_with(' ') && source.ends_with(' ');
        let display = if spaced {
            MathDisplay::Block
        } else {
            MathDisplay::Inline
        };
        match converter.to_mathml(&source, display) {
            Ok(mathml) => println!("{mathml}"),
            Err(error) => {
                eprintln!("{source}: {error}");
                std::process::exit(1);
            }
        }
    }
}
