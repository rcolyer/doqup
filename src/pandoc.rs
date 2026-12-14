//! Pandoc-flavoured syntax that comrak does not handle natively.
//!
//! Comrak already understands most of Pandoc's Markdown dialect (footnotes,
//! definition lists, sub/superscript, grid tables, attributes on headings,
//! code and links, `:::` divs). This module fills the remaining gaps with a
//! source pre-pass and an HTML post-pass:
//!
//! * metadata: YAML front matter and `%` title blocks become a title header;
//! * fenced code written as ```` ```{.python .numberLines} ```` is highlighted
//!   as Python, the first class being the language as in Pandoc;
//! * fenced divs take Pandoc attributes (`::: {#id .class key=val}`);
//! * bracketed spans (`[text]{.smallcaps}`);
//! * implicit figures (an image alone in a paragraph gets a caption);
//! * table captions (`Table: caption` or `: caption` next to a table).

use std::fmt::Write as _;

/// Document metadata gathered from YAML front matter or a Pandoc title block.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Meta {
    pub title: Option<String>,
    pub subtitle: Option<String>,
    pub authors: Vec<String>,
    pub date: Option<String>,
}

impl Meta {
    pub fn is_empty(&self) -> bool {
        self.title.is_none() && self.subtitle.is_none() && self.authors.is_empty() && self.date.is_none()
    }
}

/// Removes YAML front matter from the start of `src` and returns what it held.
///
/// Front matter is stripped in every mode: GitHub hides it too (as a table), and
/// leaving it in would show up as a thematic break followed by a heading.
pub fn split_front_matter(src: &str) -> (Meta, &str) {
    let src = src.strip_prefix('\u{feff}').unwrap_or(src);
    let mut lines = src.split_inclusive('\n');
    let Some(first) = lines.next() else { return (Meta::default(), src) };
    if first.trim_end() != "---" {
        return (Meta::default(), src);
    }
    let mut offset = first.len();
    let mut yaml = String::new();
    for line in lines {
        offset += line.len();
        let t = line.trim_end();
        if t == "---" || t == "..." {
            return (parse_yaml_meta(&yaml), &src[offset..]);
        }
        yaml.push_str(line);
    }
    // No closing delimiter: not front matter after all.
    (Meta::default(), src)
}

/// Reads the few metadata keys a viewer shows. Not a YAML parser: it takes
/// top-level `key: value` pairs and `- item` lists, which covers the usual
/// title/author/date header.
fn parse_yaml_meta(yaml: &str) -> Meta {
    let mut meta = Meta::default();
    let mut current_key: Option<String> = None;
    for line in yaml.lines() {
        if line.trim().is_empty() || line.trim_start().starts_with('#') {
            continue;
        }
        let indented = line.starts_with(' ') || line.starts_with('\t');
        let trimmed = line.trim();
        if indented || trimmed.starts_with("- ") {
            if let (Some(key), Some(item)) = (current_key.as_deref(), trimmed.strip_prefix("- "))
                && key == "author"
            {
                let item = item.trim();
                // `- name: Jane Doe` style entries.
                let item = item.strip_prefix("name:").map(str::trim).unwrap_or(item);
                meta.authors.push(unquote(item));
            }
            continue;
        }
        let Some((key, value)) = trimmed.split_once(':') else { continue };
        let key = key.trim().to_ascii_lowercase();
        let value = value.trim();
        current_key = Some(key.clone());
        if value.is_empty() || value == "|" || value == ">" {
            continue;
        }
        let value = unquote(value);
        match key.as_str() {
            "title" => meta.title = Some(value),
            "subtitle" => meta.subtitle = Some(value),
            "date" => meta.date = Some(value),
            "author" => {
                if let Some(list) = value.strip_prefix('[').and_then(|v| v.strip_suffix(']')) {
                    meta.authors.extend(list.split(',').map(|a| unquote(a.trim())).filter(|a| !a.is_empty()));
                } else {
                    meta.authors.push(value);
                }
            }
            _ => {}
        }
    }
    meta
}

fn unquote(s: &str) -> String {
    let s = s.trim();
    for q in ['"', '\''] {
        if s.len() >= 2 && s.starts_with(q) && s.ends_with(q) {
            return s[1..s.len() - 1].to_string();
        }
    }
    s.to_string()
}

/// Removes a Pandoc title block (`% Title`, `% Author; Author`, `% Date`).
pub fn split_title_block(src: &str) -> (Meta, &str) {
    if !src.starts_with('%') {
        return (Meta::default(), src);
    }
    let mut fields: Vec<String> = Vec::new();
    let mut offset = 0;
    for line in src.split_inclusive('\n') {
        if let Some(rest) = line.strip_prefix('%') {
            fields.push(rest.trim().to_string());
        } else if (line.starts_with(' ') || line.starts_with('\t')) && !line.trim().is_empty() && !fields.is_empty() {
            // Continuation line of the previous field.
            let last = fields.last_mut().unwrap();
            last.push(' ');
            last.push_str(line.trim());
        } else {
            break;
        }
        offset += line.len();
        if fields.len() == 3 && !src[offset..].starts_with([' ', '\t']) {
            break;
        }
    }
    let mut it = fields.into_iter();
    let nonempty = |s: Option<String>| s.filter(|s| !s.is_empty());
    let meta = Meta {
        title: nonempty(it.next()),
        subtitle: None,
        authors: it
            .next()
            .map(|a| a.split(';').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect())
            .unwrap_or_default(),
        date: nonempty(it.next()),
    };
    (meta, &src[offset..])
}

/// A Pandoc attribute set: `{#id .class key=value}`.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Attrs {
    pub id: Option<String>,
    pub classes: Vec<String>,
    pub pairs: Vec<(String, String)>,
}

impl Attrs {
    /// Parses the inside of `{...}`. Returns `None` if it is not attribute syntax.
    pub fn parse(s: &str) -> Option<Attrs> {
        let mut attrs = Attrs::default();
        let mut chars = s.trim().chars().peekable();
        loop {
            while chars.peek().is_some_and(|c| c.is_whitespace()) {
                chars.next();
            }
            if chars.peek().is_none() {
                break;
            }
            let mut word = String::new();
            let mut value: Option<String> = None;
            while let Some(&c) = chars.peek() {
                if c.is_whitespace() {
                    break;
                }
                if c == '=' && value.is_none() {
                    chars.next();
                    let mut v = String::new();
                    if let Some(&q @ ('"' | '\'')) = chars.peek() {
                        chars.next();
                        let mut closed = false;
                        while let Some(c) = chars.next() {
                            if c == '\\' {
                                if let Some(n) = chars.next() {
                                    v.push(n);
                                }
                            } else if c == q {
                                closed = true;
                                break;
                            } else {
                                v.push(c);
                            }
                        }
                        if !closed {
                            return None;
                        }
                    } else {
                        while let Some(&c) = chars.peek() {
                            if c.is_whitespace() {
                                break;
                            }
                            v.push(c);
                            chars.next();
                        }
                    }
                    value = Some(v);
                    break;
                }
                word.push(c);
                chars.next();
            }
            if let Some(v) = value {
                if word.is_empty() || !word.chars().all(|c| c.is_alphanumeric() || "-_:.".contains(c)) {
                    return None;
                }
                attrs.pairs.push((word, v));
            } else if let Some(id) = word.strip_prefix('#') {
                if id.is_empty() {
                    return None;
                }
                attrs.id = Some(id.to_string());
            } else if let Some(class) = word.strip_prefix('.') {
                if class.is_empty() {
                    return None;
                }
                attrs.classes.push(class.to_string());
            } else if word == "-" {
                attrs.classes.push("unnumbered".into());
            } else {
                return None;
            }
        }
        Some(attrs)
    }

    /// Renders as HTML attributes, each preceded by a space.
    pub fn to_html(&self) -> String {
        let mut out = String::new();
        if let Some(id) = &self.id {
            let _ = write!(out, " id=\"{}\"", escape_attr(id));
        }
        if !self.classes.is_empty() {
            let _ = write!(out, " class=\"{}\"", escape_attr(&self.classes.join(" ")));
        }
        for (k, v) in &self.pairs {
            // Pandoc writes unknown keys as data- attributes; keep well-known
            // HTML ones as they are.
            let known = matches!(k.as_str(), "width" | "height" | "style" | "lang" | "dir" | "title")
                || k.starts_with("data-")
                || k.starts_with("aria-");
            let name = if known { k.clone() } else { format!("data-{k}") };
            let _ = write!(out, " {}=\"{}\"", name, escape_attr(v));
        }
        out
    }
}

pub fn escape_attr(s: &str) -> String {
    escape_html(s).replace('"', "&quot;")
}

pub fn escape_html(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

const DIV_TOKEN: &str = "doqup-div-";

/// The source pre-pass. Returns the rewritten source and the attributes of
/// each fenced div, indexed by the token left in its place.
pub fn preprocess(src: &str) -> (String, Vec<Attrs>) {
    let mut out = String::with_capacity(src.len() + 64);
    let mut divs = Vec::new();
    // The fence that opened the current code block, if inside one.
    let mut code_fence: Option<(char, usize)> = None;
    for line in src.split_inclusive('\n') {
        let body = line.trim_end_matches(['\n', '\r']);
        let ending = &line[body.len()..];
        let indent = body.len() - body.trim_start_matches(' ').len();
        let stripped = &body[indent..];

        if let Some((ch, len)) = code_fence {
            let run = stripped.chars().take_while(|&c| c == ch).count();
            if indent < 4 && run >= len && stripped[run..].trim().is_empty() {
                code_fence = None;
            }
            out.push_str(line);
            continue;
        }
        if indent >= 4 {
            out.push_str(line);
            continue;
        }
        let fence_ch = stripped.chars().next().filter(|c| *c == '`' || *c == '~');
        if let Some(ch) = fence_ch {
            let run = stripped.chars().take_while(|&c| c == ch).count();
            if run >= 3 {
                code_fence = Some((ch, run));
                let info = stripped[run..].trim();
                // ```{.python .numberLines}  ->  ```python {.numberLines}
                if let Some(inner) = info.strip_prefix('{').and_then(|i| i.strip_suffix('}'))
                    && let Some(mut attrs) = Attrs::parse(inner)
                    && !attrs.classes.is_empty()
                {
                    let lang = attrs.classes.remove(0);
                    let _ = write!(out, "{}{}{} {}{}", &body[..indent], &stripped[..run], lang, braces(&attrs), ending);
                    continue;
                }
                out.push_str(line);
                continue;
            }
        }
        if stripped.starts_with(":::") {
            let run = stripped.chars().take_while(|&c| c == ':').count();
            let info = stripped[run..].trim().trim_end_matches(':').trim();
            if !info.is_empty() {
                let attrs = match info.strip_prefix('{').and_then(|i| i.strip_suffix('}')) {
                    Some(inner) => Attrs::parse(inner),
                    // `::: Warning` is shorthand for `::: {.Warning}`.
                    None if !info.contains(char::is_whitespace) => {
                        Some(Attrs { classes: vec![info.to_string()], ..Attrs::default() })
                    }
                    None => None,
                };
                if let Some(attrs) = attrs {
                    let _ =
                        write!(out, "{}{} {}{}{}", &body[..indent], &stripped[..run], DIV_TOKEN, divs.len(), ending);
                    divs.push(attrs);
                    continue;
                }
            }
        }
        out.push_str(line);
    }
    (out, divs)
}

fn braces(attrs: &Attrs) -> String {
    let mut parts = Vec::new();
    if let Some(id) = &attrs.id {
        parts.push(format!("#{id}"));
    }
    parts.extend(attrs.classes.iter().map(|c| format!(".{c}")));
    parts.extend(attrs.pairs.iter().map(|(k, v)| format!("{k}=\"{}\"", v.replace('"', "\\\""))));
    format!("{{{}}}", parts.join(" "))
}

/// The HTML post-pass.
pub fn postprocess(html: &str, divs: &[Attrs]) -> String {
    let html = restore_divs(html, divs);
    let html = bracketed_spans(&html);
    let html = implicit_figures(&html);
    table_captions(&html)
}

fn restore_divs(html: &str, divs: &[Attrs]) -> String {
    if divs.is_empty() {
        return html.to_string();
    }
    let mut out = String::with_capacity(html.len());
    let mut rest = html;
    let open = format!("<div class=\"{DIV_TOKEN}");
    while let Some(pos) = rest.find(&open) {
        out.push_str(&rest[..pos]);
        let after = &rest[pos + open.len()..];
        let digits = after.chars().take_while(char::is_ascii_digit).count();
        match (after[..digits].parse::<usize>().ok().and_then(|i| divs.get(i)), after[digits..].starts_with("\">")) {
            (Some(attrs), true) => {
                let _ = write!(out, "<div{}>", attrs.to_html());
                rest = &after[digits + 2..];
            }
            _ => {
                out.push_str(&open);
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// Turns `[text]{attrs}` in rendered text into `<span attrs>text</span>`,
/// leaving code alone.
fn bracketed_spans(html: &str) -> String {
    if !html.contains("]{") {
        return html.to_string();
    }
    let bytes = html.as_bytes();
    let mut out = String::with_capacity(html.len());
    // Positions in `out` of `[` that may open a span, innermost last.
    let mut opens: Vec<usize> = Vec::new();
    let mut code_depth = 0usize;
    let mut i = 0;
    while i < html.len() {
        let b = bytes[i];
        if b == b'<' {
            let end = html[i..].find('>').map(|e| i + e + 1).unwrap_or(html.len());
            let tag = &html[i..end];
            let name: String = tag
                .trim_start_matches(['<', '/'])
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric())
                .collect::<String>()
                .to_ascii_lowercase();
            if matches!(name.as_str(), "code" | "pre" | "script" | "style" | "kbd" | "samp") {
                if tag.starts_with("</") {
                    code_depth = code_depth.saturating_sub(1);
                } else if !tag.ends_with("/>") {
                    code_depth += 1;
                }
            }
            // A span may contain inline markup but not cross block boundaries.
            if matches!(
                name.as_str(),
                "p" | "li" | "td" | "th" | "div" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "dt" | "dd" | "blockquote"
            ) {
                opens.clear();
            }
            out.push_str(tag);
            i = end;
            continue;
        }
        if code_depth == 0 {
            if b == b'[' {
                opens.push(out.len());
            } else if b == b']' && html[i + 1..].starts_with('{') {
                if let (Some(start), Some(close)) = (opens.pop(), html[i + 2..].find('}')) {
                    let inner_attrs = &html[i + 2..i + 2 + close];
                    if let Some(attrs) =
                        (!inner_attrs.contains(['<', '\n'])).then(|| Attrs::parse(&unescape(inner_attrs))).flatten()
                    {
                        let text = out[start + 1..].to_string();
                        out.truncate(start);
                        let _ = write!(out, "<span{}>{}</span>", attrs.to_html(), text);
                        i += 2 + close + 1;
                        continue;
                    }
                }
            } else if b == b']' {
                opens.pop();
            }
        }
        let ch = html[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn unescape(s: &str) -> String {
    s.replace("&quot;", "\"").replace("&lt;", "<").replace("&gt;", ">").replace("&amp;", "&")
}

/// `<p><img ... alt="x" /></p>` becomes a `<figure>` captioned with the alt text.
fn implicit_figures(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    for line in html.split_inclusive('\n') {
        let body = line.trim_end();
        if let Some(img) = body.strip_prefix("<p>").and_then(|b| b.strip_suffix("</p>"))
            && img.starts_with("<img ")
            && img.ends_with("/>")
            && img.matches('<').count() == 1
            && let Some(alt) = attr_value(img, "alt").filter(|a| !a.is_empty())
        {
            let _ = writeln!(out, "<figure>{img}<figcaption>{alt}</figcaption></figure>");
            continue;
        }
        out.push_str(line);
    }
    out
}

fn attr_value<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let key = format!(" {name}=\"");
    let start = tag.find(&key)? + key.len();
    let len = tag[start..].find('"')?;
    Some(&tag[start..start + len])
}

/// Moves a `<p>Table: caption</p>` (or `<p>: caption</p>`) right before or
/// after a table into the table as its `<caption>`.
fn table_captions(html: &str) -> String {
    if !html.contains("<table") {
        return html.to_string();
    }
    fn caption_of(p: &str) -> Option<&str> {
        let inner = p.strip_prefix("<p>")?.strip_suffix("</p>")?;
        let cap = inner.strip_prefix("Table:").or_else(|| inner.strip_prefix(':'))?;
        (!inner.contains("</p>")).then_some(cap.trim())
    }
    let lines: Vec<&str> = html.split_inclusive('\n').collect();
    let mut out = String::with_capacity(html.len());
    let mut skip = vec![false; lines.len()];
    for idx in 0..lines.len() {
        if skip[idx] {
            continue;
        }
        let line = lines[idx];
        if line.starts_with("<table") {
            // Caption before the table.
            let mut caption = None;
            if idx > 0
                && let Some(c) = caption_of(lines[idx - 1].trim_end())
            {
                caption = Some(c.to_string());
                // Undo the caption paragraph already written.
                let prev = lines[idx - 1];
                out.truncate(out.len() - prev.len());
            }
            // Caption after the table.
            if caption.is_none()
                && let Some(end) = (idx..lines.len()).find(|&j| lines[j].starts_with("</table>"))
                && let Some(c) = lines.get(end + 1).and_then(|l| caption_of(l.trim_end()))
            {
                caption = Some(c.to_string());
                skip[end + 1] = true;
            }
            out.push_str(line);
            if let Some(c) = caption {
                let _ = writeln!(out, "<caption>{c}</caption>");
            }
            continue;
        }
        out.push_str(line);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn yaml_front_matter() {
        let (m, rest) = split_front_matter(
            "---\ntitle: \"Hello\"\nauthor:\n  - Ann\n  - name: Bob\ndate: 2024-01-01\n---\n# Body\n",
        );
        assert_eq!(m.title.as_deref(), Some("Hello"));
        assert_eq!(m.authors, vec!["Ann", "Bob"]);
        assert_eq!(m.date.as_deref(), Some("2024-01-01"));
        assert_eq!(rest, "# Body\n");
    }

    #[test]
    fn unterminated_front_matter_is_not_front_matter() {
        let src = "---\nnot: closed\n";
        assert_eq!(split_front_matter(src).1, src);
    }

    #[test]
    fn title_block() {
        let (m, rest) = split_title_block("% My Title\n% A; B\n% June 2024\n\nText\n");
        assert_eq!(m.title.as_deref(), Some("My Title"));
        assert_eq!(m.authors, vec!["A", "B"]);
        assert_eq!(m.date.as_deref(), Some("June 2024"));
        assert_eq!(rest, "\nText\n");
    }

    #[test]
    fn attrs() {
        let a = Attrs::parse("#x .a .b k=v title=\"two words\"").unwrap();
        assert_eq!(a.id.as_deref(), Some("x"));
        assert_eq!(a.classes, vec!["a", "b"]);
        assert_eq!(a.to_html(), " id=\"x\" class=\"a b\" data-k=\"v\" title=\"two words\"");
        assert!(Attrs::parse("not attrs").is_none());
    }

    #[test]
    fn code_fence_language_from_class() {
        let (out, _) = preprocess("```{.python .numberLines}\nx\n```\n");
        assert_eq!(out, "```python {.numberLines}\nx\n```\n");
    }

    #[test]
    fn divs_inside_code_untouched() {
        let src = "```\n::: {.x}\n```\n";
        assert_eq!(preprocess(src).0, src);
    }

    #[test]
    fn spans() {
        assert_eq!(
            bracketed_spans("<p>a [b <em>c</em>]{.sc} d</p>"),
            "<p>a <span class=\"sc\">b <em>c</em></span> d</p>"
        );
        assert_eq!(bracketed_spans("<p><code>[b]{.sc}</code></p>"), "<p><code>[b]{.sc}</code></p>");
        assert_eq!(bracketed_spans("<p>[x] {.y}</p>"), "<p>[x] {.y}</p>");
    }

    #[test]
    fn figures() {
        assert_eq!(
            implicit_figures("<p><img src=\"a.png\" alt=\"Cap\" /></p>\n"),
            "<figure><img src=\"a.png\" alt=\"Cap\" /><figcaption>Cap</figcaption></figure>\n"
        );
    }
}
