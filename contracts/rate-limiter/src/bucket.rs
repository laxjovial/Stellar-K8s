//! Token bucket state structure stored per caller address.
//!
//! Design goals (issue #71):
//! - Lightweight state: one bucket per caller, minimal fields.
//! - Deterministic refill derived from ledger sequence (no wall clock).
//! - Storage minimization: `HashMap<String, Bucket>` keyed by caller,
//!   pruned when a bucket would fully refill anyway.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Capacity defaults — tuned so a spam burst is absorbed but sustained spam is throttled.
pub const DEFAULT_CAPACITY: u32 = 10;
/// Tokens regenerated per ledger advance.
pub const DEFAULT_REFILL_RATE: f64 = 0.1;

/// One caller's bucket: last refill checkpoint + current token balance.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Bucket {
    /// Ledger sequence at the last refill.
    pub last_seq: u64,
    /// Fractional tokens available (kept as f64 for refill math precision).
    pub tokens: f64,
}

/// The bucket store: one bucket per caller, pruned when a bucket would fully refill anyway.
#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct BucketStore {
    buckets: HashMap<String, Bucket>,
}

impl BucketStore {
    pub fn new() -> Self {
        Self { buckets: HashMap::new() }
    }

    /// Refill (and lazily create) the caller's bucket based on ledger sequence.
    pub fn refill(&mut self, caller: &str, seq: u64, capacity: u32, refill_rate: f64) -> &mut Bucket {
        let bucket = self.buckets.entry(caller.to_string()).or_insert(Bucket {
            last_seq: seq,
            tokens: capacity as f64,
        });
        let elapsed = seq.saturating_sub(bucket.last_seq) as f64;
        if elapsed > 0.0 {
            bucket.tokens = (bucket.tokens + elapsed * refill_rate).min(capacity as f64);
            bucket.last_seq = seq;
        }
        bucket
    }

    /// Try to spend one token. Returns false when the caller is rate-limited.
    pub fn try_spend(&mut self, caller: &str, seq: u64, capacity: u32, refill_rate: f64) -> bool {
        let bucket = self.refill(caller, seq, capacity, refill_rate);
        if bucket.tokens >= 1.0 {
            bucket.tokens -= 1.0;
            true
        } else {
            false
        }
    }

    /// Remove buckets that are already full again (storage minimization).
    pub fn prune(&mut self, seq: u64, capacity: u32, refill_rate: f64) {
        self.buckets.retain(|_, b| {
            (b.tokens + (seq.saturating_sub(b.last_seq) as f64) * refill_rate) < capacity as f64
        });
    }

    pub fn len(&self) -> usize {
        self.buckets.len()
    }

    pub fn is_empty(&self) -> bool {
        self.buckets.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn burst_then_throttle() {
        let mut store = BucketStore::new();
        // First 10 calls in the same ledger window pass, the 11th is throttled.
        for i in 0..10 {
            assert!(store.try_spend("caller", 100, 10, 0.1), "call {i} should pass");
        }
        assert!(!store.try_spend("caller", 100, 10, 0.1), "11th call should be rate-limited");
    }

    #[test]
    fn refill_over_time() {
        let mut store = BucketStore::new();
        // Drain the bucket.
        for _ in 0..10 {
            assert!(store.try_spend("caller", 100, 10, 0.1));
        }
        // 10 ledger advances later: exactly 1 token regenerated.
        assert!(store.try_spend("caller", 110, 10, 0.1), "1 token should have refilled");
        assert!(!store.try_spend("caller", 110, 10, 0.1), "still empty after 1 token");
    }

    #[test]
    fn prune_removes_full_buckets() {
        let mut store = BucketStore::new();
        store.try_spend("a", 100, 10, 0.1);
        // Advance far enough that the bucket fully refills: it can be pruned.
        store.prune(200, 10, 0.1);
        assert_eq!(store.len(), 0, "full bucket should be pruned");
    }
}
