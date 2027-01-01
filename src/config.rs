use crate::Result;
use std::{env, path::PathBuf};
use tokio::{fs::File, io::AsyncReadExt};

pub enum Config {
    Direct(String),
    Profiles(Vec<(PathBuf, bool)>),
}

const INVALID: &str = "Expected a loopback CDP browser WebSocket endpoint";
const MISSING: &str = "No valid DevToolsActivePort. Enable remote debugging in the browser.";

fn endpoint(raw: &str) -> Result<String> {
    let (host, port_path) = ["127.0.0.1", "localhost", "[::1]"]
        .into_iter()
        .find_map(|host| {
            raw.strip_prefix(&format!("ws://{host}:"))
                .map(|rest| (host, rest))
        })
        .ok_or(INVALID)?;
    let (port, id) = port_path.split_once("/devtools/browser/").ok_or(INVALID)?;
    if id.is_empty() || !port.bytes().all(|b| b.is_ascii_digit()) {
        return Err(INVALID);
    }
    let port = port.parse::<u16>().map_err(|_| INVALID)?;
    if port == 0 || id.len() > 128 || !id.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-') {
        return Err(INVALID);
    }
    let host = if host == "localhost" {
        "127.0.0.1"
    } else {
        host
    };
    Ok(format!("ws://{host}:{port}/devtools/browser/{id}"))
}

fn port_file(text: &str) -> Result<String> {
    let mut lines = text.lines();
    let port = lines.next().ok_or(MISSING)?;
    let path = lines.next().ok_or(MISSING)?;
    if lines.next().is_some()
        || !path.starts_with("/devtools/browser/")
        || !port.bytes().all(|b| b.is_ascii_digit())
    {
        return Err(MISSING);
    }
    endpoint(&format!("ws://127.0.0.1:{port}{path}"))
}

// These are discovery candidates only. A custom CDP user-data root can
// always be supplied for a different browser, channel, or portable install.
const BRAVE: &str = "BraveSoftware/Brave-Browser";
// Name, Windows root, macOS root, Linux root, Flatpak application ID.
const BROWSERS: &[(&str, &str, &str, &str, &str)] = &[
    (
        "chrome",
        "Google/Chrome",
        "Google/Chrome",
        "google-chrome",
        "com.google.Chrome",
    ),
    ("brave", BRAVE, BRAVE, BRAVE, "com.brave.Browser"),
    (
        "edge",
        "Microsoft/Edge",
        "Microsoft Edge",
        "microsoft-edge",
        "com.microsoft.Edge",
    ),
    ("firefox", "", "", "", "org.mozilla.firefox"),
    (
        "chromium",
        "Chromium",
        "Chromium",
        "chromium",
        "org.chromium.Chromium",
    ),
    (
        "vivaldi",
        "Vivaldi",
        "Vivaldi",
        "vivaldi",
        "com.vivaldi.Vivaldi",
    ),
];

fn profile_paths(home: PathBuf, choice: &str) -> Vec<(PathBuf, bool)> {
    let mut paths = vec![];
    let local = PathBuf::from(
        env::var_os("LOCALAPPDATA").unwrap_or_else(|| home.join("AppData/Local").into()),
    );
    let support = home.join("Library/Application Support");
    let config = PathBuf::from(
        env::var_os("XDG_CONFIG_HOME").unwrap_or_else(|| home.join(".config").into()),
    );
    for &(browser, windows, mac, name, app) in BROWSERS {
        if choice != "auto" && choice != browser {
            continue;
        }
        if browser == "firefox" {
            let roots = if cfg!(windows) {
                vec![
                    PathBuf::from(
                        env::var_os("APPDATA")
                            .unwrap_or_else(|| home.join("AppData/Roaming").into()),
                    )
                    .join("Mozilla/Firefox/Profiles"),
                ]
            } else if cfg!(target_os = "macos") {
                vec![support.join("Firefox/Profiles")]
            } else {
                vec![
                    config.join("mozilla/firefox"),
                    home.join(".mozilla/firefox"),
                    home.join(".var/app/org.mozilla.firefox/.mozilla/firefox"),
                    home.join(".var/app/org.mozilla.firefox/config/mozilla/firefox"),
                    home.join("snap/firefox/common/.mozilla/firefox"),
                ]
            };
            for root in roots {
                if let Ok(entries) = std::fs::read_dir(root) {
                    let mut dirs: Vec<_> = entries
                        .flatten()
                        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
                        .map(|e| (e.path(), true))
                        .collect();
                    dirs.sort();
                    paths.extend(dirs);
                }
            }
            continue;
        }
        if cfg!(windows) {
            paths.push((local.join(windows).join("User Data"), false));
        } else if cfg!(target_os = "macos") {
            paths.push((support.join(mac), false));
        } else {
            paths.push((config.join(name), false));
            paths.push((
                home.join(".var/app").join(app).join("config").join(name),
                false,
            ));
            if browser == "brave" {
                paths.push((home.join("snap/brave/current/.config").join(name), false))
            }
            if browser == "chromium" {
                paths.push((home.join("snap/chromium/common/chromium"), false))
            }
        }
    }
    paths
}

impl Config {
    pub fn load() -> Result<Self> {
        Self::load_from(env::args_os().skip(1))
    }

    fn load_from<I>(args: I) -> Result<Self>
    where
        I: IntoIterator<Item = std::ffi::OsString>,
    {
        let mut args = args.into_iter();
        let mut profile = env::var_os("BROWSER_USER_DATA_DIR");
        let mut choice = env::var("BROWSER_NAME").unwrap_or_else(|_| "auto".into());
        while let Some(flag) = args.next() {
            if flag == "--doctor" {
                continue;
            }
            let value = args.next().ok_or("Missing browser option value")?;
            if flag == "--userDataDir" {
                profile = Some(value)
            } else if flag == "--browser" {
                choice = value.into_string().map_err(|_| "Invalid browser name")?
            } else {
                return Err("Usage: browser-mcp [--doctor] [--browser NAME] [--userDataDir PATH]");
            }
        }
        choice.make_ascii_lowercase();
        if choice != "auto" && !BROWSERS.iter().any(|b| b.0 == choice) {
            return Err("Unknown browser name");
        }
        if let Some(url) = env::var_os("BROWSER_CDP_URL") {
            if choice != "auto" {
                return Err("Unset BROWSER_CDP_URL before selecting a browser");
            }
            return Ok(Self::Direct(endpoint(url.to_str().ok_or(INVALID)?)?));
        }
        if let Some(path) = profile {
            if path.is_empty() {
                return Err("Empty browser profile path");
            }
            return Ok(Self::Profiles(vec![(path.into(), choice == "firefox")]));
        }
        let home = PathBuf::from(
            env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
                .ok_or("Home directory unavailable")?,
        );
        Ok(Self::Profiles(profile_paths(home, &choice)))
    }

    // A profile exception must never follow automatic discovery to another
    // browser, or apply to a direct endpoint, a Firefox session or a relative path.
    pub fn pinned_cdp_profile(&self, trusted: &std::path::Path) -> bool {
        trusted.is_absolute()
            && matches!(self, Self::Profiles(paths)
            if matches!(paths.as_slice(), [(path, false)] if path == trusted))
    }

    pub fn firefox(&self) -> bool {
        matches!(self,Self::Profiles(paths) if !paths.is_empty() && paths.iter().all(|p|p.1))
    }

    pub async fn endpoint(&mut self) -> Result<String> {
        let paths = match self {
            Self::Direct(url) => return Ok(url.clone()),
            Self::Profiles(paths) => paths,
        };
        let probe = paths.len() > 1;
        for (dir, firefox) in paths.iter() {
            let path = dir.join(if *firefox {
                "WebDriverBiDiServer.json"
            } else {
                "DevToolsActivePort"
            });
            let Ok(meta) = tokio::fs::symlink_metadata(&path).await else {
                continue;
            };
            if !meta.is_file() || meta.len() > 512 {
                continue;
            }
            let Ok(file) = File::open(path).await else {
                continue;
            };
            let mut text = String::new();
            if file.take(513).read_to_string(&mut text).await.is_err() {
                continue;
            }
            let url = if *firefox {
                let Some(port) = serde_json::from_str::<serde_json::Value>(&text)
                    .ok()
                    .and_then(|v| v["ws_port"].as_u64())
                    .and_then(|p| u16::try_from(p).ok())
                    .filter(|p| *p != 0)
                else {
                    continue;
                };
                format!("ws://127.0.0.1:{port}/session")
            } else {
                let Ok(url) = port_file(&text) else { continue };
                url
            };
            if probe {
                let port = url::Url::parse(&url)
                    .ok()
                    .and_then(|u| u.port_or_known_default())
                    .ok_or(INVALID)?;
                if !matches!(
                    tokio::time::timeout(
                        std::time::Duration::from_millis(250),
                        tokio::net::TcpStream::connect((std::net::Ipv4Addr::LOCALHOST, port))
                    )
                    .await,
                    Ok(Ok(_))
                ) {
                    continue;
                }
            }
            *paths = vec![(dir.clone(), *firefox)];
            return Ok(url);
        }
        Err("No reachable browser profile. Enable remote debugging or specify --userDataDir.")
    }
}

pub async fn doctor() -> Result<()> {
    let config = Config::load()?;
    println!(
        "TabCrab diagnostics (browser-mcp v{})",
        env!("CARGO_PKG_VERSION")
    );
    let allow = env::var("BROWSER_ALLOW").unwrap_or_default();
    let origin = env::var("BROWSER_ORIGIN").unwrap_or_default();
    println!(
        "Grants: {} | Origin: {}",
        if allow.trim().is_empty() {
            "read-only"
        } else {
            allow.trim()
        },
        if origin.trim().is_empty() {
            "(none)"
        } else {
            origin.trim()
        }
    );
    match &config {
        Config::Direct(url) => {
            let port = url::Url::parse(url)
                .ok()
                .and_then(|u| u.port_or_known_default())
                .ok_or(INVALID)?;
            let live = probe_port(port).await;
            println!(
                "Direct endpoint: port {port} ({})",
                if live { "reachable" } else { "not reachable" }
            );
            return Ok(());
        }
        Config::Profiles(paths) => {
            let mut reachable = 0usize;
            for (dir, firefox) in paths {
                let port_file_name = if *firefox {
                    "WebDriverBiDiServer.json"
                } else {
                    "DevToolsActivePort"
                };
                let port_path = dir.join(port_file_name);
                let mut status = "missing profile directory";
                if dir.is_dir() {
                    status = "no debugging socket file";
                    if let Ok(text) = tokio::fs::read_to_string(&port_path).await {
                        let parsed = if *firefox {
                            serde_json::from_str::<serde_json::Value>(&text)
                                .ok()
                                .and_then(|v| v["ws_port"].as_u64())
                                .and_then(|p| u16::try_from(p).ok())
                                .filter(|p| *p != 0)
                        } else {
                            port_file(&text).ok().and_then(|u| {
                                url::Url::parse(&u).ok().and_then(|parsed| parsed.port())
                            })
                        };
                        if let Some(port) = parsed {
                            if probe_port(port).await {
                                reachable += 1;
                                println!("[OK] {} (port {port} reachable)", dir.display());
                            } else {
                                println!("[--] {} (port {port} not listening)", dir.display());
                            }
                            continue;
                        }
                        status = "invalid debugging socket file";
                    }
                }
                println!("[--] {} ({status})", dir.display());
            }
            if reachable == 0 {
                println!(
                    "\nNo reachable browser found. Launch Brave/Chrome with --remote-debugging-port=0, e.g.:"
                );
                if cfg!(windows) {
                    println!(
                        "  & \"$env:LOCALAPPDATA\\BraveSoftware\\Brave-Browser\\Application\\brave.exe\" --remote-debugging-port=0"
                    );
                } else {
                    println!("  google-chrome --remote-debugging-port=0");
                }
            }
        }
    }
    Ok(())
}

async fn probe_port(port: u16) -> bool {
    matches!(
        tokio::time::timeout(
            std::time::Duration::from_millis(250),
            tokio::net::TcpStream::connect((std::net::Ipv4Addr::LOCALHOST, port))
        )
        .await,
        Ok(Ok(_))
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn selects_first_live_profile_and_stays_pinned() {
        let dir = env::temp_dir().join(format!("browser-discovery-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let mut paths = vec![];
        let listeners: Vec<_> = (0..3)
            .map(|_| std::net::TcpListener::bind("127.0.0.1:0").unwrap())
            .collect();
        for (n, socket) in listeners.iter().enumerate() {
            let path = dir.join(n.to_string());
            std::fs::create_dir(&path).unwrap();
            std::fs::write(
                path.join("DevToolsActivePort"),
                format!(
                    "{}\n/devtools/browser/{n}",
                    socket.local_addr().unwrap().port()
                ),
            )
            .unwrap();
            paths.push((path, false));
        }
        let mut first = Config::Profiles(paths.clone());
        assert!(first.endpoint().await.unwrap().ends_with("/0"));
        let mut remaining = listeners;
        drop(remaining.remove(0));
        let mut second = Config::Profiles(paths);
        assert!(second.endpoint().await.unwrap().ends_with("/1"));
        assert!(first.endpoint().await.unwrap().ends_with("/0"));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn ordered_and_explicit() {
        let home = PathBuf::from("/nonexistent");
        let all = profile_paths(home.clone(), "auto");
        let brave = profile_paths(home.clone(), "brave");
        assert!(all[0].0.ends_with("google-chrome"));
        assert_eq!(&all[2..5], brave.as_slice());
        assert!(all[5].0.ends_with("microsoft-edge"));
        assert_eq!(BROWSERS[3].0, "firefox");
        assert!(brave.iter().all(|(path, _)| path.ends_with(BRAVE)));
    }

    #[test]
    fn native_prompt_is_scoped_to_one_pinned_profile() {
        let dir = std::env::temp_dir().join("browser-profile");
        let first = (dir.clone(), false);
        let other = (dir.join("another"), false);
        assert!(Config::Profiles(vec![first.clone()]).pinned_cdp_profile(&dir));
        assert!(!Config::Profiles(vec![first, other.clone()]).pinned_cdp_profile(&dir));
        assert!(!Config::Profiles(vec![other]).pinned_cdp_profile(&dir));
        assert!(!Config::Profiles(vec![(dir.clone(), true)]).pinned_cdp_profile(&dir));
        assert!(
            !Config::Direct("ws://localhost:9000/devtools/browser/x".into())
                .pinned_cdp_profile(&dir)
        );
    }

    #[test]
    fn only_local_browser_sockets() {
        assert_eq!(
            port_file("9222\r\n/devtools/browser/a-b\r\n").unwrap(),
            "ws://127.0.0.1:9222/devtools/browser/a-b"
        );
        for raw in [
            "ws://evil:22/devtools/browser/a",
            "ws://localhost:0/devtools/browser/a",
            "ws://127.0.0.1:22@evil/devtools/browser/a",
            "ws://localhost:22/devtools/browser/a?secret",
            "ws://localhost:22/devtools/page/a",
        ] {
            assert!(endpoint(raw).is_err());
        }
        assert!(port_file("1234\n").is_err());
        assert!(port_file("1234\n5/devtools/browser/abc").is_err());
        assert!(port_file("1234\n/devtools/browser/").is_err());
        assert!(port_file("1\n/devtools/browser/a\nextra").is_err());
    }
}
