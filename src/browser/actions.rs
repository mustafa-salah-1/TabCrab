use super::{cdp::Connection, document::Frame};
use crate::{Result, policy, tools::Call};
use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use tokio::time::{Duration, Instant, sleep};

const STALE: &str = "Stale or non-interactive UID. Take a fresh snapshot.";
const FIELD: &str = r#"function(value,expected){
 if (!this.isConnected || location.href.split('#')[0]!==expected.split('#')[0] ||
     this.disabled || this.readOnly || this.matches('input[type=password],input[type=file],input[type=hidden]')) throw Error();
 this.focus();
 if (this.matches('input[type=checkbox],input[type=radio]')) {
   if (!['true','false'].includes(value)) throw Error();
   if (this.checked !== (value==='true')) this.click();
   return this.checked === (value==='true');
 }
 if (this.isContentEditable) this.textContent=value;
 else if (this.matches('input,select,textarea')) {
   this.value=value;
   if (this.value!==value) throw Error();
 } else throw Error();
 this.dispatchEvent(new Event('input',{bubbles:true}));
 this.dispatchEvent(new Event('change',{bubbles:true}));
 return true;
}"#;

pub(super) const INDICATOR: &str = include_str!("indicator.js");
pub(super) const CURSOR: &str = include_str!("cursor.js");
pub(super) const MOTION: &str = include_str!("motion.js");

const STYLES: &str = r#"function(a){
                const styles=getComputedStyle(this);
                const keys=new Set(['display','color','background-color','font-size','margin','padding','width','height',...(a.computedProperties||[])]);
                const computed={};
                for(const key of [...keys].slice(0,64)) {
                  const value=styles.getPropertyValue(key);
                  if (!/url\(|password|cookie|authorization|bearer/i.test(value) && !key.startsWith('--') && key!=='content')computed[key]=value.slice(0,200);
                }
                return {computed};
            }"#;

impl Connection {
    pub async fn navigate(&self, id: &str, frame: &Frame, a: &Value) -> Result<Value> {
        let s = Some(id);
        let kind = a["type"].as_str().unwrap_or("url");
        let mut same = false;
        match kind {
            "reload" => {
                self.send(
                    s,
                    "Page.reload",
                    json!({"ignoreCache":a["ignoreCache"]==true}),
                )
                .await?;
            }
            "back" | "forward" => {
                let history = self.send(s, "Page.getNavigationHistory", json!({})).await?;
                let pos = history["currentIndex"]
                    .as_i64()
                    .ok_or("History unavailable")?
                    + if kind == "back" { -1 } else { 1 };
                let entry = history["entries"]
                    .get(pos as usize)
                    .ok_or("History boundary")?;
                self.access
                    .check(entry["url"].as_str().ok_or("Missing history URL")?)?;
                same = entry["url"]
                    .as_str()
                    .is_some_and(|u| u.split('#').next() == frame.url.split('#').next());
                self.send(
                    s,
                    "Page.navigateToHistoryEntry",
                    json!({"entryId":entry["id"]}),
                )
                .await?;
            }
            _ => {
                let url = a["url"].as_str().ok_or("Missing navigation URL")?;
                self.access.check(url)?;
                let reply = self.send(s, "Page.navigate", json!({"url":url})).await?;
                if reply.get("errorText").is_some() {
                    return Err("Navigation failed");
                }
                same = reply.get("loaderId").is_none();
            }
        }
        let deadline = Instant::now() + super::timeout(a);
        loop {
            if self.events.lock().unwrap().sessions[id].dialog {
                let accept = a["handleBeforeUnload"] != "dismiss";
                self.send(s, "Page.handleJavaScriptDialog", json!({"accept":accept}))
                    .await?;
                if !accept {
                    return Err("Navigation cancelled");
                }
            }
            if let Ok(tree) = self.frames_for(id).await
                && (same || tree[0].loader_id != frame.loader_id)
            {
                self.access.check(&tree[0].url)?;
                return Ok(json!({"url":policy::public_url(&tree[0].url)}));
            }
            if Instant::now() >= deadline {
                return Err("Navigation timed out");
            }
            sleep(Duration::from_millis(50)).await;
        }
    }

    fn backend(&self, id: &str, frame: &Frame, uid: &Value) -> Result<u64> {
        let key = uid.as_str().ok_or(STALE)?;
        if !key.starts_with(&format!("{}:{}:", frame.id, frame.loader_id)) {
            return Err(STALE);
        }
        self.snapshots
            .get(id)
            .and_then(|s| s.refs.get(key))
            .copied()
            .ok_or(STALE)
    }

    async fn element(
        &self,
        id: &str,
        frame: &Frame,
        uid: &Value,
        code: &str,
        arg: &Value,
    ) -> Result<Value> {
        let backend = self.backend(id, frame, uid)?;
        let context = self.world(id, frame).await?;
        let node=self.send(Some(id),"DOM.resolveNode",json!({"backendNodeId":backend,"executionContextId":context,"objectGroup":"browser-action"})).await?;
        let object = node["object"]["objectId"].as_str().ok_or(STALE)?;
        let result = self
            .send(
                Some(id),
                "Runtime.callFunctionOn",
                json!({"objectId":object,"functionDeclaration":code,
            "arguments":[{"value":arg},{"value":frame.url}],"awaitPromise":true,"returnByValue":true}),
            )
            .await;
        self.send(
            Some(id),
            "Runtime.releaseObjectGroup",
            json!({"objectGroup":"browser-action"}),
        )
        .await?;
        let mut reply = result?;
        if reply.get("exceptionDetails").is_some() {
            return Err("Element unavailable or incompatible");
        }
        Ok(reply["result"]["value"].take())
    }

    async fn rect(&self, id: &str, frame: &Frame, uid: &Value) -> Result<(f64, f64, f64, f64)> {
        let backend = self.backend(id, frame, uid)?;
        self.send(
            Some(id),
            "DOM.scrollIntoViewIfNeeded",
            json!({"backendNodeId":backend}),
        )
        .await?;
        let reply = self
            .send(
                Some(id),
                "DOM.getBoxModel",
                json!({"backendNodeId":backend}),
            )
            .await?;
        let quad = &reply["model"]["border"];
        let coord = |i: usize| quad[i].as_f64().ok_or(STALE);
        let (x, y) = (coord(0)?, coord(1)?);
        let (w, h) = (coord(4)? - x, coord(5)? - y);
        if w <= 0. || h <= 0. {
            return Err("Element has no visible box");
        }
        Ok((x, y, w, h))
    }

    async fn pointer(
        &self,
        id: &str,
        point: (f64, f64),
        button: &str,
        count: u64,
        kind: &str,
        drag: bool,
    ) -> Result<()> {
        self.send(
            Some(id),
            "Input.dispatchMouseEvent",
            json!({"type":kind,"x":point.0,"y":point.1,
            "button":button,"buttons":if drag{1}else{0},"clickCount":count}),
        )
        .await?;
        if kind == "mouseMoved"
            && let Some(session) = self.events.lock().unwrap().sessions.get_mut(id)
        {
            session.pointer = Some(point);
        }
        Ok(())
    }

    async fn key(&self, id: &str, raw: &str) -> Result<()> {
        let mut modifiers = 0;
        let mut key = raw;
        while let Some((prefix, rest)) = key.split_once('+') {
            if key == "+" {
                break;
            }
            modifiers |= match prefix {
                "Alt" => 1,
                "Control" => 2,
                "Meta" => 4,
                "Shift" => 8,
                _ => return Err("Unknown modifier"),
            };
            key = rest;
        }
        let code = match key {
            "Enter" => 13,
            "Tab" => 9,
            "Escape" => 27,
            "Backspace" => 8,
            "Delete" => 46,
            "ArrowLeft" => 37,
            "ArrowUp" => 38,
            "ArrowRight" => 39,
            "ArrowDown" => 40,
            "Home" => 36,
            "End" => 35,
            "PageUp" => 33,
            "PageDown" => 34,
            "Space" => 32,
            _ if key.len() == 1 => key.as_bytes()[0].to_ascii_uppercase() as i32,
            _ => return Err("Unsupported key"),
        };
        let text = if modifiers & 7 != 0 {
            ""
        } else {
            match key {
                "Enter" => "\r",
                "Space" => " ",
                _ if key.len() == 1 => key,
                _ => "",
            }
        };
        for kind in ["keyDown", "keyUp"] {
            self.send(Some(id),"Input.dispatchKeyEvent",json!({"type":kind,"key":if key=="Space"{" "}else{key},
                "windowsVirtualKeyCode":code,"modifiers":modifiers,"text":if kind=="keyDown"{text}else{""}})).await?;
        }
        Ok(())
    }

    async fn screenshot(&self, id: &str, frame: &Frame, a: &Value) -> Result<Value> {
        let s = Some(id);
        let mut params = json!({"format":a["format"],"captureBeyondViewport":a["fullPage"]==true || a.get("uid").is_some()});
        if let Some(q) = a["quality"].as_u64() {
            params["quality"] = json!(q)
        }
        if a["fullPage"] == true && a.get("uid").is_some() {
            return Err("Choose fullPage or uid");
        }
        let metrics = self.send(s, "Page.getLayoutMetrics", json!({})).await?;
        let viewport = &metrics["cssVisualViewport"];
        if let Some(uid) = a.get("uid") {
            let (x, y, w, h) = self.rect(id, frame, uid).await?;
            let updated = self.send(s, "Page.getLayoutMetrics", json!({})).await?;
            let view = &updated["cssVisualViewport"];
            params["clip"] = json!({"x":x+view["pageX"].as_f64().unwrap_or(0.),"y":y+view["pageY"].as_f64().unwrap_or(0.),"width":w,"height":h,"scale":1});
        } else if a["fullPage"] == true {
            let size = &metrics["cssContentSize"];
            params["clip"] =
                json!({"x":0,"y":0,"width":size["width"],"height":size["height"],"scale":1});
        }
        let area = if let Some(clip) = params.get("clip") {
            (&clip["width"], &clip["height"])
        } else {
            (&viewport["clientWidth"], &viewport["clientHeight"])
        };
        if area.0.as_f64().unwrap_or(0.) * area.1.as_f64().unwrap_or(0.) > 16_000_000. {
            return Err("Capture exceeds pixel limit");
        }
        let transparent = a["omitBackground"] == true && a["format"] != "jpeg";
        if transparent {
            self.send(
                s,
                "Emulation.setDefaultBackgroundColorOverride",
                json!({"color":{"r":0,"g":0,"b":0,"a":0}}),
            )
            .await?;
        }
        let result = self.send(s, "Page.captureScreenshot", params).await;
        if transparent {
            self.send(s, "Emulation.setDefaultBackgroundColorOverride", json!({}))
                .await?;
        }
        let reply = result?;
        if !self
            .frames_for(id)
            .await?
            .iter()
            .any(|f| f.id == frame.id && f.loader_id == frame.loader_id)
        {
            return Err(STALE);
        }
        let data = reply["data"].as_str().ok_or("Capture failed")?;
        if let Some(path) = a["filePath"].as_str() {
            self.access
                .save(path, &STANDARD.decode(data).map_err(|_| "Invalid capture")?)?;
            return Ok(json!({"saved":true}));
        }
        Ok(json!({"data":data,"mime":format!("image/{}",a["format"].as_str().unwrap_or("png"))}))
    }

    pub async fn action(&self, id: &str, frame: &Frame, call: &Call<'_>) -> Result<Value> {
        let a = &call.args;
        let s = Some(id);
        let uid = &a["uid"];
        match call.name {
            "scroll" => return self.invoke(id, frame, MOTION, json!({"args":a})).await,
            "take_screenshot" => return self.screenshot(id, frame, a).await,
            "get_css_styles" => return self.element(id, frame, uid, STYLES, a).await,
            "upload_file" => {
                let files = a["filePaths"]
                    .as_array()
                    .filter(|v| !v.is_empty() && v.len() <= 16)
                    .ok_or("Expected 1–16 files")?
                    .iter()
                    .map(|v| self.access.path(v.as_str().ok_or("Invalid file")?, false))
                    .collect::<Result<Vec<_>>>()?;
                if self
                    .element(
                        id,
                        frame,
                        uid,
                        "function(){return this.matches('input[type=file]')}",
                        &Value::Null,
                    )
                    .await?
                    != true
                {
                    return Err("Expected a file input");
                }
                self.send(
                    s,
                    "DOM.setFileInputFiles",
                    json!({"backendNodeId":self.backend(id,frame,uid)?,"files":files}),
                )
                .await?;
            }
            "fill" | "fill_form" => {
                let fields = if call.name == "fill" {
                    std::slice::from_ref(a)
                } else {
                    a["elements"]
                        .as_array()
                        .filter(|v| !v.is_empty() && v.len() <= 64)
                        .ok_or("Expected 1–64 fields")?
                        .as_slice()
                };
                for field in fields {
                    self.backend(id, frame, &field["uid"])?;
                }
                for field in fields {
                    if frame.parent_id.is_none()
                        && self.access.tab_markers
                        && let Ok((x, y, w, h)) = self.rect(id, frame, &field["uid"]).await
                    {
                        let _ = self
                            .invoke(
                                id,
                                frame,
                                CURSOR,
                                json!({
                                    "x": x + w / 2.,
                                    "y": y + h / 2.,
                                    "highlightOnly": true,
                                    "rect": {
                                        "x": x.round(),
                                        "y": y.round(),
                                        "width": w.round(),
                                        "height": h.round()
                                    }
                                }),
                            )
                            .await;
                    }
                    if self
                        .element(id, frame, &field["uid"], FIELD, &field["value"])
                        .await?
                        != true
                    {
                        return Err("Fill failed");
                    }
                }
            }
            "type_text" => {
                self.send(s, "Input.insertText", json!({"text":a["text"]}))
                    .await?;
                if let Some(key) = a["submitKey"].as_str() {
                    self.key(id, key).await?
                }
            }
            "press_key" => {
                self.key(id, a["key"].as_str().ok_or("Missing key")?)
                    .await?
            }
            "set_ai_indicator" | "move_cursor" | "cursor_click" | "click" | "hover" | "drag" => {
                let drag = call.name == "drag";
                let visual = matches!(
                    call.name,
                    "set_ai_indicator" | "move_cursor" | "cursor_click"
                ) || (!drag && frame.parent_id.is_none() && self.access.tab_markers);
                let point = if visual {
                    self.visual(id, frame, call).await?
                } else {
                    let (x, y, w, h) = self
                        .rect(id, frame, if drag { &a["from_uid"] } else { uid })
                        .await?;
                    (x + w / 2., y + h / 2.)
                };
                if call.name == "set_ai_indicator" {
                    return Ok(json!({"visible":a["visible"]}));
                }
                if !visual {
                    self.pointer(id, point, "none", 0, "mouseMoved", false)
                        .await?;
                }
                if !matches!(call.name, "hover" | "move_cursor") {
                    let dest = if drag {
                        let (x, y, w, h) = self.rect(id, frame, &a["to_uid"]).await?;
                        (x + w / 2., y + h / 2.)
                    } else {
                        point
                    };
                    let button = a["button"].as_str().unwrap_or("left");
                    for count in 1..=if a["dblClick"] == true {
                        2
                    } else {
                        a["clickCount"].as_u64().unwrap_or(1).clamp(1, 3)
                    } {
                        self.pointer(id, point, button, count, "mousePressed", true)
                            .await?;
                        if drag {
                            for i in 1..=10 {
                                let t = i as f64 / 10.;
                                self.pointer(
                                    id,
                                    (
                                        point.0 + (dest.0 - point.0) * t,
                                        point.1 + (dest.1 - point.1) * t,
                                    ),
                                    button,
                                    0,
                                    "mouseMoved",
                                    true,
                                )
                                .await?;
                            }
                        }
                        self.pointer(id, dest, button, count, "mouseReleased", false)
                            .await?;
                    }
                }
            }
            _ => return Err("Unknown operation"),
        }
        Ok(json!({"ok":true,"dialog":self.events.lock().unwrap().sessions[id].dialog}))
    }

    async fn pointer_target(
        &self,
        id: &str,
        frame: &Frame,
        a: &Value,
        verify: bool,
    ) -> Result<Value> {
        let mut options = json!({"args":a,"pointer":true,"verify":verify});
        if let Some(uid) = a.get("uid") {
            // Resolve the same snapshot node again after motion, without synthesizing a selector.
            options["byUid"] = json!(true);
            self.element(id, frame, uid, MOTION, &options).await
        } else {
            self.invoke(id, frame, MOTION, options).await
        }
    }

    async fn visual(&self, id: &str, frame: &Frame, call: &Call<'_>) -> Result<(f64, f64)> {
        let a = &call.args;
        if call.name == "set_ai_indicator" {
            self.invoke(id, frame, INDICATOR, indicator_args(a, self.activity)?)
                .await?;
            return Ok((0., 0.));
        }
        let target = self.pointer_target(id, frame, a, false).await?;
        let end = (
            target["x"].as_f64().ok_or(STALE)?,
            target["y"].as_f64().ok_or(STALE)?,
        );
        let start = self.events.lock().unwrap().sessions[id].pointer.unwrap_or((
            target["width"].as_f64().ok_or(STALE)? / 2.,
            target["height"].as_f64().ok_or(STALE)? / 2.,
        ));
        let delta = (end.0 - start.0, end.1 - start.1);
        let distance = delta.0.hypot(delta.1);
        let duration = if target["smooth"] == true && distance > 1. {
            (0.16 + distance * 0.0006).min(0.65)
        } else {
            0.
        };
        self.invoke(
            id,
            frame,
            CURSOR,
            json!({
                "x":end.0,"y":end.1,"from":start,"duration":duration*1000.,
                "label":a["label"],"rect":target["rect"]
            }),
        )
        .await?;
        let begin = Instant::now();
        let mut ticker = tokio::time::interval(Duration::from_nanos(1_000_000_000 / 60));
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            ticker.tick().await;
            let t = if duration == 0. {
                1.
            } else {
                (begin.elapsed().as_secs_f64() / duration).min(1.)
            };
            let ease = t * t * (3. - 2. * t);
            let point = (start.0 + delta.0 * ease, start.1 + delta.1 * ease);
            self.pointer(id, point, "none", 0, "mouseMoved", false)
                .await?;
            if t >= 1. {
                break;
            }
        }
        if matches!(call.name, "cursor_click" | "click") {
            let check = self.pointer_target(id, frame, a, true).await?;
            if check["x"] != target["x"] || check["y"] != target["y"] {
                return Err(STALE);
            }
            self.invoke(
                id,
                frame,
                CURSOR,
                json!({"x":end.0,"y":end.1,"click":true,"label":a["label"]}),
            )
            .await?;
        }
        Ok(end)
    }
}

pub(super) fn indicator_args(a: &Value, activity: Option<super::TabActivity>) -> Result<Value> {
    let color = a["color"]
        .as_str()
        .unwrap_or("#f96f61")
        .trim_start_matches('#');
    if color.len() != 6 || !color.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("Expected hex color");
    }
    let mut payload =
        json!({"visible":a["visible"]!=false,"color":format!("#{color}"),"status":a["status"]});
    if let Some(activity) = activity {
        activity.add_to(&mut payload);
    }
    Ok(payload)
}
