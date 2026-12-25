//! How many patches one isolate works out at once.
//!
//! Requests share an isolate's 128 MB, and one patch can need 30 of them. A request that finds no slot is turned
//! away with a short wait: in a Worker, one request cannot wake another that is waiting.

use std::sync::atomic::{AtomicI64, Ordering::SeqCst};

const AT_ONCE: usize = 2;
/// The Worker drops a request whose caller has gone without running its clean-up, so a slot also frees itself.
const EXPIRES_AFTER_MS: i64 = 60_000;
const FREE: i64 = i64::MIN;

/// When each slot was taken, in milliseconds since 1970.
#[derive(Debug)]
pub struct Slots([AtomicI64; AT_ONCE]);

impl Default for Slots {
    fn default() -> Self {
        Self(std::array::from_fn(|_| AtomicI64::new(FREE)))
    }
}

/// Gives the slot back when dropped.
pub struct Slot<'a> {
    slot: &'a AtomicI64,
    taken_at: i64,
}

impl Slots {
    pub fn is_full(&self, now_ms: i64) -> bool {
        self.0.iter().all(|slot| is_taken(slot.load(SeqCst), now_ms))
    }

    pub fn take(&self, now_ms: i64) -> Option<Slot<'_>> {
        self.0.iter().find_map(|slot| {
            let seen = slot.load(SeqCst);
            let ours = !is_taken(seen, now_ms) && slot.compare_exchange(seen, now_ms, SeqCst, SeqCst).is_ok();
            // Not `then_some`: a slot that was never ours would free the real owner's when dropped.
            ours.then(|| Slot { slot, taken_at: now_ms })
        })
    }
}

fn is_taken(taken_at: i64, now_ms: i64) -> bool {
    now_ms.saturating_sub(taken_at) < EXPIRES_AFTER_MS
}

impl Drop for Slot<'_> {
    fn drop(&mut self) {
        // Leaves it alone when it expired and somebody else has it now.
        let _ = self.slot.compare_exchange(self.taken_at, FREE, SeqCst, SeqCst);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_slot_is_free_again_when_its_work_ends_or_is_forgotten() {
        let slots = Slots::default();
        let first = slots.take(1000);
        let second = slots.take(1000);
        assert!(first.is_some() && second.is_some() && slots.take(1000).is_none() && slots.is_full(1000));
        drop(first);
        assert!(!slots.is_full(1000));
        // Never cleaned up, as when a Worker request is cancelled.
        std::mem::forget(slots.take(1001));
        std::mem::forget(second);
        assert!(slots.take(60_999).is_none());
        assert!(slots.take(61_000).is_some());
    }
}
