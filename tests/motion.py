"""Check intermediate browser events, final positions and click accuracy."""
import json
import os
import tempfile
import time
from pathlib import Path

from client import Client
from live import browser, start

binary = os.environ.get("MCP_BIN", "target/debug/browser-mcp")
site = start()
with tempfile.TemporaryDirectory() as tmp:
    with browser(Path(tmp), site), Client(
        [binary, "--userDataDir", tmp], BROWSER_ALLOW="mutate,sensitive", BROWSER_ORIGIN=site
    ) as client:
        def tool(name, **args):
            reply = client.tool(name, **args)
            assert not reply.get("isError"), (name, reply)
            return reply.get("structuredContent") or json.loads(reply["content"][0]["text"])

        for _ in range(50):
            pages = tool("list_pages")["pages"]
            if pages:
                break
            time.sleep(.1)
        tool("navigate_page", pageId=pages[0]["id"], url=site + "/motion")
        tool("wait_for", pageId=pages[0]["id"], text=["Motion test"], timeout=3000)
        page = pages[0]["id"]

        def screenshot():
            return client.tool("take_screenshot", pageId=page)["content"][0]["data"]

        tool("move_cursor", x=90, y=280, label="AI test")
        time.sleep(.15)
        original = screenshot()
        snapshot = tool("take_snapshot", pageId=page)
        assert "AI test" not in json.dumps(snapshot)
        uid = next(n["uid"] for n in snapshot["nodes"] if n["role"] == "button" and n["name"] == "Click")
        tool("hover", pageId=page, uid=uid)
        time.sleep(.15)
        assert screenshot() == original, "Independent mouse event moved the AI pointer"
        tool("set_ai_indicator", visible=False)
        assert screenshot() != original, "Expected visible cursor before hide"
        print("Pointer stayed fixed during separate mouse input and disappeared on hide")
        assert tool("scroll", direction="down", amount=500)["windowY"] == 500
        tool("move_cursor", x=45, y=90)
        tool("cursor_click", selector="#target")
        counts = tool("get_page_text", selector="#counts")["content"]
        scrolls, moves, clicks = map(int, counts.split())
        print(f"500px scroll, {scrolls} scroll positions, {moves} pointer positions, {clicks} click")
        assert scrolls > 2 and moves > 2 and clicks == 1
        assert tool("scroll", direction="top")["windowY"] == 0
        assert tool("scroll", selector="#box", scrollContainer=True,
                    direction="down", amount=150)["y"] == 150
        assert client.tool("cursor_click", selector="#shifting")["isError"]
        assert tool("get_page_text", selector="#counts")["content"].endswith(" 1")
