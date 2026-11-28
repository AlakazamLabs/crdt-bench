//! The reference text: a plain sequence of characters that applies each edit and reports the
//! edit's position in every unit. It is the harness's own model of "the right answer", and it
//! converts a workload to each library's unit before anything is timed.

use crate::{Unit, UnitOp};

const CHUNK: usize = 1024;

#[derive(Default)]
struct Chunk {
    chars: Vec<char>,
    bytes: usize,
    utf16: usize,
}

/// A character sequence in chunks, each knowing its length in bytes and UTF-16 units.
#[derive(Default)]
pub struct RefText {
    chunks: Vec<Chunk>,
    len: usize,
}

/// An edit in Unicode scalars: delete `del` characters at `at`, then insert `ins` there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Op {
    pub at: usize,
    pub del: usize,
    pub ins: String,
}

/// A position in all three units.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Pos {
    pub scalars: usize,
    pub bytes: usize,
    pub utf16: usize,
}

impl Pos {
    /// This position in `unit`.
    pub fn in_unit(self, unit: Unit) -> usize {
        match unit {
            Unit::Bytes => self.bytes,
            Unit::Scalars => self.scalars,
            Unit::Utf16 => self.utf16,
        }
    }
}

impl RefText {
    /// The text `text`, chunked directly (one pass).
    pub fn from_text(text: &str) -> RefText {
        let chars: Vec<char> = text.chars().collect();
        let chunks = chars
            .chunks(CHUNK)
            .map(|part| Chunk {
                chars: part.to_vec(),
                bytes: part.iter().map(|c| c.len_utf8()).sum(),
                utf16: part.iter().map(|c| c.len_utf16()).sum(),
            })
            .collect();
        RefText { chunks, len: chars.len() }
    }

    /// Characters held.
    pub fn len(&self) -> usize {
        self.len
    }

    /// Whether it holds no character.
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// The position of character index `at` in every unit.
    pub fn pos(&self, at: usize) -> Pos {
        assert!(at <= self.len, "position {at} past the end {}", self.len);
        let mut p = Pos::default();
        for c in &self.chunks {
            if p.scalars + c.chars.len() <= at {
                p.scalars += c.chars.len();
                p.bytes += c.bytes;
                p.utf16 += c.utf16;
            } else {
                for ch in &c.chars[..at - p.scalars] {
                    p.bytes += ch.len_utf8();
                    p.utf16 += ch.len_utf16();
                }
                p.scalars = at;
                break;
            }
        }
        p
    }

    /// The chunk holding character index `at` and the offset inside it (the end: the last chunk).
    fn locate(&mut self, at: usize) -> (usize, usize) {
        if self.chunks.is_empty() {
            self.chunks.push(Chunk::default());
        }
        let mut seen = 0;
        for (i, c) in self.chunks.iter().enumerate() {
            if at < seen + c.chars.len() || i + 1 == self.chunks.len() {
                return (i, at - seen);
            }
            seen += c.chars.len();
        }
        unreachable!("a chunk list is never empty here")
    }

    fn insert(&mut self, at: usize, text: &str) {
        for (at, ch) in (at..).zip(text.chars()) {
            let (i, off) = self.locate(at);
            let c = &mut self.chunks[i];
            c.chars.insert(off, ch);
            c.bytes += ch.len_utf8();
            c.utf16 += ch.len_utf16();
            if c.chars.len() > 2 * CHUNK {
                let tail: Vec<char> = c.chars.split_off(CHUNK);
                let (tb, tu) = tail.iter().fold((0, 0), |(b, u), ch| (b + ch.len_utf8(), u + ch.len_utf16()));
                c.bytes -= tb;
                c.utf16 -= tu;
                self.chunks.insert(
                    i + 1,
                    Chunk {
                        chars: tail,
                        bytes: tb,
                        utf16: tu,
                    },
                );
            }
            self.len += 1;
        }
    }

    fn delete(&mut self, at: usize, len: usize) {
        assert!(at + len <= self.len, "delete {at}+{len} past the end {}", self.len);
        for _ in 0..len {
            let (i, off) = self.locate(at);
            let c = &mut self.chunks[i];
            let ch = c.chars.remove(off);
            c.bytes -= ch.len_utf8();
            c.utf16 -= ch.len_utf16();
            if c.chars.is_empty() && self.chunks.len() > 1 {
                self.chunks.remove(i);
            }
            self.len -= 1;
        }
    }

    /// Apply `op` and return it in all three units: (start, end of the deleted range).
    pub fn apply(&mut self, op: &Op) -> (Pos, Pos) {
        let start = self.pos(op.at);
        let end = self.pos(op.at + op.del);
        self.delete(op.at, op.del);
        self.insert(op.at, &op.ins);
        (start, end)
    }

    /// The whole text.
    pub fn text(&self) -> String {
        self.chunks.iter().flat_map(|c| c.chars.iter()).collect()
    }
}

/// `ops` in `unit`, and the text they end with.
pub fn convert(ops: &[Op], unit: Unit) -> (Vec<UnitOp>, String) {
    let mut r = RefText::default();
    let out = ops
        .iter()
        .map(|op| {
            let (s, e) = r.apply(op);
            UnitOp {
                at: s.in_unit(unit),
                del: e.in_unit(unit) - s.in_unit(unit),
                ins: op.ins.clone(),
            }
        })
        .collect();
    (out, r.text())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A text built in one pass answers positions like one built edit by edit.
    #[test]
    fn from_text_matches_an_edited_text() {
        let ops = crate::workload::generate("random-edits-multilingual", 6000).expect("a known workload");
        let (_, text) = convert(&ops, Unit::Bytes);
        let mut edited = RefText::default();
        for op in &ops {
            edited.apply(op);
        }
        let built = RefText::from_text(&text);
        assert_eq!(built.text(), text);
        assert_eq!(built.len(), edited.len());
        for at in (0..=built.len()).step_by(97) {
            assert_eq!(built.pos(at), edited.pos(at), "position {at}");
        }
    }

    /// The chunked text against a plain `Vec<char>`, positions against a recount, across chunk splits.
    #[test]
    fn reftext_matches_a_plain_vector() {
        let ops = crate::workload::generate("random-edits-multilingual", 6000).expect("a known workload");
        let mut r = RefText::default();
        let mut plain: Vec<char> = Vec::new();
        for (i, op) in ops.iter().enumerate() {
            let (s, e) = r.apply(op);
            let b: usize = plain[..op.at].iter().map(|c| c.len_utf8()).sum();
            let u: usize = plain[..op.at].iter().map(|c| c.len_utf16()).sum();
            assert_eq!((s.scalars, s.bytes, s.utf16), (op.at, b, u), "start of op {i}");
            let db: usize = plain[op.at..op.at + op.del].iter().map(|c| c.len_utf8()).sum();
            assert_eq!(e.bytes - s.bytes, db, "deleted bytes of op {i}");
            plain.splice(op.at..op.at + op.del, op.ins.chars());
            assert_eq!(r.len(), plain.len(), "length after op {i}");
        }
        assert_eq!(r.text(), plain.iter().collect::<String>());
        assert!(r.chunks.len() > 1, "the workload must cross a chunk split");
    }
}
