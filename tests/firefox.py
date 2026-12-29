"""Exercise WebDriver BiDi with a disposable Firefox profile."""
import os
import subprocess
import tempfile
import time
from pathlib import Path

from client import Client
from fixture import start

site = start()
binary = os.getenv("MCP_BIN", "target/debug/browser-mcp")
with tempfile.TemporaryDirectory() as tmp:
    profile = Path(tmp) / ".mozilla/firefox/test"
    profile.mkdir(parents=True)
    browser = subprocess.Popen(
        [os.getenv("FIREFOX_BIN", "firefox"), "--headless", "--no-remote",
         "--profile", str(profile), "--remote-debugging-port", "0", site],
        env=dict(os.environ, HOME=tmp, MOZ_CRASHREPORTER_DISABLE="1"),
        stdout=subprocess.DEVNULL,
    )
    try:
        for _ in range(150):
            if (profile / "WebDriverBiDiServer.json").is_file():
                break
            assert browser.poll() is None
            time.sleep(.1)
        with Client([binary], HOME=tmp, XDG_CONFIG_HOME=tmp + "/.config",
                    BROWSER_ALLOW="mutate", BROWSER_TAB_MARKERS="1", BROWSER_ORIGIN=site) as client:
            names = {t["name"] for t in client.call("tools/list")["tools"]}
            assert "cursor_click" in names and "evaluate_script" not in names and "new_page" not in names

            def invoke(name, **args):
                reply = client.tool(name, **args)
                assert not reply.get("isError"), (name, reply)
                return reply.get("structuredContent")
            for _ in range(80):
                if invoke("list_pages")["pages"]:
                    break
                time.sleep(.1)
            assert invoke("get_page_text", selector="#known")["content"] == "Read this page"
            assert invoke("get_page_text")["title"] == "Browser fixture"
            invoke("set_ai_indicator", visible=False)
            assert invoke("scroll", direction="down", amount=200)["windowY"] > 0
            selector = 'button[onclick*=setTimeout]'
            invoke("move_cursor", selector=selector)
            invoke("cursor_click", selector=selector)
            time.sleep(.5)
            assert invoke("get_page_text", selector="#result")["content"] == "delayed result"
            assert client.tool("cursor_click", selector="input[type=password]")["isError"]
            print("Firefox discovery, read, scroll, move, click and password exclusion passed")
    finally:
        browser.terminate()
        browser.wait(timeout=15)
