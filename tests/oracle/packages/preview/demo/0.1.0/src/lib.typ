// Relative to this file, and absolute from the root of the package.
#import "util.typ": twice
#import "/src/consts.typ": unit
#let norm(x) = $lr(|| #x ||)$
#let dv(f, x, deg: 1) = if deg == 1 { $(dif #f) / (dif #x)$ } else { $(dif^#deg #f) / (dif #x^#deg)$ }
#let pair(x) = twice(x)
#let one = unit
// A show rule in a package stays in the package.
#show "x": [y]
