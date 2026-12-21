//! Reference links past comrak's limit.
//!
//! As cmark does, comrak stops expanding reference links (`![][logo]` with
//! `[logo]: <data:…>` elsewhere) once their addresses add up to more than
//! the document's own size, a guard against a small file that expands to a
//! huge page. A document that shows a large embedded image twice passes that
//! limit honestly, and its later references would show as plain text.
//!
//! So `to_html` has comrak find the definitions first. If there are any, it
//! renames each one's label in the text to one no link uses, and parses
//! again: comrak then knows none of the real labels, and asks `Defs` for
//! each, which answers as comrak would have, under a far larger limit.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use comrak::nodes::NodeValue;
use comrak::options::{BrokenLinkCallback, BrokenLinkReference, Plugins};
use comrak::{Arena, Options, ResolvedReference, format_html_with_plugins, parse_document};

/// How much the addresses of all references in a document may add up to.
const LIMIT: usize = 64 << 20;

/// The document's definitions, by normalized label: the first of each.
struct Defs {
    map: HashMap<String, ResolvedReference>,
    used: AtomicUsize,
}

impl Defs {
    /// What `label` (normalized) is defined as, while the limit allows.
    fn get(&self, label: &str) -> Option<ResolvedReference> {
        let found = self.map.get(label)?;
        let size = found.url.len() + found.title.len();
        let used = self.used.fetch_add(size, Ordering::Relaxed) + size;
        (used <= LIMIT).then(|| found.clone())
    }
}

impl BrokenLinkCallback for Defs {
    fn resolve(&self, link: BrokenLinkReference) -> Option<ResolvedReference> {
        self.get(link.normalized)
    }
}

/// Renders `src` as `markdown_to_html_with_plugins` does, but with every
/// reference link resolved, up to `LIMIT`.
pub fn to_html(src: &str, options: &Options, plugins: &Plugins) -> String {
    let arena = Arena::new();
    let mut first = options.clone();
    first.parse.leave_link_reference_definitions = true;
    let root = parse_document(&arena, src, &first);

    // Where each definition's label starts in the text, and what it says.
    let mut labels = Vec::new();
    let mut map = HashMap::new();
    for node in root.descendants() {
        if let NodeValue::LinkReferenceDefinition(def) = &node.data.borrow().value {
            let pos = node.data.borrow().sourcepos.start;
            labels.push((pos.line, pos.column));
            map.entry(def.normalized_label.clone())
                .or_insert_with(|| ResolvedReference::new(def.url.clone(), def.title.clone()));
        }
    }
    if map.is_empty() {
        // Nothing to resolve: what comrak made is the page.
        let mut html = String::new();
        let _ = format_html_with_plugins(root, options, &mut html, plugins);
        return html;
    }

    let renamed = rename_labels(src, &labels);
    let mut second = options.clone();
    second.parse.broken_link_callback = Some(Arc::new(Defs { map, used: AtomicUsize::new(0) }));
    comrak::markdown_to_html_with_plugins(&renamed, &second, plugins)
}

/// `src` with the label of each definition starting at `(line, column)`
/// (counted from 1, the column in bytes) replaced by one no link uses.
fn rename_labels(src: &str, at: &[(usize, usize)]) -> String {
    let line_starts: Vec<usize> = std::iter::once(0).chain(src.match_indices('\n').map(|(i, _)| i + 1)).collect();
    let mut cuts: Vec<(usize, usize)> = at
        .iter()
        .filter_map(|&(line, column)| {
            let start = line_starts.get(line.checked_sub(1)?)? + column.checked_sub(1)?;
            let label = src.get(start..)?.strip_prefix('[')?;
            // The label ends at the first `]` not escaped: it can hold no other.
            let mut escaped = false;
            let len = label.char_indices().find_map(|(i, c)| match c {
                ']' if !escaped => Some(i),
                '\\' => {
                    escaped = !escaped;
                    None
                }
                _ => {
                    escaped = false;
                    None
                }
            })?;
            Some((start + 1, start + 1 + len))
        })
        .collect();
    cuts.sort_unstable();
    let mut out = String::with_capacity(src.len() + cuts.len() * 24);
    let mut done = 0;
    for (n, (start, end)) in cuts.into_iter().enumerate() {
        if start < done {
            continue;
        }
        out.push_str(&src[done..start]);
        // A private-use character no one types starts it.
        out.push_str(&format!("\u{e000}doqup-definition-{n}"));
        done = end;
    }
    out.push_str(&src[done..]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn html(src: &str) -> String {
        to_html(src, &Options::default(), &Plugins::default())
    }

    #[test]
    fn resolves_as_comrak_does() {
        let src = "[a] [b][] [Long  Label] [c] [x]\n\n\
                   > [a]: <a 1.png> \"T\"\n\n\
                   - [b]: b.png\n\
                   \x20 text\n\n\
                   [long label]: l.png\n\
                   [A]: second-a.png\n\n\
                   ```\n[c]: c.png\n```\n\n\
                   \\[x]: not-a-definition\n";
        let ours = html(src);
        assert_eq!(ours, comrak::markdown_to_html(src, &Options::default()));
        assert!(ours.contains("<a href=\"a%201.png\" title=\"T\">a</a>"), "{ours}");
        assert!(ours.contains("[c]") && ours.contains("[x]"), "{ours}");
    }

    #[test]
    fn has_no_limit_short_of_its_own() {
        let data = "A".repeat(200_000);
        let src = format!("![][i] ![][I]\n\n[i]: <{data}>\n");
        assert_eq!(html(&src).matches("<img").count(), 2);
        let defs = Defs {
            map: HashMap::from([("i".to_string(), ResolvedReference::new("x".repeat(LIMIT / 3 + 1), ""))]),
            used: AtomicUsize::new(0),
        };
        let ask = || defs.get("i").is_some();
        assert!(ask() && ask() && !ask());
    }
}
