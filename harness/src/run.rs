//! One cell: one library on one workload. The premise is checked first, untimed; a cell whose
//! library does not end with the reference text reports nothing else.

use std::time::{Duration, Instant};

use crate::reftext::convert;
use crate::{apply, replay, trace, workload, TextCrdt, UnitOp};

/// One measured value of a cell.
pub type Row = (&'static str, u128);

/// The shortest span a timed step is measured over: a shorter step is repeated to fill it.
const MIN_TIMED: Duration = Duration::from_secs(1);
/// The most repeats of one timed step.
const MAX_REPS: u128 = 1_000_000;
/// Names the pass counts of the three timed steps (replay, save, open) as "R:S:O". Without it
/// a cell calibrates: each step repeats until MIN_TIMED of it has been timed. With it each
/// step runs exactly its count, so every measured round of a cell does the same work.
pub const REPEATS_ENV: &str = "CRDT_BENCH_REPEATS";

/// The fixed pass counts, when the environment names them.
fn fixed_repeats() -> Result<Option<[u128; 3]>, String> {
    let text = match std::env::var(REPEATS_ENV) {
        Ok(text) if !text.is_empty() => text,
        _ => return Ok(None),
    };
    let counts: Vec<u128> = text.split(':').filter_map(|c| c.parse().ok()).filter(|&c| c > 0).collect();
    match <[u128; 3]>::try_from(counts) {
        Ok(counts) => Ok(Some(counts)),
        Err(_) => Err(format!("{REPEATS_ENV} must be three counts R:S:O, got {text:?}")),
    }
}

/// Whether a timed step has run often enough: its fixed count, or the calibration floor.
fn enough(spent: Duration, reps: u128, fixed: Option<u128>) -> bool {
    match fixed {
        Some(count) => reps >= count,
        None => spent >= MIN_TIMED || reps >= MAX_REPS,
    }
}
/// How many other authors' documents take the merged state back and are compared with it.
const CHECKED: usize = 3;

/// The process's heap, as a counting allocator sees it.
pub trait Heap {
    /// Bytes allocated and not yet freed.
    fn live(&self) -> u64;
    /// The highest `live` since the last [`Heap::reset_peak`].
    fn peak(&self) -> u64;
    /// Start a new peak from the current `live`.
    fn reset_peak(&self);
}

/// The workload in `T`'s unit and the text it must end with, after checking that `T` ends with
/// that text, before and after a save and load.
fn checked<T: TextCrdt>(name: &str, edits: usize) -> Result<(Vec<UnitOp>, String), String> {
    let ops = if name == trace::NAME {
        trace::load(edits)?
    } else {
        workload::generate(name, edits).ok_or_else(|| format!("unknown workload {name}"))?
    };
    let (unit_ops, expected) = convert(&ops, T::UNIT);
    let mut doc: T = replay(&unit_ops);
    if doc.text() != expected {
        return Err(format!("{} on {name}: text differs from the reference", T::NAME));
    }
    let saved = doc.save();
    if T::load(&saved).text() != expected {
        return Err(format!("{} on {name}: text differs after save and load", T::NAME));
    }
    Ok((unit_ops, expected))
}

/// The 64-bit FNV-1a hash of `bytes`.
fn fnv1a64(bytes: &[u8]) -> u64 {
    bytes
        .iter()
        .fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ u64::from(*b)).wrapping_mul(0x0000_0100_0000_01b3))
}

/// The value at quantile `q` (0 to 1) of `sorted`, by the nearest-rank rule.
fn quantile(sorted: &[u64], q: f64) -> u64 {
    let rank = (q * sorted.len() as f64).ceil() as usize;
    sorted[rank.clamp(1, sorted.len()) - 1]
}

/// What two clock reads around nothing cost: the median of many.
fn clock_overhead_ns() -> u64 {
    let mut samples: Vec<u64> = (0..10_001)
        .map(|_| {
            let t = Instant::now();
            t.elapsed().as_nanos() as u64
        })
        .collect();
    samples.sort_unstable();
    samples[samples.len() / 2]
}

/// The time rows of a cell: the whole replay, each edit on its own (a second replay), the save,
/// and the open (load, read the whole text, make one edit).
pub fn timing<T: TextCrdt>(name: &str, edits: usize) -> Result<Vec<Row>, String> {
    let (unit_ops, expected) = checked::<T>(name, edits)?;
    let mut rows: Vec<Row> = Vec::new();

    // A step shorter than MIN_TIMED is repeated, and its figure is the mean of the passes (the
    // count is printed beside it). The count is found once, in a calibrating run, and given
    // to every measured run. Only the step itself is timed: dropping the previous pass's
    // document or bytes is not.
    let fixed = fixed_repeats()?;
    let count = |step: usize| fixed.map(|f| f[step]);
    let t = Instant::now();
    let mut doc: T = replay(&unit_ops);
    let mut spent = t.elapsed();
    let mut reps: u128 = 1;
    while !enough(spent, reps, count(0)) {
        let t = Instant::now();
        let again: T = replay(&unit_ops);
        spent += t.elapsed();
        doc = again;
        reps += 1;
    }
    rows.push(("apply_all_ns", spent.as_nanos() / reps));
    rows.push(("apply_all_repeats", reps));

    let t = Instant::now();
    let mut saved = doc.save();
    let mut spent = t.elapsed();
    let mut reps: u128 = 1;
    while !enough(spent, reps, count(1)) {
        let t = Instant::now();
        let again = doc.save();
        spent += t.elapsed();
        saved = again;
        reps += 1;
    }
    rows.push(("save_ns", spent.as_nanos() / reps));
    rows.push(("save_repeats", reps));
    rows.push(("saved_bytes", saved.len() as u128));
    let held = doc.host_held();
    rows.push(("host_records", held.records as u128));
    rows.push(("host_record_bytes", held.bytes as u128));
    rows.push(("host_bytes_also_in_save", held.also_in_save as u128));

    let mut spent = Duration::ZERO;
    let mut reps: u128 = 0;
    loop {
        let t = Instant::now();
        let mut opened = T::load(&saved);
        let read = opened.text();
        opened.insert(0, "x");
        spent += t.elapsed();
        reps += 1;
        if read != expected {
            return Err(format!("{} on {name}: text differs in the timed open", T::NAME));
        }
        if enough(spent, reps, count(2)) {
            break;
        }
    }
    rows.push(("open_read_edit_ns", spent.as_nanos() / reps));
    rows.push(("open_repeats", reps));
    drop(doc);

    let mut each: Vec<u64> = Vec::with_capacity(unit_ops.len());
    let mut doc = T::new();
    for op in &unit_ops {
        let t = Instant::now();
        if op.del > 0 {
            doc.delete(op.at, op.del);
        }
        if !op.ins.is_empty() {
            doc.insert(op.at, &op.ins);
        }
        each.push(t.elapsed().as_nanos() as u64);
    }
    each.sort_unstable();
    rows.push(("edit_p50_ns", quantile(&each, 0.50) as u128));
    rows.push(("edit_p95_ns", quantile(&each, 0.95) as u128));
    rows.push(("edit_p99_ns", quantile(&each, 0.99) as u128));
    rows.push(("edit_max_ns", quantile(&each, 1.0) as u128));
    rows.push(("clock_overhead_ns", clock_overhead_ns() as u128));
    rows.push(("text_bytes", expected.len() as u128));
    Ok(rows)
}

/// How an `Err` starts when a row does not run a workload at all (not a failed premise).
pub const NOT_APPLICABLE: &str = "NOT-APPLICABLE";

/// The rows of a several-author cell. Every author edits their own document with no exchange
/// (timed together as `local_apply_ns`); then the first author's document takes everything
/// from each other one, and up to three others take everything back from it (`merge_ns`).
///
/// Different libraries may order concurrent insertions differently and all be correct, so
/// this cell does NOT require the same text from every library. It requires, of one library:
/// the documents brought up to date end with the same text; that text holds exactly the characters
/// the authors' own final texts hold; and each author's characters appear in it in that
/// author's own order (authors share no character, so this is an exact comparison).
pub fn concurrent<T: TextCrdt>(name: &str, edits: usize) -> Result<Vec<Row>, String> {
    if !T::SEVERAL_AUTHORS {
        return Err(format!("{NOT_APPLICABLE} {} runs single-author workloads only", T::NAME));
    }
    let authors = workload::generate_concurrent(name, edits).ok_or_else(|| format!("unknown workload {name}"))?;
    let converted: Vec<(Vec<UnitOp>, String)> = authors.iter().map(|ops| convert(ops, T::UNIT)).collect();
    let mut rows: Vec<Row> = Vec::new();

    let mut docs = T::group(converted.len());
    let t = Instant::now();
    for (doc, (ops, _)) in docs.iter_mut().zip(&converted) {
        apply(doc, ops);
    }
    rows.push(("local_apply_ns", t.elapsed().as_nanos()));
    for (k, (doc, (_, own))) in docs.iter().zip(&converted).enumerate() {
        if doc.text() != *own {
            return Err(format!(
                "{} on {name}: author {k}'s own text differs from the reference before any exchange",
                T::NAME
            ));
        }
    }

    // The first author's document takes everything from every other one; then up to CHECKED
    // others take everything back from it. With many authors, bringing EVERY document up to
    // date would hold one full copy per author in memory, which measures the harness, not the
    // library; convergence is checked on the first document and those CHECKED others.
    let t = Instant::now();
    let (first, rest) = docs.split_first_mut().ok_or("a workload with no author")?;
    for other in rest.iter_mut() {
        first.sync_from(other);
    }
    let back = rest.len().min(CHECKED);
    for other in rest.iter_mut().rev().take(back) {
        other.sync_from(first);
    }
    rows.push(("merge_ns", t.elapsed().as_nanos()));

    let merged = docs[0].text();
    let last = docs.len();
    for (k, doc) in docs.iter().enumerate().skip(last - back) {
        if doc.text() != merged {
            return Err(format!("{} on {name}: author {k}'s document did not converge", T::NAME));
        }
    }
    let mut got: Vec<char> = merged.chars().collect();
    let mut want: Vec<char> = converted.iter().flat_map(|(_, own)| own.chars()).collect();
    got.sort_unstable();
    want.sort_unstable();
    if got != want {
        return Err(format!("{} on {name}: the merged text does not hold exactly the authors' characters", T::NAME));
    }
    for (k, (_, own)) in converted.iter().enumerate() {
        let alphabet = workload::author_alphabet(k, converted.len());
        let part: String = merged.chars().filter(|c| alphabet.contains(c)).collect();
        if part != *own {
            return Err(format!("{} on {name}: author {k}'s characters are not in that author's order", T::NAME));
        }
    }

    let saved = docs[0].save();
    rows.push(("saved_bytes", saved.len() as u128));
    let held = docs[0].host_held();
    rows.push(("host_records", held.records as u128));
    rows.push(("host_record_bytes", held.bytes as u128));
    rows.push(("host_bytes_also_in_save", held.also_in_save as u128));
    rows.push(("authors", converted.len() as u128));
    rows.push(("text_bytes", merged.len() as u128));
    // not a measurement: a fingerprint of the merged text, so a reader can see where two
    // libraries ordered concurrent insertions differently
    rows.push(("text_fnv1a64", fnv1a64(merged.as_bytes()) as u128));
    Ok(rows)
}

/// The rows of a several-author cell in which the authors exchange as they go
/// ([`workload::EXCHANGING`]). In each round every author makes up to
/// [`workload::EXCHANGE_EVERY`] edits on their own document, against the text all documents
/// held after the last exchange (timed together as `local_apply_ns`); then the first document
/// takes everything from each other one and each other one takes everything back
/// (`merge_ns`), so every document is up to date before the next round.
///
/// Libraries may order concurrent insertions differently and all be correct, so the edits of
/// a round are made against the text THIS library's documents converged to: the positions
/// are drawn the same way for every library, the texts they land in may differ. Checked, of
/// one library, in every round: each author's document holds exactly what that author's edits
/// make of the shared text, and after the exchange every document holds the same text. At the
/// end: the text holds exactly the characters the authors typed and did not delete.
pub fn exchanging<T: TextCrdt>(name: &str, edits: usize) -> Result<Vec<Row>, String> {
    if !T::SEVERAL_AUTHORS {
        return Err(format!("{NOT_APPLICABLE} {} runs single-author workloads only", T::NAME));
    }
    let mut typists = workload::typists(name).ok_or_else(|| format!("unknown workload {name}"))?;
    let each = (edits / typists.len()).max(1);
    let mut docs = T::group(typists.len());
    let (mut local, mut merge) = (std::time::Duration::ZERO, std::time::Duration::ZERO);
    let mut shared = String::new();
    let (mut done, mut exchanges) = (0, 0u128);
    while done < each {
        let n = workload::EXCHANGE_EVERY.min(each - done);
        // not timed: each author's edits of this round, in this library's unit, and the text
        // they make of the shared text
        let mut rounds: Vec<(Vec<UnitOp>, String)> = Vec::with_capacity(typists.len());
        for typist in typists.iter_mut() {
            let mut model = crate::reftext::RefText::from_text(&shared);
            let mut ops = Vec::with_capacity(n);
            for _ in 0..n {
                let op = typist.next(model.len());
                let (s, e) = model.apply(&op);
                ops.push(UnitOp {
                    at: s.in_unit(T::UNIT),
                    del: e.in_unit(T::UNIT) - s.in_unit(T::UNIT),
                    ins: op.ins,
                });
            }
            rounds.push((ops, model.text()));
        }
        let t = Instant::now();
        for (doc, (ops, _)) in docs.iter_mut().zip(&rounds) {
            apply(doc, ops);
        }
        local += t.elapsed();
        for (k, (doc, (_, own))) in docs.iter().zip(&rounds).enumerate() {
            if doc.text() != *own {
                return Err(format!(
                    "{} on {name}: author {k}'s text differs from the reference in round {exchanges}",
                    T::NAME
                ));
            }
        }
        let t = Instant::now();
        let (first, rest) = docs.split_first_mut().ok_or("a workload with no author")?;
        for other in rest.iter_mut() {
            first.sync_from(other);
        }
        for other in rest.iter_mut() {
            other.sync_from(first);
        }
        merge += t.elapsed();
        shared = docs[0].text();
        for (k, doc) in docs.iter().enumerate().skip(1) {
            if doc.text() != shared {
                return Err(format!("{} on {name}: author {k}'s document did not converge in round {exchanges}", T::NAME));
            }
        }
        for typist in typists.iter_mut() {
            typist.exchanged();
        }
        done += n;
        exchanges += 1;
    }
    let mut got = std::collections::BTreeMap::new();
    for c in shared.chars() {
        *got.entry(c).or_insert(0usize) += 1;
    }
    let mut want = std::collections::BTreeMap::new();
    for typist in &typists {
        for (c, n) in typist.alive() {
            if *n > 0 {
                *want.entry(*c).or_insert(0usize) += n;
            }
        }
    }
    if got != want {
        return Err(format!(
            "{} on {name}: the text does not hold exactly the characters typed and not deleted",
            T::NAME
        ));
    }

    let mut rows: Vec<Row> = vec![("local_apply_ns", local.as_nanos()), ("merge_ns", merge.as_nanos())];
    let saved = docs[0].save();
    rows.push(("saved_bytes", saved.len() as u128));
    let held = docs[0].host_held();
    rows.push(("host_records", held.records as u128));
    rows.push(("host_record_bytes", held.bytes as u128));
    rows.push(("host_bytes_also_in_save", held.also_in_save as u128));
    rows.push(("authors", typists.len() as u128));
    rows.push(("exchanges", exchanges));
    rows.push(("text_bytes", shared.len() as u128));
    rows.push(("text_fnv1a64", fnv1a64(shared.as_bytes()) as u128));
    Ok(rows)
}

/// The memory rows of a cell, read from `heap`: what the document holds after the replay and
/// the highest the heap went during it, then the same for an open from a save. Each is the
/// difference from the heap just before, so the workload and the saved bytes are not counted.
/// The `_doc_` rows leave out what the adapter holds for the host ([`TextCrdt::host_held`]);
/// for a library that keeps its history in the document the two are equal.
///
/// Every figure is read before the harness allocates anything of its own: the rows are built
/// only at the end, so the row list's own buffer is in none of them.
pub fn memory<T: TextCrdt>(name: &str, edits: usize, heap: &dyn Heap) -> Result<Vec<Row>, String> {
    let (unit_ops, _) = checked::<T>(name, edits)?;

    let before = heap.live();
    heap.reset_peak();
    let mut doc: T = replay(&unit_ops);
    let replay_peak = heap.peak().saturating_sub(before);
    let replay_live = heap.live().saturating_sub(before);
    let replay_live_doc = replay_live.saturating_sub(doc.host_held().heap);

    let saved = doc.save();
    drop(doc);
    let before = heap.live();
    heap.reset_peak();
    let opened = T::load(&saved);
    let read = opened.text();
    let open_peak = heap.peak().saturating_sub(before);
    drop(read);
    let open_live = heap.live().saturating_sub(before);
    let open_live_doc = open_live.saturating_sub(opened.host_held().heap);
    drop(opened);

    Ok(vec![
        ("replay_peak_bytes", replay_peak as u128),
        ("replay_live_bytes", replay_live as u128),
        ("replay_live_doc_bytes", replay_live_doc as u128),
        ("open_peak_bytes", open_peak as u128),
        ("open_live_bytes", open_live as u128),
        ("open_live_doc_bytes", open_live_doc as u128),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quantiles_by_nearest_rank() {
        let v: Vec<u64> = (1..=100).collect();
        assert_eq!(
            (quantile(&v, 0.50), quantile(&v, 0.95), quantile(&v, 0.99), quantile(&v, 1.0)),
            (50, 95, 99, 100)
        );
        assert_eq!(quantile(&[7], 0.5), 7);
    }

    #[test]
    fn fnv1a64_known_values() {
        assert_eq!(fnv1a64(b""), 0xcbf2_9ce4_8422_2325);
        assert_eq!(fnv1a64(b"a"), 0xaf63_dc4c_8601_ec8c);
    }

    #[test]
    fn an_unknown_workload_is_an_error() {
        assert!(timing::<crate::adapters::yrs::YrsText>("no-such-workload", 10).is_err());
    }
}
