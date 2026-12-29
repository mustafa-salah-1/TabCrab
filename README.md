# Brave Browser MCP for Rust

Private development tree for M0 and M1. The Rust build and live acceptance
tests are pending. No binary or lockfile has been verified. Keep the previous
servers and their client configurations available.

## Baseline

The separate owner-only directory `../private-baseline/` holds the original
Extras 1.0.0 project, tests, skill, license, dependencies and the installed
DevTools 1.17.0 package under `devtools/`. Keep it outside Git. On the
migration machine run the following from this repository.

```bash
(cd ../private-baseline && sha256sum -c SHA256SUMS && node test/stdio.test.js)
python3 tests/contracts.py --baseline
```

The contract test checks hashes, the [60-row ledger](COMPATIBILITY.md) and
both original stdio tool lists. Without flags it needs only Python 3.10+.
See [measurement procedure](benches/README.md) for the controlled comparison.

## Build and acceptance

Use stable Rust with rustfmt and Clippy. The first Cargo build needs registry
access. Run in a clean checkout with the sibling backup for baseline tests.
The optional DOM check needs Node with jsdom 31 on its module path.

```bash
cargo fmt
scripts/check.sh
node tests/read.cjs
export BRAVE_BIN=/absolute/path/to/native/brave
python3 tests/baseline.py
python3 tests/live.py
```

Both live harnesses launch their own disposable browser against two local
fixture origins. They need loopback sockets and a native executable that can
access the temporary profile. They ignore any inherited BRAVE_CDP_URL.
The baseline harness performs a fixture download, opens and closes a fixture
tab and saves only fixed observations to ignored artifacts/baseline.json.
Check that file before treating the baseline as reproduced. A successful ping
after cancellation only establishes responsiveness. Verify termination of
pending work independently. The Rust harness uses one stdio process across a
browser restart and checks that EOF leaves the second browser running.
Real Brave permission prompts require a separate interactive test.

After verification commit Cargo.lock and formatting changes. With authenticated
GitHub CLI and a clean tree, `scripts/private-repo.sh` creates the private
repository specified in PLAN.md, checks visibility and origin, then pushes main.
It stops for an existing repository. No release or public sharing is intended.

## Trying the read-only server

Build with `cargo build --release --locked` after the lockfile exists. Put
`target/release/brave-browser-mcp` on PATH. In an isolated Brave profile
enable remote debugging at `brave://inspect/#remote-debugging`. Register
the command in an MCP client and approve Brave's connection prompt.

```json
{"mcpServers":{"brave-browser":{"command":"brave-browser-mcp","args":[]}}}
```

Discovery uses BRAVE_CDP_URL (local ws browser endpoint with an explicit port),
then --userDataDir PATH, then BRAVE_USER_DATA_DIR, then platform defaults.
Pass the user data root containing DevToolsActivePort. Automatic discovery tries
Linux native, Flatpak and Snap locations, or macOS Application Support or
Windows LocalAppData. Specify a root on machines with multiple active profiles.
Direct endpoints can change on restart. Update the environment and restart
the client in that case. Never share debugging endpoints.

Call `list_pages`, then `get_page_text` with the displayed zero-based
`pageIndex` and optional `selector`, `format` (markdown or text) and
`maxLength` (default 20000 UTF-16 units). Refresh the list after a disconnect
or tab change. Page IDs are separate from indices. The first readable tab
is the default, regardless of foreground focus.

## Intentional limits

- Only those two tools are registered. Update client allowlists for the new
  brave-browser prefix and those names only. To roll back, remove this entry
  and restore the old brave-devtools and brave-extras entries.
- HTTP(S) main frames only. Blocked targets leave gaps in indices. Target order
  can differ from Puppeteer. Listed indices pin tab identities until refreshed.
  No browser mutations, script input, file tools, network changes, session
  exports, download tracking or overlays. The embedded read function runs
  in an isolated world with arguments passed as data.
- The narrow CDP adapter serializes calls and retains one socket per client.
  It drops the socket on cancellation or protocol failure. Only target listing
  retries a lost connection. Typed library comparison, cross-origin attachment,
  interception, download behavior and interactive reconnect remain unverified.
- Selectors are limited to 4096 bytes. Output is capped at 100000 UTF-16 units,
  traversal at 50000 nodes and 2 million text units, targets at 128, CDP messages
  at 4 MiB and calls at 15 seconds. Errors omit private details. Markdown and
  whitespace can differ from Extras. URL metadata and generated links omit
  credentials, query strings and fragments. Form controls and editable text
  are excluded. Header redaction is best effort. Visible content and paths
  may still contain sensitive data or malicious instructions. Use only
  isolated profiles and trusted clients.
