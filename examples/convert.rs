//! Converts equations given as arguments: `convert 'a^2 + b^2'`.
//! Surround an argument with spaces for display style.

fn main() {
    for source in std::env::args().skip(1) {
        let block = source.starts_with(' ') && source.ends_with(' ');
        match typml::to_mathml(&source, block) {
            Ok(mathml) => println!("{mathml}"),
            Err(error) => {
                eprintln!("{source}: {error}");
                std::process::exit(1);
            }
        }
    }
}
