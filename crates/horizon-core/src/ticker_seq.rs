//! The order block entity tickers join `Level.blockEntityTickers` in, as one
//! number: a block entity with a ticker takes one when it is made, a moving
//! piston takes its `id` from the same counter. `Level.tickBlockEntities` runs
//! one list in the order its tickers joined, whatever their kind, so the
//! numbers say who ticks before whom.
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT: AtomicU64 = AtomicU64::new(1);

/// The next join number: greater than every number handed out before.
pub fn next() -> u64 {
    NEXT.fetch_add(1, Ordering::Relaxed)
}
