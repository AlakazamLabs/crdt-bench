//! yrs: a `Doc` with one root text, default options, one transaction per edit.

use yrs::updates::decoder::Decode;
use yrs::{Doc, GetString, ReadTxn, StateVector, Text, TextRef, Transact, Update};

use crate::{TextCrdt, Unit};

pub struct YrsText {
    doc: Doc,
    text: TextRef,
}

impl TextCrdt for YrsText {
    const NAME: &'static str = "yrs";
    /// The version as resolved in Cargo.lock (harness/build.rs).
    const VERSION: &'static str = env!("BENCH_VERSION_YRS");
    /// The default `OffsetKind` is bytes.
    const UNIT: Unit = Unit::Bytes;
    const CONFIG: &'static str = "Doc::new() defaults (offsets in bytes; garbage collection of deleted content on); one transaction per edit";
    const RETAINS: &'static str = "the current text, and deleted items as markers without their text (garbage-collected by default)";

    fn new() -> Self {
        let doc = Doc::new();
        let text = doc.get_or_insert_text("text");
        YrsText { doc, text }
    }

    fn group(n: usize) -> Vec<Self> {
        (1..=n as u64)
            .map(|id| {
                let doc = Doc::with_client_id(id);
                let text = doc.get_or_insert_text("text");
                YrsText { doc, text }
            })
            .collect()
    }

    fn sync_from(&mut self, other: &mut Self) {
        let have = self.doc.transact().state_vector();
        let diff = other.doc.transact().encode_state_as_update_v1(&have);
        let mut txn = self.doc.transact_mut();
        txn.apply_update(Update::decode_v1(&diff).expect("a diff decodes")).expect("a diff applies");
    }

    fn insert(&mut self, at: usize, text: &str) {
        let mut txn = self.doc.transact_mut();
        self.text.insert(&mut txn, at as u32, text);
    }

    fn delete(&mut self, at: usize, len: usize) {
        let mut txn = self.doc.transact_mut();
        self.text.remove_range(&mut txn, at as u32, len as u32);
    }

    fn text(&self) -> String {
        self.text.get_string(&self.doc.transact())
    }

    fn save(&mut self) -> Vec<u8> {
        self.doc.transact().encode_state_as_update_v1(&StateVector::default())
    }

    fn load(bytes: &[u8]) -> Self {
        let doc = Doc::new();
        let text = doc.get_or_insert_text("text");
        {
            let mut txn = doc.transact_mut();
            txn.apply_update(Update::decode_v1(bytes).expect("a save decodes")).expect("a save applies");
        }
        YrsText { doc, text }
    }
}
