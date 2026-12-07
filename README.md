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
| Added to a Rust program | 0.68 MB | 20.10 MB | | | 0.22 MB |
| Clean release build | 21 s | 242 s | | | 10 s |
| Zola with math-core and this | 44.92 MB | 68.59 MB | | | |
| Download, gzipped | | | 263 KB | 84 KB | |
| Per equation, 27 without code | 43.7 µs | 188.0 µs | 62.0 µs | 79.9 µs | |
| Per equation, 2 with code | 88.3 µs | 181.3 µs | | | |
| Peak memory, 300 pages of 27 | 4.5 MB | 31.4 MB | | | |
| Same MathML as `typst compile`, of 7,365 | 7,365 | 7,365 | 7,365 | 6,854 | |
| Errors among those 7,365 | 0 | 0 | 0 | 392 | |
| Measured with | aarch64-apple-darwin, rustc 1.99.1, Node 26.13.1, `opt-level = "s"`, LTO, median of 5 | | | | |

## Use

```toml
[dependencies]
typml = "0.4.0"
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

## Command line

```sh
cargo install typml
typml --block 'sum_(i=1)^n i = (n(n+1))/2'
```

`--extensions`, `--preamble FILE` and `--root DIR` are the settings of the `Config`. `--batch` converts many equations in one process: each line it reads is a JSON string, or `{"source": "...", "block": true}`, and each line it writes is `{"mathml": "...", "warnings": [...]}` or `{"error": "..."}`.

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

Each release also has `typml-typst.tar.gz`, a Typst package with the same WebAssembly. Typst already writes MathML for its own equations. The plugin gives typml's MathML as a string inside a document, to compare it or to pass it on with `typst query`.

```typ
#import "typml.typ": to-mathml

#to-mathml("a^2 + b^2 = c^2", block: true, extensions: true)
```

## What is missing

`lorem`, `numbering`, `regex` and packages (`@preview/..`) are not implemented. Labels, counters and equation numbers need a whole document. Blocks such as `box` and `heading` cannot go inside an equation. All of these return an error.

The conversion is bounded. An equation that is too long (256 KiB), nested too deeply (512 levels) or whose code runs too long returns an error.

## How it is checked

`scripts/oracle.sh` compiles 7,365 equations with Typst 0.15.1, and the tests require typml to write the same bytes. CI runs the compiler again to confirm the stored output. Another 375 equations that Typst rejects must be errors here too. Equations that import files are compared the same way. The equations include every symbol of Typst with each of its variants, and every math function with each of its parameters. The JavaScript module and the Typst plugin run all 7,365 too.

Typst has no output to compare the extensions with. They were looked at in Chrome and in WebKit, the engine of Safari, and their tests keep that output fixed. Firefox was not checked.

## License

Apache-2.0. Parts are ported from [Typst](https://github.com/typst/typst), listed in [NOTICE](NOTICE).
