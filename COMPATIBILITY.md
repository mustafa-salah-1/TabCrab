# Migration ledger

Extras 1.0.0 and DevTools 1.17.0 refer to the frozen JSON in contracts/.
Unverified means the full behavior, denial, failure and cleanup suite has yet to pass.
Only M1 is advertised. All other inputs are unavailable. The input column identifies
the reference or dependency to check before porting. Expected results and test
scenarios are targets until observed against a disposable profile.

| Tool | Source | Stage | Permission | Inputs | Expected output | Integration test | Status |
|---|---|---|---|---|---|---|---|
| list_pages | devtools | M1 | read | none | pages with IDs, titles and redacted URLs | live.py redirect and restart | unverified |
| get_page_text | extras | M1 | read | 4096-byte selector, 100k output cap | title, URL, length, truncated and content | live.py scope and missing selector | unverified |
| click | devtools | M2 | mutate | UID | clicked result | form submit once | unverified |
| close_page | devtools | M2 | mutate | ID | remaining pages | stale tab | unverified |
| drag | devtools | M2 | mutate | UID | drag result | drop zone | unverified |
| fill | devtools | M2 | mutate | UID | field updated | input value | unverified |
| fill_form | devtools | M2 | mutate | UID | form updated | multi-field form | unverified |
| handle_dialog | devtools | M2 | mutate | ID | dialog result | dismiss confirm | unverified |
| hover | devtools | M2 | mutate | UID | hover result | tooltip appears | unverified |
| navigate_page | devtools | M2 | mutate | ID | navigation result | redirect invalidates refs | unverified |
| new_page | devtools | M2 | mutate | URL | created page | second tab | unverified |
| press_key | devtools | M2 | mutate | ID | key result | focus order | unverified |
| resize_page | devtools | M4 | mutate | ID | viewport result | resize dimensions | unverified |
| select_page | devtools | M2 | mutate | ID | selected page | switch and close | unverified |
| take_screenshot | devtools | M2 | sensitive + file for save | ID | image or path | crop and symlink rejection | unverified |
| take_snapshot | devtools | M2 | read + file for save | ID | accessibility tree with UIDs | stale reference after navigation | unverified |
| type_text | devtools | M2 | mutate | ID | typing result | focused field | unverified |
| upload_file | devtools | M2 | mutate + file | UID | file selection | picker outside root | unverified |
| wait_for | devtools | M2 | read | ID | matched text or timeout | delayed text | unverified |
| scroll | extras | M3 | mutate | index | scroll position | container boundary | unverified |
| wait_for_condition | extras | M3 | read | index | match or timeout | cancel pending selector | unverified |
| extract_reader_content | extras | M3 | read | index | article and metadata | article extraction | unverified |
| query_elements | extras | M3 | read | index | element summaries | password redaction | unverified |
| get_cookies | extras | M3 | sensitive | index | scoped cookies | isolated origin | unverified |
| set_cookie | extras | M3 | sensitive + mutate | index | cookie update | expiry | unverified |
| clear_cookies | extras | M3 | sensitive + mutate | index | cleared scope | second origin untouched | unverified |
| get_storage | extras | M3 | sensitive | index | storage values | origin scope | unverified |
| set_storage | extras | M3 | sensitive + mutate | index | storage update | remove item | unverified |
| export_storage_state | extras | M3 | sensitive + file | index | state export | reject symlink | unverified |
| import_storage_state | extras | M3 | sensitive + mutate + file | index | restored state | malformed input | unverified |
| mock_network | extras | M3 | network | index | active rules | disconnect while paused | unverified |
| set_extra_headers | extras | M3 | network + sensitive | index | header status | cross-origin redirect | unverified |
| list_downloads | extras | M3 | sensitive | index | download status | interrupted download | unverified |
| list_frames | extras | M3 | read | index | frame tree | nested cross-origin | unverified |
| select_frame | extras | M3 | read | index | selected frame | detached frame | unverified |
| new_incognito_page | extras | M3 | mutate | URL | private page | storage isolation | unverified |
| brave_shields_check | extras | M3 | read | index | observations with uncertainty | ambiguous signals | unverified |
| set_ai_indicator | extras | M3 | mutate | index | indicator state | disconnect cleanup | unverified |
| move_cursor | extras | M3 | mutate | index | cursor position | hit testing | unverified |
| cursor_click | extras | M3 | mutate | index | click result | overlay target | unverified |
| emulate | devtools | M4 | mutate | ID | emulation settings | reset on disconnect | unverified |
| evaluate_script | devtools | M4 | script | ID | serialized result | deny restricted mode | unverified |
| get_console_message | devtools | M4 | sensitive | ID | message detail | redact token | unverified |
| get_css_styles | devtools | M4 | read | UID | computed styles | cascade | unverified |
| get_devtools_comments | devtools | M4 | sensitive | UI | comments | unsupported build | unverified |
| get_network_request | devtools | M4 | sensitive | ID | request detail | authorization omitted | unverified |
| lighthouse_audit | devtools | M4 | mutate + file | external | Lighthouse report | missing engine | unverified |
| list_console_messages | devtools | M4 | sensitive | ID | message list | event limit | unverified |
| list_network_requests | devtools | M4 | sensitive | ID | request list | redirect chain | unverified |
| open_devtools | devtools | M4 | mutate | UI | panel status | unsupported build | unverified |
| performance_analyze_custom_track | devtools | M4 | sensitive | trace | track analysis | missing track | unverified |
| performance_analyze_insight | devtools | M4 | sensitive | trace | insight analysis | trace engine unavailable | unverified |
| performance_start_trace | devtools | M4 | sensitive + mutate | trace | trace started | second start | unverified |
| performance_stop_trace | devtools | M4 | sensitive + file | trace | trace summary | bounded trace | unverified |
| resolve_devtools_comment | devtools | M4 | sensitive + mutate | UI | resolution status | missing comment | unverified |
| reveal_in_devtools | devtools | M4 | mutate | UI | panel selection | missing target | unverified |
| screencast_start | devtools | M4 | sensitive + file | encoder | capture status | encoder unavailable | unverified |
| screencast_stop | devtools | M4 | sensitive + file | encoder | recording path | cancel recording | unverified |
| set_logpoints | devtools | M4 | script + mutate | ID | installed logpoints | cleanup | unverified |
| take_heapsnapshot | devtools | M4 | sensitive + file | heap | snapshot path | size limit | unverified |
