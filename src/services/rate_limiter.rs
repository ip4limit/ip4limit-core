use hashbrown::HashMap;
use std::net::Ipv4Addr;

/// An in-memory IPv4 fixed-window rate limiter.
///
/// Callers supply the current Unix timestamp so the core can be tested and
/// benchmarked without a clock or an async runtime.
pub struct FixedWindowRateLimiter {
    limit: u64,
    interval: u64,
    entries: HashMap<u32, Entry>,
}

#[derive(Clone, Copy)]
struct Entry {
    window_id: u64,
    count: u64,
}

/// Result of recording one request.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CheckResult {
    Allowed,
    NewlyBlocked,
    Blocked,
}

impl CheckResult {
    /// Reports whether the request is within the configured limit.
    ///
    /// # Returns
    ///
    /// `true` only for [`Self::Allowed`].
    #[must_use]
    #[inline]
    pub fn is_allowed(self) -> bool {
        matches!(self, Self::Allowed)
    }
}

impl FixedWindowRateLimiter {
    /// Creates an empty fixed-window limiter.
    ///
    /// # Arguments
    ///
    /// * `limit` - Maximum requests allowed per address in one window.
    /// * `interval` - Window duration in seconds.
    ///
    /// # Returns
    ///
    /// A limiter with no tracked addresses.
    ///
    /// # Panics
    ///
    /// Panics when `interval` is zero.
    #[must_use]
    pub fn new(limit: u64, interval: u64) -> Self {
        assert!(interval > 0, "interval must be greater than zero");
        Self {
            limit,
            interval,
            entries: HashMap::new(),
        }
    }

    /// Records a request for an IPv4 address.
    ///
    /// # Arguments
    ///
    /// * `ip` - Client IPv4 address.
    /// * `unix_timestamp_seconds` - Current Unix timestamp in seconds.
    ///
    /// # Returns
    ///
    /// `true` while the current count is at or below the limit; otherwise
    /// `false`.
    #[inline]
    pub fn check(&mut self, ip: Ipv4Addr, unix_timestamp_seconds: u64) -> bool {
        self.check_result(ip, unix_timestamp_seconds).is_allowed()
    }

    /// Records a request and distinguishes the first rejected request.
    ///
    /// # Arguments
    ///
    /// * `ip` - Client IPv4 address.
    /// * `unix_timestamp_seconds` - Current Unix timestamp in seconds.
    ///
    /// # Returns
    ///
    /// Whether the request is allowed, newly blocked, or already blocked.
    #[inline]
    pub fn check_result(&mut self, ip: Ipv4Addr, unix_timestamp_seconds: u64) -> CheckResult {
        self.check_u32_result(u32::from(ip), unix_timestamp_seconds)
    }

    /// Records a request for an IPv4 address encoded as a `u32`.
    ///
    /// # Arguments
    ///
    /// * `ip` - Client IPv4 address encoded as a `u32`.
    /// * `unix_timestamp_seconds` - Current Unix timestamp in seconds.
    ///
    /// # Returns
    ///
    /// `true` while the current count is at or below the limit; otherwise
    /// `false`.
    #[inline]
    pub fn check_u32(&mut self, ip: u32, unix_timestamp_seconds: u64) -> bool {
        self.check_u32_result(ip, unix_timestamp_seconds)
            .is_allowed()
    }

    /// Records a `u32` address and distinguishes the first rejected request.
    ///
    /// # Arguments
    ///
    /// * `ip` - Client IPv4 address encoded as a `u32`.
    /// * `unix_timestamp_seconds` - Current Unix timestamp in seconds.
    ///
    /// # Returns
    ///
    /// Whether the request is allowed, newly blocked, or already blocked.
    #[inline]
    pub fn check_u32_result(&mut self, ip: u32, unix_timestamp_seconds: u64) -> CheckResult {
        let window_id = unix_timestamp_seconds / self.interval;
        let entry = self.entries.entry(ip).or_insert(Entry {
            window_id,
            count: 0,
        });

        if entry.window_id != window_id {
            entry.window_id = window_id;
            entry.count = 0;
        }

        let previous_count = entry.count;
        entry.count = entry.count.saturating_add(1);

        if entry.count <= self.limit {
            CheckResult::Allowed
        } else if previous_count <= self.limit {
            CheckResult::NewlyBlocked
        } else {
            CheckResult::Blocked
        }
    }

    /// Returns the number of IPv4 addresses held in memory.
    ///
    /// # Returns
    ///
    /// The number of entries in the limiter map.
    #[must_use]
    pub fn tracked_addresses(&self) -> usize {
        self.entries.len()
    }
}

#[cfg(test)]
mod tests {
    use super::{CheckResult, FixedWindowRateLimiter};
    use std::net::Ipv4Addr;

    const IP_A: Ipv4Addr = Ipv4Addr::new(192, 0, 2, 1);
    const IP_B: Ipv4Addr = Ipv4Addr::new(198, 51, 100, 2);

    /// Verifies that a new address is allowed and tracked.
    #[test]
    fn first_request_is_allowed() {
        let mut limiter = FixedWindowRateLimiter::new(3, 60);
        assert!(limiter.check(IP_A, 120));
        assert_eq!(limiter.tracked_addresses(), 1);
    }

    /// Verifies that requests below the configured limit are allowed.
    #[test]
    fn requests_below_the_limit_are_allowed() {
        let mut limiter = FixedWindowRateLimiter::new(3, 60);
        assert!(limiter.check(IP_A, 120));
        assert!(limiter.check(IP_A, 121));
    }

    /// Verifies that the request at the configured limit is allowed.
    #[test]
    fn request_exactly_at_the_limit_is_allowed() {
        let mut limiter = FixedWindowRateLimiter::new(3, 60);
        assert!(limiter.check(IP_A, 120));
        assert!(limiter.check(IP_A, 121));
        assert!(limiter.check(IP_A, 122));
    }

    /// Verifies that requests above the configured limit are rejected.
    #[test]
    fn request_above_the_limit_is_rejected() {
        let mut limiter = FixedWindowRateLimiter::new(2, 60);
        assert!(limiter.check(IP_A, 120));
        assert!(limiter.check(IP_A, 121));
        assert!(!limiter.check(IP_A, 122));
        assert!(!limiter.check(IP_A, 123));
    }

    /// Verifies that entering a new window resets the address count.
    #[test]
    fn new_window_resets_the_count() {
        let mut limiter = FixedWindowRateLimiter::new(2, 60);
        assert!(limiter.check(IP_A, 119));
        assert!(limiter.check(IP_A, 119));
        assert!(!limiter.check(IP_A, 119));
        assert!(limiter.check(IP_A, 120));
    }

    /// Verifies that each IPv4 address has an independent count.
    #[test]
    fn ipv4_addresses_have_independent_counts() {
        let mut limiter = FixedWindowRateLimiter::new(1, 60);
        assert!(limiter.check(IP_A, 120));
        assert!(!limiter.check(IP_A, 120));
        assert!(limiter.check(IP_B, 120));
        assert!(!limiter.check(IP_B, 120));
        assert_eq!(limiter.tracked_addresses(), 2);
    }

    /// Verifies that each window reports its first rejected request once.
    #[test]
    fn newly_blocked_is_reported_once_per_window() {
        let mut limiter = FixedWindowRateLimiter::new(1, 60);
        assert_eq!(limiter.check_result(IP_A, 119), CheckResult::Allowed);
        assert_eq!(limiter.check_result(IP_A, 119), CheckResult::NewlyBlocked);
        assert_eq!(limiter.check_result(IP_A, 119), CheckResult::Blocked);
        assert_eq!(limiter.check_result(IP_A, 120), CheckResult::Allowed);
        assert_eq!(limiter.check_result(IP_A, 120), CheckResult::NewlyBlocked);
    }
}
