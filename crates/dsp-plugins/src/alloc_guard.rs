//! The test build's allocator: the system one, counting what a thread asks of it while armed.
//!
//! This is what checks the first rule in `dsp-core/src/lib.rs`, no allocation inside
//! `process`, rather than leaving it asserted. The count is per thread, so the tests the
//! harness runs beside the one being measured are not counted against it.
//!
//! Not nice-plug's `assert_process_allocs`, which installs an allocator of its own and
//! aborts the whole test run on the first offence, so the report could not say which front
//! end it was.

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

thread_local! {
    static ARMED: Cell<bool> = const { Cell::new(false) };
    static COUNT: Cell<usize> = const { Cell::new(0) };
}

/// `try_with`, because a thread being torn down still frees after its locals are gone.
fn note() {
    let _ = ARMED.try_with(|armed| {
        if armed.get() {
            let _ = COUNT.try_with(|count| count.set(count.get() + 1));
        }
    });
}

struct Counting;

// Freeing counts too: a free can take the allocator's lock, which is the real-time hazard,
// as much as an allocation can.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        note();
        unsafe { System.alloc(layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        note();
        unsafe { System.alloc_zeroed(layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        note();
        unsafe { System.realloc(ptr, layout, new_size) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        note();
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static COUNTING: Counting = Counting;

/// Run `f` on this thread, and return its result with how many allocator calls it made.
pub(crate) fn allocations_during<T>(f: impl FnOnce() -> T) -> (T, usize) {
    COUNT.with(|count| count.set(0));
    ARMED.with(|armed| armed.set(true));
    let out = f();
    ARMED.with(|armed| armed.set(false));
    (out, COUNT.with(Cell::get))
}
