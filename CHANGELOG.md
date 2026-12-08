# Changelog

## Unreleased

## 0.9.0 - 2026-12-08

- chore: physics and extensions examples in the playground, and what the extensions do (`a4c82f8`)
- feat: text colors as MathML's mathcolor instead of CSS (`c34aceb`)

## 0.8.3 - 2026-12-08

- docs: plain wording for what typml is (`0a9cf82`)
- chore: plain wording in the playground (`802a1d1`)

## 0.8.2 - 2026-12-08

- docs: typml is a lightweight rewrite that keeps only the parser of the Typst compiler (`295a52c`)
- chore: the playground describes itself to search engines and link previews (`71fb8d5`)

## 0.8.1 - 2026-12-08

- ci: a playground on GitHub Pages, built from the same commit (`f668e14`)
- docs: the command line and the playground in the readmes (`2c1a2c8`)

## 0.8.0 - 2026-12-08

- feat: box, pad and move as an mpadded with the extensions (`ee6f5ea`)

## 0.7.0 - 2026-12-07

- docs: the size in the opening paragraph is 0.82 MB (`7ae8de8`)
- fix: group dropped elements as Typst does (`f946452`)
- feat: MathML Core elements with html.elem (`d5dd319`)
- feat: hide keeps its room as an mphantom with the extensions (`c41170d`)
- feat: text colors with the extensions (`befa111`)
- test: an ms element from html.elem (`4cb5ff6`)
- docs: html.elem for the MathML Core that Typst has no function for (`f393a25`)
- fix: build with the oldest supported Rust (`ebd6772`)

## 0.6.0 - 2026-12-07

- feat: look inside content: func, fields, has, at and field access (`e6a1d07`)
- feat: read data files with json, csv and read, and evaluate strings with eval (`e2c1f56`)
- feat: state and context, carried across the equations of a document (`2dc8329`)

## 0.5.0 - 2026-12-07

- feat: numbering and lorem (`7364d70`)
- feat: regular expressions behind the regex feature, and the rest of the string methods (`1f8a890`)
- feat: import packages from package directories (`7f8f8f6`)
- feat: equation numbers, function.with and type (`a8b2f0a`)
- feat: lorem behind a feature, and the docs for packages, numbers and features (`3269cdc`)
- docs: a short readme: why, how to use it, performance (`590f368`)

## 0.4.1 - 2026-12-07

- docs: typst eval in place of the deprecated typst query (`660d946`)

## 0.4.0 - 2026-12-07

- feat: command line, with a batch mode for many equations in one process (`e3f6a26`)
- feat: WebAssembly builds for JavaScript and for Typst plugins (`edb0f3e`)
- docs: comparison table, and the command line, JavaScript and Typst plugin (`e6794b5`)

## 0.3.1 - 2026-12-06

- fix: root without an index, strokes with a thickness, and modules shown in an equation (`edaa87d`)

## 0.3.0 - 2026-12-06

- ci: poll the CI run of a version commit, so one failed API call does not stop a release (`ac06f72`)
- feat: import and include read files below a root (`364b3c3`)

## 0.2.0 - 2026-12-05

- chore: crates.io badge address that GitHub has not cached (`f0186dc`)
- feat: extensions that write what Typst's MathML leaves out (`be39f44`)

## 0.1.2 - 2026-12-05

- docs: the preamble example reads a Typst file, and the limits link to Typst's issues (`741a0c9`)

## 0.1.1 - 2026-12-05

- ci: publish with a token from the repository's secrets until Trusted Publishing is set up (`9ecc9a3`)
- ci: publish through Trusted Publishing only, now that crates.io has the crate (`38609af`)
- docs: the crate documentation names the entry points, the stylesheet and the limits (`7a8229d`)

## 0.1.0 - 2026-12-06

- Converts Typst math to MathML Core, with the output of Typst 0.15.1.
