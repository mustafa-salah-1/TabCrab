"""Run with BROWSER_BIN set to a native Browser executable. Never use the default profile."""

import json
import os
import subprocess
import tempfile
import time
from contextlib import contextmanager
from pathlib import Path

from client import Client
from fixture import start

ROOT = Path(__file__).resolve().parents[1]


@contextmanager
def browser(profile, site):
    (profile / "Default").mkdir(exist_ok=True)
    (profile / "Downloads").mkdir(exist_ok=True)
    (profile / "Default/Preferences").write_text(
        json.dumps(
            {
                "download": {
                    "default_directory": str(profile / "Downloads"),
                    "prompt_for_download": False,
                }
            }
        )
    )
    process = subprocess.Popen(
        [
            os.environ["BROWSER_BIN"],
            "--headless=new",
            "--no-first-run",
            "--no-default-browser-check",
            "--disable-background-networking",
            "--disable-sync",
            "--disable-extensions",
            "--remote-debugging-port=0",
            f"--user-data-dir={profile}",
            site + "/redirect",
        ],
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )
    try:
        for _ in range(150):
            if process.poll() is not None:
                raise RuntimeError("Browser launch failed")
            if (profile / "DevToolsActivePort").is_file():
                break
            time.sleep(0.1)
        else:
            raise TimeoutError("No DevToolsActivePort")
        yield process
    finally:
        process.terminate()
        try:
            process.wait(timeout=8)
        except subprocess.TimeoutExpired:
            process.kill()
            process.wait()
        time.sleep(0.2)


def workflow(client, site):
    for _ in range(40):
        result = client.tool("list_pages")
        pages = result.get("structuredContent", {}).get("pages", [])
        page = next((p for p in pages if p["url"] == site + "/"), None)
        if page:
            read = client.tool(
                "get_page_text", pageIndex=page["pageIndex"], selector="#known"
            )
            if not read.get("isError"):
                break
        time.sleep(0.1)
    else:
        raise AssertionError("fixture missing")
    assert json.loads(read["content"][0]["text"])["content"] == "Read this page"
    assert client.tool("get_page_text", selector="#missing")["isError"]
    full = client.tool("get_page_text")
    text = json.loads(full["content"][0]["text"])["content"]
    assert "# Local fixture" in text and "Nested fixture" not in text
    assert all(
        "fixture-" + key not in text
        for key in ["password", "private", "cookie", "token"]
    )
    return page["id"]


def main():
    site = start()
    with tempfile.TemporaryDirectory() as tmp:
        profile = Path(tmp)
        with Client(
            [
                os.environ.get("MCP_BIN", ROOT / "target/debug/browser-mcp"),
                "--userDataDir",
                tmp,
            ]
        ) as client:
            with browser(profile, site):
                previous = workflow(client, site)
            (profile / "DevToolsActivePort").unlink(missing_ok=True)
            # Reuse the MCP process across the restart. EOF must leave Browser alive.
            with browser(profile, site) as process:
                assert client.tool("get_page_text", pageIndex=0)["isError"]
                assert workflow(client, site) != previous
                client.close()
                time.sleep(0.3)
                assert process.poll() is None
    print("redirect, page selection, redaction, restart, stale index and EOF OK")


if __name__ == "__main__":
    main()
