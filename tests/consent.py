"""Check profile-scoped approval without a display or a real user profile."""
import os
import tempfile
import time
from pathlib import Path

from client import Client
from live import browser, start

binary = os.getenv("MCP_BIN", "target/debug/browser-mcp")
site = start()
with tempfile.TemporaryDirectory() as tmp:
    home = Path(tmp)
    trusted = home / ".config/BraveSoftware/Brave-Browser"
    trusted.mkdir(parents=True)
    config = dict(HOME=tmp, XDG_CONFIG_HOME=str(home / ".config"),
                  DISPLAY="", WAYLAND_DISPLAY="", GDK_BACKEND="x11",
                  BROWSER_CONSENT="session", BROWSER_NATIVE_PROMPT_PROFILE=str(trusted))
    with Client([binary, "--browser", "auto"], **config) as c:
        # Start the browser after the MCP server to cover late discovery.
        with browser(trusted, site):
            for _ in range(50):
                listed = c.tool("list_pages")
                assert not listed.get("isError"), listed
                if any(page["url"] == site + "/" for page in listed["structuredContent"]["pages"]):
                    read = c.tool("get_page_text", selector="#known")
                    if not read.get("isError"):
                        break
                time.sleep(.1)
            else:
                raise AssertionError("Fixture did not finish loading")
            assert "Read this page" in read["content"][0]["text"]
            assert not c.tool("list_pages").get("isError")
        assert c.tool("get_page_text").get("isError")
    for args in (["--userDataDir", tmp], ["--browser", "firefox", "--userDataDir", str(trusted)]):
        with Client([binary, *args], **config) as other:
            assert "declined" in other.tool("list_pages")["content"][0]["text"]
print("Late discovery, session reuse, disconnect and profile-specific consent passed")
