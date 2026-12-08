//! The wrapper nodes of a Typst markup text, read from its syntax tree (#587).
//!
//! The format bar (`stokesforge-app-state::text_format`) needs to know, for
//! a title or a free text typed as Typst markup (`docs/rendering.md`), which
//! passages are bold or italic and where their code sits, so that B and I show
//! their state and can take a style **off** again. That read must follow what
//! Typst itself understands, not a hand scan: `*x*` and `_x_` are bold and
//! italic (but not in the middle of a word, nor inside math `$a_b$`, a raw
//! `` `x` `` or after an escape `\*`), `#text(weight: "bold")[x]` is bold too.
//!
//! [`markup_nodes`] is that single read. It returns every node that wraps
//! content in delimiters (`#f(...)[…]` calls with one content block, `*…*`,
//! `_…_`) with the character ranges of the whole node (`outer`) and of its
//! content (`inner`), plus the bold / italic styles it carries. Math and raw
//! are returned as indivisible nodes (`inner: None`): a gesture must never
//! cut them. Nodes whose delimiters are missing (a half-typed `#strong[x`)
//! are not returned: Typst does not render them as styles either.
//!
//! All ranges are **character** indices (egui's cursor, `text_format`), not
//! the byte offsets of the syntax tree. The result is in document order, an
//! enclosing node before the nodes it holds.

use std::ops::Range;

use typst::syntax::{ast, LinkedNode, Source, SyntaxKind};

/// The two styles the format bar toggles.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StyleKind {
    Bold,
    Italic,
}

/// How a style is written in the markup.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StyleForm {
    /// `#strong[…]` or `#emph[…]`.
    Call,
    /// `*…*` or `_…_`.
    Shorthand,
    /// `#text(weight: "bold", …)[…]` or `#text(style: "italic", …)[…]`.
    TextArg,
}

/// A bold or italic style carried by a node.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StyleSpan {
    pub kind: StyleKind,
    pub form: StyleForm,
    /// [`StyleForm::TextArg`] only: the characters to remove to drop this
    /// style and nothing else (the `weight: "bold"` argument with one of its
    /// separators). Empty for the other forms.
    pub arg: Range<usize>,
    /// [`StyleForm::TextArg`] only: the style argument is the call's only
    /// one, so dropping it leaves a bare content block to unwrap.
    pub sole: bool,
}

/// A node that wraps content, or that must stay whole.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MarkupNode {
    /// The whole node, its `#` included.
    pub outer: Range<usize>,
    /// The content between the delimiters. `None`: indivisible (math, raw, a
    /// call without exactly one content block).
    pub inner: Option<Range<usize>>,
    /// The styles it carries (a `#text(...)` call can carry both).
    pub styles: Vec<StyleSpan>,
}

/// Every wrapper or indivisible node of `text`, in document order.
pub fn markup_nodes(text: &str) -> Vec<MarkupNode> {
    let source = Source::detached(text);
    let mut to_char = vec![0usize; text.len() + 1];
    let mut count = 0;
    for (chars, (byte, _)) in text.char_indices().enumerate() {
        to_char[byte] = chars;
        count = chars + 1;
    }
    to_char[text.len()] = count;
    let mut nodes = Vec::new();
    walk(&LinkedNode::new(source.root()), &to_char, &mut nodes);
    nodes
}

fn walk(node: &LinkedNode, to_char: &[usize], out: &mut Vec<MarkupNode>) {
    let range = |node: &LinkedNode| to_char[node.range().start]..to_char[node.range().end];
    match node.kind() {
        SyntaxKind::Equation | SyntaxKind::Raw => {
            out.push(MarkupNode {
                outer: range(node),
                inner: None,
                styles: Vec::new(),
            });
            return;
        }
        SyntaxKind::Strong | SyntaxKind::Emph => {
            if let Some(found) = shorthand(node, to_char) {
                out.push(found);
            }
        }
        SyntaxKind::FuncCall if node.prev_sibling_kind() == Some(SyntaxKind::Hash) => {
            if let Some(found) = call(node, to_char) {
                out.push(found);
            }
        }
        _ => {}
    }
    for child in node.children() {
        walk(&child, to_char, out);
    }
}

/// `*…*` / `_…_`, if both delimiters are there.
fn shorthand(node: &LinkedNode, to_char: &[usize]) -> Option<MarkupNode> {
    let (delimiter, kind) = match node.kind() {
        SyntaxKind::Strong => (SyntaxKind::Star, StyleKind::Bold),
        _ => (SyntaxKind::Underscore, StyleKind::Italic),
    };
    let children: Vec<LinkedNode> = node.children().collect();
    let (first, last) = (children.first()?, children.last()?);
    if children.len() < 2 || first.kind() != delimiter || last.kind() != delimiter {
        return None;
    }
    Some(MarkupNode {
        outer: to_char[node.range().start]..to_char[node.range().end],
        inner: Some(to_char[first.range().end]..to_char[last.range().start]),
        styles: vec![StyleSpan {
            kind,
            form: StyleForm::Shorthand,
            arg: 0..0,
            sole: false,
        }],
    })
}

/// A call embedded in markup (`#f(…)[…]`).
fn call(node: &LinkedNode, to_char: &[usize]) -> Option<MarkupNode> {
    let hash = node.prev_sibling()?;
    let outer = to_char[hash.range().start]..to_char[node.range().end];
    let children: Vec<LinkedNode> = node.children().collect();
    let callee = children.first()?;
    let args = children.iter().find(|c| c.kind() == SyntaxKind::Args)?;
    let parts: Vec<LinkedNode> = args.children().collect();
    let blocks: Vec<&LinkedNode> = parts
        .iter()
        .filter(|part| part.kind() == SyntaxKind::ContentBlock)
        .collect();
    let closed_block = match (blocks.as_slice(), parts.last()) {
        ([block], Some(last)) if block.range() == last.range() => {
            let inside: Vec<LinkedNode> = block.children().collect();
            match (inside.first(), inside.last()) {
                (Some(open), Some(close))
                    if inside.len() >= 2
                        && open.kind() == SyntaxKind::LeftBracket
                        && close.kind() == SyntaxKind::RightBracket =>
                {
                    Some(to_char[open.range().end]..to_char[close.range().start])
                }
                _ => None,
            }
        }
        _ => None,
    };
    let Some(inner) = closed_block else {
        return Some(MarkupNode {
            outer,
            inner: None,
            styles: Vec::new(),
        });
    };
    let name = (callee.kind() == SyntaxKind::Ident).then(|| callee.get().leaf_text().as_str());
    let mut styles = Vec::new();
    match name {
        Some("strong") | Some("emph") if parts.len() == 1 => styles.push(StyleSpan {
            kind: if name == Some("strong") {
                StyleKind::Bold
            } else {
                StyleKind::Italic
            },
            form: StyleForm::Call,
            arg: 0..0,
            sole: false,
        }),
        Some("text") => {
            // The arguments between the parentheses, trivia aside.
            let items: Vec<&LinkedNode> = parts
                .iter()
                .filter(|part| {
                    !matches!(
                        part.kind(),
                        SyntaxKind::LeftParen
                            | SyntaxKind::RightParen
                            | SyntaxKind::Comma
                            | SyntaxKind::Space
                            | SyntaxKind::ContentBlock
                    )
                })
                .collect();
            for (index, item) in items.iter().enumerate() {
                let Some(kind) = style_of_named(item) else {
                    continue;
                };
                let arg = if items.len() == 1 {
                    to_char[item.range().start]..to_char[item.range().end]
                } else if let Some(next) = items.get(index + 1) {
                    to_char[item.range().start]..to_char[next.range().start]
                } else {
                    to_char[items[index - 1].range().end]..to_char[item.range().end]
                };
                styles.push(StyleSpan {
                    kind,
                    form: StyleForm::TextArg,
                    arg,
                    sole: items.len() == 1,
                });
            }
        }
        _ => {}
    }
    Some(MarkupNode {
        outer,
        inner: Some(inner),
        styles,
    })
}

/// The style a named argument sets: `weight: "bold"` (or a number from 600),
/// `style: "italic"` or `"oblique"`.
fn style_of_named(item: &LinkedNode) -> Option<StyleKind> {
    if item.kind() != SyntaxKind::Named {
        return None;
    }
    let children: Vec<LinkedNode> = item.children().collect();
    let name = children.iter().find(|c| c.kind() == SyntaxKind::Ident)?;
    let value = children.last()?;
    match name.get().leaf_text().as_str() {
        "weight" => match value.kind() {
            SyntaxKind::Str => {
                let text = value.cast::<ast::Str>()?.get();
                matches!(text.as_str(), "bold" | "semibold" | "extrabold" | "black")
                    .then_some(StyleKind::Bold)
            }
            SyntaxKind::Int => (value.cast::<ast::Int>()?.get() >= 600).then_some(StyleKind::Bold),
            _ => None,
        },
        "style" if value.kind() == SyntaxKind::Str => {
            let text = value.cast::<ast::Str>()?.get();
            matches!(text.as_str(), "italic" | "oblique").then_some(StyleKind::Italic)
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn styles(text: &str) -> Vec<(StyleKind, StyleForm, Range<usize>, Range<usize>)> {
        markup_nodes(text)
            .into_iter()
            .flat_map(|node| {
                let inner = node.inner.clone().unwrap_or(0..0);
                node.styles
                    .into_iter()
                    .map(move |s| (s.kind, s.form, node.outer.clone(), inner.clone()))
            })
            .collect()
    }

    #[test]
    fn calls_and_shorthands_are_read_with_character_ranges() {
        assert_eq!(
            styles("λ #strong[é] *b* _c_"),
            vec![
                (StyleKind::Bold, StyleForm::Call, 2..12, 10..11),
                (StyleKind::Bold, StyleForm::Shorthand, 13..16, 14..15),
                (StyleKind::Italic, StyleForm::Shorthand, 17..20, 18..19),
            ]
        );
    }

    #[test]
    fn text_arguments_count_when_they_make_bold_or_italic() {
        let text = "#text(weight: \"bold\", fill: red)[x]";
        let nodes = markup_nodes(text);
        assert_eq!(nodes[0].styles.len(), 1);
        let span = &nodes[0].styles[0];
        assert_eq!(
            (span.kind, span.form, span.sole),
            (StyleKind::Bold, StyleForm::TextArg, false)
        );
        let removed: String = text
            .chars()
            .skip(span.arg.start)
            .take(span.arg.len())
            .collect();
        assert_eq!(removed, "weight: \"bold\", ");
        for (source, expected) in [
            ("#text(weight: 700)[x]", true),
            ("#text(weight: 500)[x]", false),
            ("#text(weight: \"black\")[x]", true),
            ("#text(weight: \"light\")[x]", false),
            ("#text(style: \"oblique\")[x]", true),
            ("#text(style: \"normal\")[x]", false),
        ] {
            let found = markup_nodes(source)[0].styles.len() == 1;
            assert_eq!(found, expected, "{source}");
        }
    }

    #[test]
    fn math_raw_escapes_and_unclosed_markup_are_not_styles() {
        for text in [
            "$a_b$",
            "$*a*$",
            "\\*a\\*",
            "`*a*`",
            "a_b_c",
            "*x",
            "#strong[x",
            "#strong(x)",
        ] {
            assert!(styles(text).is_empty(), "{text}");
        }
        assert_eq!(markup_nodes("$a_b$").len(), 1);
    }
}
