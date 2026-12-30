<h1 align="center">Browser MCP</h1>

<p align="center"><em>You open the tab. Your assistant takes it from there.</em></p>

<p align="center">
  <img src="https://img.shields.io/badge/server-Rust-cc5427?style=flat-square" alt="Rust server">
  <img src="https://img.shields.io/badge/MCP-stdio-223044?style=flat-square" alt="MCP over stdio">
  <a href="COMPATIBILITY.md"><img src="https://img.shields.io/badge/browser-CDP%20%2B%20BiDi-223044?style=flat-square" alt="CDP and WebDriver BiDi"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-ISC-223044?style=flat-square" alt="ISC license"></a>
</p>

<p align="center">
  <a href="#quick-start">Quick start</a> ·
  <a href="#why-rust">Why Rust?</a> ·
  <a href="#permissions">Permissions</a> ·
  <a href="#tool-guide">Tool guide</a> ·
  <a href="#troubleshooting">Troubleshooting</a> ·
  <a href="COMPATIBILITY.md">Compatibility</a>
</p>

Browser MCP connects Codex, Claude Code, and other Model Context Protocol (MCP)
clients to a browser you already have open with debugging enabled. It supports
Chrome, Brave, Edge, and other Chromium browsers through CDP. Firefox has
[limited support](COMPATIBILITY.md#firefox) through WebDriver BiDi.

<p align="center">
  <a href="benches/README.md"><img src="assets/benchmark.svg" width="880" alt="One Rust server vs two Node.js servers for one client. Idle RSS was 35.6 vs 255.7 MiB. Median time for 80 calls was 257.4 vs 406.1 ms."></a>
  <br>
  <strong>86% less idle memory · 37% less time for 80 calls</strong><br>
  <sub>One Rust server compared with the original two Node.js servers on a local test page.
  <a href="benches/README.md">See the measurements</a></sub>
</p>

| Try asking your assistant | Access needed |
| --- | --- |
| “Summarize the article in my documentation tab and list the links it mentions.” | Default |
| “Find the Submit button and tell me its computed font size and color.” | Default |
| “Fill in the test form, submit it, and wait for the confirmation.” | `mutate` |
| “Take a screenshot of the dashboard.” | `sensitive` |

> [!IMPORTANT]
> **Use a dedicated browser profile.** Even with default permissions, your
> assistant can read content across open web tabs. Your MCP client may send
> that content to its model provider. Keep personal accounts out of this profile.

## Quick start

These steps target **Linux x86-64**. You need Git, stable Rust with Cargo,
a Chromium-based browser, and an MCP client. The examples use Google Chrome.

### 1. Build and install

```bash
git clone https://github.com/mustafa-salah-1/browser-mcp-rust.git
cd browser-mcp-rust
cargo build --release --locked
install -Dm755 target/release/browser-mcp "$HOME/.local/bin/browser-mcp"
printf 'Executable  %s\nProfile     %s\n' "$HOME/.local/bin/browser-mcp" "$HOME/.local/share/browser-mcp/profile"
```

Save the two paths printed above for step 3. If you already have a packaged
build, follow [Install from an archive](#install-from-an-archive) instead.

### 2. Open a dedicated browser window

```bash
google-chrome --user-data-dir="$HOME/.local/share/browser-mcp/profile" \
  --remote-debugging-port=0 https://example.com
```

Replace `google-chrome` with your browser executable if needed. Keep this window
open. Chrome picks a free debugging port and writes the connection details to
`DevToolsActivePort` in the profile directory. Keep that file private.

### 3. Connect your assistant

Choose **one** configuration. Replace both paths with the absolute paths from
step 1. Your client starts `browser-mcp` for you.

**Codex** — add this section to `~/.codex/config.toml`.

```toml
[mcp_servers.browser]
command = "/home/you/.local/bin/browser-mcp"
args = ["--userDataDir", "/home/you/.local/share/browser-mcp/profile"]
```

**Clients using JSON** — merge the `browser` entry into your existing
`mcpServers` object.

```json
{
  "mcpServers": {
    "browser": {
      "command": "/home/you/.local/bin/browser-mcp",
      "args": ["--userDataDir", "/home/you/.local/share/browser-mcp/profile"]
    }
  }
}
```

### 4. Try your first request

Restart your MCP client, then ask it to use the browser tools.

> Find example.com in my open tabs. Tell me its title and summarize the page in one sentence.

Expect the title **Example Domain** and a short explanation that the domain is
for documentation examples. Approve the browser connection if prompted.
This uses `list_pages` and `get_page_text` and needs no extra permissions.

## Why Rust?

Your MCP client starts one local executable and talks to it over standard input
and output. Once built, Browser MCP runs without a Rust toolchain, Node.js,
Python, a browser extension, or a separate background service.

| | Rust (Browser MCP) | JavaScript (Node.js) | Python |
| --- | --- | --- | --- |
| Typical launch | Run the compiled binary | Run a script with Node.js | Run a script with a Python interpreter |
| Dependencies | Cargo builds them into the executable | A package manager such as npm installs them | A tool such as pip installs them, often in a virtual environment |
| Editing the server | Compile and restart | Edit and restart | Edit and restart |
| Type checks | The compiler checks types and ownership before launch | Plain JavaScript checks types at runtime. TypeScript adds static checks | Type hints support optional static checks |

The trade-off is portability. Browser MCP needs a build for each target platform.
JavaScript and Python source can often move between machines that have a
compatible runtime and dependencies.

### What we measured

With one client, both implementations completed all 30 timed trials. Each trial
repeated four calls 20 times to list tabs, read two parts of a page, and check
the error for a missing selector. The chart uses the median trial time and
average server memory over 60 idle seconds. It excludes browser memory.

The Node.js setup ran two servers and returned differently formatted results.
Those differences also affect the numbers. **Python was not benchmarked.**
The [benchmark notes](benches/README.md) include startup, three-client runs,
and the effect of batching calls.

## Choosing a browser

To reuse a running browser, omit `--userDataDir` and set `args = []`. With no
profile or endpoint configured, Browser MCP checks reachable debugging profiles
in this order and keeps the selected profile for the server session.

**Chrome → Brave → Edge → Firefox → Chromium → Vivaldi**

To choose one browser, set `args = ["--browser", "brave"]` in TOML or
`"args": ["--browser", "brave"]` in JSON. Use lowercase browser names.
The same names work in `BROWSER_NAME`. Remove old profile and endpoint overrides
when switching. Restart the MCP server to change browsers. The server connects
to an existing debugging session. It never launches or closes your browser.

Firefox needs WebDriver BiDi enabled. On Linux, start a dedicated profile with
`firefox --profile /absolute/path/to/existing-profile --remote-debugging-port 0`.
For custom paths, pass both `--browser firefox` and `--userDataDir PATH`.
See [Firefox support](COMPATIBILITY.md#firefox) for available tools.

## Permissions

On Chromium-based browsers the default configuration exposes **16 tools** for reading pages, waiting for
changes, and managing the connection. To let your assistant click or type,
grant `mutate` for a single test site. The example below assumes your app is
running at `http://127.0.0.1:8080`.

**Codex** — add this section below the server configuration.

```toml
[mcp_servers.browser.env]
BROWSER_ALLOW = "mutate"
BROWSER_ORIGIN = "http://127.0.0.1:8080"
```

**JSON clients** — add the following `env` property alongside `command` and `args`.

```json
{
  "env": {
    "BROWSER_ALLOW": "mutate",
    "BROWSER_ORIGIN": "http://127.0.0.1:8080"
  }
}
```

Restart the client after changing permissions. A client can use granted tools
without another prompt. Remove the grants and restart when the task is done.

| Grant in `BROWSER_ALLOW` | Capability |
|---|---|
| `mutate` | Tabs, navigation, form input, dialogs, viewport, overlays and DevTools UI |
| `sensitive` | Screenshots, console, network summaries, downloads and disposable session state |
| `file` | File operations directly in an existing absolute `BROWSER_FILE_ROOT` directory |
| `network` | Scoped request mocking and blocking. Extra headers also require `sensitive` |
| `script` | Inline functions and logpoints with both `mutate` and `sensitive` |

Separate multiple grants with commas. Every grant requires `BROWSER_ORIGIN`.
Use the scheme, host, and port of your test site without a path. The origin
limits privileged actions and requested destinations. It does **not** restrict
ordinary reads to that site or prevent redirects, third-party frames, or requests
made by the page. Setting `BROWSER_ORIGIN="*"` allows any HTTP(S) origin.

<details>
<summary>Handling sensitive data, files, and recordings</summary>

URL metadata omits credentials, queries, and fragments. Visible text and paths
can still contain secrets or misleading instructions. Treat page content as
untrusted input.

Keep the file directory private and free of concurrent writers.
Output files must be new. Session data, scripts,
logpoints, heap snapshots and recordings require `new_incognito_page` or a
`new_page` with an `isolatedContext` created by this connection. State files,
screenshots, heaps and recordings can contain secrets. For optional MP4 output
set `BROWSER_FFMPEG` to an absolute trusted FFmpeg executable with libx264.
The encoder is only invoked when stopping a recording.

</details>

### One approval per MCP session on Linux

Set `BROWSER_CONSENT=session` in the server environment to show a local
**Allow / Deny** dialog on the first browser operation. This requires
`/usr/bin/zenity` and a graphical desktop. The server remembers either decision
until the MCP process exits. Closing the dialog, timing out, or failing to
launch it blocks access. Restart the server to reconsider. Browser connection
prompts and client approvals are separate.

Allow enables the configured grants on supported tools. For full access in a
trusted, disposable test profile, the following example uses a private existing
file directory and optional FFmpeg. Replace both paths with your own.
The wildcard permits privileged actions on **every HTTP(S) site** in the profile.

```toml
[mcp_servers.browser.env]
BROWSER_CONSENT = "session"
BROWSER_ALLOW = "mutate,sensitive,network,script,file"
BROWSER_ORIGIN = "*"
BROWSER_FILE_ROOT = "/absolute/path/to/private-directory"
BROWSER_FFMPEG = "/usr/bin/ffmpeg"
```

Without `BROWSER_CONSENT`, configured grants take effect immediately.
Isolated context and file restrictions still apply after approval.

### Rely on a browser’s own connection prompt

When a trusted Chromium profile already asks for permission on each debugging
connection, you can suppress the extra Linux dialog for **only that profile**.
Keep `BROWSER_CONSENT = "session"` and set `BROWSER_NATIVE_PROMPT_PROFILE` to
the exact absolute user data directory containing `DevToolsActivePort`. Choose
the profile explicitly with `--userDataDir` or let discovery pin it at startup.
Direct WebSocket endpoints, Firefox and other profiles keep the session dialog.

This setting preauthorizes the configured grants for the matching profile.
The server cannot tell whether a browser will prompt. Only use it with a
trusted client and a browser that requires approval. A browser started with an
unattended debugging port may allow immediate access. Remove the setting and
restart the MCP client to restore the extra prompt.

Keep the MCP client running. Calls reuse one connection. A new connection
can require another approval after a restart, cancellation, pause or disconnect.
No browser approval is stored or replayed. If the browser declines a connection
or times out, the server does not retry that handshake automatically.

## Tool guide

On Chromium-based browsers, Browser MCP implements 55 of the 60 tools in the [reference catalog](contracts/browser.json)
and adds `browser_batch`, `snapshot_changes`, `browser_pause`, and `browser_resume`.
The [compatibility matrix](COMPATIBILITY.md) lists the grants each tool needs
and the five remaining gaps in Lighthouse, DevTools comments, and trace analysis.

1. Call `list_pages`. DevTools uses the stable numeric `id` as `pageId`.
   Extras uses `pageIndex` or the default from `select_page`. Blocked tabs
   leave index gaps. Selection changes focus only with `bringToFront: true`.
2. Read with `get_page_text`, `extract_reader_content` and `query_elements`.
   Choose a frame with `list_frames` and `select_frame`. Reset with
   `nameOrUrl: "main"`. For element actions take a fresh `take_snapshot`.
   Use `snapshot_changes` to compare subsequent accessibility trees.
3. Use `wait_for` for text and `wait_for_condition` for URL, selector or network
   idle. `browser_shields_check` reports resource timing observations only.
4. `browser_batch` accepts up to 12 ordered steps. The same grant checks apply
   to each step. Tool errors include completed steps and a zero-based failure
   index. Cancellation and timeouts can interrupt a call without a result.
   Side effects persist. Verify the page before retrying writes.

```json
{"steps":[{"name":"list_pages"},{"name":"get_page_text","arguments":{"selector":"main","maxLength":2000}}]}
```

### Smooth scrolling and pointer movement

Use a single `scroll` call for the whole distance, for example
`{"direction":"down","amount":800}`. The browser animates the scroll and returns
the final position. Use `move_cursor` to hover or `cursor_click` to move and
click in one call. If the target moves before the click, inspect the page again.
Hidden pages and users who prefer reduced motion get immediate movement.

The violet AI pointer moves only on `move_cursor` and `cursor_click`. Your mouse
remains independent. A ripple marks each click. The overlay ignores clicks,
stays out of page text, and disappears after six idle seconds. Use
`set_ai_indicator` with `visible: false` to hide the pointer and tab marker.

### Mark tabs as you work

Set `BROWSER_TAB_MARKERS = "1"` in the server environment alongside the
`mutate` grant. Each page you work on gets a temporary violet border and
an **AI working now** badge. This includes reads inside the granted origin.
Listing tabs leaves them unchanged. Website titles stay intact.

**Optional native tab labels for Brave, Chrome and Edge**

1. Keep the [extension folder](extension/) in a permanent location.
2. Open `brave://extensions`, `chrome://extensions` or `edge://extensions`.
3. Enable **Developer mode**, click **Load unpacked**, and select the folder
   containing `manifest.json`. Refresh any tabs that were already open.

The extension uses a purple, single-tab group named **AI working now** beside
each marked tab. Pinned tabs and existing groups keep their current layout.
The extension watches for a marker on HTTP(S) pages and sends a boolean to
its local worker. A website can imitate this visual cue. It never grants access.
No titles, URLs or page content are sent to a remote service.

Markers expire after 60 idle seconds, subject to browser timer throttling.
Use `set_ai_indicator` with `visible: false` for immediate removal. Renaming,
recoloring or adding another tab to an AI group keeps it as a user group.
Firefox and browsers without the extension retain the in-page badge.

## Troubleshooting

| What you see | What to check |
| --- | --- |
| The client cannot start the server | Use the full executable path printed in step 1. |
| `No reachable browser profile` | Start the browser with both flags from step 2. Point `--userDataDir` at the directory containing the file, one level above `Default`. |
| Wrong profile selected | Set `--userDataDir` explicitly and check for a conflicting `BROWSER_CDP_URL`. |
| A tab is missing | Open an HTTP or HTTPS page. Internal browser pages are excluded. |
| A tool is missing | Check the [permission requirements](COMPATIBILITY.md) and restart the client after editing its configuration. |
| A page or element reference stopped working | Run `list_pages` again and take a fresh `take_snapshot` before interacting. |

<details>
<summary>Connection settings, recovery, and limits</summary>

The server checks `BROWSER_CDP_URL`, then `--userDataDir PATH`, then
`BROWSER_USER_DATA_DIR`, then common Chromium profile locations on Linux,
macOS and Windows. Set a user data root containing `DevToolsActivePort`.
Discovery stays pinned
to that profile across restarts. A direct `ws://127.0.0.1:PORT/devtools/browser/ID`
endpoint can change on restart. Keep it private. Older vendor-specific environment
variables are ignored.

Use `browser_pause` to interrupt work and disconnect, then `browser_resume`.
After a disconnect call `list_pages` again. Disconnects discard temporary
contexts, session overrides and interception rules. The cursor expires on its idle timer. Ordinary browser
tabs stay open. The server serializes calls per client. Limits include 128 tabs,
4 MiB CDP messages, 4,096-byte selectors, 100,000 UTF-16 text units, 30-second
waits and 35 seconds per MCP call including batches.

</details>

## Install from an archive

If you have the Linux x86-64 archive and matching `.sha256` file, run these
commands in their directory. Adjust the version to match your package.

```bash
set -e
name=browser-mcp-0.1.0-linux-x86_64
sha256sum -c "$name.tar.gz.sha256"
tar -xzf "$name.tar.gz"
bin="$HOME/.local/bin"
mkdir -p "$bin"
if test -f "$bin/browser-mcp"; then
  cp "$bin/browser-mcp" "$bin/browser-mcp.previous"
fi
install -m755 "$name/browser-mcp" "$bin/browser-mcp.new"
mv -f "$bin/browser-mcp.new" "$bin/browser-mcp"
```

Put `$HOME/.local/bin` on PATH or register the absolute executable path.
For rollback, stop the MCP client, run
`mv "$HOME/.local/bin/browser-mcp.previous" "$HOME/.local/bin/browser-mcp"`
and restart the client. Keep the bundled third-party notices with the executable.

Continue with [step 2](#2-open-a-dedicated-browser-window).

## Development

Run `scripts/check.sh` with Rust stable, Clippy, rustfmt and Python 3.11+.
Set `BROWSER_BIN` to a native Chromium-based browser executable to include
the disposable loopback workflow. Use Python 3.12+ and Podman for the clean
package check. No test needs a personal browsing profile.

```bash
export BROWSER_BIN=/absolute/path/to/chrome
scripts/check.sh
scripts/package.sh
python3 tests/clients.py
python3 tests/firefox.py
PREVIOUS_BIN=/absolute/path/to/earlier/browser-mcp python3 tests/package.py
```

The clean package test uses a locally available `registry.fedoraproject.org/fedora-minimal:45`
image. The client checks use installed Codex and Claude Code executables with
temporary configuration directories. See the [agent skill](skills/browser/SKILL.md)
and [measurement notes](benches/README.md). The test suite targets Linux x86-64.
Other platforms and client products still need independent verification.

## License

[ISC](LICENSE) © 2026 mustafa-salah-1
