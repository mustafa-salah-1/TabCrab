use super::events::Events;
use crate::{Result, config::Config, policy::Access};
use futures_util::{SinkExt, StreamExt};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};
use tokio::{
    sync::{mpsc, oneshot},
    task::JoinHandle,
    time::{Duration, timeout},
};
use tokio_tungstenite::{
    connect_async_with_config,
    tungstenite::{Message, protocol::WebSocketConfig},
};

pub const LOST: &str = "Browser disconnected. Call list_pages to refresh targets.";
const BAD_REPLY: &str = "Invalid CDP reply";
type Command = (Value, oneshot::Sender<Result<Value>>);

pub struct Connection {
    pub firefox: bool,
    commands: mpsc::Sender<Command>,
    worker: JoinHandle<()>,
    pub events: Arc<Mutex<Events>>,
    pub access: Access,
    pub(super) activity: Option<super::TabActivity>,
    pub frames: HashMap<String, (String, String)>,
    pub sessions: HashMap<String, String>,
    pub contexts: HashMap<String, String>,
    pub snapshots: HashMap<String, super::document::Snapshot>,
    pub downloads_enabled: bool,
}

impl Drop for Connection {
    fn drop(&mut self) {
        self.worker.abort();
    }
}

impl Connection {
    pub async fn connect(config: &mut Config, access: &Access) -> Result<Self> {
        // A WebSocket upgrade can trigger a native permission dialog. Give
        // the user time to respond and never retry a denied or timed-out request.
        let url = config.endpoint().await?;
        let limits = WebSocketConfig::default()
            .max_message_size(Some(4 << 20))
            .max_frame_size(Some(4 << 20));
        let firefox = url.ends_with("/session");
        let attempt = connect_async_with_config(url, Some(limits), true);
        let (mut socket, _) = timeout(Duration::from_secs(30), attempt)
            .await
            .map_err(|_| "Browser connection timed out. No retry attempted.")?
            .map_err(|_| "Browser connection declined or unavailable. No retry attempted.")?;
        let (commands, mut rx) = mpsc::channel::<Command>(1);
        let events = Arc::new(Mutex::new(Events::default()));
        let state = events.clone();
        // Keep servicing Fetch even while the MCP client is idle.
        // Only the foreground command owns a response channel.
        let worker = tokio::spawn(async move {
            let mut next = 0u64;
            let mut pending: Option<(u64, oneshot::Sender<Result<Value>>, Value)> = None;
            loop {
                let mut outbound = tokio::select! {
                    cmd=rx.recv(), if pending.is_none()=>{
                        let Some((cmd,reply))=cmd else {break};
                        pending=Some((next+1,reply,cmd["sessionId"].clone()));
                        cmd
                    }
                    msg=socket.next()=>{
                        let raw=match msg{
                            Some(Ok(Message::Text(raw)))=>raw,
                            Some(Ok(Message::Ping(_)|Message::Pong(_)))=>continue,
                            _=>break
                        };
                        let Ok(mut value)=serde_json::from_str::<Value>(&raw) else {break};
                        if let Some(id)=value["id"].as_u64(){
                            if pending.as_ref().is_some_and(|p|p.0==id) {
                                let (_,tx,_)=pending.take().unwrap();
                                let _=tx.send(if value.get("result").is_some(){Ok(value["result"].take())}else{Err("Browser rejected the call. Check arguments and refresh the page.")});
                            }
                            continue;
                        }
                        if value["method"]=="Page.javascriptDialogOpening" && pending.as_ref().is_some_and(|p|p.2==value["sessionId"]){
                            let (_,tx,_)=pending.take().unwrap();
                            let _=tx.send(Ok(json!({"dialog":true})));
                        }
                        let action=state.lock().unwrap().event(&value);
                        let Some(cmd)=action else {continue};
                        cmd
                    }
                };
                next += 1;
                outbound["id"] = json!(next);
                if socket
                    .send(Message::Text(outbound.to_string().into()))
                    .await
                    .is_err()
                {
                    break;
                }
            }
        });
        let connection = Self {
            firefox,
            commands,
            worker,
            events,
            access: access.clone(),
            activity: None,
            frames: HashMap::new(),
            sessions: HashMap::new(),
            contexts: HashMap::new(),
            snapshots: HashMap::new(),
            downloads_enabled: false,
        };
        if firefox {
            connection
                .send(None, "session.new", json!({"capabilities":{}}))
                .await?;
        }
        Ok(connection)
    }

    pub async fn send(
        &self,
        session: Option<&str>,
        method: &'static str,
        params: Value,
    ) -> Result<Value> {
        let mut request = json!({"method":method,"params":params});
        if let Some(id) = session {
            request["sessionId"] = json!(id)
        }
        let (tx, rx) = oneshot::channel();
        self.commands.send((request, tx)).await.map_err(|_| LOST)?;
        rx.await.map_err(|_| LOST)?
    }

    pub async fn attach(&mut self, page: &Target) -> Result<String> {
        if let Some(id) = self.sessions.get(&page.id) {
            return Ok(id.clone());
        }
        if self.sessions.len() >= 128 {
            return Err("Too many attached tabs");
        }
        let reply = self
            .send(
                None,
                "Target.attachToTarget",
                json!({"targetId":page.id,"flatten":true}),
            )
            .await?;
        let id = reply["sessionId"].as_str().ok_or(LOST)?.to_owned();
        self.sessions.insert(page.id.clone(), id.clone());
        self.events
            .lock()
            .unwrap()
            .sessions
            .insert(id.clone(), Default::default());
        Ok(id)
    }

    pub async fn targets(&self) -> Result<Vec<Target>> {
        if self.firefox {
            return self.firefox_targets().await;
        }
        let mut reply = self.send(None, "Target.getTargets", json!({})).await?;
        let targets: Vec<Target> =
            serde_json::from_value(reply["targetInfos"].take()).map_err(|_| BAD_REPLY)?;
        let pages: Vec<_> = targets
            .into_iter()
            .filter(|t| t.kind == "page" && t.subtype.is_empty())
            .collect();
        if pages.len() > 128 {
            return Err("More than 128 tabs. Use a smaller profile.");
        }
        Ok(pages)
    }

    pub fn retain_pages(&mut self, targets: &[Target]) {
        self.frames
            .retain(|id, _| targets.iter().any(|t| &t.id == id));
        self.sessions
            .retain(|id, _| targets.iter().any(|t| &t.id == id));
        self.snapshots
            .retain(|id, _| self.sessions.values().any(|s| s == id));
        self.events
            .lock()
            .unwrap()
            .sessions
            .retain(|id, _| self.sessions.values().any(|s| s == id));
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
    #[serde(default, rename = "browserContextId")]
    pub context: String,
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::TcpListener,
    };

    async fn listener() -> (TcpListener, Config) {
        let tcp = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let cfg = Config::Direct(format!(
            "ws://{}/devtools/browser/test",
            tcp.local_addr().unwrap()
        ));
        (tcp, cfg)
    }

    #[tokio::test]
    async fn refusal_does_not_open_another_socket() {
        let (tcp, mut cfg) = listener().await;
        let reject = tokio::spawn(async move {
            let (mut stream, _) = tcp.accept().await.unwrap();
            let mut request = [0; 2048];
            stream.read_exact(&mut request[..4]).await.unwrap();
            stream
                .write_all(b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\n\r\n")
                .await
                .unwrap();
            drop(stream);
            tcp
        });
        assert!(
            Connection::connect(&mut cfg, &Access::default())
                .await
                .is_err()
        );
        let tcp = reject.await.unwrap();
        assert!(
            timeout(Duration::from_millis(100), tcp.accept())
                .await
                .is_err()
        );
    }

    #[tokio::test]
    async fn slow_approval_and_repeated_calls_share_one_connection() {
        let (tcp, mut cfg) = listener().await;
        let server = tokio::spawn(async move {
            let (stream, _) = tcp.accept().await.unwrap();
            // Simulate a human taking longer than the former 3-second timeout.
            tokio::time::sleep(Duration::from_millis(3150)).await;
            let mut socket = tokio_tungstenite::accept_async(stream).await.unwrap();
            for _ in 0..4 {
                let msg = socket.next().await.unwrap().unwrap();
                let req: Value = serde_json::from_str(msg.to_text().unwrap()).unwrap();
                let response = json!({"id":req["id"],"result":{"targetInfos":[]}});
                socket
                    .send(Message::Text(response.to_string().into()))
                    .await
                    .unwrap();
            }
            assert!(
                timeout(Duration::from_millis(100), tcp.accept())
                    .await
                    .is_err()
            );
        });
        let connection = Connection::connect(&mut cfg, &Access::default())
            .await
            .unwrap();
        for _ in 0..4 {
            assert!(connection.targets().await.unwrap().is_empty());
        }
        server.await.unwrap();
    }
}
