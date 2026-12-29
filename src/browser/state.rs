use super::{cdp::Connection, document::Frame};
use crate::{Result, policy, tools::Call};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct State {
    origin: String,
    local: BTreeMap<String, String>,
    session: BTreeMap<String, String>,
    cookies: Vec<Cookie>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Cookie {
    name: String,
    value: String,
    path: String,
    secure: bool,
    http_only: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    expires: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    same_site: Option<String>,
}

impl Cookie {
    fn validate(&self) -> Result<()> {
        if self.name.is_empty()
            || self.name.contains([';', '=', '\n', '\r'])
            || self.value.contains([';', '\r', '\n'])
            || !self.path.starts_with('/')
            || self.path.contains([';', '\r', '\n'])
            || self
                .same_site
                .as_deref()
                .is_some_and(|v| !matches!(v, "Strict" | "Lax" | "None"))
        {
            return Err("Invalid cookie");
        }
        Ok(())
    }
}

const STORAGE: &str = r#"function(a,expected){
 if(location.href.split('#')[0]!==expected.split('#')[0])throw Error();
 const store=a.storageType==='sessionStorage'?sessionStorage:localStorage;
 const entries=s=>Object.fromEntries(Array.from({length:s.length},(_,i)=>{const k=s.key(i);return [k,s.getItem(k)]}));
 switch(a.op){
   case 'export_storage_state': return {local:entries(localStorage),session:entries(sessionStorage)};
   case 'import_storage_state':
     for(const [key,val] of Object.entries(a.local))localStorage.setItem(key,val);
     for(const [key,val] of Object.entries(a.session))sessionStorage.setItem(key,val);
     break;
   case 'get_storage':return {storageType:a.storageType, data:a.key===undefined?entries(store):{[a.key]:store.getItem(a.key)}};
   case 'set_storage':
     if(a.action==='clear')store.clear();
     else if(a.key===undefined)throw Error();
     else if(a.action==='remove')store.removeItem(a.key);
     else if(typeof a.value==='string')store.setItem(a.key,a.value);
     else throw Error();
     break;
   default:throw Error();
 }
 return {ok:true};
}"#;

impl Connection {
    pub async fn state(&self, id: &str, frame: &Frame, call: &Call<'_>) -> Result<Value> {
        let a = &call.args;
        let url = policy::http(&frame.url)?;
        let origin = url.origin().ascii_serialization();
        let host = url.host_str().ok_or("Missing host")?;
        let s = Some(id);
        if call.name == "evaluate_script" {
            let function = a["function"].as_str().ok_or("Missing function")?;
            let code = format!(
                "async function(_,expected){{if(location.href.split('#')[0]!==expected.split('#')[0])throw Error();return {{result:await ({function})()}}}}"
            );
            return self.invoke(id, frame, &code, Value::Null).await;
        }
        if matches!(call.name, "get_storage" | "set_storage") {
            let mut args = a.clone();
            args["op"] = json!(call.name);
            return self.invoke(id, frame, STORAGE, args).await;
        }
        if let Some(domain) = a["domain"].as_str()
            && domain != host
        {
            return Err("Only the current host is allowed");
        }
        let mut urls = vec![frame.url.clone()];
        if let Some(items) = a["urls"].as_array() {
            if items.is_empty() || items.len() > 32 {
                return Err("Expected 1–32 URLs");
            }
            urls.clear();
            for item in items {
                let raw = item.as_str().ok_or("Invalid URL")?;
                self.access.check(raw)?;
                urls.push(raw.to_string());
            }
        }
        let path = a["filePath"].as_str().unwrap_or("");
        if call.name == "import_storage_state" {
            let file = self.access.path(path, false)?;
            let bytes = std::fs::read(file).map_err(|_| "Cannot read state")?;
            if bytes.len() > 512000 {
                return Err("State too large");
            }
            let state: State = serde_json::from_slice(&bytes).map_err(|_| "Malformed state")?;
            if state.origin != origin || state.cookies.len() > 256 {
                return Err("Wrong origin or excessive cookies");
            }
            let mut cookies = vec![];
            for item in &state.cookies {
                item.validate()?;
                let mut cookie = json!(item);
                cookie["url"] = json!(frame.url);
                cookies.push(cookie);
            }
            self.send(s, "Network.setCookies", json!({"cookies":cookies}))
                .await?;
            return self
                .invoke(
                    id,
                    frame,
                    STORAGE,
                    json!({"op":call.name,"local":state.local,"session":state.session}),
                )
                .await;
        }
        if call.name == "set_cookie" {
            let raw = a["url"].as_str().unwrap_or(&frame.url);
            self.access.check(raw)?;
            let cookie: Cookie = serde_json::from_value(a.clone()).map_err(|_| "Invalid cookie")?;
            cookie.validate()?;
            let mut params = json!(cookie);
            params["url"] = json!(raw);
            let reply = self.send(s, "Network.setCookie", params).await?;
            if reply["success"] != true {
                return Err("Cookie rejected");
            }
            return Ok(json!({"set":true}));
        }
        let reply = self
            .send(s, "Network.getCookies", json!({"urls":urls}))
            .await?;
        let mut cookies: Vec<Cookie> = vec![];
        for item in reply["cookies"].as_array().ok_or("Missing cookies")? {
            if item["domain"] != host
                || item.get("partitionKey").is_some()
                || (a.get("name").is_some() && a["name"] != item["name"])
            {
                continue;
            }
            let mut cookie: Cookie =
                serde_json::from_value(item.clone()).map_err(|_| "Invalid cookie data")?;
            if item["session"] == true {
                cookie.expires = None
            }
            cookies.push(cookie);
        }
        match call.name {
            "clear_cookies" => {
                for cookie in &cookies {
                    self.send(
                        s,
                        "Network.deleteCookies",
                        json!({"name":cookie.name,"domain":host,"path":cookie.path}),
                    )
                    .await?;
                }
                Ok(json!({"cleared":cookies.len()}))
            }
            "export_storage_state" => {
                let mut payload = self
                    .invoke(id, frame, STORAGE, json!({"op":call.name}))
                    .await?;
                payload["cookies"] = json!(cookies);
                payload["origin"] = json!(origin);
                let bytes = serde_json::to_vec(&payload).map_err(|_| "Invalid state")?;
                if bytes.len() > 512000 || cookies.len() > 256 {
                    return Err("State too large");
                }
                self.access.save(path, &bytes)?;
                Ok(json!({"saved":true}))
            }
            _ => Ok(json!({"cookies":cookies,"count":cookies.len()})),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn state_validation_does_not_accept_unknown_formats() {
        let malformed = json!({"origin":"https://example.org","cookies":[],"local":{"test":false},"session":{}});
        assert!(serde_json::from_value::<State>(malformed).is_err());
        let cookie: Cookie = serde_json::from_value(json!({
            "name":"example","value":"one; two","path":"/","httpOnly":false,"secure":false
        }))
        .unwrap();
        assert!(cookie.validate().is_err());
    }
}
