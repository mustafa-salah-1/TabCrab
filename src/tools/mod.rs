mod page;

use crate::{Result, policy::Access};
pub use page::READ_PAGE;
use rmcp::model::Tool;
use serde_json::{Value, json};

pub const CATALOG: &str = include_str!("../../contracts/browser.json");

// One allowlist for MCP discovery and execution. Unported entries remain data only.
const ENABLED: &[(&str, &str)] = &[
    (
        "get_css_styles",
        "Read computed styles of a snapshot element.",
    ),
    (
        "list_pages",
        "List readable browser tabs with stable page IDs and zero-based indices.",
    ),
    (
        "select_page",
        "Select the default tab for both tool families. Focus requires mutation permission.",
    ),
    (
        "take_snapshot",
        "Read a compact accessibility tree. File output requires permission.",
    ),
    (
        "wait_for",
        "Wait for any of the supplied text strings in the selected document.",
    ),
    (
        "get_page_text",
        "Read text or lightweight Markdown from the selected page and frame.",
    ),
    (
        "extract_reader_content",
        "Read the main article and its headings, skipping navigation.",
    ),
    (
        "query_elements",
        "Find elements by CSS or text without reading form values.",
    ),
    (
        "list_frames",
        "List the readable frames of a tab and the selected frame.",
    ),
    (
        "select_frame",
        "Select a frame by index, name or URL. Use main to reset.",
    ),
    (
        "wait_for_condition",
        "Wait for selector state, a URL substring, or network idle.",
    ),
    (
        "browser_shields_check",
        "List cross-origin resources with zero reported transfer and decoded sizes. Blocking cannot be confirmed.",
    ),
];

// Every non-read tool is hidden until the launching client grants all capabilities.
const OPTIONAL: &[(&str, &str, &[&str])] = &[
    (
        "open_devtools",
        "Open the target's DevTools on supported browser builds.",
        &["mutate"],
    ),
    (
        "reveal_in_devtools",
        "Open a DevTools panel by name. Node and request reveals are unavailable.",
        &["mutate"],
    ),
    (
        "take_heapsnapshot",
        "Write a bounded heap snapshot in a disposable context.",
        &["file", "sensitive"],
    ),
    (
        "set_logpoints",
        "Replace exact URL logpoints in a disposable context.",
        &["script", "mutate", "sensitive"],
    ),
    (
        "screencast_start",
        "Start a bounded viewport recording in a disposable context.",
        &["file", "sensitive", "encoder"],
    ),
    (
        "screencast_stop",
        "Encode the recorded viewport as MP4.",
        &["file", "sensitive", "encoder"],
    ),
    (
        "performance_start_trace",
        "Start a bounded metadata trace.",
        &["sensitive", "mutate"],
    ),
    (
        "performance_stop_trace",
        "Stop a trace and optionally save its metadata.",
        &["sensitive", "mutate"],
    ),
    ("new_page", "Open a tab on the granted origin.", &["mutate"]),
    (
        "new_incognito_page",
        "Create a disposable isolated tab.",
        &["mutate"],
    ),
    ("close_page", "Close a tab by stable ID.", &["mutate"]),
    (
        "navigate_page",
        "Navigate a tab, reload or traverse history.",
        &["mutate"],
    ),
    ("hover", "Hover over a snapshot node.", &["mutate"]),
    ("click", "Click a snapshot node.", &["mutate"]),
    ("drag", "Drag between snapshot nodes.", &["mutate"]),
    (
        "fill",
        "Fill a field using its current snapshot UID.",
        &["mutate"],
    ),
    (
        "fill_form",
        "Fill fields in order. Changes are not rolled back.",
        &["mutate"],
    ),
    (
        "type_text",
        "Insert text into the focused field.",
        &["mutate"],
    ),
    (
        "press_key",
        "Send a key or shortcut to the page.",
        &["mutate"],
    ),
    (
        "handle_dialog",
        "Accept or dismiss a browser dialog.",
        &["mutate"],
    ),
    (
        "upload_file",
        "Set files on a file input from the granted directory.",
        &["mutate", "file"],
    ),
    (
        "take_screenshot",
        "Capture an image of the page or a snapshot element.",
        &["sensitive"],
    ),
    ("scroll", "Scroll the page or a container.", &["mutate"]),
    (
        "set_ai_indicator",
        "Show or hide a temporary noninteractive indicator.",
        &["mutate"],
    ),
    (
        "move_cursor",
        "Move a visual cursor to coordinates or an element.",
        &["mutate"],
    ),
    (
        "cursor_click",
        "Click at coordinates or the center of a selector.",
        &["mutate"],
    ),
    ("resize_page", "Resize the page viewport.", &["mutate"]),
    (
        "emulate",
        "Configure viewport, media, location or throttling.",
        &["mutate"],
    ),
    (
        "get_storage",
        "Read origin storage in a disposable context.",
        &["sensitive"],
    ),
    (
        "set_storage",
        "Update origin storage in a disposable context.",
        &["sensitive", "mutate"],
    ),
    (
        "get_cookies",
        "List cookies in a disposable context.",
        &["sensitive"],
    ),
    (
        "set_cookie",
        "Set a host cookie in a disposable context.",
        &["sensitive", "mutate"],
    ),
    (
        "clear_cookies",
        "Remove scoped cookies in a disposable context.",
        &["sensitive", "mutate"],
    ),
    (
        "export_storage_state",
        "Save disposable origin state to a new file.",
        &["sensitive", "file"],
    ),
    (
        "import_storage_state",
        "Restore disposable origin state from a file.",
        &["sensitive", "mutate", "file"],
    ),
    (
        "list_downloads",
        "List downloads observed since monitoring began.",
        &["sensitive"],
    ),
    (
        "mock_network",
        "Mock or block matching requests to the granted origin.",
        &["network"],
    ),
    (
        "set_extra_headers",
        "Set custom request headers on the granted origin.",
        &["network", "sensitive"],
    ),
    (
        "list_console_messages",
        "Observe bounded console summaries for this tab.",
        &["sensitive"],
    ),
    (
        "get_console_message",
        "Get an observed console summary.",
        &["sensitive"],
    ),
    (
        "list_network_requests",
        "Observe redacted network metadata for this tab.",
        &["sensitive"],
    ),
    (
        "get_network_request",
        "Get observed request metadata without bodies or headers.",
        &["sensitive"],
    ),
    (
        "evaluate_script",
        "Execute an inline function in a disposable test context.",
        &["script", "mutate", "sensitive"],
    ),
];

pub struct Entry {
    pub privileged: bool,
    files: bool,
    mutate: bool,
    pub tool: Tool,
    validator: jsonschema::Validator,
    defaults: Value,
}

pub fn registry(access: &Access) -> Vec<Entry> {
    let catalog: Value = serde_json::from_str(CATALOG).expect("embedded tool catalog");
    let tools = catalog["tools"].as_array().expect("catalog entries");
    let extra = [
        (
            "browser_batch",
            "Run up to 12 calls in order, stopping at the first failure.",
            json!({
                "type":"object","additionalProperties":false,"required":["steps"],"properties":{
                    "steps":{"type":"array","minItems":1,"maxItems":12,"items":{
                        "type":"object","required":["name"],"additionalProperties":false,
                        "properties":{"name":{"type":"string"},"arguments":{"type":"object"}}
                    }}
                }
            }),
        ),
        (
            "snapshot_changes",
            "Compare the current accessibility tree with the last snapshot.",
            json!({
                "type":"object","required":["pageId"],"properties":{"pageId":{"type":"integer"}},"additionalProperties":false
            }),
        ),
        (
            "browser_pause",
            "Cancel active work and pause this client.",
            json!({"type":"object","properties":{},"additionalProperties":false}),
        ),
        (
            "browser_resume",
            "Resume this client. Refresh list_pages after cancellation.",
            json!({"type":"object","properties":{},"additionalProperties":false}),
        ),
    ];
    let optional = OPTIONAL
        .iter()
        .filter(|(_, _, needs)| needs.iter().all(|n| access.has(n)))
        .map(|&(n, d, _)| (n, d));
    ENABLED
        .iter()
        .copied()
        .chain(optional)
        .chain(extra.iter().map(|&(n, d, _)| (n, d)))
        .map(|(name, description)| {
            let schema = tools
                .iter()
                .find(|t| t["name"] == name)
                .map(|t| &t["inputSchema"])
                .or_else(|| extra.iter().find(|e| e.0 == name).map(|e| &e.2))
                .expect("missing schema");
            let mut defaults = json!({});
            for (key, field) in schema["properties"].as_object().unwrap() {
                if let Some(value) = field.get("default") {
                    defaults[key] = value.clone();
                }
            }
            Entry {
                privileged: OPTIONAL.iter().any(|e| e.0 == name),
                files: access.has("file"),
                mutate: access.has("mutate"),
                tool: Tool::new(name, description, schema.as_object().unwrap().clone()),
                validator: jsonschema::validator_for(schema).expect("invalid embedded schema"),
                defaults,
            }
        })
        .collect()
}

pub struct Call<'a> {
    pub privileged: bool,
    pub name: &'a str,
    pub args: Value,
    pub page_id: Option<u64>,
    pub index: Option<usize>,
}

impl Entry {
    pub fn parse(&self, mut args: Value) -> Result<Call<'_>> {
        if !self.validator.is_valid(&args) || args.to_string().len() > 64 * 1024 {
            return Err("Invalid tool arguments");
        }
        let name = self.tool.name.as_ref();
        // Discard unrecognized Extras keys before passing data into the isolated world.
        let fields = &self.tool.input_schema["properties"];
        args.as_object_mut()
            .unwrap()
            .retain(|k, _| fields.get(k).is_some());
        for (key, value) in self.defaults.as_object().unwrap() {
            if args.get(key).is_none() {
                args[key] = value.clone();
            }
        }
        if (args.get("filePath").is_some() && !self.files)
            || (args["bringToFront"] == true && !self.mutate)
        {
            return Err("File access or focus change requires a grant");
        }
        for key in [
            "initScript",
            "sourcePath",
            "requestFilePath",
            "responseFilePath",
            "extraHttpHeaders",
            "dialogAction",
        ] {
            if args.get(key).is_some() {
                return Err("Option unsupported in this build");
            }
        }
        if name == "evaluate_script"
            && (args.get("filePath").is_some()
                || args.get("args").is_some()
                || args["format"] == "script"
                || args["waitForStableDom"] == true)
        {
            return Err("Only inline functions without arguments are supported");
        }
        if name == "export_storage_state" && args.get("filePath").is_none() {
            return Err("Choose an output file");
        }
        if args["selector"].as_str().is_some_and(|s| s.len() > 4096) {
            return Err("Selector exceeds 4096 bytes");
        }
        if let Some(limit) = args.get_mut("maxLength") {
            *limit = json!(limit.as_u64().ok_or("Invalid length")?.min(100_000));
        }
        let page_id = args
            .get("pageId")
            .map(|v| v.as_u64().ok_or("Invalid pageId"))
            .transpose()?;
        let index = args
            .get("pageIndex")
            .map(|v| {
                v.as_u64()
                    .and_then(|i| i.try_into().ok())
                    .ok_or("Invalid pageIndex")
            })
            .transpose()?;
        Ok(Call {
            privileged: self.privileged
                || args["bringToFront"] == true
                || args.get("filePath").is_some(),
            name,
            args,
            page_id,
            index,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merged_catalog_has_unique_names_and_only_enabled_tools_are_callable() {
        let catalog: Value = serde_json::from_str(CATALOG).unwrap();
        let tools = catalog["tools"].as_array().unwrap();
        assert_eq!(tools.len(), 60);
        let names: std::collections::HashSet<_> =
            tools.iter().map(|t| t["name"].as_str().unwrap()).collect();
        assert_eq!(names.len(), tools.len());
        let entries = registry(&Access::default());
        assert!(!entries.iter().any(|e| e.tool.name == "evaluate_script"));
        let read = entries
            .iter()
            .find(|e| e.tool.name == "get_page_text")
            .unwrap();
        let args = read.parse(json!({})).unwrap().args;
        assert_eq!(args["maxLength"], 20000);
        assert_eq!(args["format"], "markdown");
        assert!(read.parse(json!({"pageIndex":-1})).is_err());
    }
}
