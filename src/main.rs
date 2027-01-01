mod browser;
mod config;
mod consent;
mod mcp;
mod policy;
mod tools;

use rmcp::{ServiceExt, transport::stdio};
use std::process::ExitCode;

type Result<T> = std::result::Result<T, &'static str>;

#[tokio::main]
async fn main() -> ExitCode {
    if std::env::args_os().skip(1).any(|arg| arg == "--doctor") {
        return match config::doctor().await {
            Ok(()) => ExitCode::SUCCESS,
            Err(message) => {
                eprintln!("{message}");
                ExitCode::FAILURE
            }
        };
    }
    let mut config = match config::Config::load() {
        Ok(config) => config,
        Err(message) => {
            eprintln!("{message}");
            return ExitCode::FAILURE;
        }
    };
    // When a browser is already running, advertise only its supported tools.
    if matches!(&config,config::Config::Profiles(paths) if paths.len()>1) {
        let _ = config.endpoint().await;
    }
    let access = match policy::Access::load() {
        Ok(access) => access,
        Err(message) => {
            eprintln!("{message}");
            return ExitCode::FAILURE;
        }
    };
    let consent = match consent::Consent::load() {
        Ok(consent) => consent,
        Err(message) => {
            eprintln!("{message}");
            return ExitCode::FAILURE;
        }
    };
    let Ok(service) = mcp::Server::new(config, access, consent)
        .serve(stdio())
        .await
    else {
        eprintln!("MCP initialization failed");
        return ExitCode::FAILURE;
    };
    match service.waiting().await {
        Ok(_) => ExitCode::SUCCESS,
        Err(_) => {
            eprintln!("MCP service stopped unexpectedly");
            ExitCode::FAILURE
        }
    }
}
