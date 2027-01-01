//! Keep completed clients out of the legacy listener's live task set.

use std::{io, net::SocketAddr, time::Duration};

use tokio::{
    net::{TcpListener, TcpStream},
    task::JoinSet,
};

// Each live handler owns a socket. Leave additional connections in the
// kernel backlog until the next completion frees a slot.
const MAX_CLIENTS: usize = 256;
const RETRY_DELAY: Duration = Duration::from_secs(1);

/// Both `accept` and `join_next` are cancellation-safe when shutdown wins.
pub(super) async fn accept_while_reaping(
    listener: &TcpListener,
    tasks: &mut JoinSet<()>,
) -> io::Result<(TcpStream, SocketAddr)> {
    accept_with_capacity(tasks, MAX_CLIENTS, listener.accept()).await
}

/// Poll the lazy accept operation only after a slot becomes available.
async fn accept_with_capacity<T>(
    tasks: &mut JoinSet<()>,
    limit: usize,
    accept: impl Future<Output = io::Result<T>>,
) -> io::Result<T> {
    while tasks.len() >= limit && !tasks.is_empty() {
        reap_one(tasks).await;
    }
    tokio::pin!(accept);
    let result = tokio::select! {
        result = &mut accept => result,
        () = await_spawned_tasks(tasks), if !tasks.is_empty() => accept.await,
    };
    if result.is_err() {
        // Keep the delay inside the operation raced against shutdown.
        tokio::time::sleep(RETRY_DELAY).await;
    }
    result
}

async fn reap_one(tasks: &mut JoinSet<()>) {
    if let Some(Err(error)) = tasks.join_next().await {
        eprintln!("task error: {error}");
    }
}

pub(super) async fn await_spawned_tasks(tasks: &mut JoinSet<()>) {
    while !tasks.is_empty() {
        reap_one(tasks).await;
    }
}

#[cfg(test)]
mod tests {
    //! Controlled accepts distinguish a pending listener from a ready error.

    use std::cell::Cell;

    use futures_util::FutureExt as _;

    use super::*;

    #[tokio::test]
    async fn capacity_returns_after_a_client_exits() {
        let mut tasks = JoinSet::new();
        let (release, wait) = tokio::sync::oneshot::channel::<()>();
        tasks.spawn(async move {
            drop(wait.await);
        });
        let polled = Cell::new(false);
        let pending = accept_with_capacity(&mut tasks, 1, async {
            polled.set(true);
            Ok(7)
        });
        tokio::pin!(pending);
        assert!(
            pending.as_mut().now_or_never().is_none(),
            "full listener must wait"
        );
        assert!(!polled.get(), "listener must leave socket in backlog");
        release.send(()).expect("live handler");
        assert_eq!(pending.await.expect("accept resumes"), 7, "accepted socket");
    }

    #[tokio::test]
    async fn ready_error_is_delayed_and_cancellable() {
        let mut tasks = JoinSet::new();
        let failure = || std::future::ready(Err::<(), _>(io::Error::from(io::ErrorKind::Other)));
        assert!(
            accept_with_capacity(&mut tasks, 1, failure())
                .now_or_never()
                .is_none(),
            "a ready error must yield to shutdown"
        );
        let start = tokio::time::Instant::now();
        let error = accept_with_capacity(&mut tasks, 1, failure())
            .await
            .expect_err("accept fails");
        assert_eq!(error.kind(), io::ErrorKind::Other, "keep the accept error");
        assert!(start.elapsed() >= RETRY_DELAY, "bounded retry frequency");
    }
}
