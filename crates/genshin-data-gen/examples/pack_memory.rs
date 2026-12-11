//! Heap measurement harness for the packed `encyclopedia-v3` document.
//!
//! It depends only on `genshin-data` and never starts UI code:
//!
//! ```text
//! cargo run --release -p genshin-data-gen --example pack_memory -- \
//!     <dist>/encyclopedia-v3.json
//! ```
//!
//! The printed "parsed pack" line is the resident heap of the strong typed
//! `EntityCatalog` after parsing. Compare it with the 32.11 MiB old dynamic
//! snapshot baseline recorded in `docs/performance/baseline.md`.

#![allow(
    unsafe_code,
    reason = "the measurement harness counts allocations through a global allocator"
)]
#![expect(
    clippy::cast_precision_loss,
    clippy::expect_used,
    clippy::print_stdout,
    reason = "a measurement harness prints MiB figures and stops on a broken pack"
)]

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering};

use genshin_data::container::GamePack;
use genshin_data::entities::EntityCatalog;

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
    let Some(path) = std::env::args().nth(1) else {
        println!("用法：pack_memory <dist/encyclopedia-v3.json>");
        std::process::exit(1);
    };
    let bytes = std::fs::read(&path).expect("reads encyclopedia-v3.json");
    println!("encyclopedia source text: {:.2} MiB", mib(bytes.len()));
    let pack = GamePack::<EntityCatalog>::from_bytes(&bytes).expect("typed pack parses");
    report("parsed pack");
    println!(
        "categories: characters {}, weapons {}, artifacts {}, materials {}, domains {}, enemies {}, achievements {}, groups {}, foods {}, crafts {}",
        pack.body().characters.len(),
        pack.body().weapons.len(),
        pack.body().artifact_sets.len(),
        pack.body().materials.len(),
        pack.body().domains.len(),
        pack.body().enemies.len(),
        pack.body().achievements.len(),
        pack.body().achievement_groups.len(),
        pack.body().foods.len(),
        pack.body().crafts.len()
    );
    drop(pack);
    report("after dropping the pack");
}
