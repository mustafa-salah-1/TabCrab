mod actions;
mod capture;
mod cdp;
mod developer;
mod document;
mod events;
pub(crate) mod firefox;
mod state;

use crate::{Result, config::Config, policy, tools::Call};
use cdp::{Connection, Target};
use serde_json::{Value, json};

const STALE: &str = "Tab list changed. Call list_pages before reading again.";

#[derive(Default)]
struct Tabs {
    // Include blocked indices as holes. Do not retain titles, URLs or page data.
    entries: Vec<Option<(String, u64)>>,
    selected: Option<u64>,
    next_id: u64,
    initialized: bool,
}

impl Tabs {
    fn refresh(&mut self, targets: &[Target]) {
        let mut entries = Vec::new();
        for target in targets {
            let entry = policy::public_url(&target.url).map(|_| {
                let id = match self
                    .entries
                    .iter()
                    .flatten()
                    .find(|(key, _)| key == &target.id)
                {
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
        if !self
            .entries
            .iter()
            .flatten()
            .any(|(_, id)| Some(*id) == self.selected)
        {
            self.selected = self.entries.iter().flatten().next().map(|(_, id)| *id);
        }
        self.initialized = true;
    }

    fn resolve<'a>(&self, targets: &'a [Target], index: Option<usize>) -> Result<&'a Target> {
        let index = index
            .or_else(|| self.selected.and_then(|id| self.by_id(id).ok()))
            .ok_or("No readable browser pages")?;
        let (id, _) = self
            .entries
            .get(index)
            .ok_or("pageIndex out of range")?
            .as_ref()
            .ok_or("Page blocked by policy")?;
        targets
            .iter()
            .find(|t| &t.id == id && policy::public_url(&t.url).is_some())
            .ok_or(STALE)
    }

    fn by_id(&self, page_id: u64) -> Result<usize> {
        self.entries
            .iter()
            .position(|entry| entry.as_ref().is_some_and(|(_, id)| *id == page_id))
            .ok_or(STALE)
    }

    fn list(&self, targets: &[Target]) -> Result<(String, Value)> {
        let mut text = String::from("## Pages");
        let mut pages = Vec::new();
        for (index, entry) in self.entries.iter().enumerate() {
            let Some((_, id)) = entry else { continue };
            let target = self.resolve(targets, Some(index))?;
            let url = policy::public_url(&target.url).ok_or(STALE)?;
            let title = policy::title(&target.title);
            let selected = Some(*id) == self.selected;
            let marker = if selected { " [selected]" } else { "" };
            text.push_str(&format!(
                "\n{id}: {title} ({url}){marker} [pageIndex={index}]"
            ));
            pages.push(
                json!({"id":id, "title":title, "url":url, "selected":selected, "pageIndex":index}),
            );
        }
        Ok((text, json!({"pages":pages})))
    }
}

fn status_for(tool: &str) -> &'static str {
    match tool {
        "get_page_text" | "extract_reader_content" => "AI · Reading page",
        "take_snapshot" | "snapshot_changes" => "AI · Reading layout",
        "query_elements" | "get_css_styles" => "AI · Inspecting",
        "wait_for" | "wait_for_condition" => "AI · Waiting",
        "click" | "cursor_click" => "AI · Clicking",
        "hover" | "move_cursor" => "AI · Pointing",
        "fill" | "fill_form" => "AI · Filling form",
        "type_text" | "press_key" => "AI · Typing",
        "scroll" => "AI · Scrolling",
        "drag" => "AI · Dragging",
        "navigate_page" | "new_page" | "new_incognito_page" => "AI · Navigating",
        "take_screenshot" => "AI · Capturing view",
        _ => "AI working now",
    }
}

impl Connection {
    // Visual feedback is best-effort. Never turn a completed write into a retry.
    async fn mark_tab(&mut self, page: &Target, status: Option<&str>) -> Result<()> {
        if !self.access.tab_markers || self.access.check(&page.url).is_err() {
            return Ok(());
        }
        let mut payload = json!({"status": status});
        if let Some(activity) = self.activity {
            activity.add_to(&mut payload);
        }
        if self.firefox {
            self.invoke_bidi(page, actions::INDICATOR, json!([payload, page.url]))
                .await?;
        } else {
            let id = self.attach(page).await?;
            if self.events.lock().unwrap().sessions[&id].dialog {
                return Ok(());
            }
            let frames = self.frames_for(&id).await?;
            let top = frames.first().ok_or(STALE)?;
            self.access.check(&top.url)?;
            self.invoke(&id, top, actions::INDICATOR, payload).await?;
        }
        Ok(())
    }
}

pub struct Browser {
    config: Config,
    access: policy::Access,
    connection: Option<Connection>,
    tabs: Tabs,
}

#[derive(Clone, Copy)]
pub struct TabActivity {
    pub agent_name: Option<&'static str>,
    pub chat_scope: u64,
}

impl TabActivity {
    fn add_to(self, payload: &mut Value) {
        payload["agentName"] = json!(self.agent_name);
        payload["chatScope"] = json!(format!("{:016x}", self.chat_scope));
    }
}

impl Browser {
    pub async fn uses_native_prompt(&mut self) -> bool {
        let Some(path) = std::env::var_os("BROWSER_NATIVE_PROMPT_PROFILE") else {
            return false;
        };
        // The browser may have started after MCP discovery. Resolve the profile
        // before deciding which consent dialog applies, without opening a WebSocket.
        if matches!(&self.config, Config::Profiles(paths) if paths.len() > 1) {
            let _ = self.config.endpoint().await;
        }
        self.config.pinned_cdp_profile(std::path::Path::new(&path))
    }

    pub fn disconnect(&mut self) {
        self.connection = None
    }

    pub fn new(config: Config, access: policy::Access) -> Self {
        Self {
            config,
            access,
            connection: None,
            tabs: Tabs::default(),
        }
    }

    pub async fn run(
        &mut self,
        call: Call<'_>,
        activity: TabActivity,
    ) -> Result<(String, Option<Value>)> {
        let listing = call.name == "list_pages";
        // Taking ownership closes the socket and detaches sessions on cancellation,
        // timeout or a protocol error. No operation is replayed except discovery.
        let reusing = self.connection.is_some();
        let mut connection = match self.connection.take() {
            Some(connection) => connection,
            None => {
                if self.tabs.initialized && !listing {
                    return Err(STALE);
                }
                self.tabs.entries.clear();
                Connection::connect(&mut self.config, &self.access).await?
            }
        };
        let targets = match connection.targets().await {
            Err(cdp::LOST) if listing && reusing => {
                self.tabs.entries.clear();
                connection = Connection::connect(&mut self.config, &self.access).await?;
                connection.targets().await?
            }
            other => other?,
        };
        if listing || !self.tabs.initialized {
            self.tabs.refresh(&targets);
            connection.retain_pages(&targets);
        }
        connection.activity = Some(activity);
        let result = self.dispatch(&mut connection, &targets, call).await;
        if !matches!(result, Err(cdp::LOST)) {
            self.connection = Some(connection);
        }
        result
    }

    async fn dispatch(
        &mut self,
        connection: &mut Connection,
        targets: &[Target],
        call: Call<'_>,
    ) -> Result<(String, Option<Value>)> {
        if call.name == "list_pages" {
            return self
                .tabs
                .list(targets)
                .map(|(text, pages)| (text, Some(pages)));
        }
        let a = &call.args;
        if connection.firefox && !firefox::supported(call.name) {
            return Err("Tool unavailable on Firefox");
        }
        if matches!(call.name, "new_page" | "new_incognito_page") {
            let url = a["url"].as_str().ok_or("Missing URL")?;
            self.access.check(url)?;
            let mut params = json!({"url":url,"background":a["background"]==true});
            let private = call.name == "new_incognito_page";
            if private || a.get("isolatedContext").is_some() {
                let label = a["isolatedContext"].as_str().unwrap_or("");
                let context = if !private && let Some(context) = connection.contexts.get(label) {
                    context.clone()
                } else {
                    if connection.contexts.len() >= 16 {
                        return Err("Too many isolated contexts");
                    }
                    let reply = connection
                        .send(
                            None,
                            "Target.createBrowserContext",
                            json!({"disposeOnDetach":true}),
                        )
                        .await?;
                    let context = reply["browserContextId"]
                        .as_str()
                        .ok_or(cdp::LOST)?
                        .to_owned();
                    let key = if private {
                        format!("private-{context}")
                    } else {
                        label.to_owned()
                    };
                    connection.contexts.insert(key, context.clone());
                    context
                };
                params["browserContextId"] = json!(context);
            }
            let created = connection.send(None, "Target.createTarget", params).await?;
            let key = created["targetId"].as_str().ok_or(cdp::LOST)?;
            let deadline = tokio::time::Instant::now() + timeout(a);
            loop {
                let updated = connection.targets().await?;
                if let Some(page) = updated
                    .iter()
                    .find(|t| t.id == key && !t.url.is_empty() && t.url != "about:blank")
                {
                    self.access.check(&page.url)?;
                    // A target may advertise the requested URL while its frame
                    // still has the provisional blank document.
                    let id = connection.attach(page).await?;
                    if !connection.frames_for(&id).await.is_ok_and(|frames| {
                        frames[0].url.split('#').next() == page.url.split('#').next()
                            && !frames[0].loader_id.is_empty()
                    }) {
                        if tokio::time::Instant::now() >= deadline {
                            return Err("Tab created but document did not commit");
                        }
                        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
                        continue;
                    }
                    let _ = connection.mark_tab(page, Some(status_for(call.name))).await;
                    self.tabs.refresh(&updated);
                    if a["background"] != true {
                        self.tabs.selected = self
                            .tabs
                            .entries
                            .iter()
                            .flatten()
                            .find(|(k, _)| k == key)
                            .map(|(_, id)| *id);
                    }
                    return self
                        .tabs
                        .list(&updated)
                        .map(|(text, pages)| (text, Some(pages)));
                }
                if tokio::time::Instant::now() >= deadline {
                    return Err("Tab created but load timed out");
                }
                tokio::time::sleep(std::time::Duration::from_millis(50)).await;
            }
        }
        let index = match call.page_id {
            Some(id) => Some(self.tabs.by_id(id)?),
            None => call.index,
        };
        let target = self.tabs.resolve(targets, index)?;
        if call.privileged {
            self.access.check(&target.url)?
        }
        if !matches!(
            call.name,
            "close_page" | "handle_dialog" | "set_ai_indicator" | "navigate_page"
        ) {
            let _ = connection
                .mark_tab(target, Some(status_for(call.name)))
                .await;
        }
        if connection.firefox && call.name != "select_page" {
            return connection.firefox_call(target, &call).await;
        }
        if matches!(call.name, "open_devtools" | "reveal_in_devtools") {
            let mut params = json!({"targetId":target.id});
            if call.name == "reveal_in_devtools" {
                if a.get("uid").is_some() || a.get("reqid").is_some() {
                    return Err("Only panel selection is supported");
                }
                let panel = a["panelName"].as_str().ok_or("Provide panelName")?;
                if !matches!(
                    panel,
                    "elements"
                        | "console"
                        | "network"
                        | "sources"
                        | "resources"
                        | "timeline"
                        | "chrome-recorder"
                        | "heap-profiler"
                        | "lighthouse"
                        | "security"
                ) {
                    return Err("Unknown DevTools panel");
                }
                params["panelId"] = json!(panel);
            }
            connection.send(None, "Target.openDevTools", params).await?;
            return Ok((json!({"opened":true}).to_string(), None));
        }
        if call.name == "close_page" {
            if targets.len() == 1 {
                return Err("Refusing to close the last tab");
            }
            connection
                .send(None, "Target.closeTarget", json!({"targetId":target.id}))
                .await?;
            let mut updated = connection.targets().await?;
            if connection
                .contexts
                .iter()
                .any(|(k, v)| k.starts_with("private-") && v == &target.context)
                && !updated
                    .iter()
                    .any(|t| t.id != target.id && t.context == target.context)
            {
                connection
                    .send(
                        None,
                        "Target.disposeBrowserContext",
                        json!({"browserContextId":target.context}),
                    )
                    .await?;
                connection.contexts.retain(|_, v| v != &target.context);
            }
            updated.retain(|p| p.id != target.id);
            self.tabs.refresh(&updated);
            connection.retain_pages(&updated);
            return self
                .tabs
                .list(&updated)
                .map(|(text, pages)| (text, Some(pages)));
        }
        if call.name == "select_page" {
            if a["bringToFront"] == true {
                if connection.firefox {
                    connection
                        .send(
                            None,
                            "browsingContext.activate",
                            json!({"context":target.id}),
                        )
                        .await?;
                } else {
                    connection
                        .send(None, "Target.activateTarget", json!({"targetId":target.id}))
                        .await?;
                }
            }
            self.tabs.selected = call.page_id;
            return self
                .tabs
                .list(targets)
                .map(|(text, pages)| (text, Some(pages)));
        }
        let value = connection.document(target, &call).await?;
        if call.name == "navigate_page" {
            let _ = connection
                .mark_tab(target, Some(status_for(call.name)))
                .await;
        }
        let text = serde_json::to_string_pretty(&value).map_err(|_| "Invalid document response")?;
        if call.name == "take_snapshot"
            && let Some(path) = a["filePath"].as_str()
        {
            self.access.save(path, text.as_bytes())?;
            return Ok((json!({"saved":true}).to_string(), None));
        }
        if text.len() > 1_000_000 && call.name != "take_screenshot" {
            return Err("Response too large. Narrow the query.");
        }
        Ok((text, None))
    }
}

fn timeout(a: &Value) -> std::time::Duration {
    std::time::Duration::from_millis(
        a["timeout"]
            .as_u64()
            .filter(|n| *n > 0)
            .unwrap_or(15000)
            .min(30000),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(id: &str, url: &str) -> Target {
        serde_json::from_value(json!({"targetId":id,"type":"page","url":url,"title":"test"}))
            .unwrap()
    }

    #[test]
    fn indices_pin_identity_and_never_expose_blocked_tabs() {
        let mut tabs = Tabs::default();
        let original = [
            page("a", "chrome://settings"),
            page("b", "https://example.com"),
        ];
        tabs.refresh(&original);
        let (text, data) = tabs.list(&original).unwrap();
        assert!(!text.contains("settings"));
        assert_eq!(data["pages"][0]["pageIndex"], 1);
        assert!(tabs.resolve(&original, Some(0)).is_err());
        let replacement = [page("c", "https://other.org")];
        assert!(tabs.resolve(&replacement, None).is_err());
        tabs.refresh(&replacement);
        assert_eq!(tabs.resolve(&replacement, None).unwrap().id, "c");
        assert_eq!(tabs.list(&replacement).unwrap().1["pages"][0]["id"], 2);
    }
}
