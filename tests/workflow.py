"""Exercise the public MCP interface using only a disposable local fixture."""

import json
import os
import tempfile
import time
from pathlib import Path

from client import Client
from live import ROOT, browser, start, workflow

ALL = "mutate,sensitive,file,network,script"
BIN = os.environ.get("MCP_BIN", ROOT / "target/debug/browser-mcp")


def run():
    site = start()
    with tempfile.TemporaryDirectory() as tmp, tempfile.TemporaryDirectory() as output:
        profile, files = Path(tmp), Path(output)
        (files / "sample.txt").write_text("fixture")
        (files / "link").symlink_to(files / "sample.txt")
        with browser(profile, site):
            with Client([BIN, "--userDataDir", tmp]) as readonly:
                initial = workflow(readonly, site)
                names = {t["name"] for t in readonly.call("tools/list")["tools"]}
                assert "click" not in names and "get_cookies" not in names
                assert readonly.tool("take_snapshot", pageId=initial, filePath="test")[
                    "isError"
                ]
                denied = readonly.tool(
                    "browser_batch",
                    steps=[
                        {"name": "list_pages"},
                        {"name": "close_page", "arguments": {"pageId": initial}},
                    ],
                )
                assert (
                    denied["isError"]
                    and json.loads(denied["content"][0]["text"])["failedStep"] == 1
                )
            with Client(
                [BIN, "--userDataDir", tmp],
                BROWSER_ALLOW=ALL,
                BROWSER_ORIGIN=site,
                BROWSER_FILE_ROOT=output,
            ) as client:
                exercise(client, site, files, names)


def exercise(client, site, files, readonly):
    listed = client.call("tools/list")["tools"]
    names = {t["name"] for t in listed}
    assert len(names) == len(listed)
    tested = set()

    def tool(operation, fail=False, **args):
        result = client.tool(operation, **args)
        if bool(result.get("isError")) != fail:
            raise AssertionError(
                (operation, result["content"][0].get("text", "")[:240])
            )
        if fail:
            return
        tested.add(operation)
        if "structuredContent" in result:
            return result["structuredContent"]
        block = result["content"][0]
        if block["type"] == "image":
            return block
        if block["text"] in ("Paused", "Resumed"):
            return
        return json.loads(block["text"])

    page = workflow(client, site)
    tool("list_pages")
    tool("select_page", pageId=page)
    tool("new_page", url="file:///tmp/blocked", fail=True)
    tool("new_page", url="http://localhost:1/", fail=True)
    tool("evaluate_script", pageId=page, function="()=>1", fail=True)
    tool("get_storage", fail=True)
    for name in names - readonly:
        assert client.tool(name, pageId=-1, pageIndex=-1, invalid=True).get(
            "isError"
        ), name
    frames = tool("list_frames")
    assert frames["count"] >= 3
    tool("select_frame", frameIndex=2)
    assert "Nested fixture" in tool("get_page_text")["content"]
    tool("scroll", direction="down", fail=True)
    tool("select_frame", frameIndex=1)
    tool("select_frame", nameOrUrl="main")
    assert tool("extract_reader_content")["headings"][0] == "Local fixture"
    assert (
        tool("query_elements", selector="input[type=password]")["elements"][0]["value"]
        == "[REDACTED]"
    )
    assert tool("get_page_text", selector="#unicode", maxLength=2)["content"] == "A"
    tool("browser_shields_check")
    tool("wait_for_condition", type="url", urlPattern="127.0.0.1")
    tool(
        "wait_for_condition",
        type="selector",
        selector="#never",
        timeoutMs=100,
        fail=True,
    )
    tool("wait_for_condition", type="network_idle", idleTimeMs=100)
    batch = tool(
        "browser_batch",
        steps=[
            {"name": "list_pages"},
            {"name": "get_page_text", "arguments": {"selector": "#known"}},
        ],
    )
    assert batch["completed"][1]["content"] == "Read this page"
    print("selection, frames, reads, waits and batch permissions passed", flush=True)

    def snapshot():
        return {
            n["name"]: n["uid"]
            for n in tool("take_snapshot", pageId=page)["nodes"]
            if n["role"] not in ("StaticText", "InlineTextBox")
        }

    assert "fixture-private" not in json.dumps(
        tool("take_snapshot", pageId=page, verbose=True)
    )
    refs = snapshot()
    assert (
        "display" in tool("get_css_styles", pageId=page, uid=refs["Submit"])["computed"]
    )
    tool("fill", pageId=page, uid=refs["First name"], value="test")
    tool(
        "fill_form",
        pageId=page,
        elements=[
            {"uid": refs["First name"], "value": "Alex"},
            {"uid": refs["Last name"], "value": "Z"},
        ],
    )
    tool("press_key", pageId=page, key="End")
    tool("type_text", pageId=page, text="ed")
    tool(
        "upload_file",
        pageId=page,
        uid=refs["Attachment"],
        filePaths=["link"],
        fail=True,
    )
    tool("upload_file", pageId=page, uid=refs["Attachment"], filePaths=["sample.txt"])
    tool("hover", pageId=page, uid=refs["Submit"])
    tool("click", pageId=page, uid=refs["Submit"])
    assert tool("get_page_text", selector="#result")["content"] == "Alex-Zed-1"
    assert tool("snapshot_changes", pageId=page)["changed"]
    refs = snapshot()
    tool("drag", pageId=page, from_uid=refs["From"], to_uid=refs["To"])
    assert tool("get_page_text", selector="#result")["content"] == "dropped"
    tool("click", pageId=page, uid=refs["Dialog"])
    tool("handle_dialog", pageId=page, action="dismiss")
    tool("wait_for", pageId=page, text=["no"], timeout=1500)
    tool("scroll", direction="bottom")
    tool("scroll", direction="top")
    tool("set_ai_indicator")
    tool("move_cursor", selector="button")
    tool("cursor_click", selector="button[onclick*=setTimeout]")
    tool("wait_for", pageId=page, text=["delayed result"], timeout=2000)
    tool("set_ai_indicator", visible=False)
    assert (
        tool("take_screenshot", pageId=page, uid=refs["Submit"])["mimeType"]
        == "image/png"
    )
    tool("take_screenshot", pageId=page, filePath="link", fail=True)
    tool("take_screenshot", pageId=page, filePath="../escape.png", fail=True)
    tool("take_screenshot", pageId=page, filePath="image.png", fullPage=True)
    assert (files / "image.png").read_bytes().startswith(b"\x89PNG")
    tool("resize_page", pageId=page, width=900, height=800)
    tool("emulate", pageId=page, colorScheme="dark", viewport="800x600x1")
    tool("emulate", pageId=page)
    tool("list_downloads")
    tool("click", pageId=page, uid=refs["Save"])
    time.sleep(0.35)
    assert tool("list_downloads", waitForComplete=True, timeoutMs=2000)["count"] == 1
    tool("navigate_page", pageId=page, url=site + "/next")
    tool("click", pageId=page, uid=refs["Submit"], fail=True)
    tool("navigate_page", pageId=page, url=site + "/redirect")
    tool("wait_for", pageId=page, text=["Read this page"], timeout=3000)
    pages = tool("new_page", url=site + "/next")["pages"]
    second = next(p["id"] for p in pages if p["selected"])
    assert second != page
    tool("close_page", pageId=second)
    tool("select_page", pageId=second, fail=True)
    print(
        "input, dialog, screenshots, uploads, downloads and stale UIDs passed",
        flush=True,
    )
    private = next(
        p["id"]
        for p in tool("new_incognito_page", url=site + "/")["pages"]
        if p["selected"]
    )
    tool("wait_for", pageId=private, text=["Read this page"], timeout=3000)
    tool("set_storage", key="fixture", value="one")
    tool("set_cookie", name="sample", value="two")
    assert tool("get_cookies")["count"] == 1
    clean = next(
        p["id"]
        for p in tool("new_incognito_page", url=site + "/")["pages"]
        if p["selected"]
    )
    assert tool("get_cookies")["count"] == 0
    assert tool("get_storage")["data"] == {}
    tool("close_page", pageId=clean)
    tool("select_page", pageId=private)
    tool("get_cookies", urls=["https://example.org"], fail=True)
    tool("export_storage_state", filePath="test.json")
    tool("clear_cookies", name="sample")
    assert tool("get_cookies")["count"] == 0
    tool("set_storage", action="clear")
    tool("import_storage_state", filePath="sample.txt", fail=True)
    tool("import_storage_state", filePath="test.json")
    assert tool("get_storage", key="fixture")["data"]["fixture"] == "one"
    assert tool("get_cookies")["count"] == 1

    def evaluate(code):
        return tool("evaluate_script", pageId=private, function="async () => " + code)[
            "result"
        ]

    tool("list_console_messages", pageId=private)
    tool("list_network_requests", pageId=private)
    assert evaluate("(console.log('test message'), 42)") == 42
    messages = tool("list_console_messages", pageId=private)["items"]
    assert (
        tool("get_console_message", pageId=private, msgid=messages[-1]["msgid"])["text"]
        == "test message"
    )
    tool("set_extra_headers", headers={"Authorization": "invalid"}, fail=True)
    tool("set_extra_headers", headers={"X-Fixture": "test"})
    assert evaluate("(await fetch('/echo')).text()") == "test"
    assert evaluate("(await fetch('/cross')).text()") == "missing"
    tool("set_extra_headers", headers={})
    tool("mock_network", action="block", pattern="/probe")
    assert evaluate("fetch('/probe').then(()=>false,()=>true)") is True
    tool("mock_network", action="clear")
    tool("mock_network", action="mock", pattern="/probe", body="intercepted")
    assert evaluate("(await fetch('/probe')).text()") == "intercepted"
    tool("mock_network", action="clear")
    assert evaluate("(await fetch('/probe')).text()") == "original"
    requests = tool("list_network_requests", pageId=private)["items"]
    assert tool("get_network_request", pageId=private, reqid=requests[-1]["reqid"])[
        "url"
    ].endswith("/probe")
    tool("performance_start_trace", pageId=private, autoStop=False, reload=False)
    evaluate("document.body.offsetHeight")
    trace = tool("performance_stop_trace", pageId=private, filePath="trace.json")
    assert trace["events"] > 0
    tool(
        "set_logpoints",
        pageId=private,
        logpoints=[site + "/app.js:1 console.info('hello')"],
    )
    tool("set_logpoints", pageId=private, logpoints=[])
    tool("take_heapsnapshot", pageId=private, filePath="test.heapsnapshot")
    assert "snapshot" in json.loads((files / "test.heapsnapshot").read_bytes())
    if "screencast_start" in names:
        tool("screencast_start", pageId=private, filePath="fixture.mp4")
        for color in ("blue", "red", "white"):
            evaluate(f"document.body.style.background='{color}'")
            time.sleep(0.15)
        tool("screencast_stop", pageId=private)
        assert (files / "fixture.mp4").read_bytes()[4:8] == b"ftyp"
    tool("open_devtools", pageId=private)
    tool("reveal_in_devtools", pageId=private, panelName="console")
    tool("close_page", pageId=private)
    tool("select_page", pageId=page)
    tool("mock_network", action="mock", pattern="/probe", body="blocked by rule")
    client.seq += 1
    client.send(
        "tools/call",
        {
            "name": "wait_for_condition",
            "arguments": {"type": "selector", "selector": "#never", "timeoutMs": 20000},
        },
        id=client.seq,
    )
    time.sleep(0.25)
    client.send(
        "notifications/cancelled", {"requestId": client.seq, "reason": "fixture"}
    )
    time.sleep(0.2)
    started = time.monotonic()
    tool("list_pages")
    assert time.monotonic() - started < 4
    tool("cursor_click", selector="#probe")
    tool(
        "wait_for_condition",
        type="selector",
        selector="#probe[data-value=original]",
        timeoutMs=3000,
    )
    tool("browser_pause")
    tool("list_pages", fail=True)
    tool("browser_resume")
    assert len(tool("list_pages")["pages"]) == 1
    assert names == tested, names - tested
    print(
        f"{len(tested)} tools passed, including {len(readonly)} available by default",
        flush=True,
    )


if __name__ == "__main__":
    run()
