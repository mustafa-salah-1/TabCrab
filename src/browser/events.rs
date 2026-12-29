use super::cdp::Connection;
use crate::{Result, policy, tools::Call};
use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet, VecDeque};
use tokio::time::{Duration, Instant, sleep};

#[derive(Default)]
pub struct Events {
    pub sessions: HashMap<String, Session>,
    downloads: VecDeque<Value>,
    seq: u64,
}

#[derive(Default)]
pub struct Session {
    pub pointer: Option<(f64, f64)>,
    pub pending: HashSet<String>,
    pub activity: Option<Instant>,
    pub dialog: bool,
    monitoring: bool,
    console: VecDeque<Value>,
    requests: VecDeque<Value>,
    origin: String,
    frames: HashSet<String>,
    headers: Vec<Value>,
    rules: Vec<(regex::Regex, Value)>,
    pub trace: Option<Vec<Value>>,
    pub trace_complete: bool,
    pub limited: bool,
    pub heap: Option<String>,
    pub recording: Option<super::capture::Recording>,
    pub logpoints: Vec<String>,
}

fn push(q: &mut VecDeque<Value>, item: Value) {
    if q.len() >= 256 {
        q.pop_front();
    }
    q.push_back(item);
}

impl Events {
    pub fn event(&mut self, event: &Value) -> Option<Value> {
        let method = event["method"].as_str()?;
        let p = &event["params"];
        if method == "Browser.downloadProgress" {
            if let Some(item) = self.downloads.iter_mut().find(|d| d["guid"] == p["guid"]) {
                item["state"] = p["state"].clone();
                item["bytes"] = p["receivedBytes"].clone();
            }
            return None;
        }
        if method == "Browser.downloadWillBegin" {
            let (sid, _) = self
                .sessions
                .iter()
                .find(|(_, s)| s.frames.contains(p["frameId"].as_str().unwrap_or("")))?;
            push(
                &mut self.downloads,
                json!({"session":sid,"guid":p["guid"],"state":"inProgress",
                "filename":policy::title(p["suggestedFilename"].as_str()?),"url":policy::public_url(p["url"].as_str()?)}),
            );
            return None;
        }
        let id = event["sessionId"].as_str()?;
        let session = self.sessions.get_mut(id)?;
        self.seq += 1;
        match method {
            "Page.javascriptDialogOpening" => session.dialog = true,
            "Page.javascriptDialogClosed" => session.dialog = false,
            "Page.frameNavigated" if p["frame"].get("parentId").is_none() => {
                session.recording = None;
                session.heap = None;
                session.console.clear();
                session.requests.clear();
                if policy::http(p["frame"]["url"].as_str()?)
                    .ok()
                    .map(|u| u.origin().ascii_serialization())
                    .as_deref()
                    != Some(&session.origin)
                {
                    session.monitoring = false;
                    session.frames.clear();
                    session.headers.clear();
                    session.rules.clear();
                }
            }
            "Fetch.requestPaused" => return Some(session.intercept(id, p)),
            "Network.requestWillBeSent" => {
                session.activity = Some(Instant::now());
                if session.pending.len() < 4096 {
                    session.pending.insert(p["requestId"].as_str()?.to_owned());
                }
                if session.monitoring {
                    let req = &p["request"];
                    let url = policy::public_url(req["url"].as_str()?)?;
                    push(
                        &mut session.requests,
                        json!({"reqid":self.seq,"key":p["requestId"],"type":p["type"].as_str().unwrap_or("other").to_lowercase(),"url":url,"method":req["method"]}),
                    );
                }
            }
            "Network.responseReceived" => {
                if let Some(item) = session
                    .requests
                    .iter_mut()
                    .rev()
                    .find(|item| item["key"] == p["requestId"])
                {
                    item["status"] = p["response"]["status"].clone()
                }
            }
            "Network.loadingFinished" | "Network.loadingFailed" => {
                session.activity = Some(Instant::now());
                session.pending.remove(p["requestId"].as_str()?);
            }
            "Runtime.consoleAPICalled" if session.monitoring => {
                let text = p["args"]
                    .as_array()?
                    .iter()
                    .take(8)
                    .filter_map(|arg| arg["value"].as_str())
                    .map(policy::title)
                    .collect::<Vec<_>>()
                    .join(" ");
                push(
                    &mut session.console,
                    json!({"msgid":self.seq,"type":p["type"],"text":policy::title(&text)}),
                );
            }
            "HeapProfiler.addHeapSnapshotChunk" => {
                let chunk = p["chunk"].as_str()?;
                if let Some(heap) = &mut session.heap {
                    if heap.len() + chunk.len() <= 32 * 1024 * 1024 {
                        heap.push_str(chunk)
                    } else {
                        session.heap = None;
                    }
                }
            }
            "Page.screencastFrame" => {
                if let Some(rec) = &mut session.recording {
                    rec.frame(p);
                    return Some(
                        json!({"sessionId":id,"method":"Page.screencastFrameAck","params":{"sessionId":p["sessionId"]}}),
                    );
                }
            }
            "Tracing.dataCollected" => {
                if let Some(trace) = &mut session.trace {
                    for entry in p["value"].as_array()? {
                        if trace.len() >= 20000 {
                            session.limited = true;
                            break;
                        }
                        trace.push(json!({"name":policy::title(entry["name"].as_str().unwrap_or("")),"ts":entry["ts"],"dur":entry["dur"],"ph":entry["ph"],"pid":entry["pid"],"tid":entry["tid"]}));
                    }
                }
            }
            "Tracing.tracingComplete" => session.trace_complete = true,
            _ => {}
        }
        None
    }
}

impl Session {
    fn intercept(&self, id: &str, p: &Value) -> Value {
        let mut command = json!({"sessionId":id,"method":"Fetch.continueRequest","params":{"requestId":p["requestId"]}});
        let req = &p["request"];
        let Some(url) = req["url"].as_str() else {
            return command;
        };
        if !policy::http(url).is_ok_and(|u| u.origin().ascii_serialization() == self.origin) {
            return command;
        }
        for (pattern, response) in self.rules.iter().rev() {
            if pattern.is_match(url) {
                command["method"] = response["method"].clone();
                command["params"] = response["params"].clone();
                command["params"]["requestId"] = p["requestId"].clone();
                return command;
            }
        }
        if !self.headers.is_empty() {
            let mut headers = self.headers.clone();
            if let Some(existing) = req["headers"].as_object() {
                for (key, value) in existing {
                    if !self
                        .headers
                        .iter()
                        .any(|h| h["name"].as_str().unwrap_or("").eq_ignore_ascii_case(key))
                    {
                        headers.push(json!({"name":key,"value":value}));
                    }
                }
            }
            command["params"]["headers"] = json!(headers);
        }
        command
    }
}

fn headers(args: &Value) -> Result<Vec<Value>> {
    let mut result = vec![];
    if let Some(map) = args["headers"].as_object() {
        for (name, val) in map {
            let key = name.to_lowercase();
            if !key.starts_with("x-")
                || !key.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')
                || !val
                    .as_str()
                    .is_some_and(|s| !s.chars().any(char::is_control))
            {
                return Err("Only custom X- headers without control characters are allowed");
            }
            result.push(json!({"name":name,"value":val}))
        }
    }
    Ok(result)
}

impl Connection {
    pub async fn observe(
        &mut self,
        id: &str,
        url: &str,
        frames: Vec<String>,
        call: &Call<'_>,
    ) -> Result<Value> {
        let a = &call.args;
        let session = Some(id);
        let origin = policy::http(url)?.origin().ascii_serialization();
        self.events
            .lock()
            .unwrap()
            .sessions
            .get_mut(id)
            .unwrap()
            .origin = origin.clone();
        if call.name == "list_downloads" {
            self.events
                .lock()
                .unwrap()
                .sessions
                .get_mut(id)
                .unwrap()
                .frames = frames.into_iter().collect();
            if !self.downloads_enabled {
                self.send(
                    None,
                    "Browser.setDownloadBehavior",
                    json!({"behavior":"default","eventsEnabled":true}),
                )
                .await?;
                self.downloads_enabled = true;
            }
            let limit = Instant::now()
                + Duration::from_millis(a["timeoutMs"].as_u64().unwrap_or(15000).min(30000));
            loop {
                let rows:Vec<_>=self.events.lock().unwrap().downloads.iter().filter(|d|d["session"]==id).map(|d|json!({"filename":d["filename"],"url":d["url"],"state":d["state"],"bytes":d["bytes"]})).collect();
                if a["waitForComplete"] != true || !rows.iter().any(|d| d["state"] == "inProgress")
                {
                    return Ok(json!({"count":rows.len(),"downloads":rows}));
                }
                if Instant::now() >= limit {
                    return Err("Download wait timed out");
                }
                sleep(Duration::from_millis(75)).await;
            }
        }
        if matches!(call.name, "set_extra_headers" | "mock_network") {
            let mut hdr = headers(a)?;
            let mut rule = None;
            if call.name == "mock_network" && a["action"] != "clear" {
                let raw = a["pattern"]
                    .as_str()
                    .filter(|s| !s.is_empty() && s.len() <= 1024)
                    .ok_or("Specify a bounded pattern")?;
                let pattern = if a["isRegex"] == true {
                    raw.to_owned()
                } else {
                    regex::escape(raw)
                };
                let re = regex::RegexBuilder::new(&pattern)
                    .size_limit(262144)
                    .build()
                    .map_err(|_| "Invalid pattern")?;
                let response = if a["action"] == "block" {
                    json!({"method":"Fetch.failRequest","params":{"errorReason":"BlockedByClient"}})
                } else {
                    let status = a["status"]
                        .as_u64()
                        .filter(|s| (200..=599).contains(s))
                        .ok_or("Invalid HTTP status")?;
                    if a["contentType"]
                        .as_str()
                        .unwrap_or("")
                        .chars()
                        .any(char::is_control)
                    {
                        return Err("Invalid content type");
                    }
                    hdr.push(json!({"name":"Content-Type","value":a["contentType"]}));
                    json!({"method":"Fetch.fulfillRequest","params":{"responseCode":status,"body":STANDARD.encode(a["body"].as_str().unwrap_or("")),"responseHeaders":hdr}})
                };
                rule = Some((re, response));
            }
            let (was, active, count) = {
                let mut state = self.events.lock().unwrap();
                let s = state.sessions.get_mut(id).unwrap();
                let was = !s.rules.is_empty() || !s.headers.is_empty();
                s.origin = origin.clone();
                if call.name == "set_extra_headers" {
                    s.headers = hdr;
                } else if let Some(rule) = rule {
                    if s.rules.len() >= 16 {
                        return Err("Rule limit reached");
                    }
                    s.rules.push(rule);
                } else {
                    s.rules.clear()
                }
                (
                    was,
                    !s.rules.is_empty() || !s.headers.is_empty(),
                    s.rules.len(),
                )
            };
            if was != active {
                let (method, params) = if active {
                    (
                        "Fetch.enable",
                        json!({"patterns":[{"urlPattern":format!("{origin}/*"),"requestStage":"Request"}]}),
                    )
                } else {
                    ("Fetch.disable", json!({}))
                };
                self.send(session, method, params)
                    .await
                    .map_err(|_| super::cdp::LOST)?;
            }
            return Ok(json!({"active":active,"ruleCount":count}));
        }
        if a["includeStackTraces"] == true
            || a["includePreservedRequests"] == true
            || a["includePreservedMessages"] == true
        {
            return Err("Only current-page summaries are supported");
        }
        let console = call.name.contains("console");
        self.events
            .lock()
            .unwrap()
            .sessions
            .get_mut(id)
            .unwrap()
            .monitoring = true;
        self.send(
            session,
            if console {
                "Runtime.enable"
            } else {
                "Network.enable"
            },
            json!({}),
        )
        .await?;
        let state = self.events.lock().unwrap();
        let s = &state.sessions[id];
        let (rows, key, types) = if console {
            (&s.console, "msgid", "types")
        } else {
            (&s.requests, "reqid", "resourceTypes")
        };
        let mut rows: Vec<_> = rows
            .iter()
            .filter(|item| {
                a[types]
                    .as_array()
                    .is_none_or(|types| types.contains(&item["type"]))
            })
            .cloned()
            .collect();
        for row in &mut rows {
            row.as_object_mut().unwrap().remove("key");
        }
        if call.name.starts_with("get_") {
            return rows
                .into_iter()
                .rev()
                .find(|item| a[key].is_null() || item[key] == a[key])
                .ok_or("No matching observation");
        }
        let size = a["pageSize"].as_u64().unwrap_or(50).clamp(1, 256);
        let start = a["pageIdx"].as_u64().unwrap_or(0).min(256) * size;
        let items: Vec<_> = rows
            .iter()
            .skip(start as usize)
            .take(size as usize)
            .collect();
        Ok(json!({"total":rows.len(),"items":items}))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn network_rules_stay_on_origin_and_reset_after_navigation() {
        let mut events = Events::default();
        let session = Session {
            origin: "https://example.org".into(),
            headers: headers(&json!({"headers":{"X-Test":"fixture"}})).unwrap(),
            ..Session::default()
        };
        events.sessions.insert("session".into(), session);
        let request = |url: &str| {
            json!({"sessionId":"session","method":"Fetch.requestPaused",
            "params":{"requestId":"1","request":{"url":url,"headers":{}}}})
        };
        let original = request("https://example.org/check");
        let redirected = request("https://example.org:9090/check");
        assert_eq!(
            events.event(&original).unwrap()["params"]["headers"][0]["value"],
            "fixture"
        );
        assert!(
            events.event(&redirected).unwrap()["params"]
                .get("headers")
                .is_none()
        );
        events.event(
            &json!({"sessionId":"session","method":"Page.frameNavigated",
            "params":{"frame":{"url":"https://example.net/"}}}),
        );
        assert!(
            events.event(&original).unwrap()["params"]
                .get("headers")
                .is_none()
        );
        assert!(headers(&json!({"headers":{"Cookie":"forbidden"}})).is_err());
        assert!(headers(&json!({"headers":{"X-Test":"invalid\r\n"}})).is_err());
    }

    #[test]
    fn summaries_are_bounded_and_do_not_retain_credentials() {
        let mut state = Events::default();
        state.sessions.insert(
            "tab".into(),
            Session {
                monitoring: true,
                ..Session::default()
            },
        );
        for i in 0..300 {
            state.event(&json!({"sessionId":"tab","method":"Network.requestWillBeSent",
                "params":{"requestId":i.to_string(),"type":"Fetch","request":{"url":"https://example.org/data?token=fixture","headers":{"Authorization":"fixture"}}}}));
        }
        let rows = &state.sessions["tab"].requests;
        assert_eq!(rows.len(), 256);
        assert!(!json!(rows).to_string().contains("fixture"));
    }
}
