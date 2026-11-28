//! `bench <library> <workload> <edits> [run]`: the time and size rows of one cell, in one
//! process, on the system allocator. See `crdt_text_bench::cli` for the output.

use crdt_text_bench::cli::{parse, run, Measurement};
use crdt_text_bench::run::{concurrent, exchanging, timing, Row};
use crdt_text_bench::{workload, TextCrdt};

struct Timing;

impl Measurement for Timing {
    fn rows<T: TextCrdt>(&self, workload: &str, edits: usize) -> Result<Vec<Row>, String> {
        if workload::EXCHANGING.contains(&workload) {
            exchanging::<T>(workload, edits)
        } else if let Some(shape) = workload.strip_prefix("offline-").filter(|_| workload::OFFLINE.contains(&workload)) {
            // the long-offline case: no exchange until every author has finished
            concurrent::<T>(shape, edits)
        } else if workload::CONCURRENT.contains(&workload) {
            concurrent::<T>(workload, edits)
        } else {
            timing::<T>(workload, edits)
        }
    }
}

fn main() {
    run(&parse("bench"), Timing);
}
