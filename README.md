<h1 align="center"><img src="assets/tabcrab.png" width="220" alt="TabCrab"></h1>

<p align="center"><em>You open the tab. Your assistant takes it from there.</em></p>

<p align="center">
  <img src="https://img.shields.io/badge/server-Rust-cc5427?style=flat-square" alt="Rust server">
  <img src="https://img.shields.io/badge/MCP-stdio-223044?style=flat-square" alt="MCP over stdio">
  <a href="COMPATIBILITY.md"><img src="https://img.shields.io/badge/browser-CDP%20%2B%20BiDi-223044?style=flat-square" alt="CDP and WebDriver BiDi"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-ISC-223044?style=flat-square" alt="ISC license"></a>
</p>

<p align="center">
  <a href="#benchmarks">Benchmarks</a> ·
  <a href="#demo">Demo</a> ·
  <a href="#quick-start">Quick start</a> ·
  <a href="#platforms">Platforms</a> ·
  <a href="#permissions">Permissions</a> ·
  <a href="#guide">Guide</a> ·
  <a href="#troubleshooting">Troubleshooting</a>
</p>

TabCrab connects AI agents to your open browser through the Model Context Protocol (MCP).
Read pages, inspect layouts, or grant access to test a form.

## Benchmarks

With one client, TabCrab used **86% less idle memory** and took **37% less time**
for 80 calls than the original pair of Node.js servers.

![One client. Rust vs Node.js, idle RSS 35.6 vs 255.7 MiB and median time for 80 calls 257.4 vs 406.1 ms.](assets/benchmark.svg)

![Three clients. Rust vs Node.js, idle RSS 107.2 vs 768.1 MiB and median time for 240 calls 272.9 vs 813.0 ms.](assets/three-clients.svg)

[Local Chrome test](benches/README.md) · Linux x86-64 · 60 seconds idle · 30 timed trials · browser memory excluded.
The servers differ in process count and output format. Python was not benchmarked.

<details>
<summary>Why Rust? Compare JavaScript, Python, and Rust</summary>

Your MCP client starts one local executable and talks to it over standard input
and output. Once built, TabCrab runs without a Rust toolchain, Node.js,
Python, a browser extension, or a separate background service.

| | Rust (TabCrab) | JavaScript (Node.js) | Python |
| --- | --- | --- | --- |
| Typical launch | Run the compiled binary | Run a script with Node.js | Run a script with a Python interpreter |
| Dependencies | Cargo builds them into the executable | A package manager such as npm installs them | A tool such as pip installs them, often in a virtual environment |
| Editing the server | Compile and restart | Edit and restart | Edit and restart |
| Type checks | The compiler checks types and ownership before launch | Plain JavaScript checks types at runtime. TypeScript adds static checks | Type hints support optional static checks |

The trade-off is portability. TabCrab needs a build for each target platform.
JavaScript and Python source can often move between machines that have a
compatible runtime and dependencies.

</details>

## Demo

Watch **AI working now** switch tabs. TabCrab books a workshop in **Tide Club**,
clears the label, then adds the event to **Weekly planner**. The
[optional extension](#mark-tabs-as-you-work) shows which tab the agent is using.

<p align="center">
  <a href="assets/tabcrab-tour.mp4"><img src="assets/tabcrab-demo.gif" width="880" alt="The AI working now label appears on Tide Club during booking, then on Weekly planner while TabCrab adds the event. Both tabs stay open."></a>
</p>

[Watch the full tour (MP4, 1:52)](assets/tabcrab-tour.mp4) · The browser demo
is followed by results from all 59 Chromium tools on disposable test pages.
The run used all optional permissions and FFmpeg. The default setup exposes 16 tools.

## Quick start

**Agent compatibility** — Your agent needs to launch a local MCP server over
`stdio` and call its tools. Agents that accept only a remote server URL cannot
connect directly. Setup menus and configuration formats vary by agent.

You’ll need Git, stable Rust with Cargo, and Chrome.

**1. Install TabCrab** in Bash, Zsh, or PowerShell.

```sh
git clone https://github.com/mustafa-salah-1/TabCrab.git
cd TabCrab
cargo install --path . --locked
echo "$HOME/.local/share/browser-mcp/profile"
```

**2. Add a local server** in your agent’s MCP settings. Copy the path printed
by the last command. If you already have a `browser` entry, edit it.

| Setting | Value |
| --- | --- |
| Name | `browser` |
| Transport | `stdio` |
| Command | `browser-mcp` |
| First argument | `--userDataDir` |
| Second argument | The full profile path you copied |

For file-based settings, see the [JSON and TOML examples](#manual-setup).

## Platforms

**3. Open Chrome** with the command for your platform. Keep that window open.

> [!IMPORTANT]
> Use this separate profile without personal accounts. Your assistant can read
> all open web tabs in it and may send their content to its model provider.

**Linux x86-64** · Tested

```bash
google-chrome --user-data-dir="$HOME/.local/share/browser-mcp/profile" --remote-debugging-port=0 https://example.com
```

**macOS** · Unverified

```sh
"/Applications/Google Chrome.app/Contents/MacOS/Google Chrome" --user-data-dir="$HOME/.local/share/browser-mcp/profile" --remote-debugging-port=0 https://example.com
```

**Windows PowerShell** · Unverified

```powershell
& "$env:ProgramFiles\Google\Chrome\Application\chrome.exe" "--user-data-dir=$HOME/.local/share/browser-mcp/profile" --remote-debugging-port=0 https://example.com
```

If Chrome is installed elsewhere, change only the executable path.

**4. Verify the connection** on any platform. Restart your agent, open a new chat, and ask it to check the page.

> Use the browser tools to find example.com in my tabs. What’s the page title?

Expect **Example Domain**. Next time, start at step 3.

## Permissions

| Ask your assistant | Access |
| --- | --- |
| Summarize this article and list its links. | Default |
| Fill in my test form and submit it. | `mutate` |
| Take a screenshot of the dashboard. | `sensitive` |

<details>
<summary>Enable actions for a test site</summary>

On Chromium-based browsers the default configuration exposes **16 tools** for reading pages, waiting for
changes, and managing the connection. To let your assistant click or type,
grant `mutate` for a single test site. The example below assumes your app is
running at `http://127.0.0.1:8080`.

Set these environment variables on the `browser` server. For agents using
`mcp_servers` in TOML, add this section.

```toml
[mcp_servers.browser.env]
BROWSER_ALLOW = "mutate"
BROWSER_ORIGIN = "http://127.0.0.1:8080"
```

For agents using JSON, add `env` alongside `command` and `args`.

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

</details>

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

<details>
<summary>Session approval and browser prompts (Linux)</summary>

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

</details>

## Guide

![The MCP client connects to TabCrab over stdio. TabCrab uses CDP for Chrome, Brave and Edge, and BiDi for limited Firefox support.](assets/architecture.svg)

### Manual setup

Replace `/path/to/profile` with the full path printed in step 1.
Use forward slashes in Windows paths, for example `C:/Users/Sam/.local/share/browser-mcp/profile`.
If the client cannot find `browser-mcp`, use the full executable path.

<details>
<summary>TOML and JSON configuration examples</summary>

For TOML configurations that use `mcp_servers`, add this section.

```toml
[mcp_servers.browser]
command = "browser-mcp"
args = ["--userDataDir", "/path/to/profile"]
```

For JSON configurations that use `mcpServers`, merge the `browser` entry into the existing object.

```json
{
  "mcpServers": {
    "browser": {
      "command": "browser-mcp",
      "args": ["--userDataDir", "/path/to/profile"]
    }
  }
}
```

</details>

<details>
<summary>Other browsers and automatic discovery</summary>

To reuse a running browser, omit `--userDataDir` and set `args = []`. With no
profile or endpoint configured, TabCrab checks reachable debugging profiles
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

</details>

<details>
<summary>Tools, frames, snapshots, and batches</summary>

On Chromium-based browsers, TabCrab implements 55 of the 60 tools in the [reference catalog](contracts/browser.json)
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

</details>

<details>
<summary>Pointer movement, tab markers, and the optional extension</summary>

### Smooth scrolling and pointer movement

Use a single `scroll` call for the whole distance, for example
`{"direction":"down","amount":800}`. The browser animates the scroll and returns
the final position. Use `move_cursor` to hover or `cursor_click` to move and
click in one call. If the target moves before the click, inspect the page again.
Hidden pages and users who prefer reduced motion get immediate movement.

On Chromium, ordinary `hover` and `click` actions on the main page also
scroll targets into view and move the coral pointer automatically.
Your mouse remains independent. A ripple marks each visible click. The overlay ignores clicks,
stays out of page text, and disappears after six idle seconds. Use
`set_ai_indicator` with `visible: false` to hide the in-page pointer and badge.

### Mark tabs as you work

With `mutate` enabled, each page you work on gets a temporary coral border and
an **AI working now** badge. This includes reads inside the granted origin.
Listing tabs leaves them unchanged. Website titles stay intact.
Set `BROWSER_TAB_MARKERS=0` to disable automatic badges and pointer movement
for ordinary clicks and hovers. Explicit cursor tools still work.

**Optional native tab labels for Brave, Chrome and Edge**

1. Keep the [extension folder](extension/) in a permanent location.
2. Open `brave://extensions`, `chrome://extensions` or `edge://extensions`.
3. Enable **Developer mode**, click **Load unpacked**, and select the folder
   containing `manifest.json`. Refresh any tabs that were already open.

The extension puts tabs used by the same MCP connection in one group per browser
window. For recognized MCP clients, the group shows **Codex**, **Claude**,
**Antigravity**, or **OpenCode**.
Other clients use the popup's fallback label, which defaults to **AI working now**.
When a client shares one connection across chats, it can send a stable chat ID
in `tools/call` request metadata as `_meta["tabcrab/chatId"]` to give each chat its
own group. TabCrab sends an opaque group identifier to the extension.
When two or more recognized clients have active tab groups, TabCrab colors
Codex blue, Claude orange, Antigravity purple, and OpenCode green. A single
active client uses the popup's default group color.
Set `BROWSER_AGENT_NAME` in the MCP server's environment to one of these four
names to override detection, such as when an MCP bridge reports its own name.
Pinned tabs and existing groups keep their current layout.

The extension watches for a marker on HTTP(S) pages and sends its activity and
recognized client label to its local worker. A website can imitate this visual
cue. It never grants access. No URLs or page content are sent to a remote service.

Activity expires after 60 idle seconds by default. The chat's group stays
available while its tabs are open, and the next action reuses it. Use the popup
to ungroup tabs or clear the groups. Renaming, recoloring or manually adding a tab
to a managed group keeps it as a user group.
Firefox and browsers without the extension retain the in-page badge.

</details>

<details>
<summary>Install or roll back a Linux x86-64 archive</summary>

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

Print your profile path with `echo "$HOME/.local/share/browser-mcp/profile"`,
then continue with step 2 in [Quick start](#quick-start).

</details>

<details>
<summary>Development and tests</summary>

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
image. The [client checks](tests/clients.py) use temporary configuration
directories and skip agents whose command-line tools are missing. See the [agent skill](skills/browser/SKILL.md)
and [measurement notes](benches/README.md). The test suite targets Linux x86-64.
Other platforms and client products still need independent verification.

</details>

## Troubleshooting

| What you see | What to check |
| --- | --- |
| The client cannot start the server | Check the executable path in [Manual setup](#manual-setup). |
| `No reachable browser profile` | Start the browser with both flags from [step 3](#platforms). Point `--userDataDir` at the directory containing the file, one level above `Default`. |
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

[Tool compatibility](COMPATIBILITY.md) · [ISC license](LICENSE) © 2026 mustafa-salah-1
