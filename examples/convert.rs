//! Converts equations given as arguments: `convert 'a^2 + b^2'`.
//! Surround an argument with spaces for display style.

use typml::MathDisplay;

fn main() {
    for source in std::env::args().skip(1) {
        let spaced = source.starts_with(' ') && source.ends_with(' ');
        let display = if spaced {
            MathDisplay::Block
        } else {
            MathDisplay::Inline
        };
        match typml::to_mathml(&source, display) {
            Ok(mathml) => println!("{mathml}"),
            Err(error) => {
                eprintln!("{source}: {error}");
                std::process::exit(1);
            }
        }
    }
}
