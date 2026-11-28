//! Synthetic workloads: the single-author text shapes of the crdt-benchmarks suite
//! (https://github.com/dmonad/crdt-benchmarks, MIT, by Kevin Jahns; its "B1: No conflicts" set),
//! written here from their description, each from a fixed seed, plus multilingual variants whose
//! characters are 1 to 4 bytes long (and 1 or 2 UTF-16 units), so a wrong unit conversion shows.

use crate::reftext::Op;

/// Every workload name [`generate`] knows.
pub const NAMES: &[&str] = &[
    "append",
    "insert-string",
    "prepend",
    "random-insert",
    "random-words",
    "random-edits",
    "random-words-multilingual",
    "random-edits-multilingual",
];

const ASCII: &[char] = &[
    'a', 'b', 'c', 'd', 'e', 'f', 'g', 'h', 'i', 'j', 'k', 'l', 'm', 'n', 'o', 'p', 'q', 'r', 's', 't', 'u', 'v', 'w', 'x', 'y', 'z', ' ',
];

/// 1-byte, 2-byte, 3-byte and 4-byte characters; the last four are outside the basic plane.
const MULTI: &[char] = &['a', 'e', ' ', 'é', 'ß', 'я', 'λ', '中', '日', '한', '€', 'क', '🙂', '𝄞', '𐍈', '🧪'];

/// A small fixed generator (splitmix64), so every run and every machine makes the same workload.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// A value in `0..n` (`n` > 0).
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }

    fn word(&mut self, alphabet: &[char]) -> String {
        let len = 2 + self.below(9);
        (0..len).map(|_| alphabet[self.below(alphabet.len())]).collect()
    }
}

/// Every several-author workload [`generate_concurrent`] knows.
pub const CONCURRENT: &[&str] = &[
    "two-insert-string",
    "two-random-insert",
    "two-random-words",
    "two-random-edits",
    "many-random-words",
];

/// The several-author workloads in which the authors exchange their edits as they go: every
/// [`EXCHANGE_EVERY`] edits of each author, every document is brought up to date, as people
/// working together do. Each edit is made against the text its author sees at that moment.
pub const EXCHANGING: &[&str] = &["two-random-insert", "two-random-words", "two-random-edits"];

/// How many edits each author makes between two exchanges.
pub const EXCHANGE_EVERY: usize = 100;

/// The long-offline case, on its own: each author makes ALL their edits with no exchange, and
/// everything is merged at the end. Named for the [`CONCURRENT`] shape it replays.
pub const OFFLINE: &[&str] = &["offline-two-random-words"];

/// One author of an [`EXCHANGING`] workload: makes that author's next edit against a text of a
/// given length, in that author's own characters. A delete removes only characters this
/// author typed since the last exchange, so no two authors ever delete the same character and
/// the text every document must end with can be counted exactly.
pub struct Typist {
    rng: Rng,
    alphabet: Vec<char>,
    shape: Shape,
    /// The words typed since the last exchange that are still whole: (start, text).
    recent: Vec<(usize, String)>,
    /// How many of each character this author has typed and not deleted.
    alive: std::collections::BTreeMap<char, usize>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Shape {
    Chars,
    Words,
    Edits,
}

/// The authors of exchanging workload `name` (two); `None`: not an exchanging workload.
pub fn typists(name: &str) -> Option<Vec<Typist>> {
    let shape = match name {
        "two-random-insert" => Shape::Chars,
        "two-random-words" => Shape::Words,
        "two-random-edits" => Shape::Edits,
        _ => return None,
    };
    let authors = 2;
    Some(
        (0..authors)
            .map(|k| Typist {
                rng: Rng(0x6B65_7373_656C_0003 ^ ((k as u64 + 1) << 32)),
                alphabet: author_alphabet(k, authors),
                shape,
                recent: Vec::new(),
                alive: std::collections::BTreeMap::new(),
            })
            .collect(),
    )
}

impl Typist {
    /// An exchange happened: the text may have changed anywhere, so nothing typed before it is
    /// a delete target any more.
    pub fn exchanged(&mut self) {
        self.recent.clear();
    }

    /// How many of each character this author has typed and not deleted.
    pub fn alive(&self) -> &std::collections::BTreeMap<char, usize> {
        &self.alive
    }

    /// The next edit, against a text of `len` characters (positions in characters).
    pub fn next(&mut self, len: usize) -> Op {
        let delete = self.shape == Shape::Edits && !self.recent.is_empty() && self.rng.below(2) == 1;
        if delete {
            let (start, word) = self.recent.swap_remove(self.rng.below(self.recent.len()));
            let chars: Vec<char> = word.chars().collect();
            let del = 1 + self.rng.below(chars.len().min(9));
            let off = self.rng.below(chars.len() - del + 1);
            for c in &chars[off..off + del] {
                if let Some(n) = self.alive.get_mut(c) {
                    *n -= 1;
                }
            }
            let at = start + off;
            // later words move left; the word cut into is no longer a target
            for (s, _) in self.recent.iter_mut() {
                if *s > at {
                    *s -= del;
                }
            }
            return Op { at, del, ins: String::new() };
        }
        let text = match self.shape {
            Shape::Chars => self.alphabet[self.rng.below(self.alphabet.len())].to_string(),
            _ => self.rng.word(&self.alphabet),
        };
        let at = self.rng.below(len + 1);
        let n = text.chars().count();
        for c in text.chars() {
            *self.alive.entry(c).or_insert(0) += 1;
        }
        // words at or after the insert move right; a word the insert lands inside is split
        self.recent.retain_mut(|(s, w)| {
            let l = w.chars().count();
            if at <= *s {
                *s += n;
                true
            } else {
                at >= *s + l
            }
        });
        self.recent.push((at, text.clone()));
        ins(at, text)
    }
}

/// The characters author `k` (from 0) of `authors` types. No two authors share a character,
/// so the merged text can be split back into each author's part exactly.
pub fn author_alphabet(k: usize, authors: usize) -> Vec<char> {
    if authors == 2 {
        let first = if k == 0 { b'a' } else { b'A' };
        (first..first + 26).map(char::from).collect()
    } else {
        // sixteen characters per author from one block of the basic plane (3 bytes each in UTF-8)
        let base = 0x4E00 + 16 * k as u32;
        (base..base + 16).filter_map(char::from_u32).collect()
    }
}

/// A several-author workload: each author's edits against their OWN document, starting empty,
/// with no exchange until all have finished. `n` is the total number of edits; `many-` shapes
/// have about the square root of `n` authors, the others two. `None`: unknown name.
pub fn generate_concurrent(name: &str, n: usize) -> Option<Vec<Vec<Op>>> {
    let authors = match name {
        "many-random-words" => ((n as f64).sqrt() as usize).max(3),
        _ if CONCURRENT.contains(&name) => 2,
        _ => return None,
    };
    let each = (n / authors).max(1);
    let mut out = Vec::with_capacity(authors);
    for k in 0..authors {
        let alphabet = author_alphabet(k, authors);
        let mut rng = Rng(0x6B65_7373_656C_0002 ^ ((k as u64 + 1) << 32));
        let mut len = 0usize;
        let mut ops = Vec::with_capacity(each);
        match name {
            "two-insert-string" => {
                let text: String = (0..each).map(|_| alphabet[rng.below(alphabet.len())]).collect();
                ops.push(ins(0, text));
            }
            "two-random-insert" => {
                for i in 0..each {
                    ops.push(ins(rng.below(i + 1), alphabet[rng.below(alphabet.len())].to_string()));
                }
            }
            "two-random-words" | "many-random-words" => {
                for _ in 0..each {
                    let w = rng.word(&alphabet);
                    let at = rng.below(len + 1);
                    len += w.chars().count();
                    ops.push(ins(at, w));
                }
            }
            _ => {
                for _ in 0..each {
                    if len == 0 || rng.below(2) == 0 {
                        let w = rng.word(&alphabet);
                        let at = rng.below(len + 1);
                        len += w.chars().count();
                        ops.push(ins(at, w));
                    } else {
                        let at = rng.below(len);
                        let del = 1 + rng.below(9.min(len - at));
                        len -= del;
                        ops.push(Op { at, del, ins: String::new() });
                    }
                }
            }
        }
        out.push(ops);
    }
    Some(out)
}

fn ins(at: usize, text: String) -> Op {
    Op { at, del: 0, ins: text }
}

/// Workload `name` with `n` edits (`insert-string`: one edit of `n` characters). `None`: unknown name.
pub fn generate(name: &str, n: usize) -> Option<Vec<Op>> {
    let mut rng = Rng(0x6B65_7373_656C_0001);
    let mut len = 0usize;
    let mut ops = Vec::with_capacity(n);
    let alphabet = if name.ends_with("-multilingual") { MULTI } else { ASCII };
    match name {
        "append" => {
            for i in 0..n {
                ops.push(ins(i, ASCII[rng.below(ASCII.len())].to_string()));
            }
        }
        "insert-string" => {
            let text: String = (0..n).map(|_| ASCII[rng.below(ASCII.len())]).collect();
            ops.push(ins(0, text));
        }
        "prepend" => {
            for _ in 0..n {
                ops.push(ins(0, ASCII[rng.below(ASCII.len())].to_string()));
            }
        }
        "random-insert" => {
            for i in 0..n {
                ops.push(ins(rng.below(i + 1), ASCII[rng.below(ASCII.len())].to_string()));
            }
        }
        "random-words" | "random-words-multilingual" => {
            for _ in 0..n {
                let w = rng.word(alphabet);
                let at = rng.below(len + 1);
                len += w.chars().count();
                ops.push(ins(at, w));
            }
        }
        "random-edits" | "random-edits-multilingual" => {
            for _ in 0..n {
                if len == 0 || rng.below(2) == 0 {
                    let w = rng.word(alphabet);
                    let at = rng.below(len + 1);
                    len += w.chars().count();
                    ops.push(ins(at, w));
                } else {
                    let at = rng.below(len);
                    let del = 1 + rng.below(9.min(len - at));
                    len -= del;
                    ops.push(Op { at, del, ins: String::new() });
                }
            }
        }
        _ => return None,
    }
    Some(ops)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_name_generates_the_same_ops_twice() {
        for name in NAMES {
            let a = generate(name, 500).expect("a known workload");
            let b = generate(name, 500).expect("a known workload");
            assert_eq!(a, b, "{name} is not deterministic");
            assert!(!a.is_empty(), "{name} is empty");
        }
        assert!(generate("no-such-workload", 1).is_none());
    }

    #[test]
    fn authors_share_no_character() {
        for authors in [2, 77] {
            let mut seen = std::collections::BTreeSet::new();
            for k in 0..authors {
                for c in author_alphabet(k, authors) {
                    assert_eq!(c.len_utf16(), 1, "an author's character outside the basic plane");
                    assert!(seen.insert(c), "authors {k} of {authors} repeat {c:?}");
                }
            }
        }
        let many = generate_concurrent("many-random-words", 6000).expect("a known workload");
        assert_eq!((many.len(), many[0].len()), (77, 77));
        assert_eq!(generate_concurrent("two-random-edits", 6000).expect("a known workload").len(), 2);
        assert!(generate_concurrent("append", 10).is_none());
    }

    #[test]
    fn the_multilingual_alphabet_spans_every_width() {
        let widths: std::collections::BTreeSet<(usize, usize)> = MULTI.iter().map(|c| (c.len_utf8(), c.len_utf16())).collect();
        assert_eq!(widths.into_iter().collect::<Vec<_>>(), vec![(1, 1), (2, 1), (3, 1), (4, 2)]);
    }
}
