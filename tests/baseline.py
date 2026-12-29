"""Local only. Save a fixed set of non-sensitive observations, never raw responses."""

import json
import os
import re
import tempfile
import time
from pathlib import Path

from client import Client
from live import ROOT, browser, start


def data(reply):
    return json.loads(reply["content"][0]["text"])


def listing(dev):
    reply = dev.tool("list_pages")
    if "structuredContent" in reply:
        return reply["structuredContent"]["pages"]
    return [
        {"id": int(i), "url": url}
        for i, url in re.findall(
            r"^(\d+): (?:.*?\()?(https?://[^)\s]+)",
            reply["content"][0]["text"],
            re.MULTILINE,
        )
    ]


def main():
    site = start()
    backup = ROOT / "artifacts" / "private-baseline"
    observations = {}
    with tempfile.TemporaryDirectory() as tmp:
        profile = Path(tmp)
        downloads = profile / "Downloads"
        downloads.mkdir()
        with browser(profile, site) as process:
            port = int((profile / "DevToolsActivePort").read_text().splitlines()[0])
            devtools = [
                backup / "devtools/node_modules/.bin/chrome-devtools-mcp",
                "--no-usage-statistics",
                "--no-performance-crux",
                "--browserUrl",
                f"http://127.0.0.1:{port}",
            ]
            with (
                Client(devtools, HOME=tmp) as dev,
                Client(
                    ["node", backup / "index.js", "--userDataDir", tmp], HOME=tmp
                ) as ext,
            ):
                for _ in range(30):
                    pages = listing(dev)
                    page = next((p for p in pages if p["url"] == site + "/"), None)
                    if page:
                        break
                    time.sleep(0.1)
                else:
                    raise RuntimeError("Fixture redirect not observed")
                observations["redirect"] = "fixture root"
                original = page["id"]
                text = data(ext.tool("get_page_text", selector="#known"))
                observations["scope"] = {
                    "matched": text["content"] == "Read this page",
                    "length": text["length"],
                    "truncated": text["truncated"],
                }
                missing = ext.tool("get_page_text", selector="#absent")
                observations["missing_is_error"] = bool(missing.get("isError"))
                observations["frame_count"] = data(ext.tool("list_frames"))["count"]
                # Fixed fixture action in the disposable profile only.
                action = dev.tool(
                    "evaluate_script",
                    pageId=original,
                    function="() => document.querySelector('a[download]').click()",
                )
                observations["download_click_ok"] = not action.get("isError", False)
                tracked = data(
                    ext.tool("list_downloads", waitForComplete=True, timeoutMs=2000)
                )
                observations["download_events"] = tracked["count"]
                observations["file_created"] = (downloads / "fixture.txt").exists()
                dev.tool("new_page", url=site + "/next")
                pages = listing(dev)
                new_id = next(p["id"] for p in pages if p["url"] == site + "/next")
                dev.tool("close_page", pageId=new_id)
                observations["stale_is_error"] = bool(
                    dev.tool("select_page", pageId=new_id).get("isError")
                )
                ext.seq += 1
                ext.send(
                    "tools/call",
                    {
                        "name": "wait_for_condition",
                        "arguments": {
                            "type": "selector",
                            "selector": "#never",
                            "timeoutMs": 5000,
                        },
                    },
                    id=ext.seq,
                )
                time.sleep(0.15)
                ext.send(
                    "notifications/cancelled",
                    {"requestId": ext.seq, "reason": "fixture"},
                )
                ext.call("ping")
                observations["ping_after_cancel"] = True
                process.terminate()
                process.wait(timeout=8)
                observations["disconnect_is_error"] = bool(
                    ext.tool("get_page_text").get("isError")
                )
    output = ROOT / "artifacts"
    output.mkdir(mode=0o700, exist_ok=True)
    (output / "baseline.json").write_text(json.dumps(observations, indent=2) + "\n")
    print("Saved sanitized fixture observations")


if __name__ == "__main__":
    os.umask(0o077)
    main()
