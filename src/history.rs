//! Back and forward history of the documents and `#targets` viewed since
//! launch.
//!
//! doqup keeps this itself rather than using the web view's history, which
//! sees neither documents shown in the same page nor the scroll position
//! each step was left at.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// How many steps are kept; older ones are dropped.
const LIMIT: usize = 200;

/// Where a view is scrolled to. `y` is exact while the text keeps its
/// width; once the window or zoom changes the text flows differently, and
/// the place is found again from the block at the top of the view (by its
/// `heading` and `after`, else `block`, counting the document's top level
/// blocks from 0) and how far down it was (`offset`, as a share of its
/// height).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Position {
    pub y: f64,
    /// The width of the text, in CSS pixels, when `y` was taken.
    pub width: Option<f64>,
    pub block: Option<usize>,
    pub offset: f64,
    /// The id of the nearest heading above `block`, and how many top level
    /// blocks below the heading's own `block` is. This finds the place
    /// again even after text above the heading has changed; it is also
    /// how a position is set by hand (with no `width`).
    pub heading: Option<String>,
    pub after: usize,
}

impl Position {
    pub fn top() -> Position {
        Position::default()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    /// Unique for the session. The page tags its scroll reports with it, so
    /// a report arriving late still updates the step it belongs to.
    pub id: u64,
    pub path: PathBuf,
    /// The `#target` the step went to, if any.
    pub anchor: Option<String>,
    /// What the history menus show.
    pub label: String,
    /// Where the view was last scrolled to on this step.
    pub scroll: Position,
}

#[derive(Debug, Default)]
pub struct History {
    entries: Vec<Entry>,
    index: usize,
    next_id: u64,
}

impl History {
    pub fn current(&self) -> Option<&Entry> {
        self.entries.get(self.index)
    }

    /// Adds a step after the current one, dropping any forward steps, as a
    /// browser does. Returns the new step's id.
    pub fn visit(&mut self, path: PathBuf, anchor: Option<String>, label: String) -> u64 {
        if !self.entries.is_empty() {
            self.entries.truncate(self.index + 1);
        }
        self.next_id += 1;
        let id = self.next_id;
        self.entries.push(Entry { id, path, anchor, label, scroll: Position::top() });
        if self.entries.len() > LIMIT {
            self.entries.remove(0);
        }
        self.index = self.entries.len() - 1;
        id
    }

    pub fn can_go_back(&self) -> bool {
        !self.entries.is_empty() && self.index > 0
    }

    #[cfg(test)]
    pub fn can_go_forward(&self) -> bool {
        self.index + 1 < self.entries.len()
    }

    /// Moves to step `index`, returning it, or `None` if there is no such
    /// step or it is the current one.
    pub fn go_to(&mut self, index: usize) -> Option<&Entry> {
        if index >= self.entries.len() || index == self.index {
            return None;
        }
        self.index = index;
        self.entries.get(index)
    }

    pub fn back(&mut self) -> Option<&Entry> {
        if !self.can_go_back() {
            return None;
        }
        self.go_to(self.index - 1)
    }

    pub fn forward(&mut self) -> Option<&Entry> {
        self.go_to(self.index + 1)
    }

    /// Puts `steps` in place of the whole history, with step `index` the
    /// current one; each gets a new id. Returns the current step's id.
    pub fn replace(&mut self, steps: Vec<(PathBuf, Option<String>, String, Position)>, index: usize) -> Option<u64> {
        self.entries = steps
            .into_iter()
            .map(|(path, anchor, label, scroll)| {
                self.next_id += 1;
                Entry { id: self.next_id, path, anchor, label, scroll }
            })
            .collect();
        if self.entries.len() > LIMIT {
            let extra = self.entries.len() - LIMIT;
            self.entries.drain(..extra.min(index));
            self.entries.truncate(LIMIT);
            self.index = index - extra.min(index);
        } else {
            self.index = index;
        }
        self.index = self.index.min(self.entries.len().saturating_sub(1));
        self.current().map(|e| e.id)
    }

    /// Every step, oldest first, and the index of the current one.
    pub fn steps(&self) -> (&[Entry], usize) {
        (&self.entries, self.index)
    }

    /// Records the scroll position of the step with this id.
    pub fn set_scroll(&mut self, id: u64, scroll: Position) {
        if let Some(e) = self.entries.iter_mut().find(|e| e.id == id) {
            e.scroll = scroll;
        }
    }

    pub fn set_label(&mut self, id: u64, label: String) {
        if let Some(e) = self.entries.iter_mut().find(|e| e.id == id) {
            e.label = label;
        }
    }

    /// The steps behind the current one, nearest first, with their indexes.
    pub fn back_list(&self) -> Vec<(usize, &Entry)> {
        self.entries.iter().enumerate().take(self.index).rev().collect()
    }

    /// The steps ahead of the current one, nearest first, with their indexes.
    pub fn forward_list(&self) -> Vec<(usize, &Entry)> {
        self.entries.iter().enumerate().skip(self.index + 1).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn h(steps: &[&str]) -> History {
        let mut h = History::default();
        for s in steps {
            h.visit(PathBuf::from(s), None, s.to_string());
        }
        h
    }

    fn labels(list: Vec<(usize, &Entry)>) -> Vec<String> {
        list.into_iter().map(|(_, e)| e.label.clone()).collect()
    }

    #[test]
    fn empty_history_goes_nowhere() {
        let mut h = History::default();
        assert!(h.current().is_none());
        assert!(!h.can_go_back() && !h.can_go_forward());
        assert!(h.back().is_none() && h.forward().is_none());
        assert!(h.back_list().is_empty() && h.forward_list().is_empty());
    }

    #[test]
    fn back_and_forward() {
        let mut h = h(&["a", "b", "c"]);
        assert!(h.can_go_back() && !h.can_go_forward());
        assert_eq!(h.back().unwrap().label, "b");
        assert_eq!(h.back().unwrap().label, "a");
        assert!(h.back().is_none());
        assert!(!h.can_go_back() && h.can_go_forward());
        assert_eq!(h.forward().unwrap().label, "b");
        assert_eq!(labels(h.back_list()), ["a"]);
        assert_eq!(labels(h.forward_list()), ["c"]);
    }

    #[test]
    fn lists_are_nearest_first() {
        let mut h = h(&["a", "b", "c", "d", "e"]);
        h.go_to(2);
        assert_eq!(labels(h.back_list()), ["b", "a"]);
        assert_eq!(labels(h.forward_list()), ["d", "e"]);
        assert_eq!(h.back_list()[0].0, 1);
        assert_eq!(h.forward_list()[1].0, 4);
    }

    #[test]
    fn visiting_drops_forward_steps() {
        let mut h = h(&["a", "b", "c"]);
        h.back();
        h.back();
        h.visit(PathBuf::from("x"), None, "x".into());
        assert_eq!(labels(h.back_list()), ["a"]);
        assert!(h.forward_list().is_empty());
        assert_eq!(h.current().unwrap().label, "x");
    }

    #[test]
    fn go_to_current_or_missing_is_none() {
        let mut h = h(&["a", "b"]);
        assert!(h.go_to(1).is_none());
        assert!(h.go_to(7).is_none());
        assert_eq!(h.go_to(0).unwrap().label, "a");
    }

    #[test]
    fn scroll_is_kept_per_step_even_when_reported_late() {
        let mut h = h(&["a"]);
        let a = h.current().unwrap().id;
        let b = h.visit(PathBuf::from("b"), None, "b".into());
        // A report for `a` that arrives after the move to `b`.
        let at = |y| Position { y, ..Position::top() };
        h.set_scroll(a, at(1200.0));
        h.set_scroll(b, at(40.0));
        assert_eq!(h.current().unwrap().scroll.y, 40.0);
        assert_eq!(h.back().unwrap().scroll.y, 1200.0);
    }

    #[test]
    fn replace_puts_a_whole_history_in_place() {
        let mut h = h(&["a", "b"]);
        let old = h.current().unwrap().id;
        let step = |s: &str| (PathBuf::from(s), None, s.to_string(), Position::top());
        let id = h.replace(vec![step("x"), step("y"), step("z")], 1).unwrap();
        assert_eq!(h.current().unwrap().label, "y");
        assert_ne!(id, old);
        assert_eq!(labels(h.back_list()), ["x"]);
        assert_eq!(labels(h.forward_list()), ["z"]);
        // Too long: the steps furthest from the current one go.
        let many: Vec<_> = (0..LIMIT + 10).map(|i| step(&i.to_string())).collect();
        h.replace(many, LIMIT + 5);
        assert_eq!(h.current().unwrap().label, (LIMIT + 5).to_string());
        assert_eq!(h.steps().0.len(), LIMIT);
    }

    #[test]
    fn history_is_bounded() {
        let mut h = History::default();
        for i in 0..(LIMIT + 50) {
            h.visit(PathBuf::from(i.to_string()), None, i.to_string());
        }
        assert_eq!(h.back_list().len(), LIMIT - 1);
        assert_eq!(h.current().unwrap().label, (LIMIT + 49).to_string());
    }
}
