#!/bin/sh
# Step 1: do the pinned libraries resolve, what is in their dependency trees, are all
# licences permissive, and do they build with this toolchain? Run from the repository root.
# Each check prints its own verdict line; the last line is the overall one.
set -u
[ -f Cargo.toml ] && [ -f harness/Cargo.toml ] || { echo "=== step1: FAIL (run from the repository root)"; exit 3; }
rustc -vV
cargo -V
fail=0

echo "=== resolve (the committed Cargo.lock, unchanged: every build here and in the other steps is --locked)"
if cargo fetch --locked; then echo "=== resolve: ok"; else echo "=== resolve: FAIL"; fail=1; fi

echo "=== the pinned versions as resolved"
for lib in $(sed -n 's/^\([a-z-]*\) = "=.*/\1/p' harness/Cargo.toml); do grep -A1 "^name = \"$lib\"\$" Cargo.lock; done

echo "=== trees (normal dependencies, one per library)"
for lib in $(sed -n 's/^\([a-z-]*\) = "=.*/\1/p' harness/Cargo.toml); do
  echo "--- $lib"
  cargo tree --locked -e normal -p "$lib" --prefix depth | sort -u | wc -l
  cargo tree --locked -e normal -p "$lib"
done

echo "=== licences (normal and build dependencies of the harness)"
if cargo metadata --format-version 1 --locked | python3 -I tools/licences.py deny.toml; then :; else fail=1; fi

echo "=== the licence check fails when it should"
if python3 -I tools/licences_selftest.py; then :; else fail=1; fi

echo "=== build"
if cargo check --release --locked; then echo "=== build: ok"; else echo "=== build: FAIL"; fail=1; fi

echo "=== Cargo.lock sha256"
sha256sum Cargo.lock
mkdir -p out/step1 && cp Cargo.lock out/step1/Cargo.lock

if [ "$fail" = 0 ]; then echo "=== step1: ok"; else echo "=== step1: FAIL"; fi
exit "$fail"
