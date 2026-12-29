// Optional local approval. Keep the decision inside this MCP process. The
// browser's own connection approval is independent and always remains in force.
use crate::Result;
#[cfg(not(test))]
use std::process::Command;
#[cfg(not(test))]
use std::process::Stdio;
use tokio::sync::Mutex;

const DENIED: &str = "Browser access declined or prompt unavailable. Restart the server to retry.";

pub enum Consent {
    Configured,
    Ask(Mutex<Option<bool>>, String),
}

impl Consent {
    pub fn load() -> Result<Self> {
        match std::env::var_os("BROWSER_CONSENT") {
            None => return Ok(Self::Configured),
            Some(value) if value == "session" => {}
            _ => return Err("BROWSER_CONSENT must be session or unset"),
        }
        let grants = std::env::var("BROWSER_ALLOW").unwrap_or_default();
        let origin = std::env::var("BROWSER_ORIGIN").unwrap_or_default();
        let mut text =
            String::from("Allow this MCP client to read open web tabs until this server exits?");
        if !grants.trim().is_empty() {
            text.push_str(&format!(
                "\n\nAdditional access on {}:",
                if origin.trim() == "*" {
                    "all HTTP(S) sites"
                } else {
                    &origin
                }
            ));
            for grant in grants.split(',').map(str::trim) {
                let description = match grant {
                    "mutate" => "Click, type, submit forms, navigate and manage tabs",
                    "sensitive" => {
                        "Capture screenshots, inspect network and console data, access isolated session data"
                    }
                    "script" => "Run scripts in isolated browser contexts",
                    "network" => "Modify or block requests",
                    "file" => {
                        text.push_str(&format!(
                            "\n• Read and write files in {}",
                            std::env::var("BROWSER_FILE_ROOT").unwrap_or_default()
                        ));
                        continue;
                    }
                    _ => continue,
                };
                text.push_str(&format!("\n• {description}"));
            }
        }
        text.push_str(
            "\n\nOnly allow a trusted client. This covers subsequent calls in this session.",
        );
        Ok(Self::Ask(Mutex::new(None), text))
    }

    pub async fn check(&self) -> Result<()> {
        let Self::Ask(state, text) = self else {
            return Ok(());
        };
        let mut decision = state.lock().await;
        if decision.is_none() {
            // Fail closed even if cancellation interrupts the dialog.
            *decision = Some(false);
            *decision = Some(prompt(text).await);
        }
        if *decision == Some(true) {
            Ok(())
        } else {
            Err(DENIED)
        }
    }
}

#[cfg(not(test))]
async fn prompt(text: &str) -> bool {
    struct Dialog(std::process::Child);
    impl Drop for Dialog {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
    let Ok(child) = Command::new("/usr/bin/zenity")
        .args([
            "--question",
            "--title=Browser MCP",
            "--no-markup",
            "--default-cancel",
            "--ok-label=Allow",
            "--cancel-label=Deny",
            "--width=490",
            "--text",
            text,
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    else {
        return false;
    };
    let mut dialog = Dialog(child);
    loop {
        match dialog.0.try_wait() {
            Ok(Some(status)) => return status.success(),
            Ok(None) => tokio::time::sleep(std::time::Duration::from_millis(100)).await,
            Err(_) => return false,
        }
    }
}

#[cfg(test)]
async fn prompt(text: &str) -> bool {
    text == "allow"
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn remembers_allow_and_deny() {
        for allow in [false, true] {
            let mut gate = Consent::Ask(
                Mutex::new(None),
                if allow { "allow" } else { "deny" }.into(),
            );
            assert_eq!(gate.check().await.is_ok(), allow);
            if let Consent::Ask(_, ref mut text) = gate {
                *text = if allow { "deny" } else { "allow" }.into();
            }
            assert_eq!(gate.check().await.is_ok(), allow);
        }
    }
}
