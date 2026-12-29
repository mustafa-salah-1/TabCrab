use crate::Result;
use std::{env, path::PathBuf};
use tokio::{fs::File, io::AsyncReadExt};

pub enum Config {
    Direct(String),
    Profiles(Vec<PathBuf>),
}

const INVALID: &str = "Expected a loopback Brave browser WebSocket endpoint";
const MISSING: &str = "No valid DevToolsActivePort. Enable remote debugging in Brave.";

fn endpoint(raw: &str) -> Result<String> {
    let (host, port_path) = ["127.0.0.1", "localhost", "[::1]"]
        .into_iter()
        .find_map(|host| raw.strip_prefix(&format!("ws://{host}:")).map(|rest| (host, rest)))
        .ok_or(INVALID)?;
    let (port, id) = port_path.split_once("/devtools/browser/").ok_or(INVALID)?;
    if id.is_empty() || !port.bytes().all(|b| b.is_ascii_digit()) {
        return Err(INVALID);
    }
    let port = port.parse::<u16>().map_err(|_| INVALID)?;
    if port == 0 || id.len() > 128 || !id.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-') {
        return Err(INVALID);
    }
    let host = if host == "localhost" { "127.0.0.1" } else { host };
    Ok(format!("ws://{host}:{port}/devtools/browser/{id}"))
}

fn port_file(text: &str) -> Result<String> {
    let mut lines = text.lines();
    let port = lines.next().ok_or(MISSING)?;
    let path = lines.next().ok_or(MISSING)?;
    if lines.next().is_some() || !path.starts_with("/devtools/browser/") || !port.bytes().all(|b| b.is_ascii_digit()) {
        return Err(MISSING);
    }
    endpoint(&format!("ws://127.0.0.1:{port}{path}"))
}

impl Config {
    pub fn load() -> Result<Self> {
        let mut args = env::args_os().skip(1);
        let profile = match (args.next(), args.next(), args.next()) {
            (None, None, None) => env::var_os("BRAVE_USER_DATA_DIR"),
            (Some(flag), Some(path), None) if flag == "--userDataDir" => Some(path),
            _ => return Err("Usage: brave-browser-mcp [--userDataDir PATH]"),
        };
        if let Some(url) = env::var_os("BRAVE_CDP_URL") {
            return Ok(Self::Direct(endpoint(url.to_str().ok_or(INVALID)?)?));
        }
        if let Some(path) = profile {
            if path.is_empty() {
                return Err("Empty Brave profile path");
            }
            return Ok(Self::Profiles(vec![path.into()]));
        }
        let home = PathBuf::from(env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
            .ok_or("Home directory unavailable")?);
        let root = "BraveSoftware/Brave-Browser";
        let paths = if cfg!(windows) {
            vec![env::var_os("LOCALAPPDATA").map(PathBuf::from)
                .unwrap_or_else(|| home.join("AppData/Local")).join(root).join("User Data")]
        } else if cfg!(target_os = "macos") {
            vec![home.join("Library/Application Support").join(root)]
        } else {
            vec![
                env::var_os("XDG_CONFIG_HOME").map(PathBuf::from)
                    .unwrap_or_else(|| home.join(".config")).join(root),
                home.join(".var/app/com.brave.Browser/config").join(root),
                home.join("snap/brave/current/.config").join(root),
            ]
        };
        Ok(Self::Profiles(paths))
    }

    pub async fn endpoints(&self) -> Result<Vec<String>> {
        let paths = match self {
            Self::Direct(url) => return Ok(vec![url.clone()]),
            Self::Profiles(paths) => paths,
        };
        let mut found = Vec::new();
        for dir in paths {
            let path = dir.join("DevToolsActivePort");
            let Ok(meta) = tokio::fs::symlink_metadata(&path).await else { continue };
            if !meta.is_file() || meta.len() > 512 {
                continue;
            }
            let Ok(file) = File::open(path).await else { continue };
            let mut text = String::new();
            if file.take(513).read_to_string(&mut text).await.is_ok()
                && let Ok(url) = port_file(&text)
            {
                found.push(url);
            }
        }
        if found.is_empty() { Err(MISSING) } else { Ok(found) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_local_browser_sockets() {
        assert_eq!(port_file("9222\r\n/devtools/browser/a-b\r\n").unwrap(),
            "ws://127.0.0.1:9222/devtools/browser/a-b");
        for raw in ["ws://evil:22/devtools/browser/a", "ws://localhost:0/devtools/browser/a",
                    "ws://127.0.0.1:22@evil/devtools/browser/a",
                    "ws://localhost:22/devtools/browser/a?secret",
                    "ws://localhost:22/devtools/page/a"] {
            assert!(endpoint(raw).is_err());
        }
        assert!(port_file("1234\n").is_err());
        assert!(port_file("1234\n5/devtools/browser/abc").is_err());
        assert!(port_file("1234\n/devtools/browser/").is_err());
        assert!(port_file("1\n/devtools/browser/a\nextra").is_err());
    }
}
