//! Markdown to HTML. Pure functions: no window, no files.

use std::fmt::Write as _;

use comrak::options::Plugins;
use comrak::{Options, markdown_to_html};
use serde::{Deserialize, Serialize};

use crate::highlight::CodeBlocks;
use crate::pandoc::{self, Meta};
use crate::refs;

/// Which Markdown dialects are switched on. CommonMark, math and syntax
/// highlighting are always on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Flavor {
    pub gfm: bool,
    pub pandoc: bool,
    /// Highlight code in more languages than GitHub does.
    pub extra: bool,
}

impl Default for Flavor {
    fn default() -> Self {
        Flavor { gfm: true, pandoc: true, extra: true }
    }
}

fn options(flavor: Flavor) -> Options<'static> {
    let mut o = Options::default();
    let gfm = flavor.gfm;
    let pandoc = flavor.pandoc;
    let e = &mut o.extension;

    // Shared by both dialects.
    e.table = gfm || pandoc;
    e.strikethrough = gfm || pandoc;
    e.footnotes = gfm || pandoc;

    // GitHub.
    e.autolink = gfm;
    e.tasklist = gfm;
    e.alerts = gfm;
    e.shortcodes = gfm;
    e.math_code = gfm;

    // Pandoc.
    e.superscript = pandoc;
    e.subscript = pandoc;
    e.inline_footnotes = pandoc;
    e.description_lists = pandoc;
    e.grid_table = pandoc;
    e.block_directive = pandoc;
    e.header_attributes = pandoc;
    e.fenced_code_attributes = pandoc;
    e.inline_code_attributes = pandoc;
    e.link_attributes = pandoc;
    o.parse.smart = pandoc;
    o.render.attributes = pandoc;

    // Always: math for MathJax, and heading ids so links to sections work.
    e.math_dollars = true;
    e.math_dollars_block = true;
    e.header_id_prefix = Some(String::new());

    o.render.tasklist_classes = true;
    // A local viewer shows the author's own HTML, as GitHub and Pandoc do.
    // The page's Content-Security-Policy keeps it from running scripts.
    o.render.r#unsafe = true;
    o
}

/// Renders the Markdown file at `path`, or a notice saying why it cannot.
pub fn render_file(path: &std::path::Path, flavor: Flavor) -> String {
    match std::fs::read(path) {
        Ok(bytes) => render(&String::from_utf8_lossy(&bytes), flavor),
        Err(e) => format!(
            "<div class=\"markdown-alert markdown-alert-caution\"><p class=\"markdown-alert-title\">Cannot open {}</p><p>{}</p></div>",
            pandoc::escape_html(&path.display().to_string()),
            pandoc::escape_html(&e.to_string())
        ),
    }
}

/// Renders a Markdown document to an HTML fragment.
pub fn render(src: &str, flavor: Flavor) -> String {
    // comrak misses a link definition with its address in <…> on the last
    // line when no line break ends it, as when a file ends without one.
    let owned;
    let src = if src.ends_with('\n') {
        src
    } else {
        owned = format!("{src}\n");
        &owned
    };
    let (yaml_meta, body) = pandoc::split_front_matter(src);
    let (meta, body) = if flavor.pandoc {
        let (block_meta, rest) = pandoc::split_title_block(body);
        (if block_meta.is_empty() { yaml_meta } else { block_meta }, rest)
    } else {
        (Meta::default(), body)
    };

    let options = options(flavor);
    let code = CodeBlocks::new(flavor.extra);
    let mut plugins = Plugins::default();
    plugins.render.codefence_syntax_highlighter = Some(&code);

    let mut html = String::new();
    if flavor.pandoc && !meta.is_empty() {
        html.push_str(&title_header(&meta, &options));
    }
    if flavor.pandoc {
        let (pre, divs) = pandoc::preprocess(body);
        let out = refs::to_html(&pre, &options, &plugins);
        html.push_str(&pandoc::postprocess(&out, &divs));
    } else {
        html.push_str(&refs::to_html(body, &options, &plugins));
    }
    html
}

fn title_header(meta: &Meta, options: &Options) -> String {
    let inline = |s: &str| {
        let html = markdown_to_html(s, options);
        let html = html.trim_end();
        html.strip_prefix("<p>").and_then(|h| h.strip_suffix("</p>")).unwrap_or(html).to_string()
    };
    let mut out = String::from("<header id=\"title-block-header\">\n");
    if let Some(t) = &meta.title {
        let _ = writeln!(out, "<h1 class=\"title\">{}</h1>", inline(t));
    }
    if let Some(s) = &meta.subtitle {
        let _ = writeln!(out, "<p class=\"subtitle\">{}</p>", inline(s));
    }
    for a in &meta.authors {
        let _ = writeln!(out, "<p class=\"author\">{}</p>", inline(a));
    }
    if let Some(d) = &meta.date {
        let _ = writeln!(out, "<p class=\"date\">{}</p>", inline(d));
    }
    out.push_str("</header>\n");
    out
}

/// A heading of a rendered document.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Heading {
    pub level: u8,
    pub id: String,
    pub text: String,
}

/// The headings with ids in rendered `html`, in order.
pub fn outline(html: &str) -> Vec<Heading> {
    let mut out = Vec::new();
    let mut rest = html;
    while let Some(start) = rest.find("<h") {
        rest = &rest[start + 2..];
        let level = rest.as_bytes().first().copied().unwrap_or(0);
        if !(b'1'..=b'6').contains(&level) || !rest[1..].starts_with([' ', '>']) {
            continue;
        }
        let close = format!("</h{}>", level as char);
        let (Some(tag_end), Some(end)) = (rest.find('>'), rest.find(&close)) else { break };
        if end < tag_end {
            continue;
        }
        let tag = &rest[..tag_end];
        let inner = &rest[tag_end + 1..end];
        rest = &rest[end..];
        let Some(id) = attribute(tag, "id") else { continue };
        let text = strip_tags(inner).split_whitespace().collect::<Vec<_>>().join(" ");
        out.push(Heading { level: level - b'0', id: unescape(&id), text: unescape(&text) });
    }
    out
}

/// The value of attribute `name` in a start tag.
fn attribute(tag: &str, name: &str) -> Option<String> {
    let pat = format!(" {name}=\"");
    let at = tag.find(&pat)? + pat.len();
    let len = tag[at..].find('"')?;
    Some(tag[at..at + len].to_string())
}

fn strip_tags(html: &str) -> String {
    let mut out = String::new();
    let mut in_tag = false;
    for c in html.chars() {
        match c {
            '<' => in_tag = true,
            '>' => in_tag = false,
            c if !in_tag => out.push(c),
            _ => {}
        }
    }
    out
}

fn unescape(s: &str) -> String {
    s.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&#39;", "'").replace("&amp;", "&")
}

#[cfg(test)]
mod tests {
    #[test]
    fn link_definition_on_an_unended_last_line() {
        for gfm in [false, true] {
            for pandoc in [false, true] {
                let src = "![][a]\n\n[a]: <data:image/png;base64,iVBORw0KGgo=>";
                let html = super::render(src, super::Flavor { gfm, pandoc, extra: true });
                assert!(html.contains("<img src=\"data:image/png;base64,iVBORw0KGgo=\""), "{html}");
                assert!(!html.contains("[a]"), "{html}");
            }
        }
    }

    #[test]
    fn a_large_image_shown_twice_is_an_image_both_times() {
        // The second expansion passes comrak's own limit: the document's size.
        let data = format!("data:image/png;base64,{}", "A".repeat(200_000));
        let src = format!("![][big]\n\ntext\n\n![][big]\n\n[big]: <{data}>\n");
        for pandoc in [false, true] {
            let html = render(&src, Flavor { gfm: true, pandoc, extra: true });
            assert_eq!(html.matches(&format!("<img src=\"{data}\"")).count(), 2, "pandoc={pandoc}");
            assert!(!html.contains("![]"));
        }
    }

    #[test]
    fn the_guide_links_only_to_its_own_headings() {
        let guide = include_str!("../using_doqup.md");
        for flavor in [Flavor::default(), Flavor { gfm: false, pandoc: false, extra: false }] {
            let html = super::render(guide, flavor);
            let links: Vec<&str> = html.split("href=\"#").skip(1).filter_map(|s| s.split('"').next()).collect();
            assert!(links.len() >= 10, "the contents are links");
            for id in links {
                assert!(html.contains(&format!("id=\"{id}\"")), "no heading for #{id}");
            }
        }
    }

    #[test]
    fn outline_lists_headings_with_ids() {
        let html = render(
            "# Title & 1 < 2\n\ntext\n\n## Part *one*\n\n<h3>no id</h3>\n\n### Deep [link](x.md)\n",
            Flavor::default(),
        );
        let o = outline(&html);
        let got: Vec<(u8, &str)> = o.iter().map(|h| (h.level, h.text.as_str())).collect();
        assert_eq!(got, [(1, "Title & 1 < 2"), (2, "Part one"), (3, "Deep link")]);
        assert!(o.iter().all(|h| !h.id.is_empty()));
        assert!(html.contains(&format!("id=\"{}\"", o[1].id)));
    }

    use super::*;

    const ALL: Flavor = Flavor { gfm: true, pandoc: true, extra: true };
    const GFM: Flavor = Flavor { gfm: true, pandoc: false, extra: true };
    const PANDOC: Flavor = Flavor { gfm: false, pandoc: true, extra: true };
    const PLAIN: Flavor = Flavor { gfm: false, pandoc: false, extra: true };

    #[test]
    fn tasklists_follow_gfm() {
        assert!(render("- [x] done\n", GFM).contains("type=\"checkbox\""));
        assert!(!render("- [x] done\n", PANDOC).contains("checkbox"));
    }

    #[test]
    fn tables_in_either_dialect() {
        let t = "| a |\n|---|\n| 1 |\n";
        assert!(render(t, GFM).contains("<table>"));
        assert!(render(t, PANDOC).contains("<table>"));
        assert!(!render(t, PLAIN).contains("<table>"));
    }

    #[test]
    fn code_is_highlighted() {
        let html = render("```rust\nfn main() {}\n```\n", PLAIN);
        assert!(html.contains("hl-l-"), "{html}");
    }

    #[test]
    fn pandoc_code_class_is_language() {
        let html = render("```{.rust .numberLines}\nfn main() {}\n```\n", ALL);
        assert!(html.contains("language-rust") && html.contains("numberLines"), "{html}");
    }

    #[test]
    fn math_is_marked_for_mathjax() {
        let html = render("$a<b$ and\n\n$$\nx^2\n$$\n", PLAIN);
        assert!(html.contains("<span data-math-style=\"inline\">a&lt;b</span>"), "{html}");
        assert!(html.contains("<div data-math-style=\"display\">"), "{html}");
    }

    #[test]
    fn pandoc_extras() {
        let html = render(
            "% Title\n% Ann\n\nH~2~O x^2^\n\nTerm\n: Def\n\n::: {.note #n}\nhi\n:::\n\n[sc]{.smallcaps}\n\nNote^[inline].\n",
            PANDOC,
        );
        for want in [
            "<h1 class=\"title\">Title</h1>",
            "<p class=\"author\">Ann</p>",
            "<sub>2</sub>",
            "<sup>2</sup>",
            "<dl>",
            "<div id=\"n\" class=\"note\">",
            "<span class=\"smallcaps\">sc</span>",
            "footnote-ref",
        ] {
            assert!(html.contains(want), "missing {want} in {html}");
        }
    }

    #[test]
    fn pandoc_off_leaves_syntax_alone() {
        let html = render("% Title\n\nH~2~O\n", GFM);
        assert!(html.contains("% Title"));
        assert!(!html.contains("<sub>"));
    }

    #[test]
    fn heading_attributes() {
        assert!(render("# Hi {#top .big}\n", PANDOC).contains("id=\"top\" class=\"big\""));
    }

    #[test]
    fn table_caption() {
        let html = render("| a |\n|---|\n| 1 |\n\nTable: Numbers\n", PANDOC);
        assert!(html.contains("<caption>Numbers</caption>"), "{html}");
        let html = render("Table: Before\n\n| a |\n|---|\n| 1 |\n", PANDOC);
        assert!(html.contains("<table>\n<caption>Before</caption>"), "{html}");
    }

    #[test]
    fn front_matter_hidden_without_pandoc() {
        let html = render("---\ntitle: T\n---\n\nBody\n", GFM);
        assert_eq!(html, "<p>Body</p>\n");
    }
}
