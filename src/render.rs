//! Markdown to HTML. Pure functions: no window, no files.

use std::fmt::Write as _;
use std::sync::OnceLock;

use comrak::options::Plugins;
use comrak::plugins::syntect::{SyntectAdapter, SyntectAdapterBuilder};
use comrak::{Options, markdown_to_html, markdown_to_html_with_plugins};
use serde::{Deserialize, Serialize};
use syntect::highlighting::ThemeSet;
use syntect::html::{ClassStyle, css_for_theme_with_class_style};

use crate::pandoc::{self, Meta};

/// Which Markdown dialects are switched on. CommonMark, math and syntax
/// highlighting are always on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Flavor {
    pub gfm: bool,
    pub pandoc: bool,
}

impl Default for Flavor {
    fn default() -> Self {
        Flavor { gfm: true, pandoc: true }
    }
}

const CLASS_PREFIX: &str = "hl-";
const LIGHT_THEME: &str = "InspiredGitHub";
const DARK_THEME: &str = "base16-ocean.dark";

fn highlighter() -> &'static SyntectAdapter {
    static ADAPTER: OnceLock<SyntectAdapter> = OnceLock::new();
    ADAPTER.get_or_init(|| SyntectAdapterBuilder::new().css_with_class_prefix(CLASS_PREFIX).build())
}

/// Stylesheet for highlighted code: a light theme, and a dark one on dark screens.
pub fn syntax_css() -> String {
    let themes = ThemeSet::load_defaults();
    let style = ClassStyle::SpacedPrefixed { prefix: CLASS_PREFIX };
    let light = css_for_theme_with_class_style(&themes.themes[LIGHT_THEME], style).unwrap_or_default();
    let dark = css_for_theme_with_class_style(&themes.themes[DARK_THEME], style).unwrap_or_default();
    format!("{light}\n@media screen {{\n{}}}\n", scope_css(&dark, "html[data-theme=\"dark\"]"))
}

/// Prefixes every selector of a flat stylesheet (rules only, as syntect
/// writes) with `scope`, dropping comments.
fn scope_css(css: &str, scope: &str) -> String {
    let mut plain = String::with_capacity(css.len());
    let mut rest = css;
    while let Some(start) = rest.find("/*") {
        plain.push_str(&rest[..start]);
        rest = rest[start..].find("*/").map_or("", |end| &rest[start + end + 2..]);
    }
    plain.push_str(rest);

    let mut out = String::with_capacity(plain.len() * 2);
    for rule in plain.split('}') {
        let Some((selectors, body)) = rule.split_once('{') else { continue };
        let scoped: Vec<String> =
            selectors.split(',').map(str::trim).filter(|s| !s.is_empty()).map(|s| format!("{scope} {s}")).collect();
        if !scoped.is_empty() {
            let _ = writeln!(out, "{} {{{}}}", scoped.join(", "), body);
        }
    }
    out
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
    let (yaml_meta, body) = pandoc::split_front_matter(src);
    let (meta, body) = if flavor.pandoc {
        let (block_meta, rest) = pandoc::split_title_block(body);
        (if block_meta.is_empty() { yaml_meta } else { block_meta }, rest)
    } else {
        (Meta::default(), body)
    };

    let options = options(flavor);
    let mut plugins = Plugins::default();
    plugins.render.codefence_syntax_highlighter = Some(highlighter());

    let mut html = String::new();
    if flavor.pandoc && !meta.is_empty() {
        html.push_str(&title_header(&meta, &options));
    }
    if flavor.pandoc {
        let (pre, divs) = pandoc::preprocess(body);
        let out = markdown_to_html_with_plugins(&pre, &options, &plugins);
        html.push_str(&pandoc::postprocess(&out, &divs));
    } else {
        html.push_str(&markdown_to_html_with_plugins(body, &options, &plugins));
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

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: Flavor = Flavor { gfm: true, pandoc: true };
    const GFM: Flavor = Flavor { gfm: true, pandoc: false };
    const PANDOC: Flavor = Flavor { gfm: false, pandoc: true };
    const PLAIN: Flavor = Flavor { gfm: false, pandoc: false };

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
        assert!(html.contains("hl-storage"), "{html}");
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

    #[test]
    fn css_has_both_themes() {
        let css = syntax_css();
        assert!(css.contains(".hl-"));
        assert!(css.contains("@media screen {\nhtml[data-theme=\"dark\"] .hl-"), "{css}");
    }

    #[test]
    fn scoping_css() {
        let css = "/* theme */\n.a, .b .c {\n color: red;\n}\n.d { x: y; }\n";
        assert_eq!(
            scope_css(css, "html.dark"),
            "html.dark .a, html.dark .b .c {\n color: red;\n}\nhtml.dark .d { x: y; }\n"
        );
    }
}
