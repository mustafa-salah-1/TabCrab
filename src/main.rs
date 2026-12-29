mod browser;
mod config;
mod mcp;
mod policy;
mod tools;

use rmcp::{ServiceExt, transport::stdio};
use std::process::ExitCode;

type Result<T> = std::result::Result<T, &'static str>;

#[tokio::main]
async fn main() -> ExitCode {
    let config = match config::Config::load() {
        Ok(config) => config,
        Err(message) => {
            eprintln!("{message}");
            return ExitCode::FAILURE;
        }
    };
    let access = match policy::Access::load() {
        Ok(access) => access,
        Err(message) => {
            eprintln!("{message}");
            return ExitCode::FAILURE;
        }
    };
    let Ok(service) = mcp::Server::new(config, access).serve(stdio()).await else {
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
