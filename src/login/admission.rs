//! Bound login work across both transports. No request waits for a slot.
//! Keep the permit in the blocking task even if its caller disconnects.

use std::{
    collections::HashMap,
    net::IpAddr,
    sync::{Arc, LazyLock, Mutex},
    time::{Duration, Instant},
};

use tokio::sync::{OwnedSemaphorePermit, Semaphore};

const WINDOW: Duration = Duration::from_secs(10);
const MAX_PEERS: usize = 4096;
const MAX_ATTEMPTS: u8 = 8;
const MAX_ACTIVE: usize = 2;

pub(super) static LOGINS: LazyLock<Admission> = LazyLock::new(Admission::new);

struct Window {
    started: Instant,
    attempts: HashMap<IpAddr, u8>,
}

impl Window {
    fn record(&mut self, peer: IpAddr, now: Instant) -> bool {
        if now.saturating_duration_since(self.started) >= WINDOW {
            self.attempts.clear();
            self.started = now;
        }
        let address = peer.to_canonical();
        if self.attempts.len() >= MAX_PEERS && !self.attempts.contains_key(&address) {
            return false;
        }
        let count = self.attempts.entry(address).or_default();
        if *count >= MAX_ATTEMPTS {
            return false;
        }
        *count += 1;
        true
    }
}

pub(super) struct Admission {
    slots: Arc<Semaphore>,
    window: Mutex<Window>,
}

impl Admission {
    fn new() -> Self {
        Self {
            slots: Arc::new(Semaphore::new(MAX_ACTIVE)),
            window: Mutex::new(Window {
                started: Instant::now(),
                attempts: HashMap::new(),
            }),
        }
    }

    /// Reject overload before a database checkout or password verification.
    pub(super) fn admit(&self, peer: IpAddr) -> Option<OwnedSemaphorePermit> {
        let permit = Arc::clone(&self.slots).try_acquire_owned().ok()?;
        let mut window = self.window.lock().ok()?;
        window.record(peer, Instant::now()).then_some(permit)
    }
}

/// Keep work charged to its originating request until the worker exits.
pub(super) async fn verify(
    permit: OwnedSemaphorePermit,
    check: impl FnOnce() -> bool + Send + 'static,
) -> Result<bool, tokio::task::JoinError> {
    tokio::task::spawn_blocking(move || {
        let _permit = permit;
        check()
    })
    .await
}

#[cfg(test)]
mod tests {
    //! Use isolated counters and explicit worker coordination.
    use std::net::Ipv4Addr;

    use super::*;

    #[test]
    fn addresses_share_a_bounded_window() {
        let now = Instant::now();
        let mut window = Window {
            started: now,
            attempts: HashMap::new(),
        };
        let peer = Ipv4Addr::LOCALHOST;
        for _ in 0..MAX_ATTEMPTS {
            assert!(window.record(peer.into(), now), "budget exhausted early");
        }
        assert!(
            !window.record(peer.to_ipv6_mapped().into(), now),
            "mapped peer bypassed budget"
        );
        assert!(
            window.record(Ipv4Addr::UNSPECIFIED.into(), now),
            "unrelated peer was blocked"
        );
        assert!(
            window.record(peer.into(), now + WINDOW),
            "window did not reset"
        );
    }

    #[test]
    fn full_window_retains_known_peers() {
        let now = Instant::now();
        let mut window = Window {
            started: now,
            attempts: HashMap::new(),
        };
        for index in 0..MAX_PEERS {
            let address = Ipv4Addr::from(u32::try_from(index).expect("peer bound fits IPv4"));
            assert!(
                window.record(address.into(), now),
                "rejected peer {index} early"
            );
        }
        let extra = Ipv4Addr::LOCALHOST;
        assert!(!window.record(extra.into(), now), "unbounded address table");
        assert!(
            window.record(Ipv4Addr::UNSPECIFIED.into(), now),
            "evicted existing peer"
        );
        assert!(
            window.record(extra.into(), now + WINDOW),
            "window did not free peer slots"
        );
    }

    #[tokio::test]
    async fn cancellation_keeps_the_worker_charged() -> anyhow::Result<()> {
        let limits = Admission::new();
        let peer = IpAddr::V4(Ipv4Addr::LOCALHOST);
        let first = limits
            .admit(peer)
            .ok_or_else(|| anyhow::anyhow!("first permit"))?;
        let second = limits
            .admit(peer)
            .ok_or_else(|| anyhow::anyhow!("second permit"))?;
        let (ready, started) = tokio::sync::oneshot::channel();
        let (release, wait) = std::sync::mpsc::channel();
        let task = tokio::spawn(verify(first, move || {
            let _sent = ready.send(());
            wait.recv_timeout(Duration::from_secs(5)).is_ok()
        }));
        started.await?;
        task.abort();
        anyhow::ensure!(
            task.await.is_err_and(|e| e.is_cancelled()),
            "caller should be cancelled"
        );
        anyhow::ensure!(
            limits.admit(peer).is_none(),
            "orphaned worker lost its charge"
        );
        release.send(())?;
        let recovered =
            tokio::time::timeout(Duration::from_secs(5), limits.slots.acquire()).await??;
        drop((recovered, second));
        Ok(())
    }
}
