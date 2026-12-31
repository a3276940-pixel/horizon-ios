//! The entity id counter (`Entity.nextEntityId`), shared by a server's level
//! threads.
//!
//! Vanilla gives each new entity the next int of one counter on the server.
//! Parallel level ticks (`game/level_threads.rs`) allocate from one atomic
//! counter (`SharedEntityIds`) so ids stay unique and dense across the
//! dimensions; a game without workers still allocates sequentially through
//! its own counter.
use std::sync::{
    Arc,
    atomic::{AtomicU32, Ordering},
};

/// One game's (or level worker's) view of the entity id counter.
#[derive(Clone, Debug, Default)]
pub struct EntityCounter {
    /// The last id issued through this view.
    last: u32,
    /// The server's shared counter, when level workers share it.
    shared: Option<Arc<AtomicU32>>,
}

impl EntityCounter {
    /// A counter whose next id is `last + 1` (`Entity.nextEntityId`).
    pub fn from_last(last: u32) -> Self {
        Self { last, shared: None }
    }

    /// Make this view share `shared` with the level workers, taking the
    /// greater of the two counts.
    pub fn attach(&mut self, shared: Arc<AtomicU32>) {
        let cur = shared.load(Ordering::Relaxed).max(self.last);
        shared.store(cur, Ordering::Relaxed);
        self.last = cur;
        self.shared = Some(shared);
    }

    /// Take the shared counter's count into this view (after the workers
    /// ticked).
    pub fn sync_from_shared(&mut self) {
        if let Some(shared) = &self.shared {
            self.last = self.last.max(shared.load(Ordering::Relaxed));
        }
    }

    /// The last id issued, for the comparisons that read the counter
    /// without allocating (`EntityTickList`'s ticked-through mark, hub
    /// tracking).
    pub fn get(&self) -> u32 {
        self.last
    }

    /// Set the counter to `value` (`Entity.nextEntityId = value`).
    pub fn set(&mut self, value: u32) {
        if let Some(shared) = &self.shared {
            let mut cur = shared.load(Ordering::Relaxed);
            while value > cur {
                match shared.compare_exchange_weak(cur, value, Ordering::Relaxed, Ordering::Relaxed)
                {
                    Ok(_) => break,
                    Err(seen) => cur = seen,
                }
            }
            self.last = value.max(shared.load(Ordering::Relaxed));
        } else {
            self.last = value;
        }
    }

    /// Allocate `n` ids and return the last of them: the ids are
    /// `return - n + 1 ..= return`. `self += n` is this.
    pub fn alloc(&mut self, n: u32) -> u32 {
        if let Some(shared) = &self.shared {
            let last = shared.fetch_add(n, Ordering::Relaxed).wrapping_add(n);
            self.last = last;
        } else {
            self.last = self.last.wrapping_add(n);
        }
        self.last
    }

    /// Allocate one id: the new `Entity.nextEntityId`.
    pub fn alloc_one(&mut self) -> u32 {
        self.alloc(1)
    }
}

impl std::ops::AddAssign<u32> for EntityCounter {
    fn add_assign(&mut self, n: u32) {
        self.alloc(n);
    }
}

/// `Entity.nextEntityId` used as a plain number in an expression
/// (`self.next_entity + 1`): the last id plus `n`. Allocations that hand
/// out ids use [`EntityCounter::alloc`] instead.
impl std::ops::Add<u32> for &EntityCounter {
    type Output = u32;
    fn add(self, n: u32) -> u32 {
        self.last.wrapping_add(n)
    }
}

impl std::ops::Add<u32> for EntityCounter {
    type Output = u32;
    fn add(self, n: u32) -> u32 {
        self.last.wrapping_add(n)
    }
}

impl PartialEq<u32> for EntityCounter {
    fn eq(&self, other: &u32) -> bool {
        self.last == *other
    }
}

impl PartialEq for EntityCounter {
    fn eq(&self, other: &Self) -> bool {
        self.last == other.last
    }
}

impl From<u32> for EntityCounter {
    fn from(last: u32) -> Self {
        Self::from_last(last)
    }
}

/// Allocate `n` ids from a counter and return the first: `alloc` returns the
/// last, while spawners that pick one id then allocate a block (a dragon and
/// its crystals) name the first.
pub fn alloc_first(counter: &mut EntityCounter, n: u32) -> u32 {
    counter.alloc(n).wrapping_sub(n - 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allocations_share_the_counter_across_views() {
        let (mut main, shared) = (EntityCounter::default(), Arc::new(AtomicU32::new(0)));
        let mut main = {
            main.attach(shared.clone());
            main
        };
        let mut worker = EntityCounter::default();
        worker.attach(shared.clone());
        assert_eq!(main.alloc_one(), 1);
        assert_eq!(worker.alloc_one(), 2);
        assert_eq!(main.alloc_one(), 3);
        assert_eq!(alloc_first(&mut worker, 9), 4);
        assert_eq!(main.alloc(1), 13);
        main.sync_from_shared();
        assert_eq!(main.get(), 13);
        assert_eq!(worker.get(), 12);
        worker.sync_from_shared();
        assert_eq!(worker.get(), 13);
    }

    #[test]
    fn an_unshared_counter_is_sequential() {
        let mut counter = EntityCounter::default();
        counter += 1;
        assert_eq!(counter.get(), 1);
        assert_eq!(&counter + 1, 2);
        assert_eq!(counter.alloc_one(), 2);
        counter.set(100);
        assert_eq!(counter.alloc(9), 109);
    }
}
