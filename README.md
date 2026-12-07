# typml

[![crates.io](https://img.shields.io/crates/v/typml)](https://crates.io/crates/typml)
[![docs.rs](https://docs.rs/typml/badge.svg)](https://docs.rs/typml)
[![CI](https://github.com/1eedaegon/typml/actions/workflows/ci.yml/badge.svg)](https://github.com/1eedaegon/typml/actions/workflows/ci.yml)

Typst math to MathML, in Rust, without the Typst compiler. A static site generator can turn `$x^2$` into a `<math>` element when it builds the site, and the page needs no script.

The output is what `typst compile --format html` writes for the same equation.

[한국어](README.ko.md)

## Compared

| | typml | Typst 0.15.1 compiler | typml in WebAssembly | Typlet 0.2.0 | math-core 0.9 |
| --- | --- | --- | --- | --- | --- |
| Input | Typst | Typst | Typst | Typst | LaTeX |
| Runs in | Rust | Rust | JavaScript, Typst | JavaScript | Rust |
| Added to a Rust program | 0.73 MB | 20.10 MB | | | 0.22 MB |
| Added, with the `regex` and `lorem` features | 1.66 MB | | | | |
| Clean release build | 20 s | 242 s | | | 10 s |
| Zola with math-core and this | 44.92 MB | 68.59 MB | | | |
| Download, gzipped | | | 280 KB | 84 KB | |
| Per equation, 27 without code | 44.1 µs | 188.0 µs | 64.4 µs | 79.9 µs | |
| Per equation, 2 with code | 90.6 µs | 181.3 µs | | | |
| Peak memory, 300 pages of 27 | 4.5 MB | 31.4 MB | | | |
| Same MathML as `typst compile`, of 7,365 | 7,365 | 7,365 | 7,365 | 6,854 | |
| Errors among those 7,365 | 0 | 0 | 0 | 392 | |
| Measured with | aarch64-apple-darwin, rustc 1.99.1, Node 26.13.1, `opt-level = "s"`, LTO, median of 5 | | | | |

## Use

```toml
[dependencies]
typml = "0.4.1"
```

```rust
use typml::MathDisplay;

let mathml = typml::to_mathml("x = (-b plus.minus sqrt(b^2 - 4 a c)) / (2 a)", MathDisplay::Block)?;
let page = format!("<style>{}</style>{mathml}", typml::CSS);
```

Pass the equation without its dollar signs. `Block` is `$ x $` and `Inline` is `$x$`. `typml::CSS` is a 1.5 KB stylesheet that aligns matrices and multi-line equations. A page needs it once.

Code in an equation runs as it does in Typst: `#let`, functions, `if`, loops, `set` and `show` rules, arrays, dictionaries, `calc`, `numbering` and `type`.

Two features are off by default to keep typml small: `regex` for regular expressions, in string methods and in show rules, and `lorem` for blind text. Add `features = ["regex", "lorem"]` to the dependency to have them.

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

`#import "@preview/physica:0.9.8"` reads a package from the directories in `packages`, laid out as Typst lays them out. typml downloads nothing, but the directory where the Typst compiler keeps the packages it downloaded works.

## Extensions

Typst's MathML export is new and leaves some things out. `extensions: true` in the `Config` makes typml write them. It is off by default, and then the output is exactly Typst's.

| In the equation | Typst | With extensions |
| --- | --- | --- |
| `overline`, `underline`, `cancel` | The body without the line ([#8509](https://github.com/typst/typst/issues/8509)) | The line is drawn |
| `frac(a, b, style: "skewed")` | The numerator alone ([#8701](https://github.com/typst/typst/issues/8701)) | Both parts around a slash |
| `augment` and `gap` of a matrix | Ignored ([#8253](https://github.com/typst/typst/issues/8253), [#8260](https://github.com/typst/typst/issues/8260)) | Lines and gaps |
| `*bold*`, `_emphasis_`, raw text, links, `#(1, 2)`, quotes | HTML that ends the equation in a browser ([#8697](https://github.com/typst/typst/issues/8697)). typml returns an error | Inside `<mtext>`, where HTML is allowed |
| `set math.equation(numbering: "(1)")` | No number ([#8117](https://github.com/typst/typst/issues/8117)) | The number at the end of the line |

Numbers need to know which equation comes next. `Converter::convert_numbered` takes an `EquationCounter` for the document and returns the number in `Output::number` too, with or without extensions.

## Command line

```sh
cargo install typml
typml --block 'sum_(i=1)^n i = (n(n+1))/2'
```

`--extensions`, `--preamble FILE`, `--root DIR` and `--packages DIR` are the settings of the `Config`. Typst's own package directories are searched after the ones given. The equations of one run are numbered in order. `--batch` converts many equations in one process: each line it reads is a JSON string, or `{"source": "...", "block": true}`, and each line it writes is `{"mathml": "...", "warnings": [...]}` with `"number"` for a numbered equation, or `{"error": "..."}`. `cargo install typml --features regex,lorem` adds the two features.

## JavaScript

Each [release](https://github.com/1eedaegon/typml/releases) has `typml-js.tgz`, an npm package with the library compiled to WebAssembly.

```sh
npm install https://github.com/1eedaegon/typml/releases/latest/download/typml-js.tgz
```

```js
import { load } from "typml";

const typml = await load();
typml.toMathml("a^2 + b^2 = c^2", { block: true });
```

`typml.configure({ preamble, extensions })` and `typml.css` are the `Config` and the stylesheet. A browser has no files, so there is no `root`.

## Typst plugin

Each release also has `typml-typst.tar.gz`, a Typst package with the same WebAssembly. Typst already writes MathML for its own equations. The plugin gives typml's MathML as a string inside a document, to compare it or to pass it on with `typst eval`.

```typ
#import "typml.typ": to-mathml

#to-mathml("a^2 + b^2 = c^2", block: true, extensions: true)
```

## What is missing

Code that looks inside content (`.func()`, `.fields()`, `.body`), keeps state (`state`, `counter`), loads data (`json`, `csv`), lays out (`measure`) or runs a WebAssembly plugin is not supported. Labels and references need a whole document. Blocks such as `box` and `heading` cannot go inside an equation. All of these return an error.

That decides which packages work. Of 26 packages for math in Typst Universe, 10 import, among them physica and xarrow. Of 35 equations from physica's manual, 20 give the same MathML as Typst and 15 return an error.

The conversion is bounded. An equation that is too long (256 KiB), nested too deeply (512 levels) or whose code runs too long returns an error.

## How it is checked

`scripts/oracle.sh` compiles 7,641 equations with Typst 0.15.1, and the tests require typml to write the same bytes. CI runs the compiler again to confirm the stored output. Another 382 equations that Typst rejects must be errors here too. Equations that import files or packages, and those that need the `regex` or `lorem` feature, are compared the same way. The equations include every symbol of Typst with each of its variants, and every math function with each of its parameters. The JavaScript module and the Typst plugin run all of the main ones too.

Typst has no output to compare the extensions with, equation numbers included. They were looked at in Chrome and in WebKit, the engine of Safari, and their tests keep that output fixed. Firefox was not checked.

## License

Apache-2.0. Parts are ported from [Typst](https://github.com/typst/typst), listed in [NOTICE](NOTICE).
