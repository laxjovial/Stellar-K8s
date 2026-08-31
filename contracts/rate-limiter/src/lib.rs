//! On-chain rate limiter facade (issue #71).
//!
//! Public entry points wrap the token bucket store with a single check:
//! - `check_access` returns true/false for the caller.
//! - Storage minimization: buckets are pruned when they would fully refill anyway.

pub mod bucket;

pub use bucket::{Bucket, BucketStore, DEFAULT_CAPACITY, DEFAULT_REFILL_RATE};

/// Check whether `caller` may proceed at `seq`. Spends one token on success.
pub fn check_access(store: &mut BucketStore, caller: &str, seq: u64, capacity: u32, refill_rate: f64) -> bool {
    store.try_spend(caller, seq, capacity, refill_rate)
}
