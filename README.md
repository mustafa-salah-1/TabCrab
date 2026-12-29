# Browser MCP

**Let your AI assistant read and interact with the browser you already have open.**

Browser MCP is a small Rust server for the Model Context Protocol (MCP). It connects
tools like Codex and Claude Code to a running Chromium-based browser. Open a page
yourself, then ask your assistant to summarize it, inspect a layout, or test a form.

[Quick start](#quick-start) · [Permissions](#permissions) · [Tool guide](#tool-guide) · [Troubleshooting](#troubleshooting) · [Compatibility](COMPATIBILITY.md)

| Try asking your assistant | Access needed |
| --- | --- |
| “Summarize the article in my documentation tab and list the links it mentions.” | Default |
| “Find the Submit button and tell me its computed font size and color.” | Default |
| “Fill in the test form, submit it, and wait for the confirmation.” | `mutate` |
| “Take a screenshot of the dashboard.” | `sensitive` |

Your MCP client starts one executable and talks to it over standard input and
output. The server connects to the browser on the same machine using the Chrome
DevTools Protocol (CDP). Once built, it runs without Node.js, Rust, a browser
extension, or a background service.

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

## Permissions

The default configuration exposes **16 tools** for reading pages, waiting for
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

## Tool guide

Browser MCP implements 55 of the 60 tools in the [reference catalog](contracts/browser.json)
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

## Troubleshooting

| What you see | What to check |
| --- | --- |
| The client cannot start the server | Use the full executable path printed in step 1. |
| `No valid DevToolsActivePort` | Start the browser with both flags from step 2. Point `--userDataDir` at the directory containing the file, one level above `Default`. |
| Multiple profiles found | Set `--userDataDir` explicitly and check for a conflicting `BROWSER_CDP_URL`. |
| A tab is missing | Open an HTTP or HTTPS page. Internal browser pages are excluded. |
| A tool is missing | Check the [permission requirements](COMPATIBILITY.md) and restart the client after editing its configuration. |
| A page or element reference stopped working | Run `list_pages` again and take a fresh `take_snapshot` before interacting. |

<details>
<summary>Connection settings, recovery, and limits</summary>

The server checks `BROWSER_CDP_URL`, then `--userDataDir PATH`, then
`BROWSER_USER_DATA_DIR`, then common Chromium profile locations on Linux,
macOS and Windows. Set a user data root containing `DevToolsActivePort`.
Multiple detected profiles require an explicit choice. Discovery stays pinned
to that profile across restarts. A direct `ws://127.0.0.1:PORT/devtools/browser/ID`
endpoint can change on restart. Keep it private. Older vendor-specific environment
variables are ignored.

Use `browser_pause` to interrupt work and disconnect, then `browser_resume`.
After a disconnect call `list_pages` again. Disconnects discard temporary
contexts, session overrides, overlays and interception rules. Ordinary browser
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
PREVIOUS_BIN=/absolute/path/to/earlier/browser-mcp python3 tests/package.py
```

The clean package test uses a locally available `registry.fedoraproject.org/fedora-minimal:45`
image. The client checks use installed Codex and Claude Code executables with
temporary configuration directories. See the [agent skill](skills/browser/SKILL.md)
and [measurement notes](benches/README.md). The test suite targets Linux x86-64.
Other platforms and client products still need independent verification.

## License

[ISC](LICENSE) © 2026 mustafa-salah-1
