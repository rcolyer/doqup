//! Text search: what both Find in the page and Find in Repo match, and the
//! search of a git repository's Markdown files behind Find in Repo.
//!
//! A query matches text whatever its case, and any run of white space in it
//! matches any run of white space in the text, so a phrase is found where the
//! Markdown source wraps it onto the next line. The page (app.js) matches
//! the same way, so a match listed here can be found again there.

use std::path::{Path, PathBuf};
use std::process::Command;

use serde::Serialize;

/// A query, as words to match in order with white space between them.
pub struct Query {
    words: Vec<Vec<char>>,
}

/// One character as compared: its lower case, simply.
fn fold(c: char) -> char {
    c.to_lowercase().next().unwrap_or(c)
}

impl Query {
    /// None for a query that is only white space.
    pub fn new(text: &str) -> Option<Query> {
        let words: Vec<Vec<char>> = text.split_whitespace().map(|w| w.chars().map(fold).collect()).collect();
        (!words.is_empty()).then_some(Query { words })
    }

    /// The matches in `text`, as byte ranges, in order and not overlapping.
    pub fn find_all(&self, text: &str) -> Vec<(usize, usize)> {
        let chars: Vec<(usize, char)> = text.char_indices().map(|(i, c)| (i, fold(c))).collect();
        let byte = |i: usize| chars.get(i).map(|&(b, _)| b).unwrap_or(text.len());
        let mut out = Vec::new();
        let mut i = 0;
        while i < chars.len() {
            match self.match_at(&chars, i) {
                Some(end) => {
                    out.push((byte(i), byte(end)));
                    i = end;
                }
                None => i += 1,
            }
        }
        out
    }

    /// Where a match starting at char `i` ends, if one does.
    fn match_at(&self, chars: &[(usize, char)], mut i: usize) -> Option<usize> {
        for (n, word) in self.words.iter().enumerate() {
            if n > 0 {
                let start = i;
                while chars.get(i).is_some_and(|&(_, c)| c.is_whitespace()) {
                    i += 1;
                }
                if i == start {
                    return None;
                }
            }
            for &w in word {
                if chars.get(i).map(|&(_, c)| c) != Some(w) {
                    return None;
                }
                i += 1;
            }
        }
        Some(i)
    }
}

/// A Markdown file by its extension, for searching. Narrower than what
/// doqup opens (which takes `.txt` too): a repository's `.txt` files, such
/// as CMakeLists.txt, are seldom Markdown.
pub fn is_markdown_source(path: &Path) -> bool {
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    matches!(ext.as_str(), "md" | "markdown" | "mdown" | "mkd" | "mkdn" | "mdwn" | "mdtxt" | "mdtext" | "rmd" | "qmd")
}

/// The top of the git repository holding the folder `dir`, if any.
pub fn repo_root(dir: &Path) -> Option<PathBuf> {
    dir.ancestors().find(|d| d.join(".git").exists()).map(Path::to_path_buf)
}

/// A line with matches in it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Hit {
    /// Counted from 1.
    pub line: usize,
    /// The line, cut short around the first match if it is long.
    pub text: String,
    /// Where the matches are in `text`, in UTF-16 units, as the page counts.
    pub ranges: Vec<(usize, usize)>,
    /// Which match in the file the line's first is, counted from 0.
    pub occurrence: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FileHits {
    pub path: PathBuf,
    /// The path from the top of the repository, with `/` between folders.
    pub rel: String,
    /// All the matches in the file.
    pub total: usize,
    pub hits: Vec<Hit>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Results {
    pub files: Vec<FileHits>,
    /// How many Markdown files were searched.
    pub searched: usize,
    /// How many matches in all.
    pub matches: usize,
    /// Stopped at `MAX_HITS` lines.
    pub truncated: bool,
}

/// Lines listed at most, over all files.
const MAX_HITS: usize = 2000;
/// Larger files are passed over.
const MAX_FILE: u64 = 8 << 20;
/// Characters of a long line shown before its first match.
const BEFORE: usize = 60;
/// Characters of a line shown at most.
const SHOWN: usize = 240;

/// The Markdown files of the repository at `root`, by extension (as
/// `is_markdown` judges), sorted. git lists them, leaving out what it ignores;
/// without git, the folders are walked, all but `.git`.
pub fn markdown_files(root: &Path, is_markdown: fn(&Path) -> bool) -> Vec<PathBuf> {
    let listed = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["ls-files", "-z", "--cached", "--others", "--exclude-standard"])
        .output()
        .ok()
        .filter(|o| o.status.success());
    let mut files: Vec<PathBuf> = match listed {
        Some(out) => String::from_utf8_lossy(&out.stdout)
            .split('\0')
            .filter(|s| !s.is_empty())
            .map(|s| root.join(s))
            .filter(|p| is_markdown(p) && p.is_file())
            .collect(),
        None => {
            let mut out = Vec::new();
            walk(root, is_markdown, false, &mut out);
            out
        }
    };
    files.sort();
    files.dedup();
    files
}

/// The Markdown files in the folder `dir` and all its subfolders (Find in
/// Directories), sorted. Hidden folders (`.git`, `.cache`, …) are passed
/// over, as are links to folders, which could lead round in a circle.
pub fn markdown_files_below(dir: &Path, is_markdown: fn(&Path) -> bool) -> Vec<PathBuf> {
    let mut files = Vec::new();
    walk(dir, is_markdown, true, &mut files);
    files.sort();
    files
}

/// Collects the Markdown files below `dir`, leaving out `.git`, and with
/// `skip_hidden` every folder whose name starts with a dot.
fn walk(dir: &Path, is_markdown: fn(&Path) -> bool, skip_hidden: bool, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        // Not followed through links: a link to a folder is neither.
        let Ok(kind) = entry.file_type() else { continue };
        if kind.is_dir() {
            let name = entry.file_name();
            let hidden = name.to_string_lossy().starts_with('.');
            if name != ".git" && !(skip_hidden && hidden) {
                walk(&path, is_markdown, skip_hidden, out);
            }
        } else if kind.is_file() && is_markdown(&path) {
            out.push(path);
        }
    }
}

/// Searches `files` for `query`; their names are given from `root`.
pub fn search(root: &Path, files: &[PathBuf], query: &Query) -> Results {
    let mut results = Results::default();
    let mut listed = 0;
    for path in files {
        if std::fs::metadata(path).map(|m| m.len() > MAX_FILE).unwrap_or(true) {
            continue;
        }
        let Ok(bytes) = std::fs::read(path) else { continue };
        results.searched += 1;
        let text = String::from_utf8_lossy(&bytes);
        let found = query.find_all(&text);
        if found.is_empty() {
            continue;
        }
        results.matches += found.len();
        let mut hits = Vec::new();
        if !results.truncated {
            hits = hits_in(&text, &found);
            if listed + hits.len() > MAX_HITS {
                hits.truncate(MAX_HITS - listed);
                results.truncated = true;
            }
            listed += hits.len();
        }
        if hits.is_empty() {
            continue;
        }
        let rel = path.strip_prefix(root).unwrap_or(path);
        let rel = rel.components().map(|c| c.as_os_str().to_string_lossy()).collect::<Vec<_>>().join("/");
        results.files.push(FileHits { path: path.clone(), rel, total: found.len(), hits });
    }
    results
}

/// The lines of `text` the matches `found` start on, each with its matches.
fn hits_in(text: &str, found: &[(usize, usize)]) -> Vec<Hit> {
    let mut hits: Vec<Hit> = Vec::new();
    let mut line_no = 1;
    let mut line_start = 0;
    let mut scanned = 0;
    for (k, &(start, end)) in found.iter().enumerate() {
        let passed = &text[scanned..start];
        line_no += passed.matches('\n').count();
        if let Some(i) = passed.rfind('\n') {
            line_start = scanned + i + 1;
        }
        scanned = start;
        let line_end = text[start..].find('\n').map_or(text.len(), |i| start + i);
        let line = text[line_start..line_end].trim_end_matches('\r');
        // A match running on into the next line is marked to the line's end.
        let range = (start - line_start, end.min(line_start + line.len()) - line_start);
        match hits.last_mut() {
            Some(h) if h.line == line_no => h.ranges.push(range),
            _ => hits.push(Hit { line: line_no, text: line.to_string(), ranges: vec![range], occurrence: k }),
        }
    }
    for hit in &mut hits {
        shorten(hit);
    }
    hits
}

/// Cuts a long line down around its first match, with "…" where cut, and
/// turns the byte ranges into UTF-16 ones. Leading white space goes.
fn shorten(hit: &mut Hit) {
    let line = std::mem::take(&mut hit.text);
    let first = hit.ranges[0].0;
    let indent = line.len() - line.trim_start().len();
    let chars_before = line[indent.min(first)..first].chars().count();
    let mut from = indent.min(first);
    let mut prefix = "";
    if chars_before > BEFORE {
        from = line[..first].char_indices().rev().nth(BEFORE - 1).map_or(from, |(i, _)| i);
        prefix = "…";
    }
    let mut to = line.len();
    let mut suffix = "";
    if let Some((i, _)) = line[from..].char_indices().nth(SHOWN) {
        to = from + i;
        suffix = "…";
    }
    let units = |s: &str| s.encode_utf16().count();
    let base = units(prefix);
    hit.ranges = hit
        .ranges
        .iter()
        .filter(|&&(a, _)| a >= from && a < to)
        .map(|&(a, b)| (base + units(&line[from..a]), base + units(&line[from..b.min(to)])))
        .collect();
    hit.text = format!("{prefix}{}{suffix}", &line[from..to]);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn q(s: &str) -> Query {
        Query::new(s).unwrap()
    }

    #[test]
    fn matches_ignore_case_and_spacing() {
        assert!(Query::new("  \n").is_none());
        assert_eq!(q("foo").find_all("a Foo FOO"), [(2, 5), (6, 9)]);
        assert_eq!(q("big  cat").find_all("a big\n   cat."), [(2, 12)]);
        assert!(q("big cat").find_all("bigcat").is_empty(), "a space in the query needs one in the text");
        assert_eq!(q("aa").find_all("aaaa"), [(0, 2), (2, 4)], "matches do not overlap");
        assert_eq!(q("éclair").find_all("Un ÉCLAIR"), [(3, 10)]);
    }

    #[test]
    fn hits_by_line_with_occurrences() {
        let text = "intro\nthe cat and the cat\n\n  a cat\nend of\ncat";
        let found = q("cat").find_all(text);
        let hits = hits_in(text, &found);
        let lines: Vec<(usize, &str, usize)> = hits.iter().map(|h| (h.line, h.text.as_str(), h.occurrence)).collect();
        assert_eq!(lines, [(2, "the cat and the cat", 0), (4, "a cat", 2), (6, "cat", 3)]);
        assert_eq!(hits[0].ranges, [(4, 7), (16, 19)]);
        assert_eq!(hits[1].ranges, [(2, 5)], "leading white space goes, and the ranges move with it");
        // A phrase wrapped onto the next line is listed on its first line.
        let text = "one\nend of\nthe line";
        let hits = hits_in(text, &q("of the").find_all(text));
        assert_eq!((hits[0].line, hits[0].ranges.clone()), (2, vec![(4, 6)]));
    }

    #[test]
    fn long_lines_are_cut_around_the_match() {
        let text = format!("{}needle{}", "x".repeat(100), "y".repeat(400));
        let hits = hits_in(&text, &q("needle").find_all(&text));
        let h = &hits[0];
        assert!(h.text.starts_with('…') && h.text.ends_with('…'));
        let (a, b) = h.ranges[0];
        let shown: Vec<u16> = h.text.encode_utf16().collect();
        assert_eq!(String::from_utf16(&shown[a..b]).unwrap(), "needle");
    }

    #[test]
    fn git_lists_a_folder_of_a_repository() {
        let root = std::env::temp_dir().join(format!("doqup-git-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("docs/build")).unwrap();
        let git = |args: &[&str]| Command::new("git").arg("-C").arg(&root).args(args).output();
        // Without git there is nothing to test.
        if !git(&["init", "-q"]).is_ok_and(|o| o.status.success()) {
            return;
        }
        std::fs::write(root.join(".gitignore"), "build/\n").unwrap();
        for f in ["top.md", "docs/a.md", "docs/build/out.md"] {
            std::fs::write(root.join(f), "x").unwrap();
        }
        assert_eq!(markdown_files(&root.join("docs"), is_markdown_source), [root.join("docs/a.md")]);
        assert_eq!(markdown_files(&root, is_markdown_source), [root.join("docs/a.md"), root.join("top.md")]);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn searches_a_repository() {
        let root = std::env::temp_dir().join(format!("doqup-search-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join(".git")).unwrap();
        std::fs::create_dir_all(root.join("docs/deep")).unwrap();
        std::fs::write(root.join("README.md"), "Hello\nworld hello").unwrap();
        std::fs::write(root.join("docs/deep/a.markdown"), "no match").unwrap();
        std::fs::write(root.join("docs/b.md"), "say HELLO").unwrap();
        std::fs::write(root.join("notes.rs"), "hello").unwrap();
        std::fs::write(root.join("CMakeLists.txt"), "hello").unwrap();
        assert_eq!(repo_root(&root.join("docs/deep")), Some(root.clone()));
        // Not a real repository, so git refuses and the folders are walked.
        let files = markdown_files(&root, is_markdown_source);
        assert_eq!(files.len(), 3);
        // Below a folder: hidden folders are passed over.
        std::fs::create_dir_all(root.join("docs/.cache")).unwrap();
        std::fs::write(root.join("docs/.cache/c.md"), "hello").unwrap();
        let below = markdown_files_below(&root.join("docs"), is_markdown_source);
        assert_eq!(below, [root.join("docs/b.md"), root.join("docs/deep/a.markdown")]);
        let r = search(&root.join("docs"), &below, &q("hello"));
        assert_eq!((r.searched, r.matches), (2, 1));
        assert_eq!(r.files[0].rel, "b.md");
        std::fs::remove_dir_all(root.join("docs/.cache")).unwrap();
        let r = search(&root, &files, &q("hello"));
        assert_eq!((r.searched, r.matches, r.truncated), (3, 3, false));
        let names: Vec<&str> = r.files.iter().map(|f| f.rel.as_str()).collect();
        assert_eq!(names, ["README.md", "docs/b.md"]);
        assert_eq!(r.files[0].total, 2);
        assert_eq!(r.files[0].hits[1].occurrence, 1);
        let _ = std::fs::remove_dir_all(&root);
    }
}
