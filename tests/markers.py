"""Exercise automatic tab markers in two disposable Chrome tabs."""
import os
import tempfile
import time
from pathlib import Path

from client import Client
from live import browser, start

site = start()
binary = os.environ.get("MCP_BIN", "target/debug/browser-mcp")
with tempfile.TemporaryDirectory() as tmp, browser(Path(tmp), site):
    command = [binary, "--userDataDir", tmp]
    with Client(command, BROWSER_TAB_MARKERS="1") as read:
        for _ in range(60):
            pages = read.tool("list_pages")["structuredContent"]["pages"]
            if pages and pages[0]["title"] == "Browser fixture":
                break
            time.sleep(.1)
        assert not read.tool("get_page_text").get("isError")
        assert read.tool("list_pages")["structuredContent"]["pages"][0]["title"] == "Browser fixture"
    with Client(command, BROWSER_ALLOW="mutate,sensitive", BROWSER_ORIGIN=site,
                BROWSER_TAB_MARKERS="0") as disabled:
        first = disabled.tool("list_pages")["structuredContent"]["pages"][0]["id"]
        clean = disabled.tool("take_screenshot", pageId=first)["content"][0]["data"]
    with Client(command, BROWSER_ALLOW="mutate,sensitive", BROWSER_ORIGIN=site) as c:
        def tool(name, **args):
            r = c.tool(name, **args)
            assert not r.get("isError"), (name, r)
            return r.get("structuredContent")

        def titles():
            return {p["url"]: p for p in tool("list_pages")["pages"]}

        def expect(url, expected):
            for _ in range(40):
                if titles()[url]["title"] == expected:
                    return
                time.sleep(.05)
            raise AssertionError((url, expected, titles()))

        expect(site + "/", "Browser fixture")
        page = titles()[site + "/"]["id"]
        tool("get_page_text")
        marked = c.tool("take_screenshot", pageId=page)["content"][0]["data"]
        assert marked != clean, "Expected the default tab marker"
        expect(site + "/", "Browser fixture")
        assert "AI working now" not in str(tool("take_snapshot", pageId=page))
        tool("new_page", url=site + "/motion", background=True)
        expect(site + "/motion", "Motion test")
        expect(site + "/", "Browser fixture")
        tool("set_ai_indicator", pageIndex=titles()[site + "/"]["pageIndex"], visible=False)
        expect(site + "/", "Browser fixture")
        expect(site + "/motion", "Motion test")
        print("Automatic markers preserve both tab titles and stay out of snapshots")
