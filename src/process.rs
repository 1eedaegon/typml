//! Spacing between the items of a group.
//!
//! Ported from `typst-library/src/math/ir/process.rs` (Typst 0.15.1,
//! Apache-2.0).

use unicode_math_class::MathClass;

use crate::Error;
use crate::ir::{Item, MEDIUM, MathSize, Raw, THICK, THIN};

/// Applies spacing to the raw items of a group and drops alignment points.
///
/// `closing` says whether a closing delimiter follows the items. `split` says
/// whether alignment points split the group into columns.
pub fn process_group(
    items: impl IntoIterator<Item = Raw>,
    closing: bool,
    split: bool,
) -> Result<Vec<Item>, Error> {
    let preprocessed = preprocess(items, closing);
    if preprocessed.linebreaks > 0 || (split && preprocessed.has_align) {
        return Err(Error::unsupported("line breaks and alignment points"));
    }
    Ok(preprocessed.items.into_iter().filter_map(Raw::into_item).collect())
}

struct Preprocessed {
    items: Vec<Raw>,
    has_align: bool,
    linebreaks: u32,
}

fn preprocess(items: impl IntoIterator<Item = Raw>, closing: bool) -> Preprocessed {
    let mut resolved: Vec<Raw> = Vec::new();
    let mut last: Option<usize> = None;
    let mut space: Option<Item> = None;
    let mut has_align = false;
    let mut linebreaks: u32 = 0;

    for raw in items {
        let mut item = match raw {
            // A space survives only between items that ask for it.
            Raw::Item(Item::Space) => {
                if last.is_some() {
                    space = Some(Item::Space);
                }
                continue;
            }

            // Explicit spacing disables automatic spacing.
            Raw::Item(Item::Spacing(width, weak)) => {
                last = None;
                space = None;
                if weak {
                    let Some(previous) = last_non_ignorant(&mut resolved) else {
                        continue;
                    };
                    if let Raw::Item(Item::Spacing(previous_width, true)) = previous {
                        if *previous_width < width {
                            *previous_width = width;
                        }
                        continue;
                    }
                }
                resolved.push(Raw::Item(Item::Spacing(width, weak)));
                continue;
            }

            Raw::Align => {
                has_align = true;
                resolved.push(Raw::Align);
                continue;
            }

            Raw::Linebreak => {
                linebreaks += 1;
                resolved.push(Raw::Linebreak);
                space = None;
                last = None;
                continue;
            }

            Raw::Item(item) => item,
        };

        // A variable operator is binary when something precedes it that is
        // not itself an operator or a relation.
        if item.class() == MathClass::Vary
            && let Some(Raw::Item(previous)) = last.map(|i| &resolved[i])
            && matches!(
                previous.class(),
                MathClass::Normal
                    | MathClass::Alphabetic
                    | MathClass::Closing
                    | MathClass::Fence
            )
        {
            item.set_class(MathClass::Binary);
        }

        if !item.is_ignorant() {
            if let Some(i) = last
                && let Raw::Item(previous) = &mut resolved[i]
                && let Some(s) = spacing(previous, space.take(), &mut item)
            {
                resolved.insert(i + 1, Raw::Item(s));
            }
            last = Some(resolved.len());
        }

        resolved.push(Raw::Item(item));
    }

    let last_index = resolved.iter().rposition(|raw| !raw.is_ignorant());
    if closing
        && let Some(Raw::Item(item)) = last_non_ignorant(&mut resolved)
        && item.rclass() == MathClass::Punctuation
        && item.size().is_none_or(|size| size > MathSize::Script)
    {
        item.set_rspace(Some(THIN));
    } else if let Some(index) = last_index
        && matches!(resolved[index], Raw::Item(Item::Spacing(_, true)))
    {
        resolved.remove(index);
    }

    if !closing
        && let Some(index) = resolved.iter().rposition(|raw| !raw.is_ignorant())
        && matches!(resolved[index], Raw::Linebreak)
    {
        resolved.remove(index);
        linebreaks -= 1;
    }

    Preprocessed { items: resolved, has_align, linebreaks }
}

fn last_non_ignorant(items: &mut [Raw]) -> Option<&mut Raw> {
    items.iter_mut().rev().find(|raw| !raw.is_ignorant())
}

/// Sets the spacing between two adjacent items, or returns the space to put
/// between them.
fn spacing(l: &mut Item, space: Option<Item>, r: &mut Item) -> Option<Item> {
    use MathClass::*;

    let script = |item: &Item| item.size().is_some_and(|size| size <= MathSize::Script);

    match (l.rclass(), r.lclass()) {
        // No spacing before punctuation, thin spacing after it.
        (_, Punctuation) => {}
        (Punctuation, _) if !script(l) => l.set_rspace(Some(THIN)),

        // No spacing inside delimiters.
        (Opening, _) | (_, Closing) => {}

        // Thick spacing around relations.
        (Relation, Relation) => {}
        (Relation, _) if !script(l) => l.set_rspace(Some(THICK)),
        (_, Relation) if !script(r) => r.set_lspace(Some(THICK)),

        // Medium spacing around binary operators.
        (Binary, _) if !script(l) => l.set_rspace(Some(MEDIUM)),
        (_, Binary) if !script(r) => r.set_lspace(Some(MEDIUM)),

        // Thin spacing around large operators, unless an opening delimiter
        // follows.
        (Large, Opening | Fence) => {}
        (Large, _) => l.set_rspace(Some(THIN)),
        (_, Large) => r.set_lspace(Some(THIN)),

        _ if l.is_spaced() || r.is_spaced() => return space,

        _ => {}
    }

    None
}
