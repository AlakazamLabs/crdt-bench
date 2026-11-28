//! automerge: an `AutoCommit` document with one text object, default settings, one commit per edit.

use automerge::sync::{self, SyncDoc};
use automerge::transaction::Transactable;
use automerge::{ActorId, AutoCommit, ObjId, ObjType, ReadDoc, ROOT};

use crate::{TextCrdt, Unit};

pub struct AutomergeText {
    doc: AutoCommit,
    text: ObjId,
    /// One of exactly two documents: the other one is the only peer.
    pair: bool,
    /// What the sync protocol remembers about that peer.
    peer: sync::State,
}

impl TextCrdt for AutomergeText {
    const NAME: &'static str = "automerge";
    /// The version as resolved in Cargo.lock (harness/build.rs).
    const VERSION: &'static str = env!("BENCH_VERSION_AUTOMERGE");
    /// The default text encoding counts Unicode code points.
    const UNIT: Unit = Unit::Scalars;
    const CONFIG: &'static str = "AutoCommit::new() defaults; one commit per edit; two documents exchange through the library's sync protocol (three documented calls were timed; this is the fastest that passes bytes)";
    const RETAINS: &'static str = "every change: the full editing history";

    fn new() -> Self {
        let mut doc = AutoCommit::new();
        let text = doc.put_object(ROOT, "text", ObjType::Text).expect("a new text object");
        doc.commit();
        AutomergeText {
            doc,
            text,
            pair: false,
            peer: sync::State::new(),
        }
    }

    /// One document with the text object, forked once per author, so every author edits the
    /// same object (the way the library's documentation shares a document).
    fn group(n: usize) -> Vec<Self> {
        let mut base = Self::new();
        (1..=n as u64)
            .map(|id| AutomergeText {
                doc: base.doc.fork().with_actor(ActorId::from(id.to_be_bytes())),
                text: base.text.clone(),
                pair: n == 2,
                peer: sync::State::new(),
            })
            .collect()
    }

    /// Two documents: the library's sync protocol, with what each remembers about its peer
    /// kept between exchanges and every message passed as bytes, until neither has more to
    /// say (it brings both documents up to date). More than two: the changes since the
    /// receiver's heads (`save_after`), loaded into the receiver.
    fn sync_from(&mut self, other: &mut Self) {
        if !self.pair {
            let have = self.doc.get_heads();
            let diff = other.doc.save_after(&have);
            self.doc.load_incremental(&diff).expect("a diff loads");
            return;
        }
        loop {
            let out = other.doc.sync().generate_sync_message(&mut other.peer);
            if let Some(m) = &out {
                let m = sync::Message::decode(&m.clone().encode()).expect("a message decodes");
                self.doc.sync().receive_sync_message(&mut self.peer, m).expect("a message applies");
            }
            let back = self.doc.sync().generate_sync_message(&mut self.peer);
            if let Some(m) = &back {
                let m = sync::Message::decode(&m.clone().encode()).expect("a message decodes");
                other.doc.sync().receive_sync_message(&mut other.peer, m).expect("a message applies");
            }
            if out.is_none() && back.is_none() {
                break;
            }
        }
    }

    fn insert(&mut self, at: usize, text: &str) {
        self.doc.splice_text(&self.text, at, 0, text).expect("an insert in range");
        self.doc.commit();
    }

    fn delete(&mut self, at: usize, len: usize) {
        self.doc.splice_text(&self.text, at, len as isize, "").expect("a delete in range");
        self.doc.commit();
    }

    fn text(&self) -> String {
        self.doc.text(&self.text).expect("the text object")
    }

    fn save(&mut self) -> Vec<u8> {
        self.doc.save()
    }

    fn load(bytes: &[u8]) -> Self {
        let doc = AutoCommit::load(bytes).expect("a save loads");
        let (_, text) = doc.get(ROOT, "text").expect("a readable root").expect("the text object");
        AutomergeText {
            doc,
            text,
            pair: false,
            peer: sync::State::new(),
        }
    }
}
