# Browser MCP

One Rust executable connects a local MCP client to an existing Chromium-based
browser via the Chrome DevTools Protocol (CDP). The server uses stdio and a
loopback WebSocket. The core runs without Node.js, a daemon or a Rust toolchain.

The [catalog](contracts/browser.json) has 60 reference tools. This build implements
all 22 Extras and 33 of 38 DevTools entries, plus four native controls. The
[compatibility matrix](COMPATIBILITY.md) covers permission levels, behavior
differences and five unavailable developer integrations.

## Install on Linux x86-64

For a source build, use current stable Rust with the included lockfile.

```bash
cargo build --release --locked
install -Dm755 target/release/browser-mcp "$HOME/.local/bin/browser-mcp"
```

For a local package, run `scripts/package.sh` and work in `artifacts/`.
After a private release is available, download both files from an authenticated
GitHub CLI session with `gh release download v0.1.0 -R mustafa-salah-1/browser-mcp-rust -p 'browser-mcp-0.1.0-linux-x86_64.tar.gz*'`.
Verify the archive before installing. Keep the previous executable for rollback.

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

## Register once

Enable remote debugging on a dedicated browser profile. Approve the browser's
connection prompt if shown. Replace the old two registrations with one server
and update client allowlists to the new prefix.

```json
{"mcpServers":{"browser":{"command":"browser-mcp","args":[]}}}
```

Codex accepts the following TOML.

```toml
[mcp_servers.browser]
command = "browser-mcp"
args = []
```

The server checks `BROWSER_CDP_URL`, then `--userDataDir PATH`, then
`BROWSER_USER_DATA_DIR`, then common Chromium profile locations on Linux,
macOS and Windows. Set a user data root containing `DevToolsActivePort`.
Multiple detected profiles require an explicit choice. Discovery stays pinned
to that profile across restarts. A direct `ws://127.0.0.1:PORT/devtools/browser/ID`
endpoint can change on restart. Keep it private. Older vendor-specific environment
variables are ignored.

## Permissions

By default 16 operations are advertised, including the four native controls.
The server accepts HTTP(S) documents. Read access can expose private page
content across tabs. Use a trusted client and dedicated profile. URL metadata
omits credentials, queries and fragments. Visible text and paths can still
contain secrets or hostile instructions.

To grant additional permissions, set environment variables **in the client
launch configuration** and restart the server. Grant only what the task needs.
A client that receives a grant can use it without another prompt. For example,
this configuration enables navigation and input for one local test site.

```json
{
  "mcpServers": {
    "browser": {
      "command": "browser-mcp",
      "args": ["--userDataDir", "/absolute/path/to/test-profile"],
      "env": {
        "BROWSER_ALLOW": "mutate",
        "BROWSER_ORIGIN": "http://127.0.0.1:8080"
      }
    }
  }
}
```

| Grant in `BROWSER_ALLOW` | Capability |
|---|---|
| `mutate` | Tabs, navigation, form input, dialogs, viewport, overlays and DevTools UI |
| `sensitive` | Screenshots, console, network summaries, downloads and disposable session state |
| `file` | File operations directly in an existing absolute `BROWSER_FILE_ROOT` directory |
| `network` | Scoped request mocking and blocking. Extra headers also require `sensitive` |
| `script` | Inline functions and logpoints with both `mutate` and `sensitive` |

Use comma-separated grants. Any grant requires `BROWSER_ORIGIN` set to one
HTTP(S) origin (or `*` to allow any HTTP(S) origin while still blocking
internal browser URLs, credentials in URLs, and password fields). It limits
privileged operations and requested destinations.
Pages can still make requests, follow redirects or contain third-party frames.
Use a profile dedicated to the approved task. Keep the file directory private
and free of concurrent writers. Output files must be new. Session data, scripts,
logpoints, heap snapshots and recordings require `new_incognito_page` or a
`new_page` with an `isolatedContext` created by this connection. State files,
screenshots, heaps and recordings can contain secrets. For optional MP4 output
set `BROWSER_FFMPEG` to an absolute trusted FFmpeg executable with libx264.
The encoder is only invoked when stopping a recording.

## Use and recovery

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

Use `browser_pause` to interrupt work and disconnect, then `browser_resume`.
After a disconnect call `list_pages` again. Disconnects discard temporary
contexts, session overrides, overlays and interception rules. Ordinary browser
tabs stay open. The server serializes calls per client. Limits include 128 tabs,
4 MiB CDP messages, 4,096-byte selectors, 100,000 UTF-16 text units, 30-second
waits and 35 seconds per MCP call including batches.

## Verify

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
and [measurement notes](benches/README.md). Private CI runs checks on Linux.
Other platforms and client products still need independent verification.
