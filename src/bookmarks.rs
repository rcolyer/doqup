//! Bookmarks: saved browsing states, kept in `bookmarks.json` next to
//! `settings.json` (see `settings`), so people can read and edit them.
//!
//! A bookmark holds everything needed to return to where the reader was:
//! the document and its scroll position, the back and forward history, the
//! toolbar checkboxes and the zoom. Each field has a default, so a bookmark
//! written before a field existed still loads; fields this version does not
//! know (written by a newer doqup) are kept as they are when the file is
//! written again.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::history::Position;
use crate::render::Flavor;

/// One step of browsing: a document, the `#target` it went to, if any, and
/// where it was scrolled to.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Step {
    pub file: PathBuf,
    pub anchor: Option<String>,
    /// What the history menus show for it.
    pub label: String,
    pub scroll: Position,
    #[serde(flatten)]
    pub other: Map<String, Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Bookmark {
    /// Names the bookmark in the menus; unique within the file.
    pub id: u64,
    pub current: Step,
    /// The steps behind the current one, oldest first.
    pub back: Vec<Step>,
    /// The steps ahead of the current one, nearest first.
    pub forward: Vec<Step>,
    pub gfm: bool,
    pub pandoc: bool,
    pub extra: bool,
    pub zoom: f64,
    /// Kept up to date while in use: rewritten on each move to another
    /// document, and with the reading position when doqup closes.
    pub track: bool,
    #[serde(flatten)]
    pub other: Map<String, Value>,
}

impl Default for Bookmark {
    fn default() -> Self {
        let flavor = Flavor::default();
        Bookmark {
            id: 0,
            current: Step::default(),
            back: Vec::new(),
            forward: Vec::new(),
            gfm: flavor.gfm,
            pandoc: flavor.pandoc,
            extra: flavor.extra,
            zoom: 1.0,
            track: false,
            other: Map::new(),
        }
    }
}

impl Bookmark {
    pub fn flavor(&self) -> Flavor {
        Flavor { gfm: self.gfm, pandoc: self.pandoc, extra: self.extra }
    }

    /// A zoom no window could use (damaged or hand edited) gives 1.
    pub fn zoom(&self) -> f64 {
        if self.zoom.is_finite() && self.zoom > 0.0 { self.zoom.clamp(0.3, 4.0) } else { 1.0 }
    }
}

/// A folder of bookmarks, and of other folders.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Folder {
    #[serde(default)]
    pub id: u64,
    /// Its name; the field that tells a folder from a bookmark.
    pub folder: String,
    #[serde(default)]
    pub items: Vec<Item>,
    #[serde(flatten)]
    pub other: Map<String, Value>,
}

/// An entry of the list: a bookmark or a folder.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Item {
    // Tried first: an entry with a "folder" name is a folder; anything else
    // is a bookmark.
    Folder(Folder),
    Bookmark(Bookmark),
}

impl Item {
    pub fn id(&self) -> u64 {
        match self {
            Item::Folder(f) => f.id,
            Item::Bookmark(b) => b.id,
        }
    }

    fn set_id(&mut self, id: u64) {
        match self {
            Item::Folder(f) => f.id = id,
            Item::Bookmark(b) => b.id = id,
        }
    }
}

/// Where `Bookmarks::move_item` puts an entry, next to another one.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Place {
    Before,
    After,
    /// At the end of a folder.
    Into,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Bookmarks {
    /// Bookmarks and folders, in menu order.
    pub bookmarks: Vec<Item>,
    #[serde(flatten)]
    pub other: Map<String, Value>,
}

/// Every bookmark in `items` and in the folders within it, in menu order.
fn walk<'a>(items: &'a [Item], out: &mut Vec<&'a Bookmark>) {
    for item in items {
        match item {
            Item::Folder(f) => walk(&f.items, out),
            Item::Bookmark(b) => out.push(b),
        }
    }
}

fn find_mut(items: &mut [Item], id: u64) -> Option<&mut Item> {
    for item in items {
        if item.id() == id {
            return Some(item);
        }
        if let Item::Folder(f) = item
            && let Some(found) = find_mut(&mut f.items, id)
        {
            return Some(found);
        }
    }
    None
}

fn find(items: &[Item], id: u64) -> Option<&Item> {
    for item in items {
        if item.id() == id {
            return Some(item);
        }
        if let Item::Folder(f) = item
            && let Some(found) = find(&f.items, id)
        {
            return Some(found);
        }
    }
    None
}

/// The list holding entry `id`, and its index there.
fn parent_of(items: &mut Vec<Item>, id: u64) -> Option<(&mut Vec<Item>, usize)> {
    if let Some(i) = items.iter().position(|item| item.id() == id) {
        return Some((items, i));
    }
    for item in items.iter_mut() {
        if let Item::Folder(f) = item
            && let Some(found) = parent_of(&mut f.items, id)
        {
            return Some(found);
        }
    }
    None
}

fn all_ids(items: &[Item], out: &mut Vec<u64>) {
    for item in items {
        out.push(item.id());
        if let Item::Folder(f) = item {
            all_ids(&f.items, out);
        }
    }
}

impl Bookmarks {
    pub fn path() -> Option<PathBuf> {
        Some(dirs::config_dir()?.join("doqup").join("bookmarks.json"))
    }

    /// Reads the bookmarks. No file yet gives none; a file that cannot be
    /// read or parsed is an error, so that it is not written over.
    pub fn load_from(path: &Path) -> Result<Bookmarks, String> {
        let bytes = match std::fs::read(path) {
            Ok(b) => b,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Bookmarks::default()),
            Err(e) => return Err(format!("cannot read {}: {e}", path.display())),
        };
        let mut b: Bookmarks =
            serde_json::from_slice(&bytes).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
        b.number();
        Ok(b)
    }

    /// Writes the bookmarks, replacing the file in one step so a crash cannot
    /// leave it half written.
    pub fn save_to(&self, path: &Path) -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let tmp = path.with_extension("json.tmp");
        let mut text = serde_json::to_vec_pretty(self).expect("bookmarks serialize");
        text.push(b'\n');
        std::fs::write(&tmp, text)?;
        std::fs::rename(&tmp, path)
    }

    fn next_id(&self) -> u64 {
        let mut ids = Vec::new();
        all_ids(&self.bookmarks, &mut ids);
        ids.into_iter().max().unwrap_or(0) + 1
    }

    /// Gives an id to each entry without one (added by hand) or with one
    /// already taken.
    fn number(&mut self) {
        fn go(items: &mut [Item], seen: &mut std::collections::HashSet<u64>, next: &mut u64) {
            for item in items {
                if item.id() == 0 || !seen.insert(item.id()) {
                    *next += 1;
                    item.set_id(*next);
                    seen.insert(*next);
                }
                if let Item::Folder(f) = item {
                    go(&mut f.items, seen, next);
                }
            }
        }
        let mut next = self.next_id() - 1;
        go(&mut self.bookmarks, &mut Default::default(), &mut next);
    }

    /// Every bookmark, folders' included, in menu order.
    pub fn all(&self) -> Vec<&Bookmark> {
        let mut out = Vec::new();
        walk(&self.bookmarks, &mut out);
        out
    }

    /// Adds a bookmark at the end of folder `folder`, or of the list if
    /// that is `None` or not a folder. Returns its id.
    pub fn add_to(&mut self, mut bookmark: Bookmark, folder: Option<u64>) -> u64 {
        let id = self.next_id();
        bookmark.id = id;
        match folder.and_then(|f| find_mut(&mut self.bookmarks, f)) {
            Some(Item::Folder(f)) => f.items.push(Item::Bookmark(bookmark)),
            _ => self.bookmarks.push(Item::Bookmark(bookmark)),
        }
        id
    }

    #[cfg(test)]
    pub fn add(&mut self, bookmark: Bookmark) -> u64 {
        self.add_to(bookmark, None)
    }

    /// Adds an empty folder at the end of folder `parent`, or of the list.
    pub fn add_folder(&mut self, name: &str, parent: Option<u64>) -> u64 {
        let id = self.next_id();
        let folder = Item::Folder(Folder { id, folder: name.to_string(), ..Default::default() });
        match parent.and_then(|p| find_mut(&mut self.bookmarks, p)) {
            Some(Item::Folder(f)) => f.items.push(folder),
            _ => self.bookmarks.push(folder),
        }
        id
    }

    /// Replaces bookmark `id` with `bookmark`, keeping its id, its place in
    /// the list and anything a newer doqup stored in it. False if there is
    /// no such bookmark.
    pub fn update(&mut self, id: u64, mut bookmark: Bookmark) -> bool {
        let Some(Item::Bookmark(old)) = find_mut(&mut self.bookmarks, id) else { return false };
        bookmark.id = id;
        for (k, v) in std::mem::take(&mut old.other) {
            bookmark.other.entry(k).or_insert(v);
        }
        *old = bookmark;
        true
    }

    pub fn get(&self, id: u64) -> Option<&Bookmark> {
        match find(&self.bookmarks, id)? {
            Item::Bookmark(b) => Some(b),
            Item::Folder(_) => None,
        }
    }

    pub fn get_mut(&mut self, id: u64) -> Option<&mut Bookmark> {
        match find_mut(&mut self.bookmarks, id)? {
            Item::Bookmark(b) => Some(b),
            Item::Folder(_) => None,
        }
    }

    pub fn folder_mut(&mut self, id: u64) -> Option<&mut Folder> {
        match find_mut(&mut self.bookmarks, id)? {
            Item::Folder(f) => Some(f),
            Item::Bookmark(_) => None,
        }
    }

    /// Takes bookmark `id` out of the list.
    pub fn delete(&mut self, id: u64) -> Option<Bookmark> {
        let (list, i) = parent_of(&mut self.bookmarks, id)?;
        if !matches!(list[i], Item::Bookmark(_)) {
            return None;
        }
        match list.remove(i) {
            Item::Bookmark(b) => Some(b),
            Item::Folder(_) => unreachable!(),
        }
    }

    /// Removes folder `id`, putting what it held in its place.
    pub fn remove_folder(&mut self, id: u64) -> bool {
        let Some((list, i)) = parent_of(&mut self.bookmarks, id) else { return false };
        if !matches!(list[i], Item::Folder(_)) {
            return false;
        }
        let Item::Folder(f) = list.remove(i) else { unreachable!() };
        list.splice(i..i, f.items);
        true
    }

    /// Moves entry `id` before or after entry `target`, or into folder
    /// `target` (`None`: the end of the list). False, and nothing moved, if
    /// either is missing, or a folder would go into itself.
    pub fn move_item(&mut self, id: u64, target: Option<u64>, place: Place) -> bool {
        if target == Some(id) {
            return false;
        }
        // A folder cannot go inside itself.
        if let (Some(Item::Folder(f)), Some(t)) = (find(&self.bookmarks, id), target)
            && find(&f.items, t).is_some()
        {
            return false;
        }
        match target.map(|t| find(&self.bookmarks, t)) {
            Some(None) => return false,
            Some(Some(Item::Bookmark(_))) if place == Place::Into => return false,
            _ => {}
        }
        let Some((list, i)) = parent_of(&mut self.bookmarks, id) else { return false };
        let item = list.remove(i);
        let Some(t) = target else {
            self.bookmarks.push(item);
            return true;
        };
        if place == Place::Into {
            let Some(Item::Folder(f)) = find_mut(&mut self.bookmarks, t) else { unreachable!() };
            f.items.push(item);
        } else {
            let (list, j) = parent_of(&mut self.bookmarks, t).expect("target is in the list");
            list.insert(if place == Place::After { j + 1 } else { j }, item);
        }
        true
    }

    /// The ids of bookmarks whose document is not there.
    pub fn missing(&self) -> Vec<u64> {
        self.all().into_iter().filter(|b| !b.current.file.is_file()).map(|b| b.id).collect()
    }

    /// Every folder, folders' own included, as (id, names from the top).
    pub fn folders(&self) -> Vec<(u64, Vec<String>)> {
        fn go(items: &[Item], path: &[String], out: &mut Vec<(u64, Vec<String>)>) {
            for item in items {
                if let Item::Folder(f) = item {
                    let mut p = path.to_vec();
                    p.push(f.folder.clone());
                    out.push((f.id, p.clone()));
                    go(&f.items, &p, out);
                }
            }
        }
        let mut out = Vec::new();
        go(&self.bookmarks, &[], &mut out);
        out
    }
}

/// A bookmark's name in the menus, in two parts: `fixed`, which says where
/// the file lives (`repo: `, `~/`, `~user/`, or nothing for a full path)
/// and is never cut, and `path`, which may be cut on the left.
#[derive(Debug, Clone, PartialEq)]
pub struct Label {
    pub fixed: String,
    pub path: String,
}

/// The home folders of the people on this computer: this user's first
/// (named `None`), then other users' with their names.
pub fn homes() -> Vec<(Option<String>, PathBuf)> {
    let mut homes = Vec::new();
    let Some(mine) = dirs::home_dir() else { return homes };
    homes.push((None, mine.clone()));
    let mut add = |name: String, dir: PathBuf| {
        if dir != mine && !homes.iter().any(|(_, d)| *d == dir) && dir.parent().is_some() {
            homes.push((Some(name), dir));
        }
    };
    #[cfg(unix)]
    if let Ok(passwd) = std::fs::read_to_string("/etc/passwd") {
        for line in passwd.lines() {
            let fields: Vec<&str> = line.split(':').collect();
            let [name, _, uid, _, _, dir, ..] = fields[..] else { continue };
            let uid: u32 = uid.parse().unwrap_or(0);
            // People, not system accounts (whose homes are such as /bin).
            if (name == "root" || (1000..60000).contains(&uid)) && dir.starts_with('/') && dir != "/" {
                add(name.to_string(), PathBuf::from(dir));
            }
        }
    }
    // Other folders beside this user's home are other users' homes
    // (/home, /Users, C:\Users), named as the folder is.
    if let Some(parent) = mine.parent()
        && let Ok(entries) = std::fs::read_dir(parent)
    {
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            let shared = ["Public", "Default", "Default User", "All Users", "Shared", "lost+found"];
            if !name.starts_with('.') && !shared.contains(&name.as_str()) && e.path().is_dir() {
                add(name, e.path());
            }
        }
    }
    homes
}

/// The folder at the top of the git repository holding `file`, if any.
fn git_top(file: &Path) -> Option<&Path> {
    file.ancestors().skip(1).find(|dir| dir.join(".git").exists())
}

fn rest(path: &Path, base: &Path) -> String {
    path.strip_prefix(base).map(|r| r.display().to_string()).unwrap_or_else(|_| path.display().to_string())
}

/// Names `file`: by its git repository, if it is in one; otherwise from
/// the home folder it is in; otherwise by its full path.
pub fn label(file: &Path, homes: &[(Option<String>, PathBuf)]) -> Label {
    let sep = std::path::MAIN_SEPARATOR;
    if let Some(top) = git_top(file) {
        let name = top.file_name().map(|n| n.to_string_lossy().into_owned());
        let name = name.unwrap_or_else(|| top.display().to_string());
        return Label { fixed: format!("{name}: "), path: rest(file, top) };
    }
    // The deepest home that holds it, so a home inside another wins.
    let home = homes
        .iter()
        .filter(|(_, dir)| file.starts_with(dir) && file != dir)
        .max_by_key(|(_, dir)| dir.components().count());
    if let Some((user, dir)) = home {
        let user = user.as_deref().unwrap_or("");
        return Label { fixed: format!("~{user}{sep}"), path: rest(file, dir) };
    }
    Label { fixed: String::new(), path: file.display().to_string() }
}

/// The label as a single line no wider than `max`, as `width` measures
/// text: the path loses characters on the left, marked by "...".
pub fn fit(label: &Label, max: f64, width: impl Fn(&str) -> f64) -> String {
    let whole = format!("{}{}", label.fixed, label.path);
    if width(&whole) <= max {
        return whole;
    }
    let chars: Vec<char> = label.path.chars().collect();
    let cut = |keep: usize| format!("{}...{}", label.fixed, chars[chars.len() - keep..].iter().collect::<String>());
    // The most characters of the path's end that still fit.
    let (mut lo, mut hi) = (0, chars.len());
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        if width(&cut(mid)) <= max { lo = mid } else { hi = mid - 1 }
    }
    cut(lo)
}

/// `name` as a single line no wider than `max`, as `width` measures text,
/// cut on the right with "..." if need be.
pub fn fit_end(name: &str, max: f64, width: impl Fn(&str) -> f64) -> String {
    let name: String = name.split_whitespace().collect::<Vec<_>>().join(" ");
    if width(&name) <= max {
        return name;
    }
    let chars: Vec<char> = name.chars().collect();
    let cut = |keep: usize| format!("{}...", chars[..keep].iter().collect::<String>().trim_end());
    let (mut lo, mut hi) = (0, chars.len());
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        if width(&cut(mid)) <= max { lo = mid } else { hi = mid - 1 }
    }
    cut(lo)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_path(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("doqup-test-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir.join("sub").join("bookmarks.json")
    }

    fn step(file: &str, y: f64) -> Step {
        Step {
            file: file.into(),
            label: file.into(),
            scroll: Position { y, ..Default::default() },
            ..Default::default()
        }
    }

    #[test]
    fn round_trip() {
        let path = temp_path("bm-round-trip");
        let mut b = Bookmarks::default();
        b.add(Bookmark {
            current: step("/a/b.md", 120.5),
            back: vec![step("/a/x.md", 3.0)],
            forward: vec![step("/a/y.md", 0.0)],
            gfm: false,
            zoom: 1.21,
            ..Default::default()
        });
        b.save_to(&path).unwrap();
        assert_eq!(Bookmarks::load_from(&path).unwrap(), b);
        let _ = std::fs::remove_dir_all(path.parent().unwrap().parent().unwrap());
    }

    #[test]
    fn missing_file_is_empty_and_damaged_file_is_an_error() {
        let path = temp_path("bm-damaged");
        assert_eq!(Bookmarks::load_from(&path).unwrap(), Bookmarks::default());
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, b"{ not json").unwrap();
        assert!(Bookmarks::load_from(&path).is_err());
        let _ = std::fs::remove_dir_all(path.parent().unwrap().parent().unwrap());
    }

    #[test]
    fn old_bookmarks_load_and_new_fields_are_kept() {
        // Written before checkboxes, zoom and history were kept, plus a
        // field from some later version.
        let text = r#"{"bookmarks": [{"current": {"file": "/a.md", "scroll": {"y": 50}},
                       "sidebar": {"open": true}}], "sort": "name"}"#;
        let path = temp_path("bm-old");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, text).unwrap();
        let mut b = Bookmarks::load_from(&path).unwrap();
        let bm = b.all()[0];
        assert_eq!(bm.id, 1);
        assert_eq!(bm.current.scroll.y, 50.0);
        assert_eq!(bm.flavor(), Flavor::default());
        assert_eq!(bm.zoom(), 1.0);
        assert!(bm.back.is_empty());
        assert!(!bm.track);
        // Updating it from this version keeps the later version's fields.
        b.update(1, Bookmark { current: step("/b.md", 7.0), ..Default::default() });
        b.save_to(&path).unwrap();
        let saved: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!(saved["sort"], "name");
        assert_eq!(saved["bookmarks"][0]["sidebar"]["open"], true);
        assert_eq!(saved["bookmarks"][0]["current"]["file"], "/b.md");
        let _ = std::fs::remove_dir_all(path.parent().unwrap().parent().unwrap());
    }

    #[test]
    fn add_update_delete() {
        let mut b = Bookmarks::default();
        let one = b.add(Bookmark { current: step("/1.md", 0.0), ..Default::default() });
        let two = b.add(Bookmark { current: step("/2.md", 0.0), ..Default::default() });
        assert_ne!(one, two);
        assert!(b.update(one, Bookmark { current: step("/3.md", 0.0), ..Default::default() }));
        assert!(!b.update(99, Bookmark::default()));
        let files: Vec<_> = b.all().iter().map(|b| b.current.file.clone()).collect();
        assert_eq!(files, [PathBuf::from("/3.md"), PathBuf::from("/2.md")]);
        assert_eq!(b.get(one).unwrap().id, one);
        assert_eq!(b.delete(one).unwrap().current.file, PathBuf::from("/3.md"));
        assert!(b.delete(one).is_none());
        // A new one never takes an id still in use.
        assert!(b.add(Bookmark::default()) > two);
    }

    #[test]
    fn hand_added_bookmarks_get_unique_ids() {
        let mut b: Bookmarks = serde_json::from_str(r#"{"bookmarks": [{"id": 4}, {}, {"id": 4}]}"#).unwrap();
        b.number();
        let ids: Vec<u64> = b.bookmarks.iter().map(Item::id).collect();
        assert_eq!(ids, [4, 5, 6]);
    }

    /// The menu order of the tree, folders as `[name: ...]`.
    fn shape(items: &[Item]) -> String {
        let parts: Vec<String> = items
            .iter()
            .map(|item| match item {
                Item::Folder(f) => format!("[{}: {}]", f.folder, shape(&f.items)),
                Item::Bookmark(b) => b.current.file.display().to_string(),
            })
            .collect();
        parts.join(" ")
    }

    #[test]
    fn folders_load_and_hold_bookmarks() {
        let text = r#"{"bookmarks": [
            {"current": {"file": "a"}},
            {"folder": "Work", "items": [{"current": {"file": "b"}}, {"folder": "Old", "items": []}]},
            {"current": {"file": "c"}, "id": 9}]}"#;
        let mut b: Bookmarks = serde_json::from_str(text).unwrap();
        b.number();
        assert_eq!(shape(&b.bookmarks), "a [Work: b [Old: ]] c");
        let mut ids = Vec::new();
        all_ids(&b.bookmarks, &mut ids);
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), 5, "every entry has its own id");
        assert_eq!(b.all().len(), 3);
        let work = b.folders()[0].0;
        let d = b.add_to(Bookmark { current: step("d", 0.0), ..Default::default() }, Some(work));
        assert_eq!(shape(&b.bookmarks), "a [Work: b [Old: ] d] c");
        assert_eq!(b.folders()[1].1, ["Work", "Old"]);
        assert_eq!(b.get(d).unwrap().current.file, PathBuf::from("d"));
        assert!(b.get(work).is_none(), "a folder is not a bookmark");
        // Written and read again, it is the same.
        let again: Bookmarks = serde_json::from_str(&serde_json::to_string(&b).unwrap()).unwrap();
        assert_eq!(again, b);
    }

    #[test]
    fn moving_in_and_out_of_folders() {
        let mut b = Bookmarks::default();
        let a = b.add(Bookmark { current: step("a", 0.0), ..Default::default() });
        let f = b.add_folder("F", None);
        let g = b.add_folder("G", Some(f));
        let c = b.add(Bookmark { current: step("c", 0.0), ..Default::default() });
        assert_eq!(shape(&b.bookmarks), "a [F: [G: ]] c");
        assert!(b.move_item(a, Some(f), Place::Into));
        assert_eq!(shape(&b.bookmarks), "[F: [G: ] a] c");
        assert!(b.move_item(c, Some(a), Place::Before));
        assert_eq!(shape(&b.bookmarks), "[F: [G: ] c a]");
        assert!(b.move_item(a, Some(f), Place::Before));
        assert_eq!(shape(&b.bookmarks), "a [F: [G: ] c]");
        assert!(b.move_item(c, None, Place::Into));
        assert_eq!(shape(&b.bookmarks), "a [F: [G: ]] c");
        // Not into itself or its own folders, not into a bookmark.
        assert!(!b.move_item(f, Some(g), Place::Into));
        assert!(!b.move_item(f, Some(f), Place::Into));
        assert!(!b.move_item(c, Some(a), Place::Into));
        assert!(!b.move_item(c, Some(99), Place::After));
        assert_eq!(shape(&b.bookmarks), "a [F: [G: ]] c");
        // Removing a folder leaves what it held in its place.
        b.move_item(c, Some(g), Place::Into);
        assert!(b.remove_folder(f));
        assert_eq!(shape(&b.bookmarks), "a [G: c]");
        assert!(!b.remove_folder(a));
        assert_eq!(b.delete(c).unwrap().id, c);
        assert_eq!(shape(&b.bookmarks), "a [G: ]");
    }

    #[test]
    fn missing_documents_are_found_in_folders() {
        let here = std::env::current_dir().unwrap().join("Cargo.toml");
        let mut b = Bookmarks::default();
        b.add(Bookmark { current: Step { file: here, ..Default::default() }, ..Default::default() });
        let f = b.add_folder("F", None);
        let gone = b.add_to(Bookmark { current: step("/no/such/file.md", 0.0), ..Default::default() }, Some(f));
        assert_eq!(b.missing(), [gone]);
    }

    #[test]
    fn bad_zoom_gives_one() {
        for z in [f64::NAN, -2.0, 0.0] {
            assert_eq!(Bookmark { zoom: z, ..Default::default() }.zoom(), 1.0);
        }
        assert_eq!(Bookmark { zoom: 50.0, ..Default::default() }.zoom(), 4.0);
    }

    #[cfg(unix)]
    #[test]
    fn labels() {
        let root = std::env::temp_dir().join(format!("doqup-test-{}-labels", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let repo = root.join("home/me/code/proj");
        std::fs::create_dir_all(repo.join(".git")).unwrap();
        std::fs::create_dir_all(repo.join("docs")).unwrap();
        let homes = vec![(None, root.join("home/me")), (Some("ann".to_string()), root.join("home/ann"))];
        let l = |p: &str| {
            let l = label(&root.join(p), &homes);
            format!("{}{}", l.fixed, l.path)
        };
        assert_eq!(l("home/me/code/proj/docs/a.md"), "proj: docs/a.md");
        assert_eq!(l("home/me/notes/b.md"), "~/notes/b.md");
        assert_eq!(l("home/ann/c.md"), "~ann/c.md");
        assert_eq!(l("srv/d.md"), root.join("srv/d.md").display().to_string());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn fit_end_cuts_names_on_the_right() {
        let w = |s: &str| s.chars().count() as f64;
        assert_eq!(fit_end("Work  notes", 20.0, w), "Work notes");
        assert_eq!(fit_end("A very long folder name", 10.0, w), "A very...");
    }

    #[test]
    fn fit_cuts_the_path_on_the_left() {
        let w = |s: &str| s.chars().count() as f64;
        let label = Label { fixed: "proj: ".into(), path: "docs/guide/intro.md".into() };
        assert_eq!(fit(&label, 100.0, w), "proj: docs/guide/intro.md");
        assert_eq!(fit(&label, 20.0, w), "proj: ...de/intro.md");
        assert_eq!(fit(&label, 20.0, w).chars().count(), 20);
        // No room at all: the fixed part and the mark stay.
        assert_eq!(fit(&label, 3.0, w), "proj: ...");
        let full = Label { fixed: String::new(), path: "/srv/www/site/page.md".into() };
        assert_eq!(fit(&full, 12.0, w), "...e/page.md");
    }
}
