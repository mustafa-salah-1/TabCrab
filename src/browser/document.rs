use super::cdp::{Connection, Target};
use crate::{
    Result, policy,
    tools::{Call, READ_PAGE},
};
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::time::{Duration, Instant, sleep};

const CHANGED: &str = "Document changed or blocked. Refresh pages and frames.";
const STALE: &str = "Frame is stale. Use select_frame with nameOrUrl main.";

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Tree {
    frame: Frame,
    #[serde(default)]
    child_frames: Vec<Tree>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Frame {
    pub id: String,
    pub loader_id: String,
    pub parent_id: Option<String>,
    pub url: String,
    #[serde(default)]
    name: String,
}

impl Tree {
    fn flatten(self, output: &mut Vec<Frame>) -> Result<()> {
        if output.len() >= 256 {
            return Err("Too many frames");
        }
        if policy::public_url(&self.frame.url).is_some() {
            output.push(self.frame);
            for child in self.child_frames {
                child.flatten(output)?;
            }
        }
        Ok(())
    }
}

impl Connection {
    pub async fn document(&mut self, page: &Target, call: &Call<'_>) -> Result<Value> {
        let id = self.attach(page).await?;
        if call.name == "handle_dialog" {
            let mut params = json!({"accept":call.args["action"]=="accept"});
            if let Some(prompt) = call.args.get("promptText") {
                params["promptText"] = prompt.clone()
            }
            self.send(Some(&id), "Page.handleJavaScriptDialog", params)
                .await?;
            return Ok(json!({"handled":true}));
        }
        if self.events.lock().unwrap().sessions[&id].dialog {
            return Err("Dialog open. Use handle_dialog.");
        }
        self.in_session(&id, page, call).await
    }

    pub async fn world(&self, id: &str, frame: &Frame) -> Result<u64> {
        self.send(
            Some(id),
            "Page.createIsolatedWorld",
            json!({"frameId":frame.id,"worldName":"browser-mcp:read"}),
        )
        .await?["executionContextId"]
            .as_u64()
            .ok_or(CHANGED)
    }

    pub async fn invoke(&self, id: &str, frame: &Frame, code: &str, args: Value) -> Result<Value> {
        let context = self.world(id, frame).await?;
        let mut reply=self.send(Some(id),"Runtime.callFunctionOn",json!({
            "executionContextId":context,"functionDeclaration":code,
            "arguments":[{"value":args},{"value":frame.url}],"awaitPromise":true,"returnByValue":true,"silent":true
        })).await?;
        if reply["dialog"] == true {
            return Ok(reply);
        }
        if reply.get("exceptionDetails").is_some() {
            return Err("Page rejected the operation");
        }
        Ok(reply["result"]["value"].take())
    }

    pub async fn frames_for(&self, id: &str) -> Result<Vec<Frame>> {
        let mut reply = self.send(Some(id), "Page.getFrameTree", json!({})).await?;
        let tree: Tree = serde_json::from_value(reply["frameTree"].take()).map_err(|_| CHANGED)?;
        let mut frames = Vec::new();
        tree.flatten(&mut frames)?;
        if frames.is_empty() {
            return Err(CHANGED);
        }
        Ok(frames)
    }

    async fn in_session(&mut self, id: &str, page: &Target, call: &Call<'_>) -> Result<Value> {
        let args = &call.args;
        let session = Some(id);
        if call.privileged
            && (self.access.has("mutate")
                || self.access.has("sensitive")
                || self.access.has("network"))
        {
            self.send(session, "Page.enable", json!({})).await?;
        }
        let frames = self.frames_for(id).await?;
        if frames[0].url.split('#').next() != page.url.split('#').next() {
            return Err(CHANGED);
        }
        let selected = match self.frames.get(&page.id) {
            None => Some(0),
            Some((key, loader)) => frames
                .iter()
                .position(|f| &f.id == key && &f.loader_id == loader),
        };
        if call.name == "list_frames" {
            let list: Vec<_> = frames
                .iter()
                .enumerate()
                .map(|(index, f)| {
                    json!({
                        "index":index, "isMain":index == 0, "isSelected":Some(index) == selected,
                        "url":policy::public_url(&f.url), "name":policy::title(&f.name)
                    })
                })
                .collect();
            return Ok(json!({"count":list.len(), "frames":list}));
        }
        if call.name == "select_frame" {
            let query = args["nameOrUrl"].as_str().filter(|s| !s.is_empty());
            let index = if query == Some("main") {
                Some(0)
            } else if let Some(n) = args["frameIndex"].as_u64() {
                usize::try_from(n).ok()
            } else {
                query.and_then(|s| {
                    frames.iter().position(|f| {
                        f.name == s || policy::public_url(&f.url).is_some_and(|url| url.contains(s))
                    })
                })
            };
            let frame = index
                .and_then(|i| frames.get(i))
                .ok_or("Matching frame not found")?;
            if index == Some(0) {
                self.frames.remove(&page.id);
            } else {
                self.frames
                    .insert(page.id.clone(), (frame.id.clone(), frame.loader_id.clone()));
            }
            return Ok(
                json!({"selected":index, "url":policy::public_url(&frame.url),
                "name":policy::title(&frame.name)}),
            );
        }

        if call.name == "navigate_page" {
            self.snapshots.remove(id);
            self.frames.remove(&page.id);
            return self.navigate(id, &frames[0], args).await;
        }
        let index = selected.ok_or(STALE)?;
        let frame = &frames[index];
        if call.privileged {
            self.access.check(&frame.url)?;
        }
        if matches!(call.name, "take_snapshot" | "snapshot_changes") {
            return self
                .snapshot(
                    id,
                    frame,
                    args["verbose"] == true,
                    call.name == "snapshot_changes",
                )
                .await;
        }
        if matches!(
            call.name,
            "get_cookies"
                | "set_cookie"
                | "clear_cookies"
                | "get_storage"
                | "set_storage"
                | "export_storage_state"
                | "import_storage_state"
                | "evaluate_script"
                | "set_logpoints"
                | "screencast_start"
                | "screencast_stop"
                | "take_heapsnapshot"
        ) {
            if !self
                .contexts
                .values()
                .any(|context| context == &page.context)
            {
                return Err("Use a disposable context created by this client");
            }
            match call.name {
                "take_heapsnapshot" | "screencast_start" | "screencast_stop" => {
                    return self.capture(id, frame, call).await;
                }
                "set_logpoints" => return self.logpoints(id, args).await,
                _ => return self.state(id, frame, call).await,
            }
        }
        if matches!(
            call.name,
            "mock_network"
                | "set_extra_headers"
                | "list_downloads"
                | "list_network_requests"
                | "get_network_request"
                | "list_console_messages"
                | "get_console_message"
        ) {
            return self
                .observe(
                    id,
                    &frame.url,
                    frames.iter().map(|f| f.id.clone()).collect(),
                    call,
                )
                .await;
        }
        if matches!(
            call.name,
            "resize_page" | "emulate" | "performance_start_trace" | "performance_stop_trace"
        ) {
            return self.developer(id, call).await;
        }
        if !matches!(
            call.name,
            "get_page_text"
                | "extract_reader_content"
                | "query_elements"
                | "wait_for"
                | "wait_for_condition"
                | "browser_shields_check"
        ) {
            let mut value = self.action(id, frame, call).await?;
            if args["includeSnapshot"] == true && value["dialog"] != true {
                value["snapshot"] = self.snapshot(id, frame, false, false).await?;
            }
            return Ok(value);
        }
        let wait = matches!(call.name, "wait_for" | "wait_for_condition");
        let ms = args["timeoutMs"]
            .as_u64()
            .or_else(|| args["timeout"].as_u64())
            .filter(|&ms| ms > 0)
            .unwrap_or(15000)
            .min(30000);
        let deadline = Instant::now() + Duration::from_millis(ms);
        let network = call.name == "wait_for_condition" && args["type"] == "network_idle";
        if network {
            self.events
                .lock()
                .unwrap()
                .sessions
                .get_mut(id)
                .unwrap()
                .activity = Some(Instant::now());
            self.send(session, "Network.enable", json!({})).await?;
        }
        loop {
            if network {
                let idle = args["idleTimeMs"].as_u64().unwrap_or(500);
                let events = self.events.lock().unwrap();
                let s = &events.sessions[id];
                if s.pending.is_empty()
                    && s.activity
                        .is_some_and(|t| t.elapsed().as_millis() >= idle as u128)
                {
                    return Ok(json!({"matched":true,"type":"network_idle"}));
                }
            } else {
                if args["type"] == "url" {
                    let current = self.frames_for(id).await?;
                    let target = current.iter().find(|f| f.id == frame.id).ok_or(STALE)?;
                    let pattern = args["urlPattern"]
                        .as_str()
                        .filter(|s| !s.is_empty())
                        .ok_or("Missing URL pattern")?;
                    if policy::public_url(&target.url).is_some_and(|url| url.contains(pattern)) {
                        return Ok(json!({"matched":true,"type":"url"}));
                    }
                    if Instant::now() >= deadline {
                        return Err("Wait timed out");
                    }
                    sleep(Duration::from_millis(75)).await;
                    continue;
                }
                let context = self.world(id, frame).await?;
                let mut response = self.send(session, "Runtime.callFunctionOn", json!({
                    "executionContextId":context, "functionDeclaration":READ_PAGE,
                    "arguments":[{"value":call.name}, {"value":args}, {"value":frame.url},{"value":deadline.saturating_duration_since(Instant::now()).as_millis()}],
                    "awaitPromise":true, "returnByValue":true, "silent":true
                })).await?;
                let value = response["result"]["value"].take();
                if !value.is_object() {
                    return Err("Document unavailable or invalid selector");
                }
                match value["error"].as_str() {
                    Some("missing") => return Err("Selector not found"),
                    Some("changed") => return Err(CHANGED),
                    Some("limit") => return Err("Document too large. Try a narrower selector."),
                    Some(_) => return Err("Invalid arguments or unreadable content"),
                    None if !wait || value["matched"] == true => return Ok(value),
                    _ => {}
                }
            }
            if Instant::now() >= deadline {
                return Err("Wait timed out");
            }
            sleep(Duration::from_millis(100)).await;
        }
    }

    async fn snapshot(
        &mut self,
        id: &str,
        frame: &Frame,
        verbose: bool,
        changes: bool,
    ) -> Result<Value> {
        if changes && !self.snapshots.contains_key(id) {
            return Err("Take a snapshot first");
        }
        let reply = self
            .send(
                Some(id),
                "Accessibility.getFullAXTree",
                json!({"frameId":frame.id}),
            )
            .await?;
        let nodes = reply["nodes"].as_array().ok_or(CHANGED)?;
        let mut items = Vec::new();
        let mut refs = std::collections::HashMap::new();
        let uid = |v: &Value| {
            format!(
                "{}:{}:{}",
                frame.id,
                frame.loader_id,
                v.as_str().unwrap_or("")
            )
        };

        // AX can repeat form values as descendant StaticText names. Walk
        // child IDs independently of the order in which CDP returned nodes.
        let children: std::collections::HashMap<_, _> = nodes
            .iter()
            .filter_map(|node| Some((node["nodeId"].as_str()?, node["childIds"].as_array()?)))
            .collect();
        let mut stack: Vec<_> = nodes
            .iter()
            .filter(|node| {
                matches!(
                    node["role"]["value"].as_str(),
                    Some("textbox" | "searchbox" | "combobox" | "spinbutton" | "listbox")
                )
            })
            .filter_map(|node| node["nodeId"].as_str())
            .collect();
        let mut hidden = std::collections::HashSet::new();
        while let Some(id) = stack.pop() {
            if let Some(list) = children.get(id) {
                for child in list.iter().filter_map(Value::as_str) {
                    if hidden.insert(child) {
                        stack.push(child)
                    }
                }
            }
        }
        for node in nodes {
            if node["ignored"] == true
                || node["nodeId"]
                    .as_str()
                    .is_some_and(|key| hidden.contains(key))
            {
                continue;
            }
            let role = node["role"]["value"].as_str().unwrap_or("");
            if !verbose && matches!(role, "generic" | "InlineTextBox" | "none") {
                continue;
            }
            // Never include AX values, descriptions, URLs, or arbitrary properties.
            let name = policy::title(node["name"]["value"].as_str().unwrap_or(""));
            let key = uid(&node["nodeId"]);
            if let Some(backend) = node["backendDOMNodeId"].as_u64() {
                refs.insert(key.clone(), backend);
            }
            items.push(
                json!({"uid":key,"role":role,"name":name,"parent":node.get("parentId").map(uid)}),
            );
            if items.len() == 1500 {
                break;
            }
        }
        let after = self.frames_for(id).await?;
        if !after
            .iter()
            .any(|f| f.id == frame.id && f.loader_id == frame.loader_id)
        {
            return Err(CHANGED);
        }
        let limited = items.len() == 1500;
        let current = Snapshot { refs, items };
        let previous = self.snapshots.insert(id.to_owned(), current);
        let items = &self.snapshots[id].items;
        if changes {
            let old = previous.ok_or("Take a snapshot first")?;
            let before: std::collections::HashMap<_, _> = old
                .items
                .iter()
                .map(|i| (i["uid"].as_str().unwrap(), i))
                .collect();
            let now: std::collections::HashSet<_> =
                items.iter().map(|i| i["uid"].as_str().unwrap()).collect();
            let changed: Vec<_> = items
                .iter()
                .filter(|i| before.get(i["uid"].as_str().unwrap()).copied() != Some(*i))
                .collect();
            let removed: Vec<_> = before.keys().filter(|k| !now.contains(**k)).collect();
            return Ok(json!({"changed":changed,"removed":removed,"limited":limited}));
        }
        Ok(json!({"nodes":items, "limited":limited}))
    }
}

pub struct Snapshot {
    pub refs: std::collections::HashMap<String, u64>,
    items: Vec<Value>,
}
