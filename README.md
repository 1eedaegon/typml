# typml

[![crates.io](https://img.shields.io/crates/v/typml)](https://crates.io/crates/typml)
[![docs.rs](https://docs.rs/typml/badge.svg)](https://docs.rs/typml)
[![CI](https://github.com/1eedaegon/typml/actions/workflows/ci.yml/badge.svg)](https://github.com/1eedaegon/typml/actions/workflows/ci.yml)

Typst to MathML: a converter for Typst math, rewritten lightweight in Rust from the Typst compiler. Of the compiler's crates it keeps only the parser and small data crates (symbols, MathML tables); evaluation, show rules and the MathML export are rewritten, and the MathML is the same as `typst compile` writes.

[한국어](README.ko.md) · [Playground](https://1eedaegon.github.io/typml/): convert in the browser

## Why

In Rust, the only other way to get Typst's MathML is the Typst compiler, and it adds 20 MB to a program. typml writes the same MathML for 0.83 MB. A static site generator can render Typst equations when it builds the site, and the page needs no script.

## Use

```toml
[dependencies]
typml = "0.8.1"
```

```rust
use typml::MathDisplay;

let mathml = typml::to_mathml("sum_(i=1)^n i = (n(n+1))/2", MathDisplay::Block)?;
let page = format!("<style>{}</style>{mathml}", typml::CSS);
```

`Block` is `$ x $` and `Inline` is `$x$`. `typml::CSS` aligns matrices and multi-line equations, once per page.

| To | Use |
| --- | --- |
| Put `#set`, `#show` and `#let` before every equation | `Converter::new(Config { preamble, .. })` |
| Import files, read `json`, `csv` and text files | `root` in the `Config` |
| Import packages, such as `@preview/physica:0.9.8` | `packages` in the `Config`: directories, nothing is downloaded |
| Write MathML Core that Typst has no function for: `ms`, `maction`, `mstyle`, cell spans | `#html.elem("ms")[x]`, as in Typst |
| Draw what Typst's MathML leaves out: `overline`, `cancel`, `hide`, `box`, `pad`, `move`, text colors, matrix lines, equation numbers | `extensions: true` |
| Number the equations of a page and keep `state` from one to the next | `converter.convert_in(source, display, &mut document)` with one `Document` per page |
| Regular expressions, blind text | the `regex` and `lorem` features, off by default |
| Convert in JavaScript or in Typst | `typml-js.tgz` and `typml-typst.tar.gz` of each [release](https://github.com/1eedaegon/typml/releases) |

## Command line

```sh
cargo install typml
typml 'a^2 + b^2 = c^2'               # inline, as $x$
typml --block 'sum_(i=1)^n i'         # block, as $ x $
echo 'x^2' | typml                    # from standard input
typml --batch < equations.jsonl       # a JSON line in, a JSON line out, per equation
```

`typml --help` lists the rest: `--extensions`, `--preamble`, `--root`, `--packages` and `--css`.

## Performance

| | typml | Typst compiler |
| --- | --- | --- |
| Added to a program | 0.83 MB | 20.10 MB |
| Clean build | 18 s | 242 s |
| Per equation | 41 µs | 188 µs |
| Peak memory | 4.5 MB | 31.4 MB |
| Same MathML as `typst compile` | 8,014 of 8,014 | reference |

aarch64-apple-darwin, rustc 1.99.1, `opt-level = "s"`, LTO, median of 5 runs.

## Not supported

Code that lays out or measures content, counters, `state.final()` and other queries of the whole document, WebAssembly plugins, and the packages that need them. Labels and references. These return an error.

## License

Apache-2.0. Parts are ported from [Typst](https://github.com/typst/typst), listed in [NOTICE](NOTICE).
