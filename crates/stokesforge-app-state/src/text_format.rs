//! Text format: the Typst tags that the format bar inserts (issue #63).
//!
//! Titles, axis titles, legend entries and free texts are already **Typst
//! markup** (`docs/rendering.md`, issue #32): making a word bold means wrapping it
//! in `#strong[…]`. So no field is added to the model or to the `.stf` for
//! bold, italic, color and size of a passage; the bar writes into the text,
//! and each write goes through the same undoable action as typing. **The font
//! is no longer part of it** (issue #78): it is a field of the zone, set by
//! `StokesForgeApp::format_zone`; [`TextFormat::Font`] stays what the bar
//! asks for, but reaches this module only when no zone is targeted.
//!
//! Everything here is pure (text and character indices), tested without a
//! window. The indices are **character indices**, like those of egui's cursor.
//!
//! **Bold and italic are toggles that show their state (#587).** B and I are
//! pressed when every character of the range is bold / italic, and a click on
//! a pressed button takes the style off that range only (splitting a longer
//! `#strong[…]` in two when needed); on an unpressed one everything becomes
//! bold, once. What counts as bold is read by one reader, the Typst syntax
//! tree (`stokesforge_render::markup_nodes`): `#strong[…]`, `*…*`,
//! `#text(weight: "bold")[…]` and the italic twins, but never math, raw or an
//! escaped `\*`. [`styles_at`] (the button state), [`styles_in`] (the faces
//! used, for the missing-face message of #584) and the removal in [`apply`]
//! all go through it, so they cannot disagree. Every gesture is one text
//! change, hence one undo step, and the markup stays balanced: a selection
//! that cuts a tag's code is widened to the whole tag first, and a removal
//! inside a nested tag closes and reopens the tags it crosses.

use std::ops::Range;

use stokesforge_render::markup_nodes::{markup_nodes, MarkupNode, StyleForm, StyleKind, StyleSpan};

/// A format that the bar knows how to apply.
#[derive(Debug, Clone, PartialEq)]
pub enum TextFormat {
    Bold,
    Italic,
    Subscript,
    Superscript,
    /// Math mode `$…$`.
    Formula,
    /// Color `#RRGGBB` or `#RRGGBBAA`. An empty (automatic) or invalid color
    /// applies nothing.
    Color(String),
    /// Size in Typst points.
    Size(f64),
    /// Removes the zone's explicit size (inherited from the rendering).
    AutoSize,
    /// Family name of a font, embedded or from the system.
    Font(String),
    /// Alignment of the text in its box (#244): a field of the zone, never a
    /// tag.
    Align(stokesforge_plot::TextAlign),
}

/// The text after formatting, and the selection to hand back to the field.
#[derive(Debug, Clone, PartialEq)]
pub struct Formatted {
    pub text: String,
    /// Character indices. Empty (`n..n`): cursor only.
    pub selection: Range<usize>,
}

impl TextFormat {
    /// The opening and closing tags, or `None` if the setting applies nothing.
    fn tags(&self) -> Option<(String, String)> {
        let call = |head: String| Some((format!("#{head}["), "]".to_owned()));
        match self {
            TextFormat::Bold => call("strong".into()),
            TextFormat::Italic => call("emph".into()),
            TextFormat::Subscript => call("sub".into()),
            TextFormat::Superscript => call("super".into()),
            TextFormat::Formula => Some(("$".into(), "$".into())),
            TextFormat::Color(color) if valid_color(color) => {
                call(format!("text(fill: rgb(\"{color}\"))"))
            }
            TextFormat::Size(size) if size.is_finite() && *size > 0.0 => {
                call(format!("text(size: {size}pt)"))
            }
            TextFormat::Color(_)
            | TextFormat::Size(_)
            | TextFormat::AutoSize
            | TextFormat::Align(_) => None,
            TextFormat::Font(name) => {
                let name = name.trim();
                if name.is_empty() {
                    None
                } else {
                    let quoted = name.replace('\\', "\\\\").replace('"', "\\\"");
                    call(format!("text(font: \"{quoted}\")"))
                }
            }
        }
    }

    /// The style a toggle button shows and flips: bold and italic (#587).
    fn style_kind(&self) -> Option<StyleKind> {
        match self {
            TextFormat::Bold => Some(StyleKind::Bold),
            TextFormat::Italic => Some(StyleKind::Italic),
            _ => None,
        }
    }

    /// These settings are undone by applying them again (bold, italic,
    /// subscript, superscript, formula); color, size and font stack.
    fn toggles(&self) -> bool {
        matches!(
            self,
            TextFormat::Bold
                | TextFormat::Italic
                | TextFormat::Subscript
                | TextFormat::Superscript
                | TextFormat::Formula
        )
    }
}

fn valid_color(color: &str) -> bool {
    let hex = color.strip_prefix('#').unwrap_or("");
    matches!(hex.len(), 6 | 8) && hex.chars().all(|c| c.is_ascii_hexdigit())
}

fn byte_at(text: &str, chars: usize) -> usize {
    text.char_indices()
        .nth(chars)
        .map_or(text.len(), |(byte, _)| byte)
}

/// Applies `format` to `selection` of `text`.
///
/// - non-empty selection: it is wrapped, and stays selected inside the
///   tags;
/// - cursor only: the tags are inserted and the cursor is placed between
///   them;
/// - a toggle setting already applied exactly to the selection (tags inside
///   the selection or just around it) is removed.
///
/// Indices outside the text are clamped into it, a reversed selection is put
/// back in order. A setting that applies nothing returns the text unchanged.
pub fn apply(text: &str, selection: Range<usize>, format: &TextFormat) -> Formatted {
    let len = text.chars().count();
    let (start, end) = if selection.start <= selection.end {
        (selection.start, selection.end)
    } else {
        (selection.end, selection.start)
    };
    let (start, end) = (start.min(len), end.min(len));
    let unchanged = Formatted {
        text: text.to_owned(),
        selection: start..end,
    };
    let Some((open, close)) = format.tags() else {
        return unchanged;
    };
    if let Some(kind) = format.style_kind() {
        return toggle_style(text, start..end, kind, &open, &close);
    }
    let (open_len, close_len) = (open.chars().count(), close.chars().count());
    let (from, to) = (byte_at(text, start), byte_at(text, end));
    let selected = &text[from..to];

    if format.toggles() && start != end {
        // The tags are inside the selection.
        if selected.len() >= open.len() + close.len()
            && selected.starts_with(&open)
            && selected.ends_with(&close)
        {
            let inner = &selected[open.len()..selected.len() - close.len()];
            return Formatted {
                text: format!("{}{inner}{}", &text[..from], &text[to..]),
                selection: start..end - open_len - close_len,
            };
        }
        // The tags are just around the selection.
        if text[..from].ends_with(&open) && text[to..].starts_with(&close) {
            return Formatted {
                text: format!(
                    "{}{selected}{}",
                    &text[..from - open.len()],
                    &text[to + close.len()..]
                ),
                selection: start - open_len..end - open_len,
            };
        }
    }

    Formatted {
        text: format!("{}{open}{selected}{close}{}", &text[..from], &text[to..]),
        selection: start + open_len..end + open_len,
    }
}

/// Per character of `len`: `None` for the code of a wrapper (`#strong[`, the
/// `]`, a `*`), which has no style of its own; else `(bold, italic)`.
fn char_styles(nodes: &[MarkupNode], len: usize) -> Vec<Option<(bool, bool)>> {
    let mut styles = vec![Some((false, false)); len];
    for node in nodes {
        let Some(inner) = &node.inner else { continue };
        styles[node.outer.start..inner.start].fill(None);
        styles[inner.end..node.outer.end.min(len)].fill(None);
    }
    for node in nodes {
        let Some(inner) = &node.inner else { continue };
        for span in &node.styles {
            for style in styles[inner.clone()].iter_mut().flatten() {
                match span.kind {
                    StyleKind::Bold => style.0 = true,
                    StyleKind::Italic => style.1 = true,
                }
            }
        }
    }
    styles
}

fn ordered(range: Range<usize>, len: usize) -> (usize, usize) {
    let (start, end) = if range.start <= range.end {
        (range.start, range.end)
    } else {
        (range.end, range.start)
    };
    (start.min(len), end.min(len))
}

fn state_of(nodes: &[MarkupNode], len: usize, start: usize, end: usize) -> (bool, bool) {
    if start == end {
        let at = |kind: StyleKind| {
            nodes.iter().any(|node| {
                node.inner
                    .as_ref()
                    .is_some_and(|inner| inner.start <= start && start <= inner.end)
                    && node.styles.iter().any(|span| span.kind == kind)
            })
        };
        return (at(StyleKind::Bold), at(StyleKind::Italic));
    }
    let styles = char_styles(nodes, len);
    let seen = styles[start..end].iter().flatten();
    let (mut any, mut bold, mut italic) = (false, true, true);
    for style in seen {
        any = true;
        bold &= style.0;
        italic &= style.1;
    }
    (any && bold, any && italic)
}

/// The state of the B and I buttons for `range` (character indices), as
/// `(bold, italic)` (#587): pressed when **every** character of the range is
/// bold / italic, so a partly bold range is not pressed. The code of the tags
/// (`#strong[`, `]`, `*`) has no style and does not count. `n..n` is a cursor:
/// it is bold when it sits inside a bold passage, the tags' edges included
/// (what is typed there comes out bold). Indices outside the text are clamped.
pub fn styles_at(text: &str, range: Range<usize>) -> (bool, bool) {
    let len = text.chars().count();
    let (start, end) = ordered(range, len);
    state_of(&markup_nodes(text), len, start, end)
}

/// True if `format` is a toggle already in effect on the whole of `text`, so
/// that [`apply`] on the whole text would take it off (#705): Bold and Italic
/// by the state of the buttons ([`styles_at`]), the other toggles (subscript,
/// superscript, formula) when their tags wrap the text. Never true for a
/// setting that stacks (color, size, font, alignment).
pub fn is_applied(text: &str, format: &TextFormat) -> bool {
    let len = text.chars().count();
    match format {
        TextFormat::Bold => styles_at(text, 0..len).0,
        TextFormat::Italic => styles_at(text, 0..len).1,
        _ if format.toggles() => apply(text, 0..len, format).text.chars().count() < len,
        _ => false,
    }
}

/// Every `(bold, italic)` combination in effect on the characters of `range`
/// (character indices), in order of first appearance and without duplicates
/// (#584): a selection that holds an `#emph[…]` inside a `#strong[…]` has the
/// combination `(true, true)` there, which [`styles_at`] does not see (the
/// range as a whole is not italic). An empty range is a cursor: the result is
/// [`styles_at`] of it. The same read as the buttons (#587), so a hand-typed
/// `*x*` asks for the bold face like `#strong[x]`.
pub fn styles_in(text: &str, range: Range<usize>) -> Vec<(bool, bool)> {
    let len = text.chars().count();
    let (start, end) = ordered(range, len);
    if start == end {
        return vec![styles_at(text, start..end)];
    }
    let mut found: Vec<(bool, bool)> = Vec::new();
    for style in char_styles(&markup_nodes(text), len)[start..end]
        .iter()
        .flatten()
    {
        if !found.contains(style) {
            found.push(*style);
        }
    }
    found
}

/// One replacement of the characters `start..end` by `text` (an insertion when
/// the range is empty).
type Edit = (usize, usize, String);

fn apply_edits(chars: &[char], edits: &[Edit]) -> String {
    let mut sorted: Vec<&Edit> = edits.iter().collect();
    sorted.sort_by_key(|edit| (edit.0, edit.1));
    let mut out = String::new();
    let mut at = 0;
    for (start, end, text) in sorted {
        out.extend(&chars[at.min(*start)..*start]);
        out.push_str(text);
        at = at.max(*end);
    }
    out.extend(&chars[at..]);
    out
}

fn delta(edit: &Edit) -> isize {
    edit.2.chars().count() as isize - (edit.1 - edit.0) as isize
}

/// Where the character `at` goes: an insertion right before it comes first.
fn map_start(edits: &[Edit], at: usize) -> usize {
    let shift: isize = edits.iter().filter(|e| e.1 <= at).map(delta).sum();
    (at as isize + shift) as usize
}

/// Where the end `at` of a range goes: an insertion at `at` stays after it.
fn map_end(edits: &[Edit], at: usize) -> usize {
    let shift: isize = edits
        .iter()
        .filter(|e| e.1 < at || (e.1 == at && e.0 < e.1))
        .map(delta)
        .sum();
    (at as isize + shift) as usize
}

fn slice(chars: &[char], range: Range<usize>) -> String {
    chars[range].iter().collect()
}

/// Widens `start..end` until it cuts no tag's code: a tag it only partly
/// covers (and does not sit inside the content of) joins the range whole.
fn widen(nodes: &[MarkupNode], start: &mut usize, end: &mut usize) {
    loop {
        let mut changed = false;
        for node in nodes {
            let outer = &node.outer;
            if outer.start < *end && *start < outer.end {
                let covers = *start <= outer.start && outer.end <= *end;
                let inside = node
                    .inner
                    .as_ref()
                    .is_some_and(|inner| inner.start <= *start && *end <= inner.end);
                if !covers && !inside {
                    *start = (*start).min(outer.start);
                    *end = (*end).max(outer.end);
                    changed = true;
                }
            }
        }
        if !changed {
            return;
        }
    }
}

/// B or I applied to `start..end` (clamped, ordered): see the module header.
fn toggle_style(
    text: &str,
    selection: Range<usize>,
    kind: StyleKind,
    open: &str,
    close: &str,
) -> Formatted {
    let mut chars: Vec<char> = text.chars().collect();
    let (mut start, mut end) = (selection.start, selection.end);
    let mut nodes = markup_nodes(text);
    if start != end {
        widen(&nodes, &mut start, &mut end);
    }
    let pressed = |nodes: &[MarkupNode], len: usize, start: usize, end: usize| {
        let (bold, italic) = state_of(nodes, len, start, end);
        match kind {
            StyleKind::Bold => bold,
            StyleKind::Italic => italic,
        }
    };
    if !pressed(&nodes, chars.len(), start, end) {
        return wrap_style(&chars, &nodes, kind, start..end, open, close);
    }
    // Pressed: take the style off, one style tag at a time (the innermost
    // first) until no character of the range keeps it.
    for _ in 0..32 {
        let Some(removal) = remove_style(&chars, &nodes, kind, start, end) else {
            break;
        };
        chars = apply_edits(&chars, &removal.edits).chars().collect();
        (start, end) = (removal.start, removal.end);
        nodes = markup_nodes(&chars.iter().collect::<String>());
        if !pressed(&nodes, chars.len(), start, end) {
            break;
        }
    }
    Formatted {
        text: chars.into_iter().collect(),
        selection: start..end,
    }
}

/// Wraps `range` in the tags, after unwrapping the style tags it holds
/// (unpressed: everything becomes bold once, not `#strong[#strong[…]]`).
fn wrap_style(
    chars: &[char],
    nodes: &[MarkupNode],
    kind: StyleKind,
    range: Range<usize>,
    open: &str,
    close: &str,
) -> Formatted {
    let (start, end) = (range.start, range.end);
    let open_len = open.chars().count();
    let mut edits: Vec<Edit> = Vec::new();
    if start != end {
        for node in nodes {
            let Some(inner) = &node.inner else { continue };
            if start <= node.outer.start && node.outer.end <= end {
                for span in node.styles.iter().filter(|span| span.kind == kind) {
                    if span.form == StyleForm::TextArg && !span.sole {
                        edits.push((span.arg.start, span.arg.end, String::new()));
                    } else {
                        edits.push((node.outer.start, inner.start, String::new()));
                        edits.push((inner.end, node.outer.end, String::new()));
                    }
                }
            }
        }
    }
    edits.push((start, start, open.to_owned()));
    edits.push((end, end, close.to_owned()));
    let text = apply_edits(chars, &edits);
    let selection = if start == end {
        start + open_len..start + open_len
    } else {
        map_start(&edits, start)..map_end(&edits, end)
    };
    Formatted { text, selection }
}

struct Removal {
    edits: Vec<Edit>,
    start: usize,
    end: usize,
}

/// Takes the style `kind` off `start..end` in its innermost tag: the tag is
/// unwrapped when the range covers it, split in two around the range
/// otherwise. `None` when no tag carries the style there.
fn remove_style(
    chars: &[char],
    nodes: &[MarkupNode],
    kind: StyleKind,
    start: usize,
    end: usize,
) -> Option<Removal> {
    let cursor = start == end;
    let index = nodes
        .iter()
        .enumerate()
        .filter(|(_, node)| {
            node.styles.iter().any(|span| span.kind == kind)
                && node.inner.as_ref().is_some_and(|inner| {
                    if cursor {
                        inner.start <= start && start <= inner.end
                    } else {
                        node.outer.start < end && start < node.outer.end
                    }
                })
        })
        .min_by_key(|(_, node)| node.outer.len())?
        .0;
    let before = char_styles(nodes, chars.len());
    let span = nodes[index].styles.iter().find(|span| span.kind == kind)?;
    let build = |force_call: bool| build_removal(chars, nodes, index, span, start, end, force_call);
    let mut removal = build(false);
    if verify(chars, &before, &removal, kind).is_none() {
        // A shorthand split can land in the middle of a word, where `*` and
        // `_` do not work: rewrite the pieces as calls.
        removal = build(true);
    }
    Some(removal)
}

fn build_removal(
    chars: &[char],
    nodes: &[MarkupNode],
    index: usize,
    span: &StyleSpan,
    start: usize,
    end: usize,
    force_call: bool,
) -> Removal {
    let cursor = start == end;
    let node = &nodes[index];
    let inner = node.inner.clone().unwrap_or(0..0);
    let shorthand = span.form == StyleForm::Shorthand;
    let mut open_code = slice(chars, node.outer.start..inner.start);
    let mut close_code = slice(chars, inner.end..node.outer.end);
    if shorthand && force_call {
        open_code = match span.kind {
            StyleKind::Bold => "#strong[".to_owned(),
            StyleKind::Italic => "#emph[".to_owned(),
        };
        close_code = "]".to_owned();
    }
    // What still wraps the range once the style is off: a `#text(...)` call
    // keeps its other arguments.
    let (mid_open, mid_close) = if span.form == StyleForm::TextArg && !span.sole {
        (
            format!(
                "{}{}",
                slice(chars, node.outer.start..span.arg.start),
                slice(chars, span.arg.end..inner.start)
            ),
            close_code.clone(),
        )
    } else {
        (String::new(), String::new())
    };
    let covers = !cursor && start <= node.outer.start && node.outer.end <= end;
    let (mut s, mut e) = if covers {
        (inner.start, inner.end)
    } else {
        (start, end)
    };
    let inside = |other: &MarkupNode| {
        other.outer.start >= inner.start
            && other.outer.end <= inner.end
            && !std::ptr::eq(other, node)
    };
    if !cursor && !covers {
        // Move the cut points out of the tags that start or end exactly
        // there, so `#strong[#emph[x]]` loses its bold whole.
        loop {
            let (before_s, before_e) = (s, e);
            for other in nodes.iter().filter(|other| inside(other)) {
                match &other.inner {
                    Some(inside_other) => {
                        if inside_other.start == s {
                            s = other.outer.start;
                        }
                        if inside_other.end == e {
                            e = other.outer.end;
                        }
                    }
                    None => {
                        if other.outer.start < s && s < other.outer.end {
                            s = other.outer.start;
                        }
                        if other.outer.start < e && e < other.outer.end {
                            e = other.outer.end;
                        }
                    }
                }
            }
            if (s, e) == (before_s, before_e) {
                break;
            }
        }
    }
    // The tags crossed by a cut point are closed before it and reopened after.
    let chain = |at: usize| -> Vec<&MarkupNode> {
        nodes
            .iter()
            .filter(|other| inside(other))
            .filter(|other| {
                other.inner.as_ref().is_some_and(|i| {
                    if cursor {
                        i.start <= at && at <= i.end
                    } else {
                        i.start < at && at < i.end
                    }
                })
            })
            .collect()
    };
    let opens = |chain: &[&MarkupNode]| -> String {
        chain
            .iter()
            .map(|n| slice(chars, n.outer.start..n.inner.clone().unwrap_or(0..0).start))
            .collect()
    };
    let closes = |chain: &[&MarkupNode]| -> String {
        chain
            .iter()
            .rev()
            .map(|n| slice(chars, n.inner.clone().unwrap_or(0..0).end..n.outer.end))
            .collect()
    };
    let (chain_s, chain_e) = (chain(s), chain(e));
    let has = |piece: &[char]| {
        if shorthand {
            piece.iter().any(|c| !c.is_whitespace())
        } else {
            !piece.is_empty()
        }
    };
    let (left, right) = (has(&chars[inner.start..s]), has(&chars[e..inner.end]));
    // A shorthand marker hugs its word: the spaces at the cut stay outside.
    let mut cut_left = s;
    let mut cut_right = e;
    if shorthand && !cursor {
        if chain_s.is_empty() {
            while cut_left > inner.start && chars[cut_left - 1].is_whitespace() {
                cut_left -= 1;
            }
        }
        if chain_e.is_empty() {
            while cut_right < inner.end && chars[cut_right].is_whitespace() {
                cut_right += 1;
            }
        }
    }
    let mut edits: Vec<Edit> = Vec::new();
    edits.push((
        node.outer.start,
        inner.start,
        if left {
            open_code.clone()
        } else {
            mid_open.clone()
        },
    ));
    edits.push((
        inner.end,
        node.outer.end,
        if right {
            close_code.clone()
        } else {
            mid_close.clone()
        },
    ));
    let first = if left {
        format!(
            "{}{}{}{}",
            closes(&chain_s),
            close_code,
            mid_open,
            opens(&chain_s)
        )
    } else {
        String::new()
    };
    let second = if right {
        format!(
            "{}{}{}{}",
            closes(&chain_e),
            mid_close,
            open_code,
            opens(&chain_e)
        )
    } else {
        String::new()
    };
    let first_len = first.chars().count();
    if cursor {
        edits.push((s, s, format!("{first}{second}")));
        let shift: isize = edits
            .iter()
            .filter(|edit| edit.1 <= s && edit.0 != edit.1)
            .map(delta)
            .sum();
        let at = (s as isize + shift) as usize + first_len;
        return Removal {
            edits,
            start: at,
            end: at,
        };
    }
    if left {
        edits.push((cut_left, cut_left, first));
    }
    if right {
        edits.push((cut_right, cut_right, second));
    }
    Removal {
        start: map_start(&edits, start),
        end: map_end(&edits, end),
        edits,
    }
}

/// Whether `removal` did what it should: every character that kept its place
/// has the style it had, minus `kind` on the range. `None` when a shorthand
/// marker did not parse as one.
fn verify(
    chars: &[char],
    before: &[Option<(bool, bool)>],
    removal: &Removal,
    kind: StyleKind,
) -> Option<()> {
    let after_text = apply_edits(chars, &removal.edits);
    let after_chars = after_text.chars().count();
    let after = char_styles(&markup_nodes(&after_text), after_chars);
    // A character is in the range when it lands between the mapped bounds.
    for (at, style) in before.iter().enumerate() {
        let Some((bold, italic)) = style else {
            continue;
        };
        if chars[at].is_whitespace() {
            continue;
        }
        let new_at = map_start(&removal.edits, at);
        let in_range = removal.start <= new_at && new_at < removal.end;
        let expected = match kind {
            StyleKind::Bold => (*bold && !in_range, *italic),
            StyleKind::Italic => (*bold, *italic && !in_range),
        };
        if after.get(new_at).copied().flatten() != Some(expected) {
            return None;
        }
    }
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn applied(text: &str, selection: Range<usize>, format: TextFormat) -> (String, Range<usize>) {
        let done = apply(text, selection, &format);
        (done.text, done.selection)
    }

    /// #584: the bold and italic a range sits in, read from the tags.
    #[test]
    fn styles_at_counts_the_tags_around_the_range() {
        let text = "#strong[#emph[x]]";
        assert_eq!(styles_at(text, 14..15), (true, true));
        assert_eq!(styles_at("#emph[a] #strong[b]", 17..18), (true, false));
        assert_eq!(styles_at("#emph[a] #strong[b]", 6..7), (false, true));
        // A cursor between the tags.
        assert_eq!(styles_at("#strong[]", 8..8), (true, false));
        // The whole range must be inside: a selection across the tag is not.
        assert_eq!(styles_at("a #strong[b] c", 0..14), (false, false));
        assert_eq!(styles_at("a #strong[b] c", 0..1), (false, false));
        // Another call or an escaped bracket does not count.
        assert_eq!(styles_at("#sub[x]", 5..6), (false, false));
        assert_eq!(styles_at("#strong[\\]x]", 10..11), (true, false));
        // An unclosed tag is not a style: Typst does not render it as one.
        assert_eq!(styles_at("#strong[x", 8..9), (false, false));
    }

    /// #584: a selection wrapped around an `#emph` has the combined style on
    /// the letter, which the whole-range read misses.
    #[test]
    fn styles_in_sees_each_character_of_the_range() {
        let text = "#strong[#emph[x]] y";
        // The code of the `#emph[` has no style: only the letter counts.
        assert_eq!(styles_at(text, 8..16), (true, true));
        assert_eq!(styles_in(text, 8..16), vec![(true, true)]);
        assert_eq!(styles_in(text, 0..19), vec![(true, true), (false, false)]);
        assert_eq!(styles_in("#emph[a] #strong[b]", 0..19).len(), 3);
        assert_eq!(styles_in("#strong[]", 8..8), vec![(true, false)]);
    }

    #[test]
    fn a_selection_is_wrapped_and_stays_selected_inside() {
        let (text, selection) = applied("Abs 280 nm", 4..7, TextFormat::Bold);
        assert_eq!(text, "Abs #strong[280] nm");
        assert_eq!(selection, 12..15);
        let chars: Vec<char> = text.chars().collect();
        assert_eq!(chars[selection].iter().collect::<String>(), "280");
    }

    #[test]
    fn a_lone_cursor_inserts_the_tags_and_sits_inside() {
        let (text, selection) = applied("ab", 1..1, TextFormat::Subscript);
        assert_eq!(text, "a#sub[]b");
        assert_eq!(selection, 6..6);
        assert_eq!(
            applied("", 0..0, TextFormat::Formula),
            ("$$".to_owned(), 1..1)
        );
    }

    #[test]
    fn bold_italic_subscript_superscript_formula_each_have_their_tag() {
        for (format, expected) in [
            (TextFormat::Bold, "#strong[x]"),
            (TextFormat::Italic, "#emph[x]"),
            (TextFormat::Subscript, "#sub[x]"),
            (TextFormat::Superscript, "#super[x]"),
            (TextFormat::Formula, "$x$"),
        ] {
            assert_eq!(applied("x", 0..1, format).0, expected);
        }
    }

    #[test]
    fn color_size_and_font_apply_a_text_call() {
        assert_eq!(
            applied("x", 0..1, TextFormat::Color("#ff0000".into())).0,
            "#text(fill: rgb(\"#ff0000\"))[x]"
        );
        assert_eq!(
            applied("x", 0..1, TextFormat::Size(14.0)).0,
            "#text(size: 14pt)[x]"
        );
        assert_eq!(
            applied("x", 0..1, TextFormat::Font("Fira Sans".into())).0,
            "#text(font: \"Fira Sans\")[x]"
        );
    }

    #[test]
    fn a_font_name_with_a_quote_is_escaped() {
        assert_eq!(
            applied("x", 0..1, TextFormat::Font("A\"B".into())).0,
            "#text(font: \"A\\\"B\")[x]"
        );
    }

    #[test]
    fn a_setting_that_applies_nothing_leaves_the_text() {
        for format in [
            TextFormat::Color(String::new()),
            TextFormat::Color("rouge".into()),
            TextFormat::Size(f64::NAN),
            TextFormat::Size(0.0),
            TextFormat::Font("  ".into()),
        ] {
            assert_eq!(applied("x", 0..1, format), ("x".to_owned(), 0..1));
        }
    }

    #[test]
    fn applying_a_toggle_setting_again_removes_it() {
        // Tags around the selection.
        let (text, selection) = applied("a #strong[280] b", 10..13, TextFormat::Bold);
        assert_eq!(text, "a 280 b");
        assert_eq!(selection, 2..5);
        // Tags inside the selection.
        let (text, selection) = applied("a #emph[280] b", 2..12, TextFormat::Italic);
        assert_eq!(text, "a 280 b");
        assert_eq!(selection, 2..5);
        // Another setting undoes nothing.
        assert_eq!(
            applied("#strong[x]", 8..9, TextFormat::Italic).0,
            "#strong[#emph[x]]"
        );
        // Color and size stack.
        assert_eq!(
            applied("x", 0..1, TextFormat::Size(9.0)).0,
            "#text(size: 9pt)[x]"
        );
    }

    #[test]
    fn indices_are_characters_not_bytes() {
        let (text, selection) = applied("λ nm é", 0..1, TextFormat::Italic);
        assert_eq!(text, "#emph[λ] nm é");
        assert_eq!(selection, 6..7);
        let (text, _) = applied("λ nm é", 5..6, TextFormat::Bold);
        assert_eq!(text, "λ nm #strong[é]");
    }

    #[test]
    #[allow(clippy::reversed_empty_ranges)]
    fn a_reversed_or_out_of_range_selection_is_clamped_inside() {
        assert_eq!(applied("abc", 3..1, TextFormat::Bold).0, "a#strong[bc]");
        assert_eq!(applied("abc", 1..99, TextFormat::Bold).0, "a#strong[bc]");
        assert_eq!(applied("abc", 50..60, TextFormat::Bold).0, "abc#strong[]");
    }

    /// The text of `done` between its selection brackets, for readable asserts.
    fn marked(done: &Formatted) -> String {
        let chars: Vec<char> = done.text.chars().collect();
        let (a, b) = (done.selection.start, done.selection.end);
        let mut out: String = chars[..a].iter().collect();
        out.push('{');
        out.extend(&chars[a..b]);
        out.push('}');
        out.extend(&chars[b..]);
        out
    }

    fn click(text: &str, selection: Range<usize>, format: TextFormat) -> String {
        marked(&apply(text, selection, &format))
    }

    fn count(text: &str) -> usize {
        text.chars().count()
    }

    /// #587: two bold words selected together (the old unwrap test saw
    /// `#strong[` first and `]` last and cut `a] #strong[b`).
    #[test]
    fn two_separate_bold_words_become_one_bold_passage() {
        let text = "#strong[a] #strong[b]";
        assert_eq!(styles_at(text, 0..21), (false, false));
        let done = apply(text, 0..21, &TextFormat::Bold);
        assert_eq!(done.text, "#strong[a b]");
        assert_eq!(&done.text[done.selection.clone()], "a b");
        assert_eq!(styles_at(&done.text, done.selection), (true, false));
    }

    #[test]
    fn removing_bold_around_an_italic_keeps_the_italic() {
        // `#strong[#emph[x]]`: x is the 15th character.
        assert_eq!(
            click("#strong[#emph[x]]", 14..15, TextFormat::Bold),
            "#emph[{x}]"
        );
        // The same with the whole text selected.
        assert_eq!(
            click("#strong[#emph[x]]", 0..17, TextFormat::Bold),
            "{#emph[x]}"
        );
    }

    #[test]
    fn bold_italic_bold_ends_with_the_italic_only() {
        let first = apply("x", 0..1, &TextFormat::Bold);
        assert_eq!(first.text, "#strong[x]");
        let second = apply(&first.text, first.selection, &TextFormat::Italic);
        assert_eq!(second.text, "#strong[#emph[x]]");
        let third = apply(&second.text, second.selection, &TextFormat::Bold);
        assert_eq!(third.text, "#emph[x]");
        assert_eq!(styles_at(&third.text, third.selection), (false, true));
    }

    #[test]
    fn a_word_inside_a_bold_passage_is_split_out() {
        assert_eq!(
            click("#strong[Spectre Raman brut]", 16..21, TextFormat::Bold),
            "#strong[Spectre ]{Raman}#strong[ brut]"
        );
        // At the edges only one side is left.
        assert_eq!(
            click("#strong[Spectre Raman]", 8..15, TextFormat::Bold),
            "{Spectre}#strong[ Raman]"
        );
        assert_eq!(
            click("#strong[Spectre Raman]", 16..21, TextFormat::Bold),
            "#strong[Spectre ]{Raman}"
        );
    }

    #[test]
    fn a_partly_bold_range_is_not_pressed_and_becomes_bold_once() {
        let text = "#strong[Spectre] Raman";
        assert_eq!(styles_at(text, 0..22), (false, false));
        let done = apply(text, 0..22, &TextFormat::Bold);
        assert_eq!(done.text, "#strong[Spectre Raman]");
        assert_eq!(styles_at(&done.text, done.selection), (true, false));
        // Italic inside bold stays when everything is made bold.
        assert_eq!(
            click("#strong[a] #emph[b]", 0..19, TextFormat::Bold),
            "#strong[{a #emph[b]}]"
        );
    }

    #[test]
    fn a_cursor_inside_bold_closes_and_reopens_the_tag() {
        assert_eq!(styles_at("#strong[Spectre]", 12..12), (true, false));
        assert_eq!(
            click("#strong[Spectre]", 12..12, TextFormat::Bold),
            "#strong[Spec]{}#strong[tre]"
        );
        // At the end of the tag the cursor leaves it, at the start too.
        assert_eq!(
            click("#strong[ab]", 10..10, TextFormat::Bold),
            "#strong[ab]{}"
        );
        assert_eq!(
            click("#strong[ab]", 8..8, TextFormat::Bold),
            "{}#strong[ab]"
        );
        // Outside bold: today's empty tag with the cursor inside.
        assert_eq!(click("ab", 1..1, TextFormat::Bold), "a#strong[{}]b");
        // Inside an italic inside bold the next text stays italic.
        let done = apply("#strong[#emph[abcd]]", 16..16, &TextFormat::Bold);
        assert_eq!(done.text, "#strong[#emph[ab]]#emph[]#strong[#emph[cd]]");
        assert_eq!(styles_at(&done.text, done.selection), (false, true));
    }

    #[test]
    fn hand_typed_markup_is_recognised_and_removed() {
        assert_eq!(styles_at("*mot*", 1..4), (true, false));
        assert_eq!(click("*mot*", 1..4, TextFormat::Bold), "{mot}");
        assert_eq!(click("*mot*", 0..5, TextFormat::Bold), "{mot}");
        assert_eq!(styles_at("_x_", 1..2), (false, true));
        assert_eq!(click("_x_", 1..2, TextFormat::Italic), "{x}");
        // Only the bold-making argument goes.
        // `x` is the second character from the end of each call.
        let x = |text: &str| count(text) - 2..count(text) - 1;
        let text = "#text(weight: \"bold\", fill: red)[x]";
        assert_eq!(styles_at(text, x(text)), (true, false));
        assert_eq!(
            click(text, x(text), TextFormat::Bold),
            "#text(fill: red)[{x}]"
        );
        let text = "#text(weight: \"bold\")[x]";
        assert_eq!(click(text, x(text), TextFormat::Bold), "{x}");
        let text = "#text(style: \"italic\", fill: red)[x]";
        assert_eq!(
            click(text, x(text), TextFormat::Italic),
            "#text(fill: red)[{x}]"
        );
        // Bold and italic in one call: each button takes its own argument.
        let text = "#text(weight: \"bold\", style: \"italic\")[x]";
        assert_eq!(styles_at(text, x(text)), (true, true));
        assert_eq!(
            click(text, x(text), TextFormat::Bold),
            "#text(style: \"italic\")[{x}]"
        );
        // Math, raw and escapes are not styles.
        assert_eq!(styles_at("$a_b$", 0..5), (false, false));
        assert_eq!(styles_at("$a_b$", 1..4), (false, false));
        assert_eq!(styles_at("\\*a\\*", 0..5), (false, false));
        assert_eq!(styles_at("`*a*`", 0..5), (false, false));
        assert_eq!(styles_at("a_b_c", 0..5), (false, false));
        assert_eq!(
            click("\\*a\\*", 0..5, TextFormat::Bold),
            "#strong[{\\*a\\*}]"
        );
    }

    #[test]
    fn a_shorthand_split_hugs_its_words_or_falls_back_to_calls() {
        assert_eq!(
            click("*Spectre Raman brut*", 9..14, TextFormat::Bold),
            "*Spectre* {Raman} *brut*"
        );
        // In the middle of a word `*` would not work: calls take over.
        assert_eq!(
            click("*abcdef*", 3..5, TextFormat::Bold),
            "#strong[ab]{cd}#strong[ef]"
        );
        assert_eq!(
            click("_abcdef_", 3..5, TextFormat::Italic),
            "#emph[ab]{cd}#emph[ef]"
        );
    }

    #[test]
    fn indices_stay_characters_for_the_state() {
        assert_eq!(styles_at("λ #strong[é]", 10..11), (true, false));
        assert_eq!(styles_at("λ #strong[é]", 0..1), (false, false));
        assert_eq!(click("λ #strong[é] é", 10..11, TextFormat::Bold), "λ {é} é");
        assert_eq!(
            click("é #strong[λ μ] é", 12..13, TextFormat::Bold),
            "é #strong[λ ]{μ} é"
        );
    }

    #[test]
    fn a_selection_that_cuts_a_tag_is_widened_to_the_whole_tag() {
        // Starts inside `#str…`: the whole `#strong[b]` joins the range.
        let text = "a #strong[b] c";
        let done = apply(text, 5..14, &TextFormat::Bold);
        assert_eq!(done.text, "a #strong[b c]");
        // Ends inside the closing bracket side.
        let done = apply("#strong[ab] c", 0..9, &TextFormat::Italic);
        assert_eq!(done.text, "#emph[#strong[ab]] c");
    }

    #[test]
    fn a_toggle_always_flips_the_state_of_its_range() {
        for text in [
            "Spectre Raman brut",
            "#strong[Spectre Raman brut]",
            "#strong[Spectre] Raman *brut* _x_",
            "#strong[#emph[abc def]] ghi",
            "#text(weight: \"bold\", fill: red)[abc def]",
        ] {
            for start in 0..count(text) {
                for end in start + 1..=count(text) {
                    for (format, index) in [(TextFormat::Bold, 0), (TextFormat::Italic, 1)] {
                        let pick = |s: (bool, bool)| if index == 0 { s.0 } else { s.1 };
                        let done = apply(text, start..end, &format);
                        let after = pick(styles_at(&done.text, done.selection.clone()));
                        // The range as widened, not as asked.
                        let widened = {
                            let nodes = markup_nodes(text);
                            let (mut s, mut e) = (start, end);
                            widen(&nodes, &mut s, &mut e);
                            s..e
                        };
                        let before = pick(styles_at(text, widened));
                        assert_eq!(after, !before, "{text} {start}..{end} -> {}", done.text);
                        assert_eq!(
                            done.text.matches('[').count(),
                            done.text.matches(']').count()
                        );
                    }
                }
            }
        }
    }
}
