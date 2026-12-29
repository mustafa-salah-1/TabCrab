use super::cdp::Connection;
use crate::{Result, tools::Call};
use serde_json::{Value, json};
use tokio::time::{Duration, Instant, sleep};

fn viewport(raw: &str) -> Result<Value> {
    let mut parts = raw.split(',');
    let sizes = parts.next().unwrap_or("").split('x').collect::<Vec<_>>();
    let flags = parts.collect::<Vec<_>>();
    if sizes.len() != 3
        || flags
            .iter()
            .any(|x| !matches!(*x, "mobile" | "touch" | "landscape"))
    {
        return Err("Invalid viewport");
    }
    let w = sizes[0].parse::<u64>().map_err(|_| "Invalid width")?;
    let h = sizes[1].parse::<u64>().map_err(|_| "Invalid height")?;
    let dpr = sizes[2].parse::<f64>().map_err(|_| "Invalid pixel ratio")?;
    if !(1..=8192).contains(&w)
        || !(1..=8192).contains(&h)
        || !(0.1..=4.).contains(&dpr)
        || (w * h) as f64 * dpr * dpr > 32_000_000.
    {
        return Err("Viewport exceeds limits");
    }
    let mut params =
        json!({"width":w,"height":h,"deviceScaleFactor":dpr,"mobile":flags.contains(&"mobile")});
    if flags.contains(&"landscape") {
        params["screenOrientation"] = json!({"type":"landscapePrimary","angle":90})
    }
    Ok(params)
}

impl Connection {
    pub async fn developer(&self, id: &str, call: &Call<'_>) -> Result<Value> {
        let a = &call.args;
        let s = Some(id);
        if call.name.starts_with("performance_") {
            if call.name == "performance_start_trace" {
                if self
                    .events
                    .lock()
                    .unwrap()
                    .sessions
                    .values()
                    .any(|e| e.trace.is_some())
                {
                    return Err("Trace already active");
                }
                if a["autoStop"] == false && a.get("filePath").is_some() {
                    return Err("Set filePath on stop for manual traces");
                }
                self.send(s,"Tracing.start",json!({"categories":"devtools.timeline,blink.user_timing","transferMode":"ReportEvents"})).await?;
                {
                    let mut state = self.events.lock().unwrap();
                    let events = state.sessions.get_mut(id).unwrap();
                    events.trace = Some(vec![]);
                    events.limited = false;
                    events.trace_complete = false;
                }
                if a["reload"] == true {
                    self.send(
                        s,
                        "Page.reload",
                        json!({"ignoreCache":a["ignoreCache"]==true}),
                    )
                    .await?;
                }
                if a["autoStop"] == false {
                    return Ok(json!({"started":true}));
                }
                sleep(Duration::from_secs(2)).await;
            }
            if self.events.lock().unwrap().sessions[id].trace.is_none() {
                return Err("No active trace");
            }
            self.send(s, "Tracing.end", json!({})).await?;
            let start = Instant::now();
            while !self.events.lock().unwrap().sessions[id].trace_complete {
                if start.elapsed() > Duration::from_secs(10) {
                    return Err(super::cdp::LOST);
                }
                sleep(Duration::from_millis(30)).await;
            }
            let (trace, limited) = {
                let mut state = self.events.lock().unwrap();
                let events = state.sessions.get_mut(id).unwrap();
                (events.trace.take().unwrap_or_default(), events.limited)
            };
            if let Some(file) = a["filePath"].as_str() {
                self.access.save(
                    file,
                    &serde_json::to_vec(&json!({"traceEvents":trace}))
                        .map_err(|_| "Invalid trace")?,
                )?;
            }
            return Ok(
                json!({"events":trace.len(),"limited":limited,"saved":a.get("filePath").is_some()}),
            );
        }
        if call.name == "resize_page" {
            let params = viewport(&format!("{}x{}x1", a["width"], a["height"]))?;
            self.send(s, "Emulation.setDeviceMetricsOverride", params.clone())
                .await?;
            return Ok(params);
        }
        let metrics = a["viewport"].as_str().map(viewport).transpose()?;
        let location = if let Some(pair) = a["geolocation"].as_str() {
            let (lat, lon) = pair.split_once(',').ok_or("Invalid location")?;
            let latitude = lat.trim().parse::<f64>().map_err(|_| "Invalid latitude")?;
            let longitude = lon.trim().parse::<f64>().map_err(|_| "Invalid longitude")?;
            if !(-90.0..=90.0).contains(&latitude) || !(-180.0..=180.0).contains(&longitude) {
                return Err("Invalid location");
            }
            Some(json!({"latitude":latitude,"longitude":longitude,"accuracy":1}))
        } else {
            None
        };
        if let Some(params) = metrics {
            self.send(s, "Emulation.setDeviceMetricsOverride", params)
                .await?;
        } else {
            self.send(s, "Emulation.clearDeviceMetricsOverride", json!({}))
                .await?;
        }
        self.send(
            s,
            "Emulation.setTouchEmulationEnabled",
            json!({"enabled":a["viewport"].as_str().is_some_and(|v|v.contains(",touch"))}),
        )
        .await?;
        if let Some(params) = location {
            self.send(s, "Emulation.setGeolocationOverride", params)
                .await?;
        } else {
            self.send(s, "Emulation.clearGeolocationOverride", json!({}))
                .await?;
        }
        let mut media = vec![];
        for (key, name) in [
            ("colorScheme", "prefers-color-scheme"),
            ("forcedColors", "forced-colors"),
            ("prefersContrast", "prefers-contrast"),
            ("prefersReducedMotion", "prefers-reduced-motion"),
        ] {
            if let Some(value) = a[key].as_str()
                && value != "auto"
            {
                media.push(json!({"name":name,"value":value}))
            }
        }
        self.send(s, "Emulation.setEmulatedMedia", json!({"features":media}))
            .await?;
        self.send(
            s,
            "Emulation.setCPUThrottlingRate",
            json!({"rate":a["cpuThrottlingRate"].as_f64().unwrap_or(1.)}),
        )
        .await?;
        self.send(
            s,
            "Emulation.setUserAgentOverride",
            json!({"userAgent":a["userAgent"].as_str().unwrap_or("")}),
        )
        .await?;
        let (latency, speed) = match a["networkConditions"].as_str() {
            Some("Slow 3G") => (400, 50000),
            Some("Fast 3G") => (150, 180000),
            Some("Slow 4G") => (100, 500000),
            Some("Fast 4G") => (40, 1500000),
            _ => (0, -1),
        };
        self.send(s,"Network.emulateNetworkConditions",json!({"offline":a["networkConditions"]=="Offline","latency":latency,"downloadThroughput":speed,"uploadThroughput":speed})).await?;
        Ok(json!({"emulated":true}))
    }
}

impl Connection {
    pub async fn logpoints(&self, id: &str, args: &Value) -> Result<Value> {
        let entries = args["logpoints"]
            .as_array()
            .filter(|v| v.len() <= 16)
            .ok_or("Too many logpoints")?;
        let re = regex::Regex::new(r"^(https?://\S+?):([1-9][0-9]*)(?::([1-9][0-9]*))?\s+(.+)$")
            .unwrap();
        let mut points = vec![];
        for item in entries {
            let fields = re
                .captures(item.as_str().unwrap_or(""))
                .ok_or("Expected URL:line[:column] expression")?;
            self.access.check(&fields[1])?;
            let line = fields[2].parse::<u32>().map_err(|_| "Invalid line")? - 1;
            let column = fields
                .get(3)
                .map_or("1", |n| n.as_str())
                .parse::<u32>()
                .map_err(|_| "Invalid column")?
                - 1;
            let condition = format!("(console.log({}), false)", &fields[4]);
            points.push(json!({"url":&fields[1],"lineNumber":line,"columnNumber":column,"condition":condition}));
        }
        let s = Some(id);
        self.send(s, "Debugger.enable", json!({})).await?;
        let old = std::mem::take(
            &mut self
                .events
                .lock()
                .unwrap()
                .sessions
                .get_mut(id)
                .unwrap()
                .logpoints,
        );
        for key in old {
            self.send(s, "Debugger.removeBreakpoint", json!({"breakpointId":key}))
                .await?;
        }
        if points.is_empty() {
            self.send(s, "Debugger.disable", json!({})).await?;
        }
        for params in points {
            let result = self.send(s, "Debugger.setBreakpointByUrl", params).await?;
            let key = result["breakpointId"]
                .as_str()
                .ok_or("Breakpoint rejected")?;
            self.events
                .lock()
                .unwrap()
                .sessions
                .get_mut(id)
                .unwrap()
                .logpoints
                .push(key.to_string());
        }
        Ok(json!({"count":entries.len()}))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validate_device_metrics_before_sending_commands() {
        assert_eq!(viewport("640x360x2,mobile,touch").unwrap()["mobile"], true);
        for raw in [
            "300x200",
            "1x0x1",
            "640x480xNaN",
            "8192x8192x4",
            "600x400x1,unknown",
        ] {
            assert!(viewport(raw).is_err());
        }
    }
}
