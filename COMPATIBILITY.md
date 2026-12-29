# Tool compatibility

The table covers Chromium-based browsers. See [Firefox](#firefox) for its separate tool set.

The [catalog](contracts/browser.json) preserves 38 DevTools 1.17.0 and 22 Extras
1.0.0 input schemas. The resource timing tool is named `browser_shields_check`.
**Default** and **Opt-in** indicate a working handler exercised on a local
fixture. The test column describes the intended coverage, including cases that
remain to be verified. See [the workflow](tests/workflow.py) for actual assertions.
**Gap** entries are absent from discovery. No claim of exact legacy parity.

| Tool | Source | Stage | Permission | Inputs | Expected output | Integration test | Status |
|---|---|---|---|---|---|---|---|
| list_pages | devtools | M1 | read | none | pages with IDs, titles and redacted URLs | redirect and restart | Default |
| get_page_text | extras | M1 | read | 4096-byte selector, 100k output cap | title, URL, length, truncated and content | scope and missing selector | Default |
| click | devtools | M2 | mutate | UID | clicked result | form submit once | Opt-in |
| close_page | devtools | M2 | mutate | ID | remaining pages | stale tab | Opt-in |
| drag | devtools | M2 | mutate | UID | drag result | drop zone | Opt-in |
| fill | devtools | M2 | mutate | UID | field updated | input value | Opt-in |
| fill_form | devtools | M2 | mutate | UID | form updated | multi-field form | Opt-in |
| handle_dialog | devtools | M2 | mutate | ID | dialog result | dismiss confirm | Opt-in |
| hover | devtools | M2 | mutate | UID | hover result | tooltip appears | Opt-in |
| navigate_page | devtools | M2 | mutate | ID | navigation result | redirect invalidates refs | Opt-in |
| new_page | devtools | M2 | mutate | URL | created page | second tab | Opt-in |
| press_key | devtools | M2 | mutate | ID | key result | focus order | Opt-in |
| resize_page | devtools | M4 | mutate | ID | viewport result | resize dimensions | Opt-in |
| select_page | devtools | M2 | read + mutate for focus | ID | selected page | switch and close | Default |
| take_screenshot | devtools | M2 | sensitive + file for save | ID | image or path | crop and symlink rejection | Opt-in |
| take_snapshot | devtools | M2 | read + file for save | ID | accessibility tree with UIDs | stale reference after navigation | Default |
| type_text | devtools | M2 | mutate | ID | typing result | focused field | Opt-in |
| upload_file | devtools | M2 | mutate + file | UID | file selection | picker outside root | Opt-in |
| wait_for | devtools | M2 | read | ID | matched text or timeout | delayed text | Default |
| scroll | extras | M3 | mutate | index | scroll position | container boundary | Opt-in |
| wait_for_condition | extras | M3 | read | index | match or timeout | cancel pending selector | Default |
| extract_reader_content | extras | M3 | read | index | article and metadata | article extraction | Default |
| query_elements | extras | M3 | read | index | element summaries | password redaction | Default |
| get_cookies | extras | M3 | sensitive | index | scoped cookies | isolated origin | Opt-in |
| set_cookie | extras | M3 | sensitive + mutate | index | cookie update | expiry | Opt-in |
| clear_cookies | extras | M3 | sensitive + mutate | index | cleared scope | second origin untouched | Opt-in |
| get_storage | extras | M3 | sensitive | index | storage values | origin scope | Opt-in |
| set_storage | extras | M3 | sensitive + mutate | index | storage update | remove item | Opt-in |
| export_storage_state | extras | M3 | sensitive + file | index | state export | reject symlink | Opt-in |
| import_storage_state | extras | M3 | sensitive + mutate + file | index | restored state | malformed input | Opt-in |
| mock_network | extras | M3 | network | index | active rules | disconnect while paused | Opt-in |
| set_extra_headers | extras | M3 | network + sensitive | index | header status | cross-origin redirect | Opt-in |
| list_downloads | extras | M3 | sensitive | index | download status | interrupted download | Opt-in |
| list_frames | extras | M3 | read | index | frame tree | nested cross-origin | Default |
| select_frame | extras | M3 | read | index | selected frame | detached frame | Default |
| new_incognito_page | extras | M3 | mutate | URL | private page | storage isolation | Opt-in |
| browser_shields_check | extras | M3 | read | index | cross-origin resource timing observations | ambiguous signals | Default |
| set_ai_indicator | extras | M3 | mutate | index | indicator state | separate tab markers and hide | Opt-in |
| move_cursor | extras | M3 | mutate | index | cursor position | hit testing | Opt-in |
| cursor_click | extras | M3 | mutate | index | click result | overlay target | Opt-in |
| emulate | devtools | M4 | mutate | ID | emulation settings | reset on disconnect | Opt-in |
| evaluate_script | devtools | M4 | script + mutate + sensitive | ID | serialized result | deny restricted mode | Opt-in |
| get_console_message | devtools | M4 | sensitive | ID | message detail | redact token | Opt-in |
| get_css_styles | devtools | M4 | read | UID | computed styles | cascade | Default |
| get_devtools_comments | devtools | M4 | sensitive | UI | comments | unsupported build | Gap |
| get_network_request | devtools | M4 | sensitive | ID | request detail | authorization omitted | Opt-in |
| lighthouse_audit | devtools | M4 | mutate + file | external | Lighthouse report | missing engine | Gap |
| list_console_messages | devtools | M4 | sensitive | ID | message list | event limit | Opt-in |
| list_network_requests | devtools | M4 | sensitive | ID | request list | redirect chain | Opt-in |
| open_devtools | devtools | M4 | mutate | UI | panel status | unsupported build | Opt-in |
| performance_analyze_custom_track | devtools | M4 | sensitive | trace | track analysis | missing track | Gap |
| performance_analyze_insight | devtools | M4 | sensitive | trace | insight analysis | trace engine unavailable | Gap |
| performance_start_trace | devtools | M4 | sensitive + mutate + file for save | trace | trace started | second start | Opt-in |
| performance_stop_trace | devtools | M4 | sensitive + mutate + file for save | trace | trace summary | bounded trace | Opt-in |
| resolve_devtools_comment | devtools | M4 | sensitive + mutate | UI | resolution status | missing comment | Gap |
| reveal_in_devtools | devtools | M4 | mutate | UI | panel selection | missing target | Opt-in |
| screencast_start | devtools | M4 | sensitive + file + encoder | encoder | capture status | encoder unavailable | Opt-in |
| screencast_stop | devtools | M4 | sensitive + file + encoder | encoder | recording path | cancel recording | Opt-in |
| set_logpoints | devtools | M4 | script + mutate + sensitive | ID | installed logpoints | cleanup | Opt-in |
| take_heapsnapshot | devtools | M4 | sensitive + file | heap | snapshot path | size limit | Opt-in |

## Intentional differences

- The default registry adds `browser_batch`, `snapshot_changes`, `browser_pause` and
  `browser_resume`. They are native extensions and do not count toward the 60.
  Schema comparison and individual grants are checked by [contracts.py](tests/contracts.py).
- Page IDs are local to a connection. Extras indices may have holes. Frames use
  the attached target's frame tree. Out-of-process iframes may be absent. Snapshot
  UIDs expire with document changes. Snapshots cap output at 1,500 nodes.
- Text is lightweight Markdown or plain text. Passwords and form values are
  excluded on a best-effort basis. Queries return a limited field set. Reader
  content uses an article or main element. URL waits inspect sanitized URLs.
  Network idle covers events observed after attachment.
- Input supports standard fields and common keys. Field filling rejects password
  inputs. The AI cursor uses a temporary, non-interactive overlay in the main viewport.
  Only cursor commands move the marker. The optional activity indicator
  uses a non-interactive page border and badge. An optional Chromium extension
  adds a native tab group label while preserving the website title. It expires
  independently in each tab after 60 idle seconds.
- File paths resolve directly under a configured directory. Outputs must be
  new files. Storage state uses a private JSON format with origin, local and
  session maps, and host cookies visible at the current URL. Import merges
  entries. Domain-wide and partitioned cookies are excluded. State, arbitrary
  inline functions, logpoints, heaps and screencasts require disposable contexts.
- Request interception only matches the granted origin. Custom headers must
  start with `X-`. Download tracking starts on the first list call. Network
  and console inspection retain 256 summaries per tab, omit bodies, headers
  and stack traces, and do not support preserved navigation history.
- CSS returns computed values only. Emulation uses preset throttling and
  viewport metrics. Use the separate header tool. Navigation init scripts,
  script files and argument binding are disabled. Logpoints take exact URLs.
  DevTools panel operations require experimental browser support. Element
  and request reveals are unavailable.
- The trace file is JSON containing up to 20,000 metadata events. Traces may
  include browser-wide timing information. Heaps are limited to 32 MiB.
  Recordings require an explicit MP4 filename and an optional FFmpeg executable.
  They encode viewport updates at an estimated constant frame rate for up to
  600 frames, 24 MiB of input or 60 seconds. Navigation discards the capture.

## Five unavailable DevTools operations

| Operations | Missing integration |
|---|---|
| `get_devtools_comments`, `resolve_devtools_comment` | The tested CDP interface exposes no comment thread API. A compatible DevTools frontend integration is needed. |
| `lighthouse_audit` | A real Lighthouse engine and its report format are required. No engine ships with this binary. |
| `performance_analyze_custom_track`, `performance_analyze_insight` | DevTools trace processing, custom track definitions and insight-set identifiers are unavailable in metadata-only traces. |

## Firefox

Firefox uses WebDriver BiDi. The server supports top-level HTTP(S) tabs and
exposes `list_pages`, `select_page`, `get_page_text`, `query_elements`,
`extract_reader_content`, `browser_batch`, `browser_pause`, and `browser_resume`.
The `mutate` grant adds `scroll`, `set_ai_indicator`, `move_cursor`, and `cursor_click`. Identify tabs
by URL because the context list omits titles. Use a CSS selector or viewport
coordinates for pointer actions. The AI cursor hides after six idle seconds. Other tools require
a Chromium-based browser. If Firefox starts after the server, restart the server
to refresh discovery.
