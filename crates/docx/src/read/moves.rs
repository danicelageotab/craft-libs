//! Tracked moves written without range markers: a `w:moveFrom` / `w:moveTo` outside any
//! `w:moveFromRangeStart`…`End` / `w:moveToRangeStart`…`End` (ECMA-376 §17.13.5.22–25). Such a
//! file carries no name linking the two ends, so before the body is read each stretch of source
//! text (with the paragraph marks moved along with it) is paired with the destination stretch
//! that has the same author, date and text, in document order. A pair reads as one move;
//! anything left unpaired reads as a plain deletion or insertion, as before.

use std::collections::{HashMap, VecDeque};

use super::story::children_of_choice;
use super::{MAX_MOVES, MAX_OPEN_MOVES, Reader};
use crate::xml::{El, MAX_DEPTH};

/// Starts the provisional name of a move paired here; XML text can't hold this character, so it
/// never meets a name from the file. [`Reader::finish_moves`] gives each pair its final name.
pub(super) const PROVISIONAL: char = '\u{1}';

/// The address of element `e`, which identifies it while its tree is read.
pub(super) fn el_key(e: &El) -> usize {
    std::ptr::from_ref(e).addr()
}

/// A stretch of markerless move text of one kind.
struct Stretch {
    author: String,
    date: String,
    text: String,
    /// The `w:moveFrom` / `w:moveTo` elements in it (see [`el_key`]).
    els: Vec<usize>,
}

/// The body as the reader will see it: the move ranges open (as `w:id`s) and the stretches.
#[derive(Default)]
struct Scan {
    open: [Vec<String>; 2],
    /// A range of each kind ended in the paragraph being scanned (its mark belongs to it).
    closed_here: [bool; 2],
    /// Inside a markerless element of each kind.
    inside: [bool; 2],
    /// The stretch of each kind still being extended, as an index in `stretches`.
    current: [Option<usize>; 2],
    stretches: [Vec<Stretch>; 2],
}

impl Scan {
    fn blocks(&mut self, parent: &El, in_para: bool, depth: usize) {
        if depth > MAX_DEPTH {
            return;
        }
        for e in parent.els() {
            match e.name.as_str() {
                "w:p" => self.para(e, depth + 1),
                "w:pPr" | "w:txbxContent" | "w:drawing" | "w:pict" | "w:object" => {}
                "w:moveFromRangeStart" | "w:moveFromRangeEnd" | "w:moveToRangeStart" | "w:moveToRangeEnd" => self.range(e),
                "w:moveFrom" | "w:moveTo" if in_para => {
                    let side = usize::from(e.name == "w:moveTo");
                    let markerless = self.open.get(side).is_some_and(Vec::is_empty);
                    if markerless {
                        self.extend(side, e);
                    }
                    let was = self.inside.get(side).copied().unwrap_or(false);
                    self.set_inside(side, markerless || was);
                    self.blocks(e, in_para, depth + 1);
                    self.set_inside(side, was);
                }
                "w:r" | "m:r" => self.content(e),
                "mc:AlternateContent" => {
                    if let Some(c) = children_of_choice(e) {
                        self.blocks(c, in_para, depth + 1);
                    }
                }
                _ => self.blocks(e, in_para, depth + 1),
            }
        }
    }

    fn set_inside(&mut self, side: usize, v: bool) {
        if let Some(i) = self.inside.get_mut(side) {
            *i = v;
        }
    }

    /// A paragraph: its content, then its mark, which comes after the content.
    fn para(&mut self, p: &El, depth: usize) {
        self.closed_here = [false, false];
        let mut marks: [Option<&El>; 2] = [None, None];
        for k in p.child("w:pPr").and_then(|ppr| ppr.child("w:rPr")).into_iter().flat_map(El::els) {
            match k.name.as_str() {
                "w:moveFrom" => marks[0] = Some(k),
                "w:moveTo" => marks[1] = Some(k),
                _ => {}
            }
        }
        self.blocks(p, true, depth);
        for (side, mark) in marks.into_iter().enumerate() {
            let ranged = self.open.get(side).is_some_and(|o| !o.is_empty()) || self.closed_here.get(side).copied().unwrap_or(false);
            match mark {
                Some(m) if !ranged => {
                    if let Some(s) = self.extend(side, m) {
                        s.text.push('\n');
                    }
                }
                _ => self.end(side),
            }
        }
    }

    /// As [`Reader::move_range`] tracks the open ranges.
    fn range(&mut self, e: &El) {
        let (side, start) = match e.name.as_str() {
            "w:moveFromRangeStart" => (0, true),
            "w:moveFromRangeEnd" => (0, false),
            "w:moveToRangeStart" => (1, true),
            _ => (1, false),
        };
        let id = e.attr("w:id").unwrap_or("").chars().take(64).collect::<String>();
        let Some(open) = self.open.get_mut(side) else { return };
        if start {
            if !e.attr("w:name").unwrap_or("").is_empty() && open.len() < MAX_OPEN_MOVES {
                open.push(id);
            }
        } else if let Some(i) = open.iter().rposition(|x| *x == id) {
            open.remove(i);
            if let Some(c) = self.closed_here.get_mut(side) {
                *c = true;
            }
        }
    }

    /// Text outside a markerless element of a kind ends that kind's stretch; inside one, it is
    /// the stretch's text.
    fn content(&mut self, r: &El) {
        for side in 0..2 {
            if !self.inside.get(side).copied().unwrap_or(false) {
                self.end(side);
            } else if let Some(s) = self.current.get(side).copied().flatten().and_then(|i| self.stretches.get_mut(side)?.get_mut(i)) {
                run_text(r, &mut s.text, 0);
            }
        }
    }

    fn end(&mut self, side: usize) {
        if let Some(c) = self.current.get_mut(side) {
            *c = None;
        }
    }

    /// Add markerless element `e` to the current stretch of its kind, or start one when the
    /// author or date differ.
    fn extend(&mut self, side: usize, e: &El) -> Option<&mut Stretch> {
        // As `Reader::revision_named` reads them.
        let author = e.attr("w:author").unwrap_or("").chars().take(256).collect::<String>();
        let date = e.attr("w:date").unwrap_or("").chars().take(64).collect::<String>();
        let total = self.stretches.iter().map(Vec::len).sum::<usize>();
        let stretches = self.stretches.get_mut(side)?;
        let current = self.current.get_mut(side)?;
        let same = current.and_then(|i| stretches.get(i)).is_some_and(|s| s.author == author && s.date == date);
        if !same {
            if total >= MAX_MOVES {
                *current = None;
                return None;
            }
            stretches.push(Stretch { author, date, text: String::new(), els: Vec::new() });
            *current = Some(stretches.len() - 1);
        }
        let s = stretches.get_mut((*current)?)?;
        s.els.push(el_key(e));
        Some(s)
    }
}

/// The text of a run, for comparing the two ends of a move.
fn run_text(e: &El, out: &mut String, depth: usize) {
    if depth > MAX_DEPTH {
        return;
    }
    for k in e.els() {
        match k.name.as_str() {
            "w:t" | "w:delText" | "w:instrText" | "w:delInstrText" | "m:t" => out.push_str(&k.text()),
            "w:tab" | "w:ptab" => out.push('\t'),
            "w:br" | "w:cr" => out.push('\n'),
            "w:noBreakHyphen" => out.push('\u{2011}'),
            "w:softHyphen" => out.push('\u{00AD}'),
            "w:drawing" | "w:pict" | "w:object" => out.push(craft_wordmodel::para::OBJ),
            "w:rPr" | "m:rPr" => {}
            _ => run_text(k, out, depth + 1),
        }
    }
}

impl Reader<'_> {
    /// Run `f` to read one story (`w:body`, `w:hdr`, `w:ftr`, `w:footnote`, `w:endnote`,
    /// `w:comment`, `w:txbxContent`, …) with isolated move-range and markerless-move pairing state.
    pub(super) fn with_story_moves<T>(&mut self, root: &El, f: impl FnOnce(&mut Self) -> T) -> T {
        let outer_open = std::mem::take(&mut self.moves.open);
        let outer_closed = std::mem::take(&mut self.moves.closed_here);
        let outer_markerless = std::mem::take(&mut self.moves.markerless);
        self.pair_markerless_moves(root);
        let out = f(self);
        self.moves.open = outer_open;
        self.moves.closed_here = outer_closed;
        self.moves.markerless = outer_markerless;
        out
    }

    /// Pair the markerless moves of a story (`w:body`, `w:hdr`, `w:ftr`, …) before it is read.
    pub(super) fn pair_markerless_moves(&mut self, body: &El) {
        let mut scan = Scan { open: self.moves.open.clone().map(|o| o.into_iter().map(|(id, _)| id).collect()), ..Scan::default() };
        scan.blocks(body, false, 0);
        let [from, to] = scan.stretches;
        let mut dests: HashMap<(&str, &str, &str), VecDeque<&Stretch>> = HashMap::new();
        for s in to.iter().filter(|s| !s.text.is_empty()) {
            dests.entry((&s.author, &s.date, &s.text)).or_default().push_back(s);
        }
        for s in from.iter().filter(|s| !s.text.is_empty()) {
            if self.moves.seen.len() >= MAX_MOVES {
                break;
            }
            let Some(d) = dests.get_mut(&(s.author.as_str(), s.date.as_str(), s.text.as_str())).and_then(VecDeque::pop_front) else { continue };
            let n = self.moves.next_markerless;
            self.moves.next_markerless += 1;
            let name = format!("{PROVISIONAL}{n}");
            for k in s.els.iter().chain(&d.els) {
                self.moves.markerless.insert(*k, name.clone());
            }
            // Both ranges, as far as `finish_moves` is concerned.
            self.moves.seen.insert(name, 0b1111);
        }
    }
}
