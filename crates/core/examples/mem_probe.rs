//! Heap measurement probe: what the parsed encyclopedia and game data packs hold.
//!
//! Run with `cargo run --release -p genshin-go-core --example mem_probe`.
#![allow(
    unsafe_code,
    reason = "measurement probe counts allocations through a global allocator"
)]
#![allow(
    clippy::cast_precision_loss,
    clippy::expect_used,
    clippy::print_stdout,
    reason = "measurement probe prints MiB figures and stops on a broken bundled pack"
)]

use std::{
    alloc::{GlobalAlloc, Layout, System},
    sync::atomic::{AtomicUsize, Ordering},
};

struct Counting;

static CURRENT: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let current = CURRENT.fetch_add(layout.size(), Ordering::Relaxed) + layout.size();
        PEAK.fetch_max(current, Ordering::Relaxed);
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        CURRENT.fetch_sub(layout.size(), Ordering::Relaxed);
        unsafe { System.dealloc(ptr, layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        if new_size >= layout.size() {
            let grown = new_size - layout.size();
            let current = CURRENT.fetch_add(grown, Ordering::Relaxed) + grown;
            PEAK.fetch_max(current, Ordering::Relaxed);
        } else {
            CURRENT.fetch_sub(layout.size() - new_size, Ordering::Relaxed);
        }
        unsafe { System.realloc(ptr, layout, new_size) }
    }
}

#[global_allocator]
static ALLOC: Counting = Counting;

fn mib(bytes: usize) -> f64 {
    bytes as f64 / (1024.0 * 1024.0)
}

fn report(label: &str) {
    println!(
        "{label}: heap now {:.2} MiB, peak {:.2} MiB",
        mib(CURRENT.load(Ordering::Relaxed)),
        mib(PEAK.load(Ordering::Relaxed))
    );
}

fn main() {
    report("process start");

    // The inflated source text is transient in the launcher: it is dropped
    // right after the typed snapshot parses, so the resident figure below is
    // measured with that copy already released.
    let bundled = genshin_go_core::encyclopedia::bundled_bytes().expect("bundled pack inflates");
    println!("encyclopedia source text: {:.2} MiB", mib(bundled.len()));
    let data =
        genshin_go_core::encyclopedia::Data::parse(&bundled).expect("bundled encyclopedia parses");
    drop(bundled);
    report("parsed encyclopedia snapshot (source text dropped)");
    drop(data);
    report("after dropping the snapshot");

    let game = include_str!("../../../assets/game-data-v2.json");
    println!("game data source text: {:.2} MiB", mib(game.len()));
    let parsed: serde_json::Value = serde_json::from_str(game).expect("game data is valid JSON");
    report("game data Value tree");
    drop(parsed);
    report("after dropping the game data tree");
}
