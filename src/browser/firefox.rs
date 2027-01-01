// Firefox uses WebDriver BiDi. Keep fixed scripts in a separate realm and pass
// parameters as data. Only top-level HTTP(S) contexts are exposed.
use super::{
    Connection, Target,
    actions::{CURSOR, INDICATOR, MOTION, indicator_args},
};
use crate::{
    Result,
    tools::{Call, READ_PAGE},
};
use serde_json::{Value, json};

pub(crate) fn supported(name: &str) -> bool {
    matches!(
        name,
        "list_pages"
            | "select_page"
            | "get_page_text"
            | "query_elements"
            | "extract_reader_content"
            | "set_ai_indicator"
            | "scroll"
            | "cursor_click"
            | "move_cursor"
            | "browser_batch"
            | "browser_pause"
            | "browser_resume"
    )
}

impl Connection {
    pub(super) async fn firefox_targets(&self) -> Result<Vec<Target>> {
        let tree = self
            .send(None, "browsingContext.getTree", json!({"maxDepth":0}))
            .await?;
        let tabs = tree["contexts"]
            .as_array()
            .ok_or("Invalid Firefox context list")?;
        if tabs.len() > 128 {
            return Err("Too many Firefox tabs");
        }
        tabs.iter()
            .map(|item| {
                serde_json::from_value(
                    json!({"targetId":item["context"],"url":item["url"],"type":"page","title":""}),
                )
                .map_err(|_| "Invalid Firefox tab")
            })
            .collect()
    }

    pub(super) async fn invoke_bidi(
        &self,
        tab: &Target,
        script: &str,
        args: Value,
    ) -> Result<Value> {
        let declaration =
            format!("async (data)=>JSON.stringify(await ({script})(...JSON.parse(data)))");
        let reply = self
            .send(
                None,
                "script.callFunction",
                json!({
                "target":{"context":tab.id,"sandbox":"browser-mcp"},
                "functionDeclaration":declaration,"awaitPromise":true,
                "arguments":[{"type":"string","value":args.to_string()}]
                }),
            )
            .await?;
        let value = reply["result"]["value"]
            .as_str()
            .ok_or("Firefox page changed or selector unavailable")?;
        let data: Value = serde_json::from_str(value).map_err(|_| "Invalid Firefox result")?;
        if data.get("error").is_some() {
            return Err("Firefox page changed or selector unavailable");
        }
        Ok(data)
    }

    pub(super) async fn firefox_call(
        &self,
        tab: &Target,
        call: &Call<'_>,
    ) -> Result<(String, Option<Value>)> {
        let a = &call.args;
        let data = match call.name {
            "get_page_text" | "extract_reader_content" | "query_elements" => {
                self.invoke_bidi(tab, READ_PAGE, json!([call.name, a, tab.url, 0]))
                    .await?
            }
            "set_ai_indicator" => {
                self.invoke_bidi(
                    tab,
                    INDICATOR,
                    json!([indicator_args(a, self.agent_name)?, tab.url]),
                )
                .await?;
                json!({"visible":a["visible"]!=false})
            }
            "scroll" => {
                self.invoke_bidi(tab, MOTION, json!([{"args":a}, tab.url]))
                    .await?
            }
            "cursor_click" | "move_cursor" => {
                let point = self
                    .invoke_bidi(tab, MOTION, json!([{"args":a,"pointer":true}, tab.url]))
                    .await?;
                let duration = if point["smooth"] == true { 320 } else { 0 };
                let mut marker =
                    json!({"x":point["x"],"y":point["y"],"duration":duration,"label":a["label"]});
                self.invoke_bidi(tab, CURSOR, json!([marker, tab.url]))
                    .await?;
                let mut actions = vec![
                    json!({"type":"pointerMove","x":point["x"],"y":point["y"],"duration":duration}),
                ];
                self.send(None,"input.performActions",json!({"context":tab.id,"actions":[{"type":"pointer","id":"mouse","parameters":{"pointerType":"mouse"},"actions":actions}]})).await?;
                if call.name == "cursor_click" {
                    let check = self
                        .invoke_bidi(
                            tab,
                            MOTION,
                            json!([{"args":a,"pointer":true,"verify":true},tab.url]),
                        )
                        .await?;
                    if check["x"] != point["x"] || check["y"] != point["y"] {
                        return Err("Target moved before click");
                    }
                    marker["duration"] = json!(0);
                    marker["click"] = json!(true);
                    self.invoke_bidi(tab, CURSOR, json!([marker, tab.url]))
                        .await?;
                    actions.clear();
                    let button = match a["button"].as_str() {
                        Some("middle") => 1,
                        Some("right") => 2,
                        _ => 0,
                    };
                    for _ in 0..a["clickCount"].as_u64().unwrap_or(1).clamp(1, 3) {
                        actions.push(json!({"type":"pointerDown","button":button}));
                        actions.push(json!({"type":"pointerUp","button":button}));
                    }
                    self.send(None,"input.performActions",json!({"context":tab.id,"actions":[{"type":"pointer","id":"mouse","parameters":{"pointerType":"mouse"},"actions":actions}]})).await?;
                }
                json!({"ok":true})
            }
            _ => return Err("Tool unavailable on Firefox"),
        };
        Ok((data.to_string(), Some(data)))
    }
}
