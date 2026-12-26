//! Keep completed clients out of the legacy listener's live task set.

use std::{io, net::SocketAddr};

use tokio::{
    net::{TcpListener, TcpStream},
    task::JoinSet,
};

/// Both `accept` and `join_next` are cancellation-safe when shutdown wins.
pub(super) async fn accept_while_reaping(
    listener: &TcpListener,
    tasks: &mut JoinSet<()>,
) -> io::Result<(TcpStream, SocketAddr)> {
    tokio::select! {
        result = listener.accept() => result,
        () = await_spawned_tasks(tasks), if !tasks.is_empty() => listener.accept().await,
    }
}

pub(super) async fn await_spawned_tasks(join_set: &mut JoinSet<()>) {
    while let Some(res) = join_set.join_next().await {
        if let Err(e) = res {
            eprintln!("task error: {e}");
        }
    }
}
