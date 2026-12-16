//! Syntax highlighting of fenced code, with the grammars and language names
//! GitHub uses, and extra languages from the same sources (see
//! scripts/update-languages.py).

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fmt::{self, Write as _};
use std::io::{Cursor, Read as _};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Mutex, OnceLock, PoisonError};

use comrak::adapters::{SyntaxHighlightMeta, SyntaxHighlighterAdapter};
use comrak::html::{escape, write_opening_tag};
use giallo::{CompiledTheme, FontStyle, HighlightOptions, Registry, Style, ThemeVariant};
use serde::Deserialize;
use zip::ZipArchive;

static LANGUAGES: &[u8] = include_bytes!("../assets/languages.zip");
const LIGHT: &str = include_str!("../assets/themes/light.json");
const DARK: &str = include_str!("../assets/themes/dark.json");

/// Class prefixes for the colours of the light and the dark theme.
const LIGHT_PREFIX: &str = "hl-l";
const DARK_PREFIX: &str = "hl-d";

/// languages.json in the archive.
#[derive(Deserialize)]
struct Table {
    /// What may follow ``` , in lowercase, and the scope of its grammar.
    names: HashMap<String, String>,
    /// The same for the languages GitHub does not highlight.
    extra: HashMap<String, String>,
    /// The other grammars each grammar refers to.
    includes: HashMap<String, Vec<String>>,
}

struct Highlighter {
    table: Table,
    grammars: Mutex<Grammars>,
}

/// Highlights the code blocks of a document.
pub struct CodeBlocks {
    /// Whether to highlight more languages than GitHub does.
    extra: bool,
}

impl CodeBlocks {
    pub fn new(extra: bool) -> CodeBlocks {
        CodeBlocks { extra }
    }
}

/// The grammars opened so far. There are hundreds, and most documents use a
/// few, so each is unpacked when first needed.
struct Grammars {
    archive: ZipArchive<Cursor<&'static [u8]>>,
    registry: Registry,
    loaded: HashSet<String>,
}

impl Highlighter {
    fn get() -> &'static Highlighter {
        static HIGHLIGHTER: OnceLock<Highlighter> = OnceLock::new();
        HIGHLIGHTER.get_or_init(Highlighter::new)
    }

    fn new() -> Highlighter {
        let mut archive = ZipArchive::new(Cursor::new(LANGUAGES)).expect("languages.zip is built in");
        let table = serde_json::from_slice(&unpack(&mut archive, "languages.json")).expect("languages.json is valid");
        let mut registry = Registry::default();
        for theme in [LIGHT, DARK] {
            registry.add_theme_from_bytes(theme.as_bytes()).expect("the themes are valid");
        }
        Highlighter { table, grammars: Mutex::new(Grammars { archive, registry, loaded: HashSet::new() }) }
    }

    /// The grammar for a code block: by its language or, without one, by its
    /// `#!` line.
    fn scope(&self, lang: &str, code: &str, extra: bool) -> Option<&str> {
        let find = |name: &str| {
            let name = name.to_lowercase();
            let more = || self.table.extra.get(&name).filter(|_| extra);
            self.table.names.get(&name).or_else(more).map(String::as_str)
        };
        if lang.is_empty() {
            return find(interpreter(code)?);
        }
        // Like GitHub, take `rust,ignore` for `rust`.
        let first = lang.split(',').next().unwrap_or(lang);
        find(lang).or_else(|| find(first)).or_else(|| find(first.trim_start_matches('.')))
    }

    /// `code` as HTML, or `None` if it cannot be highlighted.
    fn highlight(&self, scope: &str, code: &str) -> Option<String> {
        let mut grammars = self.grammars.lock().unwrap_or_else(PoisonError::into_inner);
        grammars.load(scope, &self.table.includes);
        let options = HighlightOptions::new(scope, ThemeVariant::Dual { light: "light", dark: "dark" });
        let highlighted = grammars.registry.highlight(code, &options).ok()?;
        let ThemeVariant::Dual { light, dark } = highlighted.theme else { return None };

        let mut out = String::with_capacity(code.len() * 4);
        let mut open = String::new();
        let mut length = 0;
        for (i, line) in highlighted.tokens.iter().enumerate() {
            if i > 0 {
                out.push('\n');
                length += 1;
            }
            for token in line {
                let ThemeVariant::Dual { light: l, dark: d } = &token.style else { return None };
                let mut classes = String::new();
                add_classes(&mut classes, LIGHT_PREFIX, l, light);
                add_classes(&mut classes, DARK_PREFIX, d, dark);
                if classes != open {
                    if !open.is_empty() {
                        out.push_str("</span>");
                    }
                    if !classes.is_empty() {
                        let _ = write!(out, "<span class=\"hl{classes}\">");
                    }
                    open = classes;
                }
                let _ = escape(&mut out, &token.text);
                length += token.text.len();
            }
        }
        if !open.is_empty() {
            out.push_str("</span>");
        }
        // Never show a block with some of its text missing.
        let shown = code.len() - code.matches("\r\n").count();
        if length + 1 == shown && code.ends_with('\n') {
            out.push('\n');
            length += 1;
        }
        (length == shown).then_some(out)
    }
}

impl Grammars {
    fn load(&mut self, scope: &str, includes: &HashMap<String, Vec<String>>) {
        if self.loaded.contains(scope) {
            return;
        }
        let mut todo = vec![scope];
        while let Some(scope) = todo.pop() {
            if self.loaded.insert(scope.to_string()) {
                let grammar = unpack(&mut self.archive, &format!("grammars/{scope}.json"));
                if let Err(e) = self.registry.add_grammar_from_bytes(&grammar) {
                    eprintln!("doqup: cannot read the grammar {scope}: {e}");
                }
                todo.extend(includes.get(scope).into_iter().flatten().map(String::as_str));
            }
        }
        self.registry.link_grammars();
    }
}

fn unpack(archive: &mut ZipArchive<Cursor<&'static [u8]>>, name: &str) -> Vec<u8> {
    let mut bytes = Vec::new();
    if let Ok(mut file) = archive.by_name(name) {
        let _ = file.read_to_end(&mut bytes);
    }
    bytes
}

/// `python` for `#!/usr/bin/env python3.12`.
fn interpreter(code: &str) -> Option<&str> {
    let mut words = code.lines().next()?.strip_prefix("#!")?.split_whitespace();
    let mut program = words.next()?.rsplit('/').next()?;
    if program == "env" {
        program = words.find(|w| !w.starts_with('-') && !w.contains('='))?;
    }
    Some(program.trim_end_matches(|c: char| c.is_ascii_digit() || c == '.'))
}

fn add_classes(classes: &mut String, prefix: &str, style: &Style, theme: &CompiledTheme) {
    if style.foreground != theme.default_style.foreground {
        let _ = write!(classes, " {prefix}-{}", hex(&style.foreground.as_hex()));
    }
    if style.background != theme.default_style.background {
        let _ = write!(classes, " {prefix}-bg-{}", hex(&style.background.as_hex()));
    }
    for (flag, name) in [(FontStyle::BOLD, "b"), (FontStyle::ITALIC, "i"), (FontStyle::UNDERLINE, "u")] {
        if style.font_style.contains(flag) {
            let _ = write!(classes, " {prefix}-{name}");
        }
    }
}

fn hex(color: &str) -> String {
    color.trim_start_matches('#').to_lowercase()
}

/// Stylesheet for highlighted code: a light theme, and a dark one on dark
/// screens (but not on paper).
pub fn css() -> String {
    let mut css = String::new();
    theme_css(&mut css, LIGHT, &format!(".{LIGHT_PREFIX}"));
    let dark = "html[data-theme=\"dark\"]";
    let _ = writeln!(css, "@media screen {{");
    // Undo the light theme, then apply the dark one.
    let _ = writeln!(
        css,
        "{dark} .hl {{ color: inherit; background: none; font-weight: inherit; font-style: inherit; text-decoration: inherit; }}"
    );
    theme_css(&mut css, DARK, &format!("{dark} .{DARK_PREFIX}"));
    css.push_str("}\n");
    css
}

fn theme_css(css: &mut String, theme: &str, selector: &str) {
    #[derive(Deserialize)]
    struct Theme {
        #[serde(rename = "tokenColors")]
        rules: Vec<Rule>,
    }
    #[derive(Deserialize)]
    struct Rule {
        settings: BTreeMap<String, String>,
    }
    let theme: Theme = serde_json::from_str(theme).expect("the themes are valid");
    let colors = |key: &str| -> BTreeSet<String> {
        theme.rules.iter().filter_map(|r| r.settings.get(key)).map(|c| hex(c)).collect()
    };
    for c in colors("foreground") {
        let _ = writeln!(css, "{selector}-{c} {{ color: #{c}; }}");
    }
    for c in colors("background") {
        let _ = writeln!(css, "{selector}-bg-{c} {{ background: #{c}; }}");
    }
    let _ = writeln!(css, "{selector}-b {{ font-weight: bold; }}");
    let _ = writeln!(css, "{selector}-i {{ font-style: italic; }}");
    let _ = writeln!(css, "{selector}-u {{ text-decoration: underline; }}");
}

impl SyntaxHighlighterAdapter for CodeBlocks {
    fn write_highlighted(&self, output: &mut dyn fmt::Write, block: &SyntaxHighlightMeta<'_>) -> fmt::Result {
        let highlighter = Highlighter::get();
        let html = highlighter.scope(block.lang, block.code, self.extra).and_then(|scope| {
            // A fault in some grammar must not cost the reader the document.
            catch_unwind(AssertUnwindSafe(|| highlighter.highlight(scope, block.code))).ok().flatten()
        });
        match html {
            Some(html) => output.write_str(&html),
            None => escape(output, block.code),
        }
    }

    fn write_pre_tag(
        &self,
        output: &mut dyn fmt::Write,
        _block: &SyntaxHighlightMeta<'_>,
        attributes: BTreeMap<&str, Cow<'_, str>>,
    ) -> fmt::Result {
        write_opening_tag(output, "pre", attributes)
    }

    fn write_code_tag(
        &self,
        output: &mut dyn fmt::Write,
        _block: &SyntaxHighlightMeta<'_>,
        attributes: BTreeMap<&str, Cow<'_, str>>,
    ) -> fmt::Result {
        write_opening_tag(output, "code", attributes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scope(lang: &str) -> Option<&str> {
        Highlighter::get().scope(lang, "", false)
    }

    fn html(lang: &str, code: &str) -> String {
        let h = Highlighter::get();
        h.highlight(h.scope(lang, code, true).unwrap(), code).unwrap()
    }

    #[test]
    fn github_names_are_known() {
        for (names, want) in [
            (&["csharp", "C#", "cs", "cake"][..], "source.cs"),
            (&["javascript", "js", "node", "jsx", "mjs"], "source.js"),
            (&["typescript", "ts"], "source.ts"),
            (&["rust", "rs", "Rust", "rust,ignore", ".rs"], "source.rust"),
            (&["python", "py", "python3"], "source.python"),
            (&["shell", "sh", "bash", "zsh"], "source.shell"),
            (&["console", "ShellSession", "bash session"], "text.shell-session"),
            (&["golang", "go"], "source.go"),
            (&["c++", "cpp"], "source.c++"),
            (&["objective-c", "objc", "obj-c", "m"], "source.objc"),
            (&["yaml", "yml"], "source.yaml"),
            (&["visual-basic-.net", "vbnet", "vb.net"], "source.vbnet"),
            (&["dockerfile"], "source.dockerfile"),
        ] {
            for name in names {
                assert_eq!(scope(name), Some(want), "{name}");
            }
        }
        for plain in ["text", "txt", "plaintext", "nonsense"] {
            assert_eq!(scope(plain), None, "{plain}");
        }
    }

    #[test]
    fn extra_languages_are_known_when_on() {
        let h = Highlighter::get();
        for (name, want) in [
            ("plsql", "source.plsql.oracle"),
            ("Org", "source.org"),
            ("risc-v", "source.riscv"),
            ("systemd", "source.systemd"),
            ("mips", "source.mips"),
            ("logo", "source.logo"),
        ] {
            assert_eq!(h.scope(name, "", true), Some(want), "{name}");
            assert_eq!(h.scope(name, "", false), None, "{name}");
        }
        // They never replace a language GitHub has.
        assert!(h.table.extra.keys().all(|name| !h.table.names.contains_key(name)));
        for plain in ["text", "txt", "plaintext", "nonsense"] {
            assert_eq!(h.scope(plain, "", true), None, "{plain}");
        }
    }

    #[test]
    fn openscad_is_highlighted() {
        let code = "// A box\nmodule box(size = 10) {\n  translate([0, 0, 5]) cube(size, center = true);\n}\n";
        for name in ["openscad", "OpenSCAD", "scad"] {
            assert_eq!(scope(name), Some("source.scad"), "{name}");
            assert!(html(name, code).matches("hl-l-").count() > 8, "{}", html(name, code));
        }
    }

    #[test]
    fn scripts_without_a_language_go_by_their_first_line() {
        let h = Highlighter::get();
        assert_eq!(h.scope("", "#!/usr/bin/env python3.12\n", false), Some("source.python"));
        assert_eq!(h.scope("", "#!/bin/bash -e\n", false), Some("source.shell"));
        assert_eq!(h.scope("", "just words\n", true), None);
    }

    #[test]
    fn text_is_kept_and_escaped() {
        for code in ["", "\n", "a < b && c\n", "\n\nlet x = \"<b>\";\n\n\n", "let é = 1;", "let a;\r\nlet b;\r\n"] {
            let html = html("rust", code);
            let mut text = String::new();
            for part in html.split('<') {
                text.push_str(part.split_once('>').map_or(part, |(_, t)| t));
            }
            let text = text.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&amp;", "&");
            assert_eq!(text, code.replace("\r\n", "\n"));
        }
    }

    #[test]
    fn every_color_used_is_in_the_stylesheet() {
        let css = css();
        let html = html("csharp", "// hi\npublic class A : B { string s = $\"x{1}\"; }\n");
        assert!(html.contains("hl-l-") && html.contains("hl-d-"), "{html}");
        for class in html.split("class=\"").skip(1).flat_map(|s| s.split('"').next().unwrap().split(' ')) {
            assert!(css.contains(&format!(".{class} {{")), "{class}");
        }
    }

    /// Both stopped the engine before doqup's changes to it (vendor/giallo/DOQUP.md).
    #[test]
    fn rules_that_match_nothing_do_no_harm() {
        let antlers = "{{ yield:seo_body }}\n<html lang=\"{{ site:short_locale }}\">\n{{ template_content }}\n";
        assert!(html("antlers", antlers).contains("hl-l-"));
        assert!(html("nemerle", "module Program { }\n").contains("hl-l-"));
    }

    /// Reads every grammar: the engine panics on a regex it cannot parse.
    #[test]
    fn every_grammar_loads() {
        let h = Highlighter::new();
        let scopes: BTreeSet<_> = h.table.names.values().chain(h.table.extra.values()).collect();
        assert!(scopes.len() > 800);
        let broken: Vec<_> = scopes
            .into_iter()
            .filter(|scope| !matches!(catch_unwind(AssertUnwindSafe(|| h.highlight(scope, "x\n"))), Ok(Some(_))))
            .collect();
        assert!(broken.is_empty(), "{broken:?}");
    }
}
