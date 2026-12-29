"""Optional CLI integration checks in temporary, unauthenticated client homes."""

import json
import os
import shutil
import subprocess
import tempfile
import time
from pathlib import Path

from client import Client
from live import ROOT, browser, start

BIN = Path(os.environ.get("MCP_BIN", ROOT / "target/release/browser-mcp")).resolve()


def codex(home, profile, site):
    (home / "config.toml").write_text(
        "[mcp_servers.browser]\ncommand = "
        + json.dumps(str(BIN))
        + "\nargs = "
        + json.dumps(["--userDataDir", str(profile)])
        + "\n"
    )
    client = Client(["codex", "app-server"], CODEX_HOME=str(home), HOME=str(home))
    try:
        client.call(
            "initialize",
            clientInfo={"name": "fixture", "title": "Fixture", "version": "1"},
            capabilities={"experimentalApi": True},
        )
        client.send("initialized", {})
        thread = client.call(
            "thread/start",
            ephemeral=True,
            cwd=str(home),
            approvalPolicy="never",
            sandbox="read-only",
        )["thread"]["id"]

        def invoke(tool, **arguments):
            return client.call(
                "mcpServer/tool/call",
                threadId=thread,
                server="browser",
                tool=tool,
                arguments=arguments,
            )

        previous = None
        for _ in range(2):
            (profile / "DevToolsActivePort").unlink(missing_ok=True)
            with browser(profile, site) as process:
                for attempt in range(50):
                    listing = invoke("list_pages")
                    pages = (listing.get("structuredContent") or {}).get("pages", [])
                    current = next((p for p in pages if p["url"] == site + "/"), None)
                    if current:
                        reply = invoke("get_page_text", selector="#known")
                        if not reply.get("isError"):
                            break
                    time.sleep(0.1)
                else:
                    raise AssertionError("Codex could not read the fixture")
                assert current["id"] != previous
                assert (
                    json.loads(reply["content"][0]["text"])["content"]
                    == "Read this page"
                )
                if previous is not None:
                    client.close()
                    assert process.poll() is None
                previous = current["id"]
        print("Codex app-server read, restart, reconnect and EOF passed")
    finally:
        client.close()


def claude(home, profile):
    env = dict(
        os.environ,
        HOME=str(home),
        CLAUDE_CONFIG_DIR=str(home),
        CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC="1",
    )
    for key in (
        "BROWSER_CDP_URL",
        "BROWSER_ALLOW",
        "BROWSER_ORIGIN",
        "BROWSER_FILE_ROOT",
    ):
        env.pop(key, None)

    def run(*args):
        return subprocess.run(
            ["claude", "mcp", *args],
            env=env,
            cwd=home,
            capture_output=True,
            text=True,
            timeout=40,
            check=True,
        ).stdout

    run(
        "add",
        "--scope",
        "user",
        "browser",
        "--",
        str(BIN),
        "--userDataDir",
        str(profile),
    )
    status = run("get", "browser")
    assert "Connected" in status, status[:400]
    print("Claude Code MCP connection passed")


if __name__ == "__main__":
    site = start()
    for integration in (codex, claude):
        if not shutil.which(integration.__name__):
            continue
        with tempfile.TemporaryDirectory() as tmp:
            home = Path(tmp)
            profile = home / "fixture"
            profile.mkdir()
            if integration is codex:
                codex(home, profile, site)
            else:
                with browser(profile, site):
                    claude(home, profile)
