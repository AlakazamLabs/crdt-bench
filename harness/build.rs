//! Names the build of every compared library in its rows' version column: the version that
//! Cargo.lock resolves each one to, read at build time, so no name can go stale. A lock that
//! does not hold exactly one copy of each library, from crates.io, fails the build rather than
//! print a name it can't vouch for.

use std::path::PathBuf;

/// Each compared library, and the variable its version is passed in.
const LIBRARIES: &[(&str, &str)] = &[
    ("yrs", "BENCH_VERSION_YRS"),
    ("automerge", "BENCH_VERSION_AUTOMERGE"),
    ("loro", "BENCH_VERSION_LORO"),
    ("diamond-types", "BENCH_VERSION_DIAMOND_TYPES"),
    ("kessel-crdt", "BENCH_VERSION_KESSEL_CRDT"),
];
const CRATES_IO: &str = "registry+https://github.com/rust-lang/crates.io-index";

/// The value of `key = "value"` in one `[[package]]` block.
fn field<'a>(block: &'a str, key: &str) -> Option<&'a str> {
    block.lines().find_map(|l| l.strip_prefix(key)?.strip_prefix(" = \"")?.strip_suffix('"'))
}

fn main() {
    let here = PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").expect("cargo sets CARGO_MANIFEST_DIR"));
    let lock = here.join("../Cargo.lock");
    println!("cargo:rerun-if-changed={}", lock.display());
    let text = std::fs::read_to_string(&lock).unwrap_or_else(|e| panic!("can't read {}: {e}", lock.display()));

    for (name, var) in LIBRARIES {
        // each `[[package]]` block of this name: its version and source
        let found: Vec<_> = text
            .split("[[package]]")
            .skip(1)
            .filter(|block| field(block, "name") == Some(*name))
            .map(|block| (field(block, "version"), field(block, "source")))
            .collect();
        let version = match found.as_slice() {
            [(Some(version), Some(source))] if *source == CRATES_IO => *version,
            _ => panic!("{} must hold exactly one {name} from crates.io; it holds {found:?}", lock.display()),
        };
        println!("cargo:rustc-env={var}={version}");
    }
}
