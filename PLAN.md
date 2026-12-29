# Browser MCP in Rust

Build one native executable that lets Claude Code, Codex, Antigravity, Cursor and other local MCP clients control an existing browser session over the Chrome DevTools Protocol (CDP). Start with a **private GitHub repository**. Keep source, CI logs, benchmarks and release artifacts private until the owner explicitly decides to publish.

## Verification status on Linux x86-64

Updated 2026-12-29. This file remains open until private distribution and outstanding client checks are complete.

| Milestone | Evidence |
|---|---|
| M0 | 60 original input schemas preserved. Private backup checked. [Sanitized observations](tests/baseline.json) reproduced with the original servers. |
| M1 | Locked Rust build, local MCP initialization, page listing, reads, redirects, restart, stale IDs and graceful EOF passed on two Chromium-based browsers (160 and 159). |
| M2 | [Disposable browser workflow](tests/workflow.py) passed multi-tab input, snapshot UIDs, frames, drag, dialog, upload, download and navigation checks. |
| M3 | All 22 Extras have handlers and live fixture coverage. [Behavior differences](COMPATIBILITY.md) include scope restrictions and reduced outputs. |
| M4 | 33 DevTools handlers exercised. Five missing integrations are recorded in the compatibility matrix. |
| M5 | Batch, snapshot changes, cached references and event-based waits exercised. [Local benchmark](benches/README.md) covers one and three clients. |
| M6 | Linux archive, checksum, notices, agent skill and private CI definition prepared. A Fedora Minimal installation and rollback to an earlier local build passed without Node.js or Cargo. Codex read the fixture across browser restarts. Claude Code connected. |

### Remaining release checks

- Create or verify the private GitHub destination, push the reviewed source, run private CI and verify the draft package before publishing privately.
- Test Cursor and Antigravity, interactive browser approvals, and additional operating systems and architectures on their actual platforms.
- Keep the five documented DevTools gaps visible. Do not announce full compatibility until a real implementation passes for each.

## 1. Preserve the migration baseline first

Before deleting the JavaScript folder, copy this plan and its adjacent `contracts/` directory outside it. Keep a separate private backup of the original code, license, skill and tests until migration is verified. The schema files alone cannot reconstruct tool behavior.

The [merged Browser contract](contracts/browser.json) contains all 60 tools. Each entry retains its original input schema and identifies its source. The source versions are DevTools 1.17.0 (38 tools) and Extras 1.0.0 (22 tools).

Both snapshots come from MCP initialization and `tools/list` without connecting to a real browser. They include names and advertised schemas, not runtime results. Other versions and flags may expose different tools.
- Before retiring the baseline, run both servers against a disposable browser profile and a local fixture website. Save sanitized examples of success, failure, side effects and cancellation. Include missing elements, redirects, nested frames, stale tabs, downloads and interrupted connections. Keep real browsing data out of fixtures.

Track each of the 60 tools in a compatibility matrix with its source, milestone, permissions, input differences, expected output, integration test and status. Start every row as unverified. Preserve existing names, argument defaults, result formats and error behavior where safe. Record intentional differences and migration instructions. Changing from two server names to one also changes client tool prefixes and allowlists.

## 2. Set up a new private project

The local project and Git history exist. Once GitHub authentication is available, check the account and destination `mustafa-salah-1/browser-mcp-rust`. Create a private repository if absent and verify its visibility before pushing. The private workflow runs checks on push and creates a draft from a manual dispatch on `main`. It never publishes automatically.

If the name is taken, stop and inspect the destination before pushing. Never import the old Git metadata, credentials, cookies, profile directories, screenshots or session exports. Retain applicable license notices for any reused material. Review third-party licenses before distribution.

## 3. Runtime and architecture

The user installs one platform-specific binary, enables remote debugging in a compatible browser, registers the binary once per client and approves any browser connection prompt. The client launches a stdio process as needed. A second client can start a second process. No daemon, Node.js or Rust toolchain is required for the core release.

Target configuration after installation, with the executable on PATH

```json
{
  "mcpServers": {
    "browser": {
      "command": "browser-mcp",
      "args": []
    }
  }
}
```

- **MCP** — use Rust stable, Tokio, rmcp, Serde and the embedded JSON Schemas. Verify compatible versions in the first build and commit Cargo.lock. Reserve stdout for JSON-RPC. Send sanitized diagnostics to stderr. Support cancellation and graceful EOF.
- **Browser connection** — prototype a typed CDP library against compatible browsers. Check target attachment, cross-origin frames, request interception and downloads. Use a narrow WebSocket CDP adapter if required. Keep protocol details behind a browser interface. Small scripts may execute inside pages without Node.js.
- **Discovery** — preserve priority of `BROWSER_CDP_URL`, then `--userDataDir PATH`, then `BROWSER_USER_DATA_DIR`, then automatic discovery. Read DevToolsActivePort from the user data root. Check Linux native, Flatpak and Snap, macOS Application Support and Windows LocalAppData. Check common Chromium-based browser paths. Require explicit selection for ambiguous profiles. Validate endpoints and default to loopback. Never print the debugging URL.
- **Session state** — track targets, frames, execution contexts, download events and document generations per client. Preserve Extras zero-based pageIndex separately from DevTools page IDs. Invalidate element references on navigation. Serialize mutations per tab, bound parallel work across tabs and avoid acting on a replacement tab after reconnect.
- **Lifecycle** — connect on first browser call. Reconnect with bounded backoff. Never replay an uncertain click, submission or write. On shutdown detach sessions and clean up owned overlays and interception rules. Leave the user's browser and existing tabs running.

Start with one crate. Add modules as features land.

```text
src/
  main.rs            CLI and stdio lifecycle
  config.rs          profile discovery and limits
  mcp.rs             tool registration, schemas and errors
  browser/           CDP transport, events, tabs, frames and references
  tools/             one module per capability group
  policy.rs          permissions, redaction and file boundaries
  browser/actions.rs cursor, activity indicators and page input
tests/               protocol, fixture website and browser integration tests
contracts/           reference schemas
benches/             reproducible workloads
skills/browser/SKILL.md
```

## 4. Delivery milestones

| Stage | Work | Exit test |
| --- | --- | --- |
| M0 — Baseline | Freeze schemas, safe fixtures, compatibility matrix and benchmark procedure. | All 60 names mapped. Old behavior reproducible from a private backup. |
| M1 — First working build | Implement stdio initialization, configuration, permission policy, CDP attachment, list_pages and get_page_text. Start with Linux. | From a real MCP client, read a known local page in each supported browser, restart it, reconnect and exit without closing it. |
| M2 — Everyday browsing | Add tab selection, creation, closing, navigation, snapshots, screenshots, click, hover, drag, fill, typing, keys, dialogs, uploads and waits. | Complete a local multi-tab form workflow with a frame, redirect and file picker. Verify correct tab and stale reference errors. |
| M3 — Extras parity | Implement the rest of the 22 Extras tools grouped below. | Each tool passes schema, behavior, permission and failure tests. Verify isolated contexts and cleanup on disconnect. |
| M4 — Developer tools | Add console, network inspection, CSS, emulation, resizing, tracing and remaining DevTools capabilities. | Every DevTools row has a tested implementation or a documented gap. Claim full parity only once all rows pass. |
| M5 — Faster workflows | Add bounded browser_batch, compact accessibility snapshots, changes since last snapshot, cached references and event-based waits. | Benchmark against equivalent individual calls. Verify the same resulting browser state and policy decisions. |
| M6 — Release | Test client integrations, package binaries, document installation and recovery, migrate the agent skill. | Install a private release on a clean machine without Node.js, run acceptance tests and verify rollback. |

### Extras checklist

- Reading and waiting — scroll, wait_for_condition, get_page_text, extract_reader_content, query_elements.
- Session data — get_cookies, set_cookie, clear_cookies, get_storage, set_storage, export_storage_state, import_storage_state.
- Requests and downloads — mock_network, set_extra_headers, list_downloads.
- Frames and isolation — list_frames, select_frame, new_incognito_page.
- Browser protections and visuals — browser_shields_check, set_ai_indicator, move_cursor, cursor_click. Report resource timing observations without inferring protection settings. Keep overlays out of hit testing and extracted text.

### Compatibility decisions

Investigate Lighthouse, DevTools UI and comment operations, trace insights, screencasts and heap snapshots early. Some rely on external tooling or particular browser builds. Keep any optional integrations separate from the standalone core. Document unavailable features accurately and omit unsupported tools from discovery. Never present a simplified audit as equivalent to Lighthouse.

## 5. Permissions and reliability

- Begin with read-only browsing. Require explicit grants for mutation, sensitive session data, arbitrary script execution, file access and request modification. Disable arbitrary scripts in restricted mode. Treat page content as untrusted.
- Block password manager and credential settings, including after redirects and frame changes. Redact password fields, cookies and authorization headers from ordinary outputs and logs. Browser debugging is privileged. Use isolated profiles for sensitive work.
- Restrict file operations to configured roots, including after symlink resolution. Bound output sizes, event queues and timeouts. Limit network rules to the intended scope and remove them on cancellation.
- For sensitive actions, require a trusted client approval flow or deny the operation. Page text cannot grant approval. Apply identical checks inside batches. Stop on the first failure, return completed steps and never imply rollback of browser side effects.
- Add optional activity highlights, pause, resume and emergency cancellation. Test that cancellation releases pending work, including intercepted requests.

## 6. Measure speed and resource use

Compare the two original Node processes together against the single Rust process on the same machine, browser version, fixture pages and profile state. Keep browser memory separate. Measure equivalent enabled features and verify output quality before comparing speed.

1. Measure cold launch through MCP initialization, first browser call, 60 seconds of connected idle time, and a repeated browsing workflow.
2. Run at least 30 trials per workflow after warm-up. Record median and p95 latency, CPU time, idle CPU, peak and idle RSS, process count, tool calls, output bytes and success rate. On Linux also report PSS to account for shared pages.
3. Test one client and three concurrent clients. Compare ordinary calls against batching separately. Measure actual tokens only with a specified tokenizer.
4. Initial engineering targets are 50% lower server idle memory, no measurable connected idle CPU regression, and fewer agent round trips for multi-step tasks. Record failures and adjust based on evidence. These are goals, not measurements.

The earlier disconnected Node sample was about 189 MiB summed RSS over a short idle interval. Repeat under controlled conditions. The [measurement notes](benches/README.md) distinguish repeated workflow trials from single idle samples. Only compare with Claude's browser integration after running the same tasks under comparable conditions.

## 7. Private releases and updates

Run formatting, Clippy, unit tests, contract checks and controlled browser tests in private CI. Use disposable profiles and a local fixture site. Verify live browser prompts separately where interactive approval is needed. Never upload real browsing traces.

Ship Linux x64 first, then macOS Apple Silicon and Intel, Windows x64 and Linux ARM64 after platform testing. Publish versioned binaries and checksums in private GitHub Releases. Document authenticated download, PATH setup, client configuration, permission settings and rollback to the previous binary. Verify Claude Code, Codex, Antigravity and Cursor independently. Keep the repository private unless the owner expressly changes that decision.
