//! Close idle, unauthenticated Wireframe sockets after the preamble.
//! Wireframe 0.3's read timeout imposes a polling interval only. Shutdown on
//! a duplicate handle interrupts the read owned by the transport.

use std::{
    net::Shutdown,
    sync::{Arc, Weak},
    time::Duration,
};

use socket2::Socket;
use tokio::sync::Mutex;
use tokio_util::task::AbortOnDropHandle;

use crate::handler::Session;

/// The application owns the task, so early disconnects release its handle.
pub(crate) fn watch(
    socket: Arc<Socket>,
    session: Weak<Mutex<Session>>,
    interval: Duration,
) -> AbortOnDropHandle<()> {
    AbortOnDropHandle::new(tokio::spawn(async move {
        loop {
            tokio::time::sleep(interval).await;
            let Some(current) = session.upgrade() else {
                break;
            };
            // A handler may be completing login. Do not disconnect a busy
            // session or wait for its lock while retaining the socket.
            let Ok(state) = current.try_lock() else {
                continue;
            };
            if !state.is_authenticated()
                && let Err(error) = socket.shutdown(Shutdown::Both)
            {
                tracing::warn!(kind=?error.kind(),"failed to close idle login socket");
            }
            break;
        }
    }))
}

#[cfg(test)]
mod tests {
    //! A duplicate handle must interrupt a real pending read.
    use anyhow::Result;
    use rstest::rstest;
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::{TcpListener, TcpStream},
        time::timeout,
    };

    use super::*;

    #[rstest]
    #[case(false)]
    #[case(true)]
    #[tokio::test]
    async fn watchdog_respects_authentication(#[case] authenticated: bool) -> Result<()> {
        let listener = TcpListener::bind("127.0.0.1:0").await?;
        let mut peer = TcpStream::connect(listener.local_addr()?).await?;
        let (mut stream, _) = listener.accept().await?;
        let socket = socket2::SockRef::from(&stream).try_clone()?;
        let mut session = Session::default();
        if authenticated {
            session.apply_login(1, "user", crate::privileges::Privileges::default_user());
        }
        let shared = Arc::new(Mutex::new(session));
        timeout(
            Duration::from_secs(2),
            watch(Arc::new(socket), Arc::downgrade(&shared), Duration::ZERO),
        )
        .await??;
        if authenticated {
            stream.write_all(b"x").await?;
            anyhow::ensure!(peer.read_u8().await? == b'x', "authenticated socket closed");
        } else {
            let count = timeout(Duration::from_secs(2), peer.read(&mut [0])).await??;
            anyhow::ensure!(count == 0, "idle peer did not receive EOF");
        }
        Ok(())
    }
}
