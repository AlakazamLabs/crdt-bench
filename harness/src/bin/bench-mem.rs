//! `bench-mem <library> <workload> <edits> [run]`: the memory rows of one cell, in one process.
//! This binary alone counts every allocation, so its timings would not be comparable and it
//! prints none; `bench` measures time on the plain system allocator.

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

use crdt_text_bench::cli::{parse, run, Measurement};
use crdt_text_bench::run::{memory, Heap, Row};
use crdt_text_bench::TextCrdt;

/// The system allocator, counting live bytes and their peak.
struct Counting;

static LIVE: AtomicU64 = AtomicU64::new(0);
static PEAK: AtomicU64 = AtomicU64::new(0);

fn grew(by: usize) {
    let live = LIVE.fetch_add(by as u64, Relaxed) + by as u64;
    PEAK.fetch_max(live, Relaxed);
}

// SAFETY: every call is passed straight to `System`, which upholds the `GlobalAlloc` contract;
// the counters are only read and written, never used to decide what `System` is asked.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let p = unsafe { System.alloc(layout) };
        if !p.is_null() {
            grew(layout.size());
        }
        p
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        let p = unsafe { System.alloc_zeroed(layout) };
        if !p.is_null() {
            grew(layout.size());
        }
        p
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) };
        LIVE.fetch_sub(layout.size() as u64, Relaxed);
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        let p = unsafe { System.realloc(ptr, layout, new_size) };
        if !p.is_null() {
            LIVE.fetch_sub(layout.size() as u64, Relaxed);
            grew(new_size);
        }
        p
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

impl Heap for Counting {
    fn live(&self) -> u64 {
        LIVE.load(Relaxed)
    }
    fn peak(&self) -> u64 {
        PEAK.load(Relaxed)
    }
    fn reset_peak(&self) {
        PEAK.store(LIVE.load(Relaxed), Relaxed);
    }
}

struct Memory;

impl Measurement for Memory {
    fn rows<T: TextCrdt>(&self, workload: &str, edits: usize) -> Result<Vec<Row>, String> {
        memory::<T>(workload, edits, &Counting)
    }
}

fn main() {
    run(&parse("bench-mem"), Memory);
}
