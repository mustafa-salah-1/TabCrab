mod cdp;

use crate::{Result, config::Config, policy, tools::Read};
use cdp::{Connection, Target};
use serde_json::{Value, json};

const STALE: &str = "Tab list changed. Call list_pages before reading again.";

#[derive(Default)]
struct Tabs {
    // Include blocked indices as holes. Do not retain titles, URLs or page data.
    entries: Vec<Option<(String, u64)>>,
    next_id: u64,
    initialized: bool,
}

impl Tabs {
    fn refresh(&mut self, targets: &[Target]) {
        let mut entries = Vec::new();
        for target in targets {
            let entry = policy::public_url(&target.url).map(|_| {
                let id = match self.entries.iter().flatten().find(|(key, _)| key == &target.id) {
                    Some((_, id)) => *id,
                    None => {
                        self.next_id += 1;
                        self.next_id
                    }
                };
                (target.id.clone(), id)
            });
            entries.push(entry);
        }
        self.entries = entries;
        self.initialized = true;
    }

    fn resolve<'a>(&self, targets: &'a [Target], index: Option<usize>) -> Result<&'a Target> {
        let index = index.or_else(|| self.entries.iter().position(Option::is_some))
            .ok_or("No readable pages in Brave")?;
        let (id, _) = self.entries.get(index).ok_or("pageIndex out of range")?
            .as_ref().ok_or("Page blocked by policy")?;
        targets.iter().find(|t| &t.id == id && policy::public_url(&t.url).is_some()).ok_or(STALE)
    }

    fn list(&self, targets: &[Target]) -> Result<(String, Value)> {
        let mut text = String::from("## Pages");
        let mut pages = Vec::new();
        for (index, entry) in self.entries.iter().enumerate() {
            let Some((_, id)) = entry else { continue };
            let target = &targets[index];
            let url = policy::public_url(&target.url).ok_or(STALE)?;
            let title = policy::title(&target.title);
            let selected = pages.is_empty();
            let marker = if selected { " [selected]" } else { "" };
            text.push_str(&format!("\n{id}: {title} ({url}){marker} [pageIndex={index}]"));
            pages.push(json!({"id":id, "title":title, "url":url, "selected":selected, "pageIndex":index}));
        }
        Ok((text, json!({"pages":pages})))
    }
}

pub struct Browser {
    config: Config,
    connection: Option<Connection>,
    tabs: Tabs,
}

impl Browser {
    pub fn new(config: Config) -> Self {
        Self { config, connection: None, tabs: Tabs::default() }
    }

    pub async fn run(&mut self, read: Option<Read>) -> Result<(String, Option<Value>)> {
        // Taking ownership closes the socket and detaches sessions on cancellation,
        // timeout or a protocol error. No operation is replayed except discovery.
        let mut connection = match self.connection.take() {
            Some(connection) => connection,
            None => {
                if self.tabs.initialized && read.is_some() {
                    return Err(STALE);
                }
                self.tabs.entries.clear();
                Connection::connect(&self.config).await?
            }
        };
        let targets = match connection.targets().await {
            Err(cdp::LOST) if read.is_none() => {
                self.tabs.entries.clear();
                connection = Connection::connect(&self.config).await?;
                connection.targets().await?
            }
            other => other?,
        };
        if targets.len() > 128 {
            return Err("More than 128 tabs. Use a smaller profile.");
        }
        if read.is_none() || !self.tabs.initialized {
            self.tabs.refresh(&targets);
        }
        let result = if let Some(args) = read {
            let target = match self.tabs.resolve(&targets, args.page_index) {
                Ok(target) => target,
                Err(message) => {
                    self.connection = Some(connection);
                    return Err(message);
                }
            };
            let value = connection.read(target, json!(args)).await?;
            crate::tools::page_text(value).map(|text| (text, None))
        } else {
            self.tabs.list(&targets).map(|(text, pages)| (text, Some(pages)))
        };
        self.connection = Some(connection);
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(id: &str, url: &str) -> Target {
        serde_json::from_value(json!({"targetId":id,"type":"page","url":url,"title":"test"})).unwrap()
    }

    #[test]
    fn indices_pin_identity_and_never_expose_blocked_tabs() {
        let mut tabs = Tabs::default();
        let original = [page("a","chrome://settings"), page("b","https://example.com")];
        tabs.refresh(&original);
        let (text, data) = tabs.list(&original).unwrap();
        assert!(!text.contains("settings"));
        assert_eq!(data["pages"][0]["pageIndex"], 1);
        assert!(tabs.resolve(&original, Some(0)).is_err());
        let replacement = [page("c","https://other.org")];
        assert!(tabs.resolve(&replacement, None).is_err());
        tabs.refresh(&replacement);
        assert_eq!(tabs.resolve(&replacement, None).unwrap().id, "c");
        assert_eq!(tabs.list(&replacement).unwrap().1["pages"][0]["id"], 2);
    }
}
