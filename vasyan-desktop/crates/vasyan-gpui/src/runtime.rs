use std::future::Future;
use std::sync::OnceLock;
use tokio::runtime::{Builder, Runtime};

static TOKIO_RT: OnceLock<Runtime> = OnceLock::new();

pub fn tokio_runtime() -> &'static Runtime {
    TOKIO_RT.get_or_init(|| {
        Builder::new_multi_thread()
            .worker_threads(4)
            .thread_name("vasyan-tokio")
            .enable_all()
            .build()
            .expect("failed to initialize Tokio runtime")
    })
}

/// Runs a Tokio-dependent future on the shared Tokio runtime and awaits its
/// result from any async executor (such as GPUI's foreground/background tasks).
pub async fn run_tokio<F, T>(fut: F) -> T
where
    F: Future<Output = T> + Send + 'static,
    T: Send + 'static,
{
    let (tx, rx) = tokio::sync::oneshot::channel();
    tokio_runtime().spawn(async move {
        let res = fut.await;
        let _ = tx.send(res);
    });
    rx.await.expect("tokio task cancelled")
}

/// Stop the network request when its search task is replaced or dropped.
pub async fn run_search_request<F, T>(future: F) -> T
where
    F: Future<Output = T> + Send + 'static,
    T: Send + 'static,
{
    let (mut sender, receiver) = tokio::sync::oneshot::channel();
    tokio_runtime().spawn(async move {
        tokio::select! {
            result = future => { let _ = sender.send(result); }
            _ = sender.closed() => {}
        }
    });
    receiver.await.expect("search request task ended without a result")
}
