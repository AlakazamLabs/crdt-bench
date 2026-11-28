//! loro: a `LoroDoc` with one root text, default settings, one commit per edit.

use loro::{ExportMode, LoroDoc, LoroText};

use crate::{TextCrdt, Unit};

pub struct LoroTextDoc {
    doc: LoroDoc,
    text: LoroText,
}

impl TextCrdt for LoroTextDoc {
    const NAME: &'static str = "loro";
    /// The version as resolved in Cargo.lock (harness/build.rs).
    const VERSION: &'static str = env!("BENCH_VERSION_LORO");
    /// `LoroText::insert` and `delete` count Unicode scalar values.
    const UNIT: Unit = Unit::Scalars;
    const CONFIG: &'static str = "LoroDoc::new() defaults; one commit per edit; saved as a full snapshot";
    const RETAINS: &'static str =
        "full state and applied history (its shallow snapshot, an export option that drops old history, is not used: it is not the default)";

    fn new() -> Self {
        let doc = LoroDoc::new();
        let text = doc.get_text("text");
        LoroTextDoc { doc, text }
    }

    fn group(n: usize) -> Vec<Self> {
        (1..=n as u64)
            .map(|id| {
                let doc = LoroDoc::new();
                doc.set_peer_id(id).expect("a peer id");
                let text = doc.get_text("text");
                LoroTextDoc { doc, text }
            })
            .collect()
    }

    fn sync_from(&mut self, other: &mut Self) {
        let have = self.doc.oplog_vv();
        let diff = other.doc.export(ExportMode::updates(&have)).expect("an update export");
        self.doc.import(&diff).expect("a diff imports");
    }

    fn insert(&mut self, at: usize, text: &str) {
        self.text.insert(at, text).expect("an insert in range");
        self.doc.commit();
    }

    fn delete(&mut self, at: usize, len: usize) {
        self.text.delete(at, len).expect("a delete in range");
        self.doc.commit();
    }

    fn text(&self) -> String {
        self.text.to_string()
    }

    fn save(&mut self) -> Vec<u8> {
        self.doc.export(ExportMode::Snapshot).expect("a snapshot")
    }

    fn load(bytes: &[u8]) -> Self {
        let doc = LoroDoc::new();
        doc.import(bytes).expect("a save imports");
        let text = doc.get_text("text");
        LoroTextDoc { doc, text }
    }
}
