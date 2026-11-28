//! diamond-types: a `ListCRDT` (an operation log and its checked-out text), one agent, default
//! encoding options.

use diamond_types::list::encoding::EncodeOptions;
use diamond_types::list::ListCRDT;
use diamond_types::AgentId;

use crate::{TextCrdt, Unit};

pub struct DiamondText {
    doc: ListCRDT,
    agent: AgentId,
}

impl TextCrdt for DiamondText {
    const NAME: &'static str = "diamond-types";
    /// The version as resolved in Cargo.lock (harness/build.rs).
    const VERSION: &'static str = env!("BENCH_VERSION_DIAMOND_TYPES");
    /// Positions count Unicode scalar values.
    const UNIT: Unit = Unit::Scalars;
    const CONFIG: &'static str =
        "ListCRDT::new(); default encode options; an exchange sends the whole log (both documented calls were timed; this is the faster)";
    const RETAINS: &'static str = "its operation log under the default encode options";

    fn new() -> Self {
        let mut doc = ListCRDT::new();
        let agent = doc.get_or_create_agent_id("bench");
        DiamondText { doc, agent }
    }

    fn group(n: usize) -> Vec<Self> {
        (1..=n)
            .map(|id| {
                let mut doc = ListCRDT::new();
                let agent = doc.get_or_create_agent_id(&format!("author{id}"));
                DiamondText { doc, agent }
            })
            .collect()
    }

    /// The sender encodes its whole operation log; the receiver takes what it lacks. (The crate
    /// can also encode from a given version, `OpLog::encode_from`. Both were timed on these
    /// workloads, and sending the whole log was the faster of the two for this library at
    /// every size tried, so that is what this adapter uses.)
    fn sync_from(&mut self, other: &mut Self) {
        let log = other.doc.oplog.encode(EncodeOptions::default());
        self.doc.merge_data_and_ff(&log).expect("a log merges");
    }

    fn insert(&mut self, at: usize, text: &str) {
        self.doc.insert(self.agent, at, text);
    }

    fn delete(&mut self, at: usize, len: usize) {
        self.doc.delete(self.agent, at..at + len);
    }

    fn text(&self) -> String {
        self.doc.branch.content().to_string()
    }

    fn save(&mut self) -> Vec<u8> {
        self.doc.oplog.encode(EncodeOptions::default())
    }

    fn load(bytes: &[u8]) -> Self {
        let mut doc = ListCRDT::load_from(bytes).expect("a save loads");
        let agent = doc.get_or_create_agent_id("bench");
        DiamondText { doc, agent }
    }
}
