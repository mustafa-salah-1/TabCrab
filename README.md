<h1 align="center"><img src="assets/tabcrab.png" width="220" alt="TabCrab"></h1>

<p align="center"><em>You open the tab. Your assistant takes it from there.</em></p>

<p align="center">
  <img src="https://img.shields.io/badge/server-Rust-cc5427?style=flat-square" alt="Rust server">
  <img src="https://img.shields.io/badge/MCP-stdio-223044?style=flat-square" alt="MCP over stdio">
  <a href="COMPATIBILITY.md"><img src="https://img.shields.io/badge/browser-CDP%20%2B%20BiDi-223044?style=flat-square" alt="CDP and WebDriver BiDi"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-ISC-223044?style=flat-square" alt="ISC license"></a>
</p>

<p align="center">
  <a href="#quick-start">Quick start</a> ·
  <a href="GUIDE.md#permissions">Permissions</a> ·
  <a href="GUIDE.md#tool-guide">Tools</a> ·
  <a href="GUIDE.md#troubleshooting">Troubleshooting</a>
</p>

TabCrab is a browser MCP server that lets Codex, Claude Code, and other MCP clients read open tabs,
inspect layouts, and test forms with your permission.

**Why Rust?** One executable per client. No Node.js, Python, or Rust installation
needed after building. [Compare the three languages](GUIDE.md#why-rust).

<p align="center">
  <a href="benches/README.md"><img src="assets/benchmark.svg" width="880" alt="One Rust server vs two Node.js servers for one client. Idle RSS was 35.6 vs 255.7 MiB. Median time for 80 calls was 257.4 vs 406.1 ms."></a>
  <br>
  <strong>86% less idle memory · 37% less time for 80 calls</strong><br>
  <sub>One Rust server compared with the original two Node.js servers on a local test page.
  <a href="benches/README.md">See the measurements</a></sub>
</p>

## Quick start

Tested on **Linux x86-64** with Chrome. Windows and macOS are unverified.
You’ll need Git, stable Rust with Cargo, Google Chrome, and the Codex CLI.

### 1. Build and install

Run these commands once in a terminal.

```bash
git clone https://github.com/mustafa-salah-1/browser-mcp-rust.git
cd browser-mcp-rust
cargo build --release --locked
install -Dm755 target/release/browser-mcp "$HOME/.local/bin/browser-mcp"
```

### 2. Connect Codex

Run this once in the same terminal. Codex will start the server for you.

```bash
codex mcp add browser -- "$HOME/.local/bin/browser-mcp" \
  --userDataDir "$HOME/.local/share/browser-mcp/profile"
```

Using another client or already have a `browser` entry? See [manual setup](GUIDE.md#manual-setup).

### 3. Open Chrome

> [!IMPORTANT]
> Keep personal accounts out of this separate profile. Your assistant can
> read all open web tabs in it and may send their contents to its model provider.

```bash
google-chrome --user-data-dir="$HOME/.local/share/browser-mcp/profile" \
  --remote-debugging-port=0 https://example.com
```

Keep this window open. Repeat this step whenever you reopen Chrome.

### 4. Test the connection

Open a new terminal, run `codex`, and ask the following.

> Use the browser MCP tools to find example.com in my open tabs. What’s the page title?

Approve the connection if prompted. You should see **Example Domain**.

Now try asking for a page summary. To click or type, [enable `mutate` for your test site](GUIDE.md#permissions).

[Other browsers](GUIDE.md#choosing-a-browser) · [Compatibility](COMPATIBILITY.md) · [Full guide](GUIDE.md) · [ISC license](LICENSE)
