# typml

[![crates.io](https://img.shields.io/crates/v/typml.svg)](https://crates.io/crates/typml)
[![docs.rs](https://docs.rs/typml/badge.svg)](https://docs.rs/typml)
[![CI](https://github.com/1eedaegon/typml/actions/workflows/ci.yml/badge.svg)](https://github.com/1eedaegon/typml/actions/workflows/ci.yml)

Typst math to MathML Core, as a Rust library. Pass the source of an equation and get the `<math>` element that `typst compile --format html` writes for it. A static site generator can render Typst equations at build time and send no script to the browser.

typml does not contain the Typst compiler. It uses Typst's parser and symbol tables and ports the code that turns math into MathML. Linking it adds about 0.6 MB to a program.

[Install](#install) · [Convert](#convert) · [Stylesheet](#stylesheet) · [Preamble](#preamble) · [Code](#code) · [Limits](#limits) · [Not converted](#not-converted) · [Verification](#verification) · [한국어](README.ko.md)

## Install

```toml
[dependencies]
typml = "0.1.2"
```

Rust 1.92 or later.

## Convert

Pass the source without its dollar signs. Typst tells a block equation (`$ x $`) from an inline one (`$x$`) by the spaces inside the dollar signs, so the second argument says which one it is.

```rust
use typml::MathDisplay;

let block = typml::to_mathml("x = (-b plus.minus sqrt(b^2 - 4 a c)) / (2 a)", MathDisplay::Block)?;
let inline = typml::to_mathml("a^2 + b^2", MathDisplay::Inline)?;
```

`convert` returns the warnings as well. They use the wording of the Typst compiler.

```rust
let output = typml::convert("overline(x)", MathDisplay::Inline)?;
assert_eq!(output.warnings, ["overline was ignored during MathML export"]);
```

From a shell:

```sh
cargo run --example convert -- 'sum_(i=1)^n i = (n(n+1))/2'
```

## Stylesheet

Multi-line equations, matrices and `cases` are tables whose cells are aligned by class, because MathML Core has no attribute for that. `typml::CSS` (1.5 KB) is the stylesheet Typst writes into its own HTML export. Include it once per page.

```rust
let page = format!("<style>{}</style>{}", typml::CSS, block);
```

## Preamble

A `Converter` takes Typst markup that comes before every equation, written like the top of a document: `#set` and `#show` rules and `#let` definitions. Keep it in a file of its own, here `math.typ`:

```typ
#set math.mat(delim: "[")
#let ket(x) = $lr(| #x chevron.r)$
```

```rust
use typml::{Config, Converter, MathDisplay};

let converter = Converter::new(Config { preamble: include_str!("math.typ").into() })?;
let mathml = converter.to_mathml("mat(1, 2) ket(psi)", MathDisplay::Inline)?;
```

`Converter::new` evaluates the preamble once and returns its error if it has one. Text in the preamble is dropped.

| Set rule | Fields that change the output |
| --- | --- |
| `math.mat`, `math.vec` | `delim`, `align` |
| `math.cases` | `delim`, `reverse` |
| `math.frac` | `style` |
| `math.lr`, `math.stretch` | `size` |
| `math.accent` | `dotless` |
| `math.limits` | `inline` |
| `math.op` | `limits` |

Set rules for `text`, `math.equation`, `math.cancel` and layout elements are accepted and change nothing, as in Typst's MathML. Show rules select text (`show "x": ..`), an element of math (`show math.frac: ..`) or everything (`show: ..`).

## Code

An equation can contain code after `#`.

```typ
#let sq(x) = $#x^2$; sq(a) + sq(b) = #calc.pow(3, 2)
mat(..#range(3).map(i => range(3).map(j => if i == j { 1 } else { 0 })))
```

| | Supported |
| --- | --- |
| Values | none, auto, booleans, integers, floats, strings, lengths, ratios, angles, arrays, dictionaries, content, symbols, functions, arguments |
| Expressions | arithmetic, comparison, `and`, `or`, `not`, `in`, assignment to variables, elements and fields, calls with named and spread arguments, method calls |
| Statements | `let` with destructuring, `set`, `show`, `if`, `for`, `while`, `break`, `continue`, `return`, `context` |
| Functions | `let f(x, y: 1, ..rest) = ..`, `x => ..`, closures, recursion |
| Blocks | `{ .. }`, and `[ .. ]` with text, escapes, equations and code |
| Library | `h`, `text`, `str`, `int`, `float`, `range`, `repr`, `assert`, `upper`, `lower`, `linebreak`, and the modules `math`, `sym`, `calc`, `std` |
| Methods | arrays: `len first last at slice contains rev join sum product map filter any all fold enumerate zip flatten push pop insert remove`. Strings: `len first last contains starts-with ends-with rev trim split replace clusters`. Dictionaries: `len at keys values pairs insert remove` |

## Limits

No input makes the conversion panic or run without bound. Past these limits it returns an error.

| Limit | Value |
| --- | --- |
| Source | 256 KiB |
| Nesting of syntax, evaluation and values | 512 levels |
| Expressions evaluated | 100,000 |
| Depth of function calls | 64 |
| Values copied | about 2 million nodes |

An equation with code or a preamble, longer than 4 KiB or nested deeper than 32 levels is converted on a thread of its own, which has a larger stack. That costs about 30 µs. WebAssembly has no threads, so there such an equation is an error.

## Not converted

These return an error. typml never returns output that differs from Typst's.

| Input | Why |
| --- | --- |
| `*strong*`, `_emph_`, raw text, links, lists, smart quotes, `box`, `block`, `highlight`, `footnote` | Typst writes an HTML element into the `<math>` element, and a browser closes the equation at that point |
| A value shown as it is: `#(1, 2)`, `#true`, `#1em` | Typst writes it as highlighted code, which is HTML too |
| `lorem`, `numbering`, `regex` | Not implemented |
| `import`, `include`, show rules that select by regex or set a style | Not implemented |
| Labels, counters, state, queries | They need a document |

Layout elements that Typst leaves out of HTML, such as `rect`, `v` and `align`, are left out with the same warning.

Where the output leaves something out, typml does what Typst 0.15.1 does. These are the issues in Typst's repository:

| Behavior | Typst |
| --- | --- |
| `overline` and `underline` are written as their body, with a warning | [#8509](https://github.com/typst/typst/issues/8509): MathML Core has no element for them |
| A skewed fraction is written as its numerator, with a warning | [#8701](https://github.com/typst/typst/issues/8701) |
| `augment` of a matrix draws no lines | [#8253](https://github.com/typst/typst/issues/8253) |
| `gap`, `row-gap` and `column-gap` change nothing | [#8260](https://github.com/typst/typst/issues/8260) |
| `h` with a ratio or a fraction makes no space | [#6358](https://github.com/typst/typst/pull/6358) |
| Equations are not numbered | [#8117](https://github.com/typst/typst/issues/8117) |
| A smart quote would be text outside any element, so it is an error here | [#8697](https://github.com/typst/typst/issues/8697) |
| An HTML element inside `<math>` is an error here | A note in Typst's source says the content of an equation is not restricted yet. HTML export is tracked in [#5512](https://github.com/typst/typst/issues/5512) |

## Verification

`scripts/oracle.sh` compiles every equation in `tests/oracle/cases.txt` with the Typst compiler and stores its MathML. `cargo test` compares, and CI regenerates the stored output to check that it is what Typst writes.

| Check | Scope |
| --- | --- |
| Same output | 2,476 equations give the same bytes as Typst 0.15.1 |
| Same rejections | 166 equations that Typst rejects are errors |
| HTML | 48 equations for which Typst writes HTML into the equation are errors |
| Gaps | 3 equations that Typst accepts and typml does not implement are errors |
| Preamble | A preamble gives the output of the same markup in a block around the equation. Those block forms are among the 2,476 |
| Stylesheet | `typml::CSS` equals the stylesheet in Typst's output |
| No panic | About 30,000 mutations of the corpus, nesting to 100,000 levels, and code that loops, recurses or doubles its values without end |
| Coverage | 97.6% of lines. The rest is unreachable arms and the failure to start a thread |
| Size | `examples/convert` is 0.60 MB larger than a program that prints its arguments, built with `opt-level = "s"`, LTO, one codegen unit, `panic = "abort"` and `strip`. The same program with math-core 0.9, for LaTeX, is 0.22 MB larger |
| Speed | 4.6 µs per equation without code and 33 µs with code, on an Apple silicon laptop |

Not tested: rendering in browsers other than a look at Chrome, other versions of Typst, WebAssembly, and Windows.

## Versions

The output follows one version of Typst, now 0.15.1. Before 1.0, a release that changes the Rust API or moves to a Typst version with different output raises the minor version.

## License

Apache-2.0. Parts are ported from [Typst](https://github.com/typst/typst), listed in [NOTICE](NOTICE).
