//! The `doqup:` custom protocol: the page shell, its assets, and files of the
//! open document's folder.
//!
//! The page for a document is served at the URL of the document's folder
//! (`doqup://localhost/fs/home/me/notes/`), so relative links and images in the
//! Markdown, `../` included, resolve to real files without any rewriting.

use std::borrow::Cow;
use std::path::{Path, PathBuf};

use wry::http::{Request, Response, StatusCode, header};

use crate::pandoc::{escape_attr, escape_html};
use crate::render::Flavor;

pub const SCHEME: &str = "doqup";

/// Where pages of the custom protocol live. WebView2 maps custom schemes onto
/// `http://<scheme>.localhost`.
#[cfg(target_os = "windows")]
pub const ORIGIN: &str = "http://doqup.localhost";
#[cfg(not(target_os = "windows"))]
pub const ORIGIN: &str = "doqup://localhost";

const FS_PREFIX: &str = "/fs";
const ASSET_PREFIX: &str = "/__doqup__/";

const INDEX_HTML: &str = include_str!("../assets/index.html");
const APP_JS: &[u8] = include_bytes!("../assets/app.js");
const STYLE_CSS: &[u8] = include_bytes!("../assets/style.css");
/// Wheel scrolling for WebKitGTK, which pages include on Linux only.
pub const WHEEL_JS: &str = include_str!("../assets/wheel.js");
const MATHJAX_JS: &[u8] = include_bytes!("../assets/tex-svg-full.js");

/// Scripts come only from the app itself: raw HTML in a document may style
/// itself but cannot run code with access to the app's IPC.
const CSP: &str = "default-src 'self' doqup: http://doqup.localhost; \
    script-src 'self' doqup: http://doqup.localhost; \
    style-src 'self' doqup: http://doqup.localhost 'unsafe-inline'; \
    img-src * data: blob: doqup:; media-src * data: blob: doqup:; font-src * data: doqup:; \
    connect-src 'self' doqup: http://doqup.localhost; object-src 'none'; frame-src 'none'";

/// The wheel scrolling script for a page of its own (the Bookmark Manager,
/// Find in Repo): on Linux only, as WebKitGTK alone needs it.
pub fn page_wheel() -> &'static str {
    if cfg!(target_os = "linux") { WHEEL_JS } else { "" }
}

fn platform() -> &'static str {
    if cfg!(target_os = "windows") {
        "windows"
    } else if cfg!(target_os = "macos") {
        "macos"
    } else {
        "linux"
    }
}

/// What the page shell is served with.
pub struct Page {
    pub dark: bool,
    pub flavor: Flavor,
    /// The document's zoom (the toolbar keeps its size).
    pub zoom: f64,
    /// The document to show, if it lives in the folder of the page asked for.
    pub doc: Option<PageDoc>,
}

/// A document built into the page as it is served, so the first paint is
/// the document rather than an empty shell it is pushed into later.
pub struct PageDoc {
    pub path: PathBuf,
    pub html: String,
    /// The `#target` or scroll position to show it at.
    pub anchor: Option<String>,
    pub scroll: Option<crate::history::Position>,
}

const WELCOME: &str = "<div class=\"welcome\">\n  <h1>{{LOGO}}</h1>\n  \
    <p>Open a Markdown file with <kbd>{{MOD}}</kbd>+<kbd>O</kbd>, or drop one on this window.</p>\n</div>";

const LOGO_SVG: &str = include_str!("../assets/doqup-logo.svg");

/// The logo, inline so its wordmark can follow the theme: the artwork is
/// drawn as it is, and over the wordmark's area (below y 625 of its 678x844
/// viewBox) the dark ink takes the page's `--logo-ink` colour, which is
/// light in dark mode.
fn themed_logo() -> String {
    let start = LOGO_SVG.find("<path").unwrap_or(0);
    let end = LOGO_SVG.rfind("</svg>").unwrap_or(LOGO_SVG.len());
    let body = strip_ids(&LOGO_SVG[start..end]);
    format!(
        "<svg class=\"logo\" xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 678 844\" role=\"img\" aria-label=\"doqup\">\
         <defs><clipPath id=\"doqup-logo-art\"><rect width=\"678\" height=\"625\"/></clipPath>\
         <clipPath id=\"doqup-logo-word\"><rect y=\"625\" width=\"678\" height=\"219\"/></clipPath></defs>\
         <g clip-path=\"url(#doqup-logo-art)\">{body}</g>\
         <g class=\"logo-word\" clip-path=\"url(#doqup-logo-word)\">{body}</g></svg>"
    )
}

/// Drops `id="…"` attributes: the logo's body is used twice in one page.
fn strip_ids(svg: &str) -> String {
    let mut out = String::with_capacity(svg.len());
    let mut rest = svg;
    while let Some(i) = rest.find(" id=\"").or_else(|| rest.find("\n     id=\"")) {
        let attr = rest[i..].find("id=\"").unwrap() + i;
        let Some(close) = rest[attr + 4..].find('"') else { break };
        out.push_str(&rest[..i]);
        rest = &rest[attr + 4 + close + 1..];
    }
    out.push_str(rest);
    out
}

fn index_html(page: &Page) -> String {
    let modifier = if cfg!(target_os = "macos") { "⌘" } else { "Ctrl" };
    let checked = |on: bool| if on { " checked" } else { "" };
    let doc = page.doc.as_ref();
    let name = doc.and_then(|d| d.path.file_name()).map(|n| n.to_string_lossy().into_owned());
    let mut view = String::new();
    if let Some(d) = doc {
        view.push_str(" data-doc");
        if let Some(a) = &d.anchor {
            view.push_str(&format!(" data-anchor=\"{}\"", escape_attr(a)));
        }
        if let Some(pos) = &d.scroll {
            let json = serde_json::to_string(pos).expect("position serializes");
            view.push_str(&format!(" data-scroll=\"{}\"", escape_attr(&json)));
        }
    }
    if page.zoom != 1.0 && page.zoom.is_finite() && page.zoom > 0.0 {
        view.push_str(&format!(" style=\"zoom: {}\"", page.zoom));
    }
    // One pass, so text from the document is never taken for a placeholder.
    fill(INDEX_HTML, |key| match key {
        "THEME" => Some(if page.dark { "dark" } else { "light" }.into()),
        "PLATFORM" => Some(platform().into()),
        "WHEEL" => {
            Some(if cfg!(target_os = "linux") { "<script src=\"/__doqup__/wheel.js\"></script>" } else { "" }.into())
        }
        "MOD" => Some(modifier.into()),
        "TITLE" => Some(escape_html(name.as_deref().unwrap_or("doqup"))),
        "GFM" => Some(checked(page.flavor.gfm).into()),
        "PANDOC" => Some(checked(page.flavor.pandoc).into()),
        "EXTRA" => Some(checked(page.flavor.extra).into()),
        "NAME" => Some(escape_html(name.as_deref().unwrap_or(""))),
        "PATH" => Some(
            doc.map(|d| format!(" data-path=\"{}\"", escape_attr(&d.path.display().to_string()))).unwrap_or_default(),
        ),
        "VIEW" => Some(view.clone()),
        "CONTENT" => Some(match doc {
            Some(d) => d.html.clone(),
            None => WELCOME.replace("{{MOD}}", modifier).replace("{{LOGO}}", &themed_logo()),
        }),
        _ => None,
    })
}

/// Replaces each `{{KEY}}` in `template` that `value` knows.
fn fill(template: &str, value: impl Fn(&str) -> Option<String>) -> String {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(start) = rest.find("{{") {
        let Some(len) = rest[start + 2..].find("}}") else { break };
        let key = &rest[start + 2..start + 2 + len];
        out.push_str(&rest[..start]);
        match value(key) {
            Some(v) => out.push_str(&v),
            None => out.push_str(&rest[start..start + len + 4]),
        }
        rest = &rest[start + len + 4..];
    }
    out.push_str(rest);
    out
}

/// The page URL for documents in `dir`.
pub fn dir_url(dir: &Path) -> String {
    let mut s = dir.to_string_lossy().replace('\\', "/");
    if !s.starts_with('/') {
        s.insert(0, '/');
    }
    if !s.ends_with('/') {
        s.push('/');
    }
    format!("{ORIGIN}{FS_PREFIX}{}", percent_encode(&s))
}

/// True for URLs of the page itself (the shell at a folder URL), which the
/// web view may navigate to. Everything else is a link to follow outside.
pub fn is_page_url(url: &str) -> bool {
    let Some(rest) = url.strip_prefix(ORIGIN) else { return false };
    let path = rest.split(['#', '?']).next().unwrap_or("");
    path.is_empty() || path.ends_with('/')
}

/// The local file a URL of ours points at, with its `#fragment` if any.
pub fn file_for_url(url: &str) -> Option<(PathBuf, Option<String>)> {
    let rest = url.strip_prefix(ORIGIN)?;
    let (rest, fragment) = match rest.split_once('#') {
        Some((r, f)) => (r, Some(percent_decode(f)).filter(|f| !f.is_empty())),
        None => (rest, None),
    };
    let path = rest.split('?').next().unwrap_or("");
    Some((fs_path(path)?, fragment))
}

/// Maps a URL path under `/fs` to a file path.
fn fs_path(url_path: &str) -> Option<PathBuf> {
    let rest = url_path.strip_prefix(FS_PREFIX)?;
    let decoded = percent_decode(rest);
    if cfg!(target_os = "windows") {
        // "/C:/Users/me" -> "C:/Users/me"; "//server/share" stays a UNC path.
        let trimmed = if decoded.as_bytes().get(2) == Some(&b':') { &decoded[1..] } else { &decoded[..] };
        Some(PathBuf::from(trimmed.replace('/', "\\")))
    } else {
        Some(PathBuf::from(decoded))
    }
}

/// Answers a request of the page. `page` gives what the shell is served
/// with, for the folder the page is at: the appearance and the document are
/// written in so they are right from the first paint.
pub fn respond(
    req: &Request<Vec<u8>>,
    syntax_css: &[u8],
    page: impl FnOnce(Option<&Path>) -> Page,
) -> Response<Cow<'static, [u8]>> {
    let path = req.uri().path();
    if let Some(asset) = path.strip_prefix(ASSET_PREFIX) {
        return match asset {
            "app.js" => ok("text/javascript; charset=utf-8", Cow::Borrowed(APP_JS)),
            "style.css" => ok("text/css; charset=utf-8", Cow::Borrowed(STYLE_CSS)),
            "wheel.js" => ok("text/javascript; charset=utf-8", Cow::Borrowed(WHEEL_JS.as_bytes())),
            "syntax.css" => ok("text/css; charset=utf-8", Cow::Owned(syntax_css.to_vec())),
            "mathjax.js" => ok("text/javascript; charset=utf-8", Cow::Borrowed(MATHJAX_JS)),
            _ => not_found(),
        };
    }
    if path == "/" || path.ends_with('/') {
        let dir = fs_path(path);
        let mut res = ok("text/html; charset=utf-8", Cow::Owned(index_html(&page(dir.as_deref())).into_bytes()));
        res.headers_mut().insert("Content-Security-Policy", CSP.parse().unwrap());
        return res;
    }
    let Some(file) = fs_path(path) else { return not_found() };
    match std::fs::read(&file) {
        Ok(bytes) => ok(mime_for(&file), Cow::Owned(bytes)),
        Err(_) => not_found(),
    }
}

fn ok(mime: &str, body: Cow<'static, [u8]>) -> Response<Cow<'static, [u8]>> {
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, mime)
        .header(header::CACHE_CONTROL, "no-cache")
        .body(body)
        .unwrap()
}

fn not_found() -> Response<Cow<'static, [u8]>> {
    Response::builder()
        .status(StatusCode::NOT_FOUND)
        .header(header::CONTENT_TYPE, "text/plain")
        .body(Cow::Borrowed(&b"not found"[..]))
        .unwrap()
}

fn mime_for(path: &Path) -> &'static str {
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    match ext.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" | "jfif" => "image/jpeg",
        "gif" => "image/gif",
        "svg" => "image/svg+xml",
        "webp" => "image/webp",
        "avif" => "image/avif",
        "bmp" => "image/bmp",
        "ico" => "image/x-icon",
        "css" => "text/css",
        "js" | "mjs" => "text/javascript",
        "html" | "htm" => "text/html",
        "json" => "application/json",
        "pdf" => "application/pdf",
        "mp4" | "m4v" => "video/mp4",
        "webm" => "video/webm",
        "ogv" => "video/ogg",
        "mp3" => "audio/mpeg",
        "ogg" | "oga" => "audio/ogg",
        "wav" => "audio/wav",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "ttf" => "font/ttf",
        "otf" => "font/otf",
        "txt" | "md" | "markdown" => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}

fn percent_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~/:@!$&'()*+,;=".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn percent_decode(s: &str) -> String {
    String::from_utf8_lossy(&percent_decode_bytes(s)).into_owned()
}

pub fn percent_decode_bytes(s: &str) -> Vec<u8> {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hex = |b: u8| (b as char).to_digit(16);
            if let (Some(h), Some(l)) = (hex(bytes[i + 1]), hex(bytes[i + 2])) {
                out.push((h * 16 + l) as u8);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(doc: Option<PageDoc>) -> String {
        index_html(&Page { dark: true, flavor: Flavor { gfm: true, pandoc: false, extra: true }, zoom: 1.0, doc })
    }

    #[test]
    fn fill_replaces_known_keys_once() {
        let out = fill("a {{X}} b {{Y}} {{X}}", |k| (k == "X").then(|| "{{Y}}".to_string()));
        assert_eq!(out, "a {{Y}} b {{Y}} {{Y}}");
        assert_eq!(fill("open {{ end", |_| Some("!".into())), "open {{ end");
    }

    #[test]
    fn logo_is_inline_without_ids() {
        let logo = themed_logo();
        assert!(logo.starts_with("<svg class=\"logo\"") && logo.ends_with("</svg>"));
        assert!(!logo.contains("<?xml"));
        // Only the logo's own clip paths have ids: the body appears twice.
        assert_eq!(logo.matches("id=\"").count(), 2);
        assert_eq!(logo.matches("<path").count(), 2 * LOGO_SVG.matches("<path").count());
    }

    #[test]
    fn page_without_a_document_welcomes() {
        let html = page(None);
        assert!(html.contains("class=\"welcome\""));
        assert!(html.contains("data-theme=\"dark\""));
        assert!(html.contains("id=\"opt-gfm\" checked>") && html.contains("id=\"opt-pandoc\">"));
        assert!(html.contains("id=\"opt-extra\" checked>"));
        assert!(!html.contains("{{") && !html.contains("data-doc"));
    }

    #[test]
    fn page_with_a_document_shows_it_from_the_start() {
        let html = page(Some(PageDoc {
            path: PathBuf::from("/notes/a \"b\".md"),
            html: "<h1>Hi {{MOD}}</h1>".into(),
            anchor: Some("sec".into()),
            scroll: None,
        }));
        assert!(!html.contains("class=\"welcome\""));
        assert!(html.contains("<h1>Hi {{MOD}}</h1>"), "document text is left alone");
        assert!(html.contains(" data-doc data-anchor=\"sec\">"));
        assert!(html.contains("data-path=\"/notes/a &quot;b&quot;.md\""));
        assert!(html.contains("<title>a &quot;b&quot;.md</title>") || html.contains("<title>a \"b\".md</title>"));
    }

    #[cfg(not(target_os = "windows"))]
    #[test]
    fn url_round_trip() {
        let url = dir_url(Path::new("/home/me/My Notes/ü"));
        assert_eq!(url, "doqup://localhost/fs/home/me/My%20Notes/%C3%BC/");
        assert!(is_page_url(&url));
        assert!(is_page_url(&format!("{url}#intro")));
        let (p, frag) = file_for_url(&format!("{url}img%20one.png#x")).unwrap();
        assert_eq!(p, PathBuf::from("/home/me/My Notes/ü/img one.png"));
        assert_eq!(frag.as_deref(), Some("x"));
        assert!(!is_page_url(&format!("{url}other.md")));
        assert!(!is_page_url("https://example.com/"));
    }

    #[test]
    fn decode_edge_cases() {
        assert_eq!(percent_decode("a%2"), "a%2");
        assert_eq!(percent_decode("%41%zz"), "A%zz");
        assert_eq!(percent_decode("%41"), "A");
    }
}
