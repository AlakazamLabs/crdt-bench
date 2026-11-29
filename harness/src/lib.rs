//! A text CRDT benchmark harness: one small trait, one short adapter per library, workloads
//! every library replays identically, and a check that each ends with the same text before
//! any timing counts.
#![forbid(unsafe_code)]

pub mod adapters;
pub mod cli;
pub mod reftext;
pub mod run;
pub mod trace;
pub mod workload;

/// The one reason text for a cell a row does not run: the end of that row's description in
/// `libraries.tsv`, the cell's exit-3 message, and the report's "not run" cells (report.py's
/// `NOT_RUN`) all say these words.
pub const SINGLE_AUTHOR_ONLY: &str = "single author only";

/// The unit a library's text API counts positions in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unit {
    /// UTF-8 bytes.
    Bytes,
    /// Unicode scalar values.
    Scalars,
    /// UTF-16 code units.
    Utf16,
}

/// One plain-text document of one library, used the way that library's documentation
/// recommends, with its default settings. Each edit is one committed change.
pub trait TextCrdt: Sized {
    /// The library's crate name.
    const NAME: &'static str;
    /// The exact published version linked.
    const VERSION: &'static str;
    /// The unit its text API counts in under default settings.
    const UNIT: Unit;
    /// How this row ran: the settings used, in a few words. Printed with the results.
    const CONFIG: &'static str;
    /// What a document of this row keeps (history, deleted text), in neutral words taken from
    /// the library's own documentation. Printed beside its memory and size figures.
    const RETAINS: &'static str;
    /// Whether this row runs the several-author workloads. A row that does not ends its
    /// [`CONFIG`](TextCrdt::CONFIG) with `; ` and [`SINGLE_AUTHOR_ONLY`].
    const SEVERAL_AUTHORS: bool = true;

    /// An empty document.
    fn new() -> Self;
    /// `n` empty documents of one shared text, one per author, that can exchange edits.
    fn group(n: usize) -> Vec<Self>;
    /// Bring in everything `other` holds that this document lacks, through the library's own
    /// exchange format (bytes out of `other`, bytes into this document).
    fn sync_from(&mut self, other: &mut Self);
    /// Insert `text` at `at` (in [`Self::UNIT`]).
    fn insert(&mut self, at: usize, text: &str);
    /// Delete `len` units at `at`.
    fn delete(&mut self, at: usize, len: usize);
    /// The whole text.
    fn text(&self) -> String;
    /// The library's recommended full save of the document.
    fn save(&mut self) -> Vec<u8>;
    /// A document from a save.
    fn load(bytes: &[u8]) -> Self;
    /// What the library leaves to its host to keep beside the document, as this adapter holds
    /// it in memory. Nothing for a library that keeps its history inside the document.
    fn host_held(&self) -> HostHeld {
        HostHeld::default()
    }
}

/// Change records a library hands to its host instead of keeping them in the document.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HostHeld {
    /// How many records.
    pub records: u64,
    /// Their bytes as written (what a host would put on disk).
    pub bytes: u64,
    /// The bytes among them that a save also contains (a store header, say), so that
    /// "save plus records" can count them once.
    pub also_in_save: u64,
    /// The heap this adapter uses to hold them in memory.
    pub heap: u64,
}

/// One edit in a library's own unit: delete `del` units at `at`, then insert `ins` there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnitOp {
    pub at: usize,
    pub del: usize,
    pub ins: String,
}

/// Apply `ops` to `doc`, in order.
pub fn apply<T: TextCrdt>(doc: &mut T, ops: &[UnitOp]) {
    for op in ops {
        if op.del > 0 {
            doc.delete(op.at, op.del);
        }
        if !op.ins.is_empty() {
            doc.insert(op.at, &op.ins);
        }
    }
}

/// Replay `ops` into a new document of `T`.
pub fn replay<T: TextCrdt>(ops: &[UnitOp]) -> T {
    let mut doc = T::new();
    apply(&mut doc, ops);
    doc
}
