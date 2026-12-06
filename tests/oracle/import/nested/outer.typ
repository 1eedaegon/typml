// A path without a slash in front is relative to this file.
#import "inner.typ": twice
#import "/helpers.typ": norm
#let both(x) = twice(norm(x))
