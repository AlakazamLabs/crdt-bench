//! The command line both binaries share: `<library> <workload> <edits> [run]`, or `libraries`.

use crate::adapters::{with_library, ForLibrary, LIBRARIES};
use crate::run::Row;
use crate::{workload, TextCrdt};

/// A cell's arguments.
pub struct Cell {
    pub library: String,
    pub workload: String,
    pub edits: usize,
    pub run: String,
}

/// Parse the arguments. `libraries` prints the library names and exits 0; anything else that
/// is not a cell prints the usage and exits 2.
pub fn parse(binary: &str) -> Cell {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some("libraries") {
        println!("{}", LIBRARIES.join(" "));
        std::process::exit(0);
    }
    if args.get(1).map(String::as_str) == Some("describe") {
        // one tab-separated line per library: name, version, how it ran, what it keeps
        for name in LIBRARIES {
            with_library(name, Describe);
        }
        std::process::exit(0);
    }
    let edits = args.get(3).and_then(|s| s.parse::<usize>().ok());
    match (args.get(1), args.get(2), edits) {
        (Some(library), Some(workload), Some(edits)) => Cell {
            library: library.clone(),
            workload: workload.clone(),
            edits,
            run: args.get(4).cloned().unwrap_or_else(|| "0".to_owned()),
        },
        _ => {
            eprintln!("usage: {binary} <library> <workload> <edits> [run], or: {binary} libraries | describe");
            eprintln!("libraries: {}", LIBRARIES.join(" "));
            eprintln!("workloads: {} {}", workload::NAMES.join(" "), crate::trace::NAME);
            eprintln!("several authors, exchanging as they go (bench only): {}", workload::EXCHANGING.join(" "));
            eprintln!("several authors, one paste each (bench only): two-insert-string");
            eprintln!("long offline branches merged at the end (bench only): {}", workload::OFFLINE.join(" "));
            std::process::exit(2);
        }
    }
}

struct Describe;

impl ForLibrary for Describe {
    type Out = ();

    fn with<T: TextCrdt>(self) {
        println!("{}\t{}\t{}\t{}", T::NAME, T::VERSION, T::CONFIG, T::RETAINS);
    }
}

struct Measure<'a, M> {
    cell: &'a Cell,
    measure: M,
}

/// A measurement of one cell, generic over the adapter.
pub trait Measurement {
    /// The rows for adapter `T`, or why the premise failed.
    fn rows<T: TextCrdt>(&self, workload: &str, edits: usize) -> Result<Vec<Row>, String>;
}

impl<M: Measurement> ForLibrary for Measure<'_, M> {
    type Out = Result<(), String>;

    fn with<T: TextCrdt>(self) -> Self::Out {
        let c = self.cell;
        for (metric, value) in self.measure.rows::<T>(&c.workload, c.edits)? {
            println!("{},{},{},{},{},{metric},{value}", T::NAME, T::VERSION, c.workload, c.edits, c.run);
        }
        Ok(())
    }
}

/// Run `measure` on `cell` and print one CSV row per value:
/// `library,version,workload,edits,run,metric,value`. Exit 1 when the premise fails (nothing
/// is printed but the reason), 2 for an unknown library, 3 when the row does not run this
/// workload.
pub fn run<M: Measurement>(cell: &Cell, measure: M) {
    match with_library(&cell.library, Measure { cell, measure }) {
        Some(Ok(())) => {}
        Some(Err(why)) if why.starts_with(crate::run::NOT_APPLICABLE) => {
            eprintln!("{why}");
            std::process::exit(3);
        }
        Some(Err(why)) => {
            eprintln!("PREMISE-FAIL {why}");
            std::process::exit(1);
        }
        None => {
            eprintln!("unknown library {}", cell.library);
            std::process::exit(2);
        }
    }
}
