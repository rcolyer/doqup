//! Clickable links for the PDFs WebKitGTK prints, which have none.
//!
//! Before printing, `pdfLinks` in app.js paints each link of the document
//! in a colour of its own, rgb(253, n >> 8, n & 255), and puts a dot of its
//! own where each link within the document leads. Here those fills are
//! found in the PDF, taken out, and made link annotations: a link to an
//! address, or to the page and height its dot was printed at.

use std::collections::HashMap;
use std::path::Path;

use lopdf::content::{Content, Operation};
use lopdf::{Dictionary, Document, Object, ObjectId};
use serde::Deserialize;

/// The document's links, as `pdfLinks` in app.js gives them.
#[derive(Debug, Default, Deserialize)]
pub struct Links {
    pub links: Vec<Link>,
}

/// Where a link leads: an address, or one of the places in the document.
#[derive(Debug, Deserialize)]
pub struct Link {
    pub uri: Option<String>,
    pub place: Option<usize>,
}

/// The red of every mark, out of 255.
const MARK_RED: f32 = 253.0;

/// Forms within forms are followed this deep.
const MAX_DEPTH: usize = 8;

/// A rectangle on a page, in the page's own coordinates (from the bottom).
#[derive(Clone, Copy, Debug, PartialEq)]
struct Rect {
    left: f32,
    bottom: f32,
    right: f32,
    top: f32,
}

/// A transformation matrix: [a b c d e f].
type Matrix = [f32; 6];

const IDENTITY: Matrix = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];

/// `m` then `n`.
fn multiply(m: &Matrix, n: &Matrix) -> Matrix {
    [
        m[0] * n[0] + m[1] * n[2],
        m[0] * n[1] + m[1] * n[3],
        m[2] * n[0] + m[3] * n[2],
        m[2] * n[1] + m[3] * n[3],
        m[4] * n[0] + m[5] * n[2] + n[4],
        m[4] * n[1] + m[5] * n[3] + n[5],
    ]
}

fn transform(m: &Matrix, x: f32, y: f32) -> (f32, f32) {
    (m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5])
}

/// The rectangle covering `x y w h re` once transformed by `m`.
fn bounds(m: &Matrix, [x, y, w, h]: [f32; 4]) -> Rect {
    let corners = [transform(m, x, y), transform(m, x + w, y), transform(m, x, y + h), transform(m, x + w, y + h)];
    let xs = corners.map(|c| c.0);
    let ys = corners.map(|c| c.1);
    Rect {
        left: xs.into_iter().fold(f32::INFINITY, f32::min),
        bottom: ys.into_iter().fold(f32::INFINITY, f32::min),
        right: xs.into_iter().fold(f32::NEG_INFINITY, f32::max),
        top: ys.into_iter().fold(f32::NEG_INFINITY, f32::max),
    }
}

/// The number a fill colour marks, if it is a mark's.
fn mark_number(rgb: [f32; 3]) -> Option<u32> {
    let [r, g, b] = rgb.map(|c| (c * 255.0).round());
    let n = (g as u32) << 8 | b as u32;
    (r == MARK_RED && n > 0).then_some(n)
}

fn numbers<const N: usize>(operands: &[Object]) -> Option<[f32; N]> {
    let values: Vec<f32> = operands.iter().map(|o| o.as_float().ok()).collect::<Option<_>>()?;
    values.try_into().ok()
}

/// What one content stream holds of the marks.
#[derive(Debug, Default)]
struct Scan {
    /// The stream without its marks.
    operations: Vec<Operation>,
    /// Each mark's number and where it was drawn.
    marks: Vec<(u32, Rect)>,
    /// The forms the stream draws, by name, with the matrix they are drawn in.
    forms: Vec<(Vec<u8>, Matrix)>,
}

/// Finds the marks a content stream draws, in `ctm`, and takes them out.
fn scan(operations: Vec<Operation>, ctm: Matrix) -> Scan {
    let mut scan = Scan::default();
    let mut stack = Vec::new();
    let mut state = (ctm, None::<[f32; 3]>);
    // The current path: its rectangles, and whether it has anything else.
    let mut rects: Vec<(usize, [f32; 4])> = Vec::new();
    let mut other = false;
    let mut drop = vec![false; operations.len()];
    for (i, op) in operations.iter().enumerate() {
        match op.operator.as_str() {
            "q" => stack.push(state),
            "Q" => state = stack.pop().unwrap_or(state),
            "cm" => {
                if let Some(m) = numbers::<6>(&op.operands) {
                    state.0 = multiply(&m, &state.0);
                }
            }
            "rg" => state.1 = numbers::<3>(&op.operands),
            "g" | "k" | "cs" | "sc" | "scn" => state.1 = None,
            "re" => match numbers::<4>(&op.operands) {
                Some(r) => rects.push((i, r)),
                None => other = true,
            },
            "m" | "l" | "c" | "v" | "y" | "h" => other = true,
            "f" | "F" | "f*" => {
                if let Some(n) = state.1.and_then(mark_number).filter(|_| !other && !rects.is_empty()) {
                    for (at, r) in &rects {
                        scan.marks.push((n, bounds(&state.0, *r)));
                        drop[*at] = true;
                    }
                    drop[i] = true;
                }
                rects.clear();
                other = false;
            }
            "n" | "S" | "s" | "B" | "B*" | "b" | "b*" => {
                rects.clear();
                other = false;
            }
            "Do" => {
                if let Some(Ok(name)) = op.operands.first().map(Object::as_name) {
                    scan.forms.push((name.to_vec(), state.0));
                }
            }
            _ => {}
        }
    }
    scan.operations = operations.into_iter().zip(drop).filter(|(_, d)| !d).map(|(op, _)| op).collect();
    scan
}

/// The forms among `resources`' XObjects, by name.
fn forms_of(doc: &Document, resources: &[&Dictionary]) -> HashMap<Vec<u8>, ObjectId> {
    let mut forms = HashMap::new();
    for res in resources {
        let Ok(xobjects) = res.get(b"XObject").and_then(|x| doc.dereference(x)).and_then(|(_, x)| x.as_dict()) else {
            continue;
        };
        for (name, object) in xobjects {
            let Ok(id) = object.as_reference() else { continue };
            let is_form = doc
                .get_object(id)
                .and_then(Object::as_stream)
                .is_ok_and(|s| s.dict.get(b"Subtype").and_then(Object::as_name).is_ok_and(|n| n == b"Form"));
            if is_form {
                forms.entry(name.clone()).or_insert(id);
            }
        }
    }
    forms
}

/// Takes the marks out of a form drawn in `ctm`, and out of the forms it
/// draws in turn, adding them to `marks` for `page`.
fn scan_form(
    doc: &mut Document,
    id: ObjectId,
    ctm: Matrix,
    page: ObjectId,
    marks: &mut Vec<(u32, ObjectId, Rect)>,
    depth: usize,
) -> Result<(), String> {
    if depth > MAX_DEPTH {
        return Ok(());
    }
    let stream = doc.get_object(id).and_then(Object::as_stream).map_err(|e| e.to_string())?;
    let matrix = stream.dict.get(b"Matrix").ok().and_then(|m| m.as_array().ok()).and_then(|a| numbers::<6>(a));
    let ctm = multiply(&matrix.unwrap_or(IDENTITY), &ctm);
    let content = stream.decompressed_content().unwrap_or_else(|_| stream.content.clone());
    let own =
        stream.dict.get(b"Resources").ok().and_then(|r| doc.dereference(r).ok()).and_then(|(_, r)| r.as_dict().ok());
    let forms = forms_of(doc, &own.into_iter().collect::<Vec<_>>());
    let found = scan(Content::decode(&content).map_err(|e| e.to_string())?.operations, ctm);
    if !found.marks.is_empty() {
        let encoded = Content { operations: found.operations }.encode().map_err(|e| e.to_string())?;
        let stream = doc.get_object_mut(id).and_then(Object::as_stream_mut).map_err(|e| e.to_string())?;
        stream.set_plain_content(encoded);
        let _ = stream.compress();
    }
    marks.extend(found.marks.into_iter().map(|(n, r)| (n, page, r)));
    for (name, ctm) in found.forms {
        if let Some(&form) = forms.get(&name) {
            scan_form(doc, form, ctm, page, marks, depth + 1)?;
        }
    }
    Ok(())
}

/// Takes every mark out of the document: each one's number, page and place.
fn take_marks(doc: &mut Document) -> Result<Vec<(u32, ObjectId, Rect)>, String> {
    let mut marks = Vec::new();
    for page in doc.get_pages().into_values() {
        let content = doc.get_page_content(page);
        let operations = Content::decode(&content).map_err(|e| e.to_string())?.operations;
        let (own, inherited) = doc.get_page_resources(page).map_err(|e| e.to_string())?;
        let mut resources: Vec<&Dictionary> = own.into_iter().collect();
        resources.extend(inherited.iter().filter_map(|id| doc.get_dictionary(*id).ok()));
        let forms = forms_of(doc, &resources);
        let found = scan(operations, IDENTITY);
        if !found.marks.is_empty() {
            let encoded = Content { operations: found.operations }.encode().map_err(|e| e.to_string())?;
            doc.change_page_content(page, encoded).map_err(|e| e.to_string())?;
        }
        marks.extend(found.marks.into_iter().map(|(n, r)| (n, page, r)));
        for (name, ctm) in found.forms {
            if let Some(&form) = forms.get(&name) {
                scan_form(doc, form, ctm, page, &mut marks, 0)?;
            }
        }
    }
    Ok(marks)
}

/// Gives the link annotation its target: an address or a place.
fn action(link: &Link, places: &HashMap<usize, (ObjectId, Rect)>) -> Option<(&'static [u8], Object)> {
    if let Some(uri) = &link.uri {
        let mut action = Dictionary::new();
        action.set("Type", Object::Name(b"Action".to_vec()));
        action.set("S", Object::Name(b"URI".to_vec()));
        action.set("URI", Object::string_literal(uri.as_bytes().to_vec()));
        return Some((b"A", Object::Dictionary(action)));
    }
    let (page, at) = places.get(&link.place?)?;
    // A little above the place, so it does not start at the page's edge.
    let dest = vec![
        Object::Reference(*page),
        Object::Name(b"XYZ".to_vec()),
        Object::Real(at.left.into()),
        Object::Real((at.top + 6.0).into()),
        Object::Null,
    ];
    Some((b"Dest", Object::Array(dest)))
}

/// Makes the marks in the PDF at `path` its links.
pub fn add(path: &Path, links: &Links) -> Result<(), String> {
    let mut doc = Document::load(path).map_err(|e| format!("cannot read it back for its links: {e}"))?;
    let marks = take_marks(&mut doc)?;
    if marks.is_empty() {
        return Ok(());
    }
    let count = links.links.len() as u32;
    let mut places = HashMap::new();
    for (n, page, rect) in &marks {
        if *n > count {
            places.entry((*n - count - 1) as usize).or_insert((*page, *rect));
        }
    }
    let mut annots: HashMap<ObjectId, Vec<Object>> = HashMap::new();
    for (n, page, rect) in &marks {
        let Some(link) = (*n as usize).checked_sub(1).and_then(|i| links.links.get(i)) else { continue };
        let Some((key, target)) = action(link, &places) else { continue };
        let mut annot = Dictionary::new();
        annot.set("Type", Object::Name(b"Annot".to_vec()));
        annot.set("Subtype", Object::Name(b"Link".to_vec()));
        let r = [rect.left, rect.bottom, rect.right, rect.top].map(|v| Object::Real(v.into()));
        annot.set("Rect", Object::Array(r.to_vec()));
        annot.set("Border", Object::Array(vec![0.into(), 0.into(), 0.into()]));
        annot.set(key, target);
        let id = doc.add_object(annot);
        annots.entry(*page).or_default().push(Object::Reference(id));
    }
    for (page, mut list) in annots {
        let existing = match doc.get_dictionary(page).and_then(|p| p.get(b"Annots")) {
            Ok(Object::Array(a)) => a.clone(),
            Ok(Object::Reference(id)) => doc.get_object(*id).and_then(Object::as_array).cloned().unwrap_or_default(),
            _ => Vec::new(),
        };
        list.splice(0..0, existing);
        doc.get_dictionary_mut(page).map_err(|e| e.to_string())?.set("Annots", Object::Array(list));
    }
    doc.save(path).map_err(|e| format!("cannot write its links: {e}"))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ops(content: &str) -> Vec<Operation> {
        Content::decode(content.as_bytes()).unwrap().operations
    }

    fn text(operations: Vec<Operation>) -> String {
        String::from_utf8(Content { operations }.encode().unwrap()).unwrap()
    }

    #[test]
    fn marks_are_found_where_they_are_drawn_and_taken_out() {
        // As Skia draws: the page flipped, then a scale and an offset.
        let found = scan(
            ops("1 0 0 -1 0 792 cm q .5 0 0 .5 40 50 cm .9922 0 .0078 rg 202 85 32 20 re f Q \
                 q 0 0 0 rg 0 0 10 10 re f Q"),
            IDENTITY,
        );
        assert_eq!(found.marks.len(), 1);
        let (n, r) = found.marks[0];
        assert_eq!(n, 2);
        let close = |a: f32, b: f32| (a - b).abs() < 0.01;
        assert!(close(r.left, 141.0) && close(r.right, 157.0), "{r:?}");
        assert!(close(r.top, 792.0 - 92.5) && close(r.bottom, 792.0 - 102.5), "{r:?}");
        let left = text(found.operations);
        assert!(!left.contains("202 85 32 20 re"), "{left}");
        assert!(left.contains("0 0 10 10 re"), "{left}");
    }

    #[test]
    fn large_numbers_and_other_fills() {
        assert_eq!(mark_number([0.9922, 0.0039, 0.0]), Some(256));
        assert_eq!(mark_number([0.9922, 1.0, 1.0]), Some(65535));
        assert_eq!(mark_number([0.9922, 0.0, 0.0]), None);
        assert_eq!(mark_number([0.9882, 0.0, 0.0078]), None);
        // A shape that is not only rectangles is no mark.
        let found = scan(ops(".9922 0 .0078 rg 0 0 m 5 5 l 0 0 4 4 re f"), IDENTITY);
        assert!(found.marks.is_empty());
    }

    #[test]
    fn forms_are_noted_with_their_matrix() {
        let found = scan(ops("q 2 0 0 2 0 0 cm /X4 Do Q /X5 Do"), IDENTITY);
        assert_eq!(found.forms, vec![(b"X4".to_vec(), [2.0, 0.0, 0.0, 2.0, 0.0, 0.0]), (b"X5".to_vec(), IDENTITY)]);
    }
}
