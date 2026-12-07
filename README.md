# A text CRDT benchmark

A CRDT (conflict-free replicated data type) is a data structure that several copies can edit
independently and then merge, all ending in the same state, with no conflicts to resolve by
hand. This repository measures Rust libraries that offer a CRDT for text: one harness, and one
short adapter per library (the code that drives that library's own API). Every library replays
the same edits, and the harness checks that each ends with the expected text before any figure
counts.

This harness is made by Alakazam Labs, who also make kessel-crdt, one of the libraries it
measures.

**Status: under construction.** No results are published from this repository yet.

## Terms

- **Workload**: one named sequence of edits (the list is below).
- **Size**: the number of edits a workload runs at.
- **Row**: one library used in one way, under one name. Every library has one row, named after
  it; kessel-crdt has two, `kessel-crdt` and `kessel-crdt-provisional` (see "Compared
  libraries"). A row's name is what a cell is given as `<library>`, and what the `library`
  column holds.
- **Cell**: one row on one workload at one size, run in its own process.
- **Figure**: one measured value of a cell (a time, a memory or save size, or a count). A cell
  prints each figure as one line, `library,version,workload,edits,run,metric,value`.
- **Round**: one pass over every cell. A full run is one warm-up round, then nine measured
  rounds. Each figure a result reports is the median of the nine measured rounds, with the
  lowest and the highest beside it.
- **Exchange**: in a two-author workload, the two authors sending each other their edits, after
  which both documents are up to date.

## What it measures, and its limit

Exactly one workload is real editing: the keystroke history of a LaTeX paper. Everything else
is synthetic, generated from fixed seeds (`harness/src/workload.rs`). Read the results as "this
trace and these shapes", not as "real editing in general".

The single-author workloads follow the shapes of the
[crdt-benchmarks](https://github.com/dmonad/crdt-benchmarks) suite by Kevin Jahns (its "B1: No
conflicts" set, MIT; see `NOTICE`), written here from their description, plus multilingual
variants whose characters take 1 to 4 bytes in UTF-8 (and 1 or 2 UTF-16 units), so that a
library that converts positions between units wrongly shows it:

`append`, `insert-string`, `prepend`, `random-insert`, `random-words`, `random-edits`,
`random-words-multilingual`, `random-edits-multilingual`.

They run at 6,000 and 60,000 edits (the full run's sizes, which `SIZES` can replace; see "The
full run"). For these, the expected text comes from the harness's own reference text
(`harness/src/reftext.rs`), a plain string that applies the same edits.

### The real trace, and its credit

The workload `automerge-paper` is the editing history of the paper "A Conflict-Free Replicated
JSON Datatype" by Martin Kleppmann and Alastair R. Beresford, published by Martin Kleppmann in
the [automerge-perf](https://github.com/automerge/automerge-perf) repository under the [Creative
Commons Attribution 4.0 International licence](https://creativecommons.org/licenses/by/4.0/) (CC
BY 4.0). It is used unchanged and is not stored in this repository: `tools/fetch_trace.sh`
downloads it at one pinned commit of that repository,
`da212e984c777d31ee7d888f82637288aa4c61d3`, and refuses it unless its sha256 matches the one in
the script. It always runs whole, so its size is given as `0` edits. The harness checks that
replaying it gives the trace's own final text before any library sees it.

### Two authors

Two authors work on one text: each makes 100 edits, then the two exchange their edits, and so
on. After each exchange both documents are up to date, and each author's next edits are made
against the text they then see. The workloads are `two-random-insert`, `two-random-words` and
`two-random-edits`; `two-insert-string` is one paste each, exchanged once. They run at the same
sizes as the single-author workloads, and a size counts the edits of both authors together: at
6,000 edits each author makes 3,000 (in `two-insert-string`, one paste of 3,000 characters).

Libraries may order concurrent insertions differently and all be correct. So for these workloads
the harness does not require the same text from every library, and the edits made between two
exchanges are made against the text that library's own documents agreed on: positions are drawn
the same way for every library, the texts they land in may differ. It requires, of each library
on its own, at every exchange: each author's document holds exactly what that author's edits
make of the shared text; after the exchange both documents hold the same text; and at the end
the text holds exactly the characters the authors typed and did not delete.

One cell is a different case and is labelled as such: `offline-two-random-words`, at 6,000 edits
only (3,000 for each author), whatever `SIZES` says. There each author makes all their edits
with no exchange, and everything is merged at the end, like two long offline branches. It is a
costly shape for a merge, it is not how the other cells work, and its times should not be read
as everyday collaboration.

## Compared libraries

Each library is used through its documented text type and runs on its documented default
settings, with one difference for kessel-crdt, given below; kessel-crdt additionally has a
labelled second row. Each is pinned to one exact published version in `harness/Cargo.toml`.

| library | version | licence | source |
|---|---|---|---|
| yrs | 0.28.1 | MIT | https://crates.io/crates/yrs/0.28.1 |
| automerge | 0.12.0 | MIT | https://crates.io/crates/automerge/0.12.0 |
| loro | 1.18.0 | MIT | https://crates.io/crates/loro/1.18.0 |
| diamond-types | 1.0.0 | ISC | https://crates.io/crates/diamond-types/1.0.0 |
| kessel-crdt | 0.0.1 | MIT OR Apache-2.0 | https://crates.io/crates/kessel-crdt/0.0.1 |

These libraries and their dependencies are fetched unmodified from crates.io at build time. They
are not redistributed here: this repository holds no copy of their source and publishes no built
binary or container.

The rows, how each is used, and what its document keeps (each row's own words are printed by
`bench describe`, and in `libraries.tsv` with every run):

| row | how it is used | what it keeps |
|---|---|---|
| `yrs` | `Doc::new()` defaults; one transaction per edit | the current text, and deleted items as markers without their text (deleted content is garbage-collected by default) |
| `automerge` | `AutoCommit::new()` defaults; one commit per edit | every change: the full editing history |
| `loro` | `LoroDoc::new()` defaults; one commit per edit | the full state and the full applied history |
| `diamond-types` | `ListCRDT::new()`; default encode options | its full operation log: every operation, with the text of every insertion |
| `kessel-crdt` | low-level API, default settings, with its multi-writer mode turned on (below); nothing is compacted; one change per edit | full history: every change in the document, and every change record kept for the host |
| `kessel-crdt-provisional` | a second kessel-crdt row using its compacting single-replica mode (the library's default settings, no optional features); one change per edit, and after every min(200, max(100, n/30)) edits (n: edits so far) the adapter compacts the document | the text, the deleted text and the changes since its latest compaction (at most 200); nothing from before it |

> Correction to the `kessel-crdt-provisional` row: it was first described as built with default settings and no optional features. The harness turned on kessel-crdt's optional unstable-multi-writer feature for every build, so this row's binary had that feature compiled in. The row uses the default single-writer configuration. Its only use of the feature is one setting that writes that same default, and it never runs the multi-writer exchange code. A rerun built without the feature (run aa1f7c4e) is published with the release, and this row's figures now come from it; the run of record's figures for this row are superseded. In that rerun, memory figures were identical with and without the feature. Of its 133 timings, 20 differed by more than the limits set before the run: 19 were slower with the feature, by up to 5% and mostly in the insert-string cells, and one was 6% faster. The other rows come from the run of record. Between the two runs, the same build's timings moved by up to 11% in some insert-string cells, so compare this row with the others there with care.

The difference for kessel-crdt: the calls that exchange edits between two documents, which the
two-author workloads need, are behind an optional feature, `unstable-multi-writer`, off by
default. The `kessel-crdt` row turns that feature on, and with it the library's multi-writer
mode; no other setting is changed. The provisional row does not use that mode, and runs the
single-author workloads and the trace only (`--no-default-features` builds without the feature,
with the provisional row alone).

The trade-off of the provisional row, beside the others: it keeps no edit history from before
its latest compaction, while automerge, loro and diamond-types keep their full editing history
(as does the `kessel-crdt` row), and yrs keeps deleted items without their text. The provisional
row's memory and save sizes are therefore not like for like with those rows; it is labelled
provisional wherever it prints.

Notes on each library's dependencies and advisories, in the same form for all:

- **yrs**: one dependency, smallstr 0.3.1, carries an "unmaintained" notice (RUSTSEC-2026-0215).
- **automerge**: none.
- **loro**: two dependencies, imbl and imbl-sized-chunks, are MPL-2.0. One dependency,
  atomic-polyfill 1.0.3, carries an "unmaintained" notice (RUSTSEC-2023-0089).
- **diamond-types**: one dependency, smartstring 1.0.1, is MPL-2.0 and carries an
  "unmaintained" notice (RUSTSEC-2026-0249). diamond-types 1.0.0 depends on a version of
  lz4_flex affected by RUSTSEC-2026-0041; the harness only decompresses data it produced itself.
- **kessel-crdt**: none.

Every dependency is under one of the licences `deny.toml` allows (MIT, Apache-2.0,
BSD-2-Clause, BSD-3-Clause, BSL-1.0, ISC, Zlib, Unicode-3.0), except the three MPL-2.0 ones
above; no MPL files are in this repository. `deny.toml` allows exactly those three by name, and
`tools/licences.py` fails if any other crate would need an exception. `deny.toml` ignores the
four advisories above, each with its reason: each "unmaintained" notice is for a dependency of
a library as published, which can't be replaced without changing the benchmarked version; and
RUSTSEC-2026-0041 (decompressing invalid data can expose the contents of uninitialised memory)
because the harness only decompresses data it produced itself. loro also depends on lz4_flex,
at 0.11.7, a version that advisory does not affect.

## What each figure includes

The same rules apply to every library. Four of the libraries keep everything inside the
document. kessel-crdt instead returns a change record for every edit, which the program using it
(its host) must keep, usually on disk; the adapter keeps them in memory. The figures count both:

- `replay_live_bytes`, `open_live_bytes`: memory in use after the replay, or after opening a
  save, for the document **and** anything the library leaves its host to keep.
- `replay_live_doc_bytes`, `open_live_doc_bytes`: the document alone. For a library that keeps
  everything inside the document this is the same figure.
- `saved_bytes`: the size of the library's own full save (see the next table).
- `host_record_bytes`: the bytes of the records the host keeps beside the document (0 for a
  library that keeps everything inside it). `host_bytes_also_in_save`: those of them the save
  already contains, so that "save plus records" counts them once. For `kessel-crdt-provisional`
  the save *is* its kept records, so all of them; for `kessel-crdt`, none.

The comparison uses the figures with everything the host keeps; the document-alone figures are
shown beside them, labelled as extra. Times (`*_ns`) and counts (`*_repeats`: how many times a
timed step ran in one round, see "The full run"; `exchanges`, `authors`, `host_records`) are
printed by the cell as well; `text_bytes` and `text_fnv1a64` identify the final text.

### What each library's save contains

The saves do not hold the same things, so their sizes are not like for like without this table.
Each entry quotes or follows the library's own source at the pinned version.

| library | the save used | what it holds |
|---|---|---|
| yrs 0.28.1 | `encode_state_as_update_v1` from an empty state vector | "full document state including pending updates and entire delete set". Deleted content is garbage-collected by default (`skip_gc` is `false`), so the save keeps which items were deleted, not their text. |
| automerge 0.12.0 | `save` | "the entirety of this document in a compact form": every change, so the full editing history. |
| loro 1.18.0 | `export(ExportMode::Snapshot)` | "full state + applied history". |
| diamond-types 1.0.0 | `oplog.encode(EncodeOptions::default())` | The default options are `ENCODE_FULL`: every operation (inserts and deletes, with their authors and parent versions) and the text of every insertion, compressed with LZ4, so the full editing history. Its option to store deleted text a second time is off. |
| kessel-crdt 0.0.1 | a checkpoint (the library's `checkpoint_cut`) | The current text and the identity and order of every character, deleted ones included, without deleted text. The editing history is in the change records the host keeps, counted as above. |

yrs's saved size can differ between rounds of the same cell: `Doc::new()` gives each document a
random 53-bit client id, and the save writes that id as a variable-length integer (7 bits per
byte) in every stored item's origin, so a smaller or larger id makes the save smaller or larger
(yrs 0.28.1: `src/doc.rs` lines 556 to 558, `src/block.rs` lines 119 to 122 and 787 to 791,
`src/updates/encoder.rs` lines 91 to 93).

## The correctness check

Before any figure is taken, every row replays the workload and its text is compared with the
expected text, byte for byte, and again after a save and a load. A cell whose text differs prints
no figure, only the reason, and exits 1. On the single-author workloads every library must
therefore end byte-equal to every other.

## Running it

Every command below runs from the repository root.

### What you need

- **Linux**: the scripts read `/proc` and `/sys`, use `sha256sum` and pin cells with `taskset`.
- **rustup**: it reads `rust-toolchain.toml` here and installs that toolchain (Rust 1.99.1, with
  rustfmt and clippy). Results are only given for that toolchain.
- **cargo-deny**: `cargo install --locked cargo-deny@0.22.2`.
- **Python 3.11 or later** (`tools/licences.py` uses `tomllib`), **curl**, **sha256sum**
  (coreutils) and **taskset** (util-linux).
- Network access to crates.io and to raw.githubusercontent.com (for the trace).
- Run time, memory and disk for a full run: given with the first published results, from
  that run.

### Checks, then a small run

```
cargo deny --locked check   # licences, bans, sources, advisories
sh tools/step1.sh           # resolve, dependency trees, licences, build
sh tools/step2.sh           # format, lints, tests, every cell at 6,000 edits, and the trace
```

Each prints one verdict line per check, and its last line is the overall verdict. `step1.sh`
copies `Cargo.lock` to `out/step1/`. `step2.sh` runs every single-author and two-author cell at
6,000 edits (the size is fixed) and every row on the whole trace, once each; it fetches the trace
itself, into a temporary folder, and removes that folder at the end. `tools/run.sh` does not
run these checks itself: run them first, and run it only once all three pass.

### The full run

```
sh tools/run.sh [--warm] [LARGE]
```

It deletes `target-job/` and builds from nothing into it, as a step of its own. Then it fetches
the trace (into a temporary folder, removed at the end), waits for a quiet machine (see "The
machine"), runs one warm-up round and nine measured rounds at 6,000 and 60,000
edits, and writes to `out/run/`:

- `rows.csv`: every figure line of the run, as `library,version,workload,edits,run,metric,value`
  (`run` is `warm` for the warm-up round, then `1` to `9`; in each measured round one cell per
  row, `random-edits` at the first size, runs a second time, labelled `Na`, "again", beside its
  first run `N`, to check that the machine agrees with itself);
- `libraries.tsv` (each row's version, settings and what it keeps), `notrun.tsv` (cells a row
  does not run, each once; the report prints them as "not run (single author only)", the
  words that row's description ends with), `machine-start.txt` and `machine-end.txt`;
- `results.html`, the report, from `report/report.py`. It prints whether the run is valid, and
  an invalid run's page says so at the top.

Each figure in the report is the median of the nine measured rounds, with the lowest and the
highest beside it. A timed step that takes less than a second runs several times within its
cell, and its figure is the mean of those passes; how many passes is settled once per cell in the
warm-up round (repeating the step until one second has passed) and kept for every measured round.

The arguments: `--warm`, if given, must come first. It skips the cold-build check (next
paragraph) and keeps `target-job/` from an earlier run instead of deleting it, for a quick try
that is not a result to publish; everything else, the warm-up round included, runs as without
it. `LARGE`, if given, is one more size (a number of edits, such as `600000`) for `append` and
`insert-string` only. The environment variable `SIZES` replaces the two sizes, as a quoted list
(for example `SIZES="6000"`), for every single-author and two-author workload except the offline
cell and the trace.

The cold-build check: the run turns off any compiler wrapper (`RUSTC_WRAPPER`) and sccache,
builds in its own `target-job/`, and prints these settings. It cannot see every build cache: if
your machine or CI runner restores one, say so by setting `BENCH_HAS_BUILD_CACHE` to anything
non-empty, and the run refuses (exit status 5).

### The machine

Every cell is pinned to one CPU: the last one in the list of CPUs the run's process may use
(`Cpus_allowed_list` in `/proc/self/status`). To choose it, start the run under `taskset`: with
`taskset -c 2-7 sh tools/run.sh` the cells run on CPU 7. A machine with only one CPU cannot give
a valid run, since the idle check below needs at least one other CPU.

Before the first cell, `tools/settle.sh` waits until the machine is quiet, so that the build
(or anything else that ran just before) does not carry into the timed cells. Quiet means
either the 1-minute load average is below 0.5, or all CPUs together were busy for at most 2% of
the last 60 s (from the kernel's tick counts; a load average falls slowly, the ticks show an
idle machine at once). It checks every 5 s and prints each reading as it waits. It waits at most
10 minutes; set `SETTLE_MAX_S` (seconds) to change that. If the machine is still not quiet then,
the run ends there, before any cell, and is invalid: it says `machine not quiet: load X after
Y s`. `--warm` waits the same way, so a quick try also shows whether the machine is quiet enough;
on a busy machine give it a short `SETTLE_MAX_S`. What it saw, the load at the start among it, is
written into `machine-start.txt` (`settle_*` lines).

`report/report.py` marks a run valid only if all of these hold:

- the machine was quiet when timing started, by the rule above, from the `settle_*` lines;
- the other CPUs (every CPU of the machine other than the pinned one, as `/proc/stat` lists
  them, whether or not the run may use them, taken together) were busy for at most 2% of the
  run, from the kernel's tick counts at the start and the end;
- no thermal throttling was counted during the run;
- for every row, the cell run twice per round agrees with itself: the medians of `N` and `Na`
  are within 2% of each other, and every single round within 5%;
- every `--expect` setting matches the machine at the start and at the end. `tools/run.sh`
  passes three: `governor=performance`, `turbo_off=1` and `smt_active=0`.

So the full run needs the CPU frequency fixed (a `performance` governor, turbo off) and SMT
(hyper-threading) off; setting these usually needs root. `turbo_off` is read from
`/sys/devices/system/cpu/intel_pstate/no_turbo`, so a machine without that file reads
`unreadable` there and cannot give a valid run. `tools/machine.sh` prints 16 facts about the machine at the start and the
end: the CPU model, threads and cores, SHA extensions (hardware hashing, which kessel-crdt's
dependency sha2 uses when the CPU has it), kernel, libc, memory, swap in use, governor, turbo,
SMT, load, CPU tick counts, the pinned CPU, the throttle count and the Rust version. It prints no
host name or address. To check other settings, rerun the report with them: `python3 -I
report/report.py out/run --expect governor=performance turbo_off=1 smt_active=0` (any
`key=value` that `machine.sh` prints).

Times depend on the machine they ran on.

### One cell by hand

```
cargo build --release --locked --bins
target/release/bench libraries
target/release/bench describe
target/release/bench <library> <workload> <edits> [run]
target/release/bench-mem <library> <workload> <edits> [run]
```

`bench` prints a cell's time and size figures on the system allocator; `bench-mem` prints its
memory figures from a counting allocator (and no times, since counting would distort them).
`bench libraries` lists the row names a cell accepts as `<library>`; `bench describe` prints
each row's version, settings and what it keeps. `run` is a label for the `run` column (default
`0`). For `automerge-paper`, give `0` edits and set `CRDT_BENCH_TRACE` to the path `sh
tools/fetch_trace.sh DIR` prints (it downloads into `DIR`). Exit status: 0 when the figures are
printed, 1 when the text does not match, 2 for a usage error or an unknown row, 3 when that row
does not run that workload.

### Rerunning a published result (when results are published)

No result is published yet. Each published result will name four things, and together with the
summary rule above (the median of nine measured rounds) they are enough to rerun it:

1. **The commit** of this repository it ran at. Every library is pinned to one exact version in
   `harness/Cargo.toml`, and the version column is read from `Cargo.lock` when the harness is
   built, for all five libraries (`harness/build.rs`), so it names the version actually built;
   the build fails unless the lock holds exactly one copy of each library, from crates.io.
2. **`Cargo.lock`**, committed here, with each crate's checksum; every build is `--locked`, so
   nothing resolves again. A result names the lock's sha256; if yours differs, you are not
   building what was measured.
3. **The toolchain**: `rust-toolchain.toml` at that commit.
4. **The trace**, at its pinned commit, which `tools/fetch_trace.sh` checks against its pinned
   sha256, and **the machine**, as `tools/machine.sh` prints it.

## Licence

This repository is licensed under either of the MIT licence (`LICENSE-MIT`) or the Apache
License, Version 2.0 (`LICENSE-APACHE`), at your option. `NOTICE` credits the trace and the
workloads and names the libraries used under their own licences. To report a security problem,
see `SECURITY.md`.
