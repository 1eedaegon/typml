# typml

[![crates.io](https://img.shields.io/crates/v/typml)](https://crates.io/crates/typml)
[![docs.rs](https://docs.rs/typml/badge.svg)](https://docs.rs/typml)
[![CI](https://github.com/1eedaegon/typml/actions/workflows/ci.yml/badge.svg)](https://github.com/1eedaegon/typml/actions/workflows/ci.yml)

Typst math to MathML, in Rust, without the Typst compiler. A static site generator can turn `$x^2$` into a `<math>` element when it builds the site, and the page needs no script.

The output is what `typst compile --format html` writes for the same equation. The Typst compiler adds tens of megabytes to a program. typml adds about 0.65 MB.

[한국어](README.ko.md)

## Use

```toml
[dependencies]
typml = "0.3.1"
```

```rust
use typml::MathDisplay;

let mathml = typml::to_mathml("x = (-b plus.minus sqrt(b^2 - 4 a c)) / (2 a)", MathDisplay::Block)?;
let page = format!("<style>{}</style>{mathml}", typml::CSS);
```

Pass the equation without its dollar signs. `Block` is `$ x $` and `Inline` is `$x$`. `typml::CSS` is a 1.5 KB stylesheet that aligns matrices and multi-line equations. A page needs it once.

Code in an equation runs as it does in Typst: `#let`, functions, `if`, loops, `set` and `show` rules, arrays, dictionaries and `calc`.

## Shared definitions

What every equation should start with goes in a preamble. It is written like the top of a Typst document, so it can live in a file of its own.

```typ
#set math.mat(delim: "[")
#let ket(x) = $lr(| #x chevron.r)$
```

```rust
use typml::{Config, Converter, MathDisplay};

let converter = Converter::new(Config {
    preamble: include_str!("math.typ").into(),
    ..Config::default()
})?;
let mathml = converter.to_mathml("mat(1, 2) ket(psi)", MathDisplay::Inline)?;
```

`#import` and `#include` read files once the `Config` has a `root`, the directory that paths start from, like the root of a Typst project. Imported files can import others. Without a root typml reads no files.

## Extensions

Typst's MathML export is new and leaves some things out. `extensions: true` in the `Config` makes typml write them. It is off by default, and then the output is exactly Typst's.

| In the equation | Typst | With extensions |
| --- | --- | --- |
| `overline`, `underline`, `cancel` | The body without the line ([#8509](https://github.com/typst/typst/issues/8509)) | The line is drawn |
| `frac(a, b, style: "skewed")` | The numerator alone ([#8701](https://github.com/typst/typst/issues/8701)) | Both parts around a slash |
| `augment` and `gap` of a matrix | Ignored ([#8253](https://github.com/typst/typst/issues/8253), [#8260](https://github.com/typst/typst/issues/8260)) | Lines and gaps |
| `*bold*`, `_emphasis_`, raw text, links, `#(1, 2)`, quotes | HTML that ends the equation in a browser ([#8697](https://github.com/typst/typst/issues/8697)). typml returns an error | Inside `<mtext>`, where HTML is allowed |

## What is missing

`lorem`, `numbering`, `regex` and packages (`@preview/..`) are not implemented. Labels, counters and equation numbers need a whole document. Blocks such as `box` and `heading` cannot go inside an equation. All of these return an error.

The conversion is bounded. An equation that is too long (256 KiB), nested too deeply (512 levels) or whose code runs too long returns an error.

## How it is checked

`scripts/oracle.sh` compiles 7,365 equations with Typst 0.15.1, and the tests require typml to write the same bytes. CI runs the compiler again to confirm the stored output. Another 375 equations that Typst rejects must be errors here too. Equations that import files are compared the same way. The equations include every symbol of Typst with each of its variants, and every math function with each of its parameters.

Typst has no output to compare the extensions with. They were looked at in Chrome and in WebKit, the engine of Safari, and their tests keep that output fixed. Firefox was not checked.

## License

Apache-2.0. Parts are ported from [Typst](https://github.com/typst/typst), listed in [NOTICE](NOTICE).
