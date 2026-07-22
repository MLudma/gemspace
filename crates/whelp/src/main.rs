use clap::{Parser, Subcommand};
use std::io;
use std::process::ExitCode;
use url::Url;

mod all_pages;
mod justify;
mod mime;
mod redis;
mod resend;
mod response;
mod router;
mod util;
mod wire;

#[derive(Parser)]
#[command(name = "whelp", about = "Gemini capsule content engine")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    Serve { url: String },
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match cli.command {
        Command::Serve { url } => {
            let response = match Url::parse(&url) {
                Ok(u) => router::route(&u),
                Err(_) => response::Response::bad_request("invalid url").with_ttl(0),
            };
            let mut stdout = io::stdout().lock();
            if wire::write(&mut stdout, &response).is_err() {
                return ExitCode::from(1);
            }
            ExitCode::SUCCESS
        }
    }
}
