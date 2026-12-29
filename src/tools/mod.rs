use crate::Result;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Default, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
enum Format {
    Text,
    #[default]
    Markdown,
}

#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Read {
    pub page_index: Option<usize>,
    selector: Option<String>,
    #[serde(default)]
    format: Format,
    #[serde(default = "default_limit")]
    max_length: u64,
}

fn default_limit() -> u64 {
    20_000
}

pub fn parse(name: &str, args: Value) -> Result<Option<Read>> {
    match name {
        "list_pages" if args == serde_json::json!({}) => Ok(None),
        "get_page_text" => {
            let params = args.as_object().ok_or("Expected an object")?;
            for key in ["pageIndex", "selector"] {
                if params.get(key).is_some_and(Value::is_null) {
                    return Err("Null arguments are not supported");
                }
            }
            let mut read: Read = serde_json::from_value(args).map_err(|_| "Invalid read arguments")?;
            const MAX_SAFE: u64 = 9_007_199_254_740_991;
            if !(1..=MAX_SAFE).contains(&read.max_length)
                || read.page_index.is_some_and(|i| i as u64 > MAX_SAFE)
                || read.selector.as_ref().is_some_and(|s| s.len() > 4096)
            {
                return Err("Argument out of range");
            }
            read.max_length = read.max_length.min(100_000);
            Ok(Some(read))
        }
        _ => Err("Unsupported tool or invalid arguments"),
    }
}

pub fn page_text(value: Value) -> Result<String> {
    match value["error"].as_str() {
        Some("missing") => Err("Selector not found"),
        Some("changed") => Err("Page changed or blocked. Call list_pages."),
        Some("limit") => Err("Document too large. Try a narrower selector."),
        Some(_) => Err("Invalid selector or unreadable content"),
        None if value["content"].is_string() => {
            serde_json::to_string_pretty(&value).map_err(|_| "Invalid page response")
        }
        None => Err("Invalid page response"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn contract_fields_and_limits() {
        let schema = serde_json::to_value(schemars::schema_for!(Read)).unwrap();
        let contract: Value = serde_json::from_str(include_str!("../../contracts/brave-extras.json")).unwrap();
        let tool = contract["tools"].as_array().unwrap().iter().find(|t| t["name"] == "get_page_text").unwrap();
        let fields = schema["properties"].as_object().unwrap();
        let advertised = tool["inputSchema"]["properties"].as_object().unwrap();
        assert_eq!(fields.len(), advertised.len());
        assert!(fields.keys().all(|name| advertised.contains_key(name)));
        let read = parse("get_page_text", json!({})).unwrap().unwrap();
        assert_eq!(read.max_length, 20000);
        assert_eq!(json!(read)["format"], "markdown");
        for args in [json!({"pageIndex":-1}), json!({"selector":null}), json!({"format":"html"}),
            json!({"maxLength":0}), json!({"maxLength":9007199254740992_u64})] {
            assert!(parse("get_page_text", args).is_err());
        }
        assert!(parse("list_pages", json!({"x":1})).is_err());
        assert!(parse("evaluate_script", json!({})).is_err());
    }
}
