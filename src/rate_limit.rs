use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::Mutex;
use std::time::{Duration, Instant};

pub struct RateLimiter {
    buckets: Mutex<HashMap<IpAddr, Vec<Instant>>>,
    max_requests: usize,
    window: Duration,
}

impl RateLimiter {
    pub fn new(max_requests: usize, window_secs: u64) -> Self {
        Self {
            buckets: Mutex::new(HashMap::new()),
            max_requests,
            window: Duration::from_secs(window_secs),
        }
    }

    pub fn allow(&self, ip: IpAddr) -> bool {
        let now = Instant::now();
        let cutoff = now - self.window;
        let mut map = match self.buckets.lock() {
            Ok(m) => m,
            Err(_) => return true,
        };

        // Periodic opportunistic cleanup if map grows
        if map.len() > 2048 {
            map.retain(|_, times| {
                times.retain(|t| *t > cutoff);
                !times.is_empty()
            });
        }

        let entry = map.entry(ip).or_default();
        entry.retain(|t| *t > cutoff);
        if entry.len() >= self.max_requests {
            return false;
        }
        entry.push(now);
        true
    }
}
