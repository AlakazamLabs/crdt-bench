//! kessel-crdt (the published crate, pinned like the others): one
//! document with one text root, the default `Config`, one change per edit.
//!
//! This library leaves storage to its host: every change returns a record the host keeps, and
//! a document is opened from records. The adapter is that host, in memory: it keeps each
//! record as the edit returns it (inside the timed replay), and a save is the store the
//! library's `checkpoint_cut` returns (the checkpoint's own header record, then the checkpoint's
//! records), framed with a 4-byte length each (4 bytes per record of the saved size are that
//! framing). The key, secret and nonce below are values a host must supply; they are not tuning.
//!
//! Because the change records live with the host, every memory and size figure is printed twice
//! for this library: the document alone, and the document with the records this adapter holds
//! (`host_held`). A host would usually keep them on disk.
//!
//! Two rows share this adapter ([`Path`]). [`LowLevel`] is the description above, in the
//! library's multi-writer mode (feature `unstable-multi-writer`, single-replica mode off), where
//! the stable point moves only when the host sets it, and this adapter never does. [`Provisional`]
//! is a second row using the library's compacting single-replica mode (its default), through the
//! same public API, where the stable point follows the document's head by itself (each change
//! returns an S record, which the adapter keeps): every min(200, max(100, n/30)) changes it cuts
//! the store and adopts the cut, so the records before the cut are dropped and no edit history
//! from before it is kept. It is labelled as provisional wherever it prints.

use kessel_crdt::admit::{DigestKey, StoreNonce, StoreSecret};
use kessel_crdt::api::{Config, Engine, ReadText};
use kessel_crdt::change::{Edit, EditOptions};
use kessel_crdt::codec::format::RecordIndex;
use kessel_crdt::engine::Doc;
use kessel_crdt::history::RecordSource;
use kessel_crdt::schema::{Root, RootKind, Schema};
use kessel_crdt::text::Hunk;
use kessel_crdt::AgentId;
use std::marker::PhantomData;

use crate::{HostHeld, TextCrdt, Unit};

const ROOT: &str = "text";

fn schema() -> Schema {
    Schema::default().with_root(Root::new(ROOT, RootKind::Text))
}

/// The configuration of author `id`'s document: the default, with the values a host must
/// supply (one key for the shared document; a secret and a nonce for each author's own store),
/// and single-replica mode as the row's [`Path`] says. Without feature `kessel-multi` the
/// library's default (single-replica mode on) is the only mode built.
fn config(id: u64, single_replica: bool) -> Config {
    let mut nonce = [3; 16];
    nonce[..8].copy_from_slice(&id.to_be_bytes());
    let config = Config::new(DigestKey::from_bytes([1; 32]))
        .with_store_secret(StoreSecret::from_bytes([2; 32]))
        .with_store_nonce(StoreNonce::from_bytes(nonce));
    with_mode(config, single_replica)
}

#[cfg(feature = "kessel-multi")]
fn with_mode(config: Config, single_replica: bool) -> Config {
    config.with_single_replica(single_replica)
}

#[cfg(not(feature = "kessel-multi"))]
fn with_mode(config: Config, single_replica: bool) -> Config {
    assert!(single_replica, "multi-writer mode needs feature kessel-multi");
    config
}

/// The host's records, in memory.
#[derive(Default)]
struct Records {
    list: Vec<Vec<u8>>,
    bytes: u64,
}

impl Records {
    fn push(&mut self, record: Vec<u8>) {
        self.bytes += record.len() as u64;
        self.list.push(record);
    }
}

impl RecordSource for Records {
    fn len(&self) -> u64 {
        self.list.len() as u64
    }
    fn byte_len(&self) -> u64 {
        self.bytes
    }
    fn is_empty(&self) -> bool {
        self.list.is_empty()
    }
    fn read(&self, at: RecordIndex) -> Option<Vec<u8>> {
        self.list.get(at.0 as usize).cloned()
    }
    fn record_len(&self, at: RecordIndex) -> Option<u64> {
        self.list.get(at.0 as usize).map(|r| r.len() as u64)
    }
}

/// Which way a row uses the library.
pub trait Path {
    const NAME: &'static str;
    const CONFIG: &'static str;
    const RETAINS: &'static str;
    /// Whether the stable point follows the head (the library's single-replica mode), and the
    /// adapter cuts.
    const STABLE_AT_HEAD: bool;
}

/// The low-level API with its defaults and nothing else.
pub struct LowLevel;

impl Path for LowLevel {
    const NAME: &'static str = "kessel-crdt";
    const CONFIG: &'static str = "low-level API, default Config but multi-writer (feature unstable-multi-writer, single-replica mode off), no other optional features; the stable point is never moved, so nothing is compacted; one change per edit; change records kept in memory by the adapter";
    const RETAINS: &'static str = "full history: every change inside the document, plus every change record held for the host";
    const STABLE_AT_HEAD: bool = false;
}

/// A single writer that moves the stable point and cuts its store, through the public API.
pub struct Provisional;

impl Path for Provisional {
    const NAME: &'static str = "kessel-crdt-provisional";
    const CONFIG: &'static str = "provisional: low-level API, default Config (single-replica mode: the stable point follows the latest change, and its record is kept; compaction on), no optional features; every min(200, max(100, n/30)) changes (n: changes so far) the adapter cuts the store and adopts the cut, inline, so the cut is inside the timed replay (a host could cut on a background thread instead); nothing is purged; one change per edit; records kept in memory by the adapter; single author only";
    const RETAINS: &'static str = "the text, the deleted text and the changes since its latest compaction (at most 200); nothing from before it";
    const STABLE_AT_HEAD: bool = true;
}

/// How many changes until the next cut, with `n` changes so far.
fn cadence(n: u64) -> u64 {
    (n / 30).clamp(100, 200)
}

pub struct KesselText<P: Path = LowLevel> {
    doc: Doc,
    records: Records,
    agent: AgentId,
    /// Changes so far, changes since the last cut, and cuts so far ([`Provisional`] only).
    changes: u64,
    since_cut: u64,
    cuts: u64,
    path: PhantomData<P>,
}

impl<P: Path> KesselText<P> {
    fn author(id: u64) -> Self {
        let doc = Doc::new(schema(), config(id, P::STABLE_AT_HEAD)).expect("a new document");
        let mut records = Records::default();
        for record in doc.encode_records(&Records::default()).expect("the header record") {
            records.push(record.into_vec());
        }
        Self::over(doc, records, id)
    }

    fn over(doc: Doc, records: Records, id: u64) -> Self {
        KesselText {
            doc,
            records,
            agent: AgentId::new(id).expect("an agent id"),
            changes: 0,
            since_cut: 0,
            cuts: 0,
            path: PhantomData,
        }
    }

    fn edit(&mut self, hunk: Hunk) {
        let edit = Edit::Text {
            root: ROOT.into(),
            hunks: vec![hunk],
        };
        let change = self
            .doc
            .edit_as(self.agent, &[edit], &EditOptions::default(), &self.records)
            .expect("an edit in range");
        // the change's record, then (single-replica mode only) the stable point's record it took, in that order
        for record in [change.record, change.stable_record].into_iter().flatten() {
            self.records.push(record.into_vec());
        }
        if P::STABLE_AT_HEAD {
            self.settle();
        }
    }

    /// The single writer's step after an edit (the stable point already follows the head):
    /// when enough changes have gathered, the store is cut.
    fn settle(&mut self) {
        self.changes += 1;
        self.since_cut += 1;
        if self.since_cut >= cadence(self.changes) {
            self.cut();
        }
    }

    /// Cut the store and adopt the cut, the way the library documents it for a host, but on
    /// this thread: fork, cut the fork, adopt, and keep the new generation's records only.
    fn cut(&mut self) {
        self.cuts += 1;
        let mut nonce = [5; 16];
        nonce[..8].copy_from_slice(&self.cuts.to_be_bytes());
        let fork = self.doc.fork(None, StoreNonce::from_bytes(nonce)).expect("a fork at the head");
        let mut cut = fork.cut(&self.records).expect("a cut");
        let adopted = self.doc.adopt_cut(&mut cut, &self.records).expect("the cut is adopted");
        let mut next = Records::default();
        for record in cut.records().expect("a cut holds its records").iter().chain(&adopted.resealed) {
            next.push(record.as_bytes().to_vec());
        }
        self.records = next;
        self.since_cut = 0;
    }
}

impl<P: Path> TextCrdt for KesselText<P> {
    const NAME: &'static str = P::NAME;
    /// The version as resolved in Cargo.lock (harness/build.rs).
    const VERSION: &'static str = env!("BENCH_VERSION_KESSEL_CRDT");
    /// Text hunks count UTF-8 bytes.
    const UNIT: Unit = Unit::Bytes;
    const CONFIG: &'static str = P::CONFIG;
    const RETAINS: &'static str = P::RETAINS;
    /// With several authors the stable point is what every author has, which a sync layer
    /// works out; the provisional row has none, so it runs alone.
    const SEVERAL_AUTHORS: bool = !P::STABLE_AT_HEAD;

    fn new() -> Self {
        Self::author(1)
    }

    fn group(n: usize) -> Vec<Self> {
        (1..=n as u64).map(Self::author).collect()
    }

    /// What `other` holds past this document's version vector, as the parts the library cuts
    /// it into, each checked as a relayed update and applied in order. Without feature
    /// `kessel-multi` only the provisional row is built, and it runs alone.
    fn sync_from(&mut self, other: &mut Self) {
        #[cfg(feature = "kessel-multi")]
        {
            use kessel_crdt::{admit::Admission, Untrusted};
            let have = self.doc.encode_version_vector().expect("a version vector");
            let parts = other.doc.encode_diff_parts_from(Untrusted(have.as_bytes()), &other.records).expect("a diff");
            for part in parts {
                let checked = self
                    .doc
                    .check_update(Untrusted(part.as_bytes()), Admission::relay(), &self.records)
                    .expect("a relayed part checks");
                let change = self.doc.apply_without_hunks(checked, &self.records).expect("a relayed part applies");
                for record in [change.record, change.stable_record].into_iter().flatten() {
                    self.records.push(record.into_vec());
                }
            }
        }
        #[cfg(not(feature = "kessel-multi"))]
        {
            let _ = other;
            unreachable!("without feature kessel-multi only the provisional row is built, and it runs alone");
        }
    }

    fn insert(&mut self, at: usize, text: &str) {
        self.edit(Hunk {
            start: at,
            end: at,
            insert: text.to_owned(),
        });
    }

    fn delete(&mut self, at: usize, len: usize) {
        self.edit(Hunk {
            start: at,
            end: at + len,
            insert: String::new(),
        });
    }

    fn text(&self) -> String {
        self.doc.text(ROOT).expect("the text root")
    }

    /// [`LowLevel`]: the checkpoint cut, a whole new store (the checkpoint's own header, which
    /// the checkpoint is sealed over, then its records; the store's record 0 is a new store's
    /// header and doesn't open a checkpoint). [`Provisional`]: the host's store as it stands (the
    /// last cut plus the records since), which is what such a host has on disk.
    fn save(&mut self) -> Vec<u8> {
        if P::STABLE_AT_HEAD {
            let mut out = Vec::with_capacity(self.records.bytes as usize + 4 * self.records.list.len());
            for record in &self.records.list {
                out.extend_from_slice(&(record.len() as u32).to_le_bytes());
                out.extend_from_slice(record);
            }
            return out;
        }
        let store = self.doc.checkpoint_cut(&self.records).expect("a checkpoint cut");
        let mut out = Vec::with_capacity(store.iter().map(|record| 4 + record.as_bytes().len()).sum());
        for record in &store {
            out.extend_from_slice(&(record.as_bytes().len() as u32).to_le_bytes());
            out.extend_from_slice(record.as_bytes());
        }
        out
    }

    fn host_held(&self) -> HostHeld {
        let list = &self.records.list;
        let buffers: usize = list.iter().map(Vec::capacity).sum();
        HostHeld {
            records: list.len() as u64,
            bytes: self.records.bytes,
            // the provisional row's save is these records themselves; the low-level row's save
            // shares none of them (its header is the checkpoint's own, not record 0)
            also_in_save: if P::STABLE_AT_HEAD { self.records.bytes } else { 0 },
            heap: (buffers + list.capacity() * std::mem::size_of::<Vec<u8>>()) as u64,
        }
    }

    fn load(bytes: &[u8]) -> Self {
        let mut records = Records::default();
        let mut rest = bytes;
        while let Some((len, tail)) = rest.split_first_chunk::<4>() {
            let (record, tail) = tail.split_at(u32::from_le_bytes(*len) as usize);
            records.push(record.to_vec());
            rest = tail;
        }
        let (doc, _) = Doc::load(schema(), config(1, P::STABLE_AT_HEAD), &records)
            .unwrap_or_else(|f| panic!("a save loads: refused {} at record {:?}: {:?}", f.refusal.code().0, f.record, f.refusal));
        Self::over(doc, records, 1)
    }
}
