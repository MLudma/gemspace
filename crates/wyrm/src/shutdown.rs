use tokio::sync::broadcast;

pub type Sender = broadcast::Sender<()>;
pub type Receiver = broadcast::Receiver<()>;

pub fn channel() -> (Sender, Receiver) {
    broadcast::channel(1)
}

pub fn install(tx: Sender) {
    tokio::spawn(async move {
        let mut sigterm =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
                .expect("failed to install SIGTERM handler");
        let mut sigint =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::interrupt())
                .expect("failed to install SIGINT handler");

        tokio::select! {
            _ = sigterm.recv() => {
                tracing::info!("received SIGTERM, shutting down");
            }
            _ = sigint.recv() => {
                tracing::info!("received SIGINT, shutting down");
            }
        }

        let _ = tx.send(());
    });
}
