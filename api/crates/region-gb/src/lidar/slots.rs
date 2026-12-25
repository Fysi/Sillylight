//! How many patches one isolate works out at once.
//!
//! Requests share an isolate's 128 MB, and one patch can need 30 of them. A request that finds no slot is turned
//! away with a short wait: in a Worker, one request cannot wake another that is waiting.

use std::cell::Cell;

const AT_ONCE: usize = 2;
/// The Worker drops a request whose caller has gone without running its clean-up, so a slot also frees itself.
const EXPIRES_AFTER_MS: i64 = 60_000;
const FREE: i64 = i64::MIN;

thread_local! {
    /// When each slot was taken, in milliseconds since 1970. An isolate has one thread, so all its requests share
    /// these, although the Worker builds everything else anew for each of them.
    static TAKEN_AT: Cell<[i64; AT_ONCE]> = const { Cell::new([FREE; AT_ONCE]) };
}

/// Gives the slot back when dropped.
pub struct Slot {
    index: usize,
    taken_at: i64,
}

pub fn is_full(now_ms: i64) -> bool {
    TAKEN_AT.get().iter().all(|taken_at| is_taken(*taken_at, now_ms))
}

pub fn take(now_ms: i64) -> Option<Slot> {
    let mut slots = TAKEN_AT.get();
    let (index, slot) = slots.iter_mut().enumerate().find(|(_, taken_at)| !is_taken(**taken_at, now_ms))?;
    *slot = now_ms;
    TAKEN_AT.set(slots);
    Some(Slot { index, taken_at: now_ms })
}

fn is_taken(taken_at: i64, now_ms: i64) -> bool {
    now_ms.saturating_sub(taken_at) < EXPIRES_AFTER_MS
}

impl Drop for Slot {
    fn drop(&mut self) {
        let mut slots = TAKEN_AT.get();
        // Leaves it alone when it expired and somebody else has it now.
        if let Some(slot) = slots.get_mut(self.index).filter(|taken_at| **taken_at == self.taken_at) {
            *slot = FREE;
            TAKEN_AT.set(slots);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_slot_is_free_again_when_its_work_ends_or_is_forgotten() {
        TAKEN_AT.set([FREE; AT_ONCE]);
        let first = take(1000);
        let second = take(1000);
        assert!(first.is_some() && second.is_some() && take(1000).is_none() && is_full(1000));
        drop(first);
        assert!(!is_full(1000));
        // Never cleaned up, as when a Worker request is cancelled.
        std::mem::forget(take(1001));
        std::mem::forget(second);
        assert!(take(60_999).is_none());
        assert!(take(61_000).is_some());
    }

    #[test]
    fn a_slow_request_does_not_free_the_slot_that_another_has_by_now() {
        TAKEN_AT.set([FREE; AT_ONCE]);
        let slow = take(1000);
        let other = take(50_000);
        let later = take(61_000);
        assert!(later.is_some() && is_full(61_000));
        drop(slow);
        assert!(is_full(61_000));
        drop((other, later));
    }
}
