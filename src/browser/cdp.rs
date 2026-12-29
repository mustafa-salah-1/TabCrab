use crate::{Result, config::Config};
use futures_util::{SinkExt, StreamExt};
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::{net::TcpStream, time::{Duration, sleep, timeout}};
use tokio_tungstenite::{
    MaybeTlsStream, WebSocketStream, connect_async_with_config,
    tungstenite::{Message, protocol::WebSocketConfig},
};

pub const LOST: &str = "Brave disconnected. Call list_pages to refresh targets.";
const BAD_REPLY: &str = "Invalid Brave protocol reply";

pub struct Connection {
    socket: WebSocketStream<MaybeTlsStream<TcpStream>>,
    next: u64,
}

#[derive(Deserialize)]
struct Reply {
    id: Option<u64>,
    result: Option<Value>,
}

impl Connection {
    pub async fn connect(config: &Config) -> Result<Self> {
        let mut error = LOST;
        for delay in [0, 150, 450] {
            sleep(Duration::from_millis(delay)).await;
            let endpoints = match config.endpoints().await {
                Ok(urls) => urls,
                Err(message) => {
                    error = message;
                    continue;
                }
            };
            error = LOST;
            for url in endpoints {
                let limits = WebSocketConfig::default()
                    .max_message_size(Some(4 << 20))
                    .max_frame_size(Some(4 << 20));
                let attempt = connect_async_with_config(url, Some(limits), true);
                if let Ok(Ok((socket, _))) = timeout(Duration::from_secs(3), attempt).await {
                    return Ok(Self { socket, next: 1 });
                }
            }
        }
        Err(error)
    }

    // One outstanding command. Ignore unrelated events without buffering a queue.
    pub async fn send(&mut self, session: Option<&str>, method: &'static str, params: Value)
        -> Result<Value>
    {
        let id = self.next;
        self.next += 1;
        let mut request = json!({"id": id, "method": method, "params": params});
        if let Some(session) = session {
            request["sessionId"] = json!(session);
        }
        self.socket.send(Message::Text(request.to_string().into())).await.map_err(|_| LOST)?;
        while let Some(message) = self.socket.next().await {
            match message.map_err(|_| LOST)? {
                Message::Text(raw) => {
                    let reply: Reply = serde_json::from_str(raw.as_str()).map_err(|_| BAD_REPLY)?;
                    if reply.id == Some(id) {
                        return reply.result.ok_or("Brave rejected the call. Refresh with list_pages.");
                    }
                }
                Message::Close(_) => break,
                _ => continue,
            }
        }
        Err(LOST)
    }

    pub async fn targets(&mut self) -> Result<Vec<Target>> {
        let mut reply = self.send(None, "Target.getTargets", json!({})).await?;
        let targets: Vec<Target> = serde_json::from_value(reply["targetInfos"].take())
            .map_err(|_| BAD_REPLY)?;
        Ok(targets.into_iter().filter(|t| t.kind == "page" && t.subtype.is_empty()).collect())
    }

    pub async fn read(&mut self, page: &Target, args: Value) -> Result<Value> {
        let attached = self.send(None, "Target.attachToTarget",
            json!({"targetId":page.id, "flatten":true})).await?;
        let id = attached["sessionId"].as_str().ok_or(BAD_REPLY)?;
        let session = Some(id);
        let tree = self.send(session, "Page.getFrameTree", json!({})).await?;
        let frame = &tree["frameTree"]["frame"];
        let frame_url = frame["url"].as_str().ok_or(BAD_REPLY)?;
        if frame_url.split('#').next() != page.url.split('#').next()
            || crate::policy::public_url(&page.url).is_none() {
            return Err("Page changed or blocked. Refresh with list_pages.");
        }
        let world = self.send(session, "Page.createIsolatedWorld", json!({
            "frameId": frame["id"], "worldName": "brave-browser-mcp:read"
        })).await?;
        let context = world["executionContextId"].as_u64().ok_or(BAD_REPLY)?;
        let mut response = self.send(session, "Runtime.callFunctionOn", json!({
            "executionContextId":context,
            "functionDeclaration":include_str!("../tools/read.js"),
            "arguments":[{"value":args}, {"value":page.url}],
            "returnByValue":true, "silent":true
        })).await?;
        self.send(None, "Target.detachFromTarget", json!({"sessionId":id})).await?;
        let value = response["result"]["value"].take();
        if !value.is_object() {
            return Err("Page unavailable or selector invalid");
        }
        Ok(value)
    }
}

#[derive(Deserialize)]
pub struct Target {
    #[serde(rename = "targetId")]
    pub id: String,
    #[serde(rename = "type")]
    kind: String,
    #[serde(default)]
    subtype: String,
    pub url: String,
    pub title: String,
}
