//! The memory figures hold together: for every row on every single-author workload, the peak
//! during the replay is at least the memory held after it, and the same for an open. Runs the
//! real `bench-mem` binary (its counting allocator is the one the figures come from), one
//! process per cell, as the run does.

use std::collections::HashMap;
use std::process::Command;

const WORKLOADS: [&str; 8] = [
    "append",
    "insert-string",
    "prepend",
    "random-insert",
    "random-words",
    "random-edits",
    "random-words-multilingual",
    "random-edits-multilingual",
];
const EDITS: &str = "6000";

fn output(binary: &str, args: &[&str]) -> (i32, String) {
    let out = Command::new(binary).args(args).output().expect("the binary runs");
    (out.status.code().unwrap_or(-1), String::from_utf8(out.stdout).expect("utf-8 output"))
}

#[test]
fn peak_is_at_least_live_for_every_row() {
    let (rc, libs) = output(env!("CARGO_BIN_EXE_bench"), &["libraries"]);
    assert_eq!(rc, 0, "bench libraries");
    let libs: Vec<&str> = libs.split_whitespace().collect();
    assert!(!libs.is_empty(), "no rows listed");
    let mut wrong = Vec::new();
    let mut cells = 0;
    for lib in libs.iter().copied() {
        for w in WORKLOADS {
            let (rc, rows) = output(env!("CARGO_BIN_EXE_bench-mem"), &[lib, w, EDITS, "test"]);
            assert_eq!(rc, 0, "bench-mem {lib} {w} {EDITS} exited {rc}");
            let figures: HashMap<&str, u128> = rows
                .lines()
                .filter_map(|line| {
                    let f: Vec<&str> = line.split(',').collect();
                    (f.len() == 7).then(|| (f[5], f[6].parse().expect("a number")))
                })
                .collect();
            for (peak, live) in [("replay_peak_bytes", "replay_live_bytes"), ("open_peak_bytes", "open_live_bytes")] {
                let (p, l) = (figures[peak], figures[live]);
                if p < l {
                    wrong.push(format!("{lib} {w} {EDITS}: {peak} {p} < {live} {l}"));
                }
            }
            cells += 1;
        }
    }
    assert_eq!(cells, libs.len() * WORKLOADS.len());
    assert!(wrong.is_empty(), "peak below live in {} cases:\n{}", wrong.len(), wrong.join("\n"));
}
