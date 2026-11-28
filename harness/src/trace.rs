//! The one real editing trace: the keystroke history of a LaTeX paper (Martin Kleppmann and
//! Alastair R. Beresford, "A Conflict-Free Replicated JSON Datatype"), published in the
//! automerge-perf repository under CC BY 4.0. It is never stored in this repository:
//! `tools/fetch_trace.sh` downloads it by commit and checks its sha256, and the environment
//! variable `CRDT_BENCH_TRACE` names the downloaded file.
//!
//! The file is JavaScript: `const edits = [[position, deleteCount, "text"], ...]` (the text is
//! absent for a pure deletion) and `const finalText = "..."`. Both are JSON inside, and this
//! module reads exactly that shape, with no dependency.

use crate::reftext::Op;

/// The workload's name.
pub const NAME: &str = "automerge-paper";

/// The environment variable naming the downloaded trace file.
pub const PATH_VAR: &str = "CRDT_BENCH_TRACE";

/// The trace: its edits, and the text its authors recorded as the result.
pub struct Trace {
    pub ops: Vec<Op>,
    pub final_text: String,
}

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    fn skip_space(&mut self) {
        while self.bytes.get(self.at).is_some_and(|b| b.is_ascii_whitespace()) {
            self.at += 1;
        }
    }

    /// Whether the next non-space byte is `b`, consuming it if so.
    fn take(&mut self, b: u8) -> bool {
        self.skip_space();
        let found = self.bytes.get(self.at) == Some(&b);
        if found {
            self.at += 1;
        }
        found
    }

    fn expect(&mut self, b: u8) -> Result<(), String> {
        if self.take(b) {
            Ok(())
        } else {
            Err(format!("expected '{}' at byte {}", b as char, self.at))
        }
    }

    fn number(&mut self) -> Result<usize, String> {
        self.skip_space();
        let start = self.at;
        while self.bytes.get(self.at).is_some_and(u8::is_ascii_digit) {
            self.at += 1;
        }
        let digits = std::str::from_utf8(&self.bytes[start..self.at]).map_err(|e| e.to_string())?;
        digits.parse().map_err(|_| format!("expected a number at byte {start}"))
    }

    fn hex4(&mut self) -> Result<u32, String> {
        let digits = self.bytes.get(self.at..self.at + 4).and_then(|d| std::str::from_utf8(d).ok());
        let value = digits.and_then(|d| u32::from_str_radix(d, 16).ok());
        self.at += 4;
        value.ok_or_else(|| format!("a bad \\u escape before byte {}", self.at))
    }

    /// A JSON string, its escapes resolved.
    fn string(&mut self) -> Result<String, String> {
        self.expect(b'"')?;
        let mut out: Vec<u8> = Vec::new();
        loop {
            let b = *self.bytes.get(self.at).ok_or("an unterminated string")?;
            self.at += 1;
            match b {
                b'"' => break,
                b'\\' => {
                    let e = *self.bytes.get(self.at).ok_or("an unterminated escape")?;
                    self.at += 1;
                    let ch = match e {
                        b'n' => '\n',
                        b't' => '\t',
                        b'r' => '\r',
                        b'b' => '\u{8}',
                        b'f' => '\u{c}',
                        b'u' => {
                            let hi = self.hex4()?;
                            let code = if (0xD800..0xDC00).contains(&hi) && self.bytes.get(self.at..self.at + 2) == Some(b"\\u") {
                                self.at += 2;
                                let lo = self.hex4()?;
                                0x10000 + ((hi - 0xD800) << 10) + (lo.wrapping_sub(0xDC00) & 0x3FF)
                            } else {
                                hi
                            };
                            char::from_u32(code).ok_or_else(|| format!("a bad \\u escape before byte {}", self.at))?
                        }
                        other => other as char,
                    };
                    out.extend_from_slice(ch.encode_utf8(&mut [0; 4]).as_bytes());
                }
                other => out.push(other),
            }
        }
        String::from_utf8(out).map_err(|e| e.to_string())
    }
}

/// Parse the trace file's text.
pub fn parse(source: &str) -> Result<Trace, String> {
    let edits_at = source.find("const edits = ").ok_or("no `const edits = ` in the trace file")?;
    let mut r = Reader {
        bytes: source.as_bytes(),
        at: edits_at + "const edits = ".len(),
    };
    r.expect(b'[')?;
    let mut ops = Vec::new();
    while r.take(b'[') {
        let at = r.number()?;
        r.expect(b',')?;
        let del = r.number()?;
        let ins = if r.take(b',') { r.string()? } else { String::new() };
        r.expect(b']')?;
        ops.push(Op { at, del, ins });
        if !r.take(b',') {
            break;
        }
    }
    r.expect(b']')?;
    let text_at = source.find("const finalText = ").ok_or("no `const finalText = ` in the trace file")?;
    let mut r = Reader {
        bytes: source.as_bytes(),
        at: text_at + "const finalText = ".len(),
    };
    let final_text = r.string()?;
    // The file counts positions in UTF-16 code units; the harness counts Unicode scalars.
    // They are the same number as long as no character is outside the basic plane, so that is
    // required here rather than assumed.
    if ops.iter().any(|op| op.ins.chars().any(|c| c.len_utf16() != 1)) {
        return Err("the trace holds a character outside the basic plane: its positions need converting".to_owned());
    }
    Ok(Trace { ops, final_text })
}

/// Load the trace named by [`PATH_VAR`]. With `edits` > 0, only its first `edits` edits.
pub fn load(edits: usize) -> Result<Vec<Op>, String> {
    let path = std::env::var(PATH_VAR).map_err(|_| format!("{NAME} needs {PATH_VAR} set to the downloaded trace (tools/fetch_trace.sh)"))?;
    let source = std::fs::read_to_string(&path).map_err(|e| format!("{path}: {e}"))?;
    let trace = parse(&source)?;
    // the file's own answer: replaying every edit on the reference text must give its finalText
    let (_, text) = crate::reftext::convert(&trace.ops, crate::Unit::Scalars);
    if text != trace.final_text {
        return Err(format!("{NAME}: replaying the trace does not give the file's finalText"));
    }
    let mut ops = trace.ops;
    if edits > 0 {
        ops.truncate(edits);
    }
    Ok(ops)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "const edits = [\n  [0, 0, \"\\\\\"],\n  [1, 0, \"d\"],\n  [2, 0, \"\\n\"],\n  [1, 1],\n  [1, 0, \"\\u00e9\\\"\"]\n];\n\nconst finalText = \"\\\\\\u00e9\\\"\\n\";\n\nif (typeof module === 'object') module.exports = { edits, finalText }\n";

    #[test]
    fn the_sample_parses_and_replays_to_its_final_text() {
        let t = parse(SAMPLE).expect("the sample parses");
        assert_eq!(t.ops.len(), 5);
        assert_eq!(
            t.ops[3],
            Op {
                at: 1,
                del: 1,
                ins: String::new()
            }
        );
        assert_eq!(t.ops[4].ins, "é\"");
        assert_eq!(t.final_text, "\\é\"\n");
        let (_, text) = crate::reftext::convert(&t.ops, crate::Unit::Scalars);
        assert_eq!(text, t.final_text);
    }

    #[test]
    fn a_character_outside_the_basic_plane_is_refused() {
        let astral = SAMPLE.replace("\\u00e9", "\\ud83d\\ude42");
        assert!(parse(&astral).is_err());
    }
}
