mod cache;
mod config;
mod error;
mod handler;
mod logging;
mod protocol;
mod server;
mod shutdown;
mod tls;
mod whelp_exec;

use std::path::PathBuf;
use std::sync::Arc;

use clap::{Parser, Subcommand};

use crate::{config::Config, error::Result, handler::WhelpExec};

#[derive(Parser)]
#[command(name = "wyrm", about = "Geminispace capsule daemon")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    Run {
        #[arg(long, default_value = "/etc/wyrm/config.toml")]
        config: PathBuf,
    },
    GenCert {
        #[arg(long)]
        hostname: String,
        #[arg(long)]
        out_dir: PathBuf,
    },
}

#[tokio::main]
async fn main() -> Result<()> {
    std::panic::set_hook(Box::new(|info| {
        tracing::error!("panic: {info}");
    }));

    if rustls::crypto::ring::default_provider()
        .install_default()
        .is_err()
    {
        // Already installed by a prior caller; benign in our flow.
    }

    let cli = Cli::parse();

    match cli.command {
        Command::Run { config } => run(config).await?,
        Command::GenCert { hostname, out_dir } => tls::gen_cert(&hostname, &out_dir)?,
    }

    Ok(())
}

async fn run(config_path: PathBuf) -> Result<()> {
    let cfg = Config::load(&config_path).unwrap_or_else(|e| {
        eprintln!("{e}");
        std::process::exit(2);
    });

    cfg.validate();

    logging::init(&cfg.log_level);

    tracing::info!(
        hostname = %cfg.hostname,
        bind_addr = %cfg.bind_addr,
        port = cfg.port,
        whelp_path = %cfg.whelp_path.display(),
        "wyrm starting"
    );

    let tls_config = tls::build_server_config(&cfg.cert_path, &cfg.key_path).unwrap_or_else(|e| {
        eprintln!("TLS error: {e}");
        std::process::exit(2);
    });

    let cache = Arc::new(cache::Cache::new(cfg.cache_max_bytes));
    let whelp_exec = Arc::new(WhelpExec::new(cfg.whelp_path.clone()));

    let addr = format!("{}:{}", cfg.bind_addr, cfg.port);
    let listener = tokio::net::TcpListener::bind(&addr)
        .await
        .unwrap_or_else(|e| {
            eprintln!("bind error {addr}: {e}");
            std::process::exit(2);
        });

    tracing::info!("listening on {addr}");

    let (shutdown_tx, shutdown_rx) = shutdown::channel();
    shutdown::install(shutdown_tx);

    let hostname: Arc<str> = cfg.hostname.as_str().into();
    server::run(
        listener,
        tls_config,
        whelp_exec,
        cache,
        hostname,
        shutdown_rx,
    )
    .await?;

    tracing::info!("wyrm stopped");
    Ok(())
}
