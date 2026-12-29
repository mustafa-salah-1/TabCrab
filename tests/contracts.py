"""Compare public stdio discovery, reference schemas and permission boundaries."""

import json
import os
import tempfile
from pathlib import Path

from client import Client

ROOT = Path(__file__).resolve().parents[1]
BIN = os.environ.get("MCP_BIN", ROOT / "target/debug/browser-mcp")
catalog = json.loads((ROOT / "contracts/browser.json").read_text())
schemas = {t["name"]: t["inputSchema"] for t in catalog["tools"]}
assert len(catalog["tools"]) == len(schemas) == 60
assert sum(t["source"] == "browser-extras" for t in catalog["tools"]) == 22
extensions = {"browser_batch", "browser_pause", "browser_resume", "snapshot_changes"}
gaps = {
    "lighthouse_audit",
    "get_devtools_comments",
    "resolve_devtools_comment",
    "performance_analyze_insight",
    "performance_analyze_custom_track",
}
encoder = {"screencast_start", "screencast_stop"}
matrix = {
    parts[1].strip(): parts[-2].strip()
    for line in (ROOT / "COMPATIBILITY.md").read_text().splitlines()
    if line.endswith((" Default |", " Opt-in |", " Gap |"))
    for parts in [line.split("|")]
}
assert matrix.keys() == schemas.keys()
assert gaps == {name for name, status in matrix.items() if status == "Gap"}
with tempfile.TemporaryDirectory() as tmp:
    cmd = [BIN, "--userDataDir", tmp]
    config = {"BROWSER_ORIGIN": "http://127.0.0.1:4567", "BROWSER_FILE_ROOT": tmp}
    for grants in (
        "",
        "mutate",
        "sensitive",
        "network",
        "file",
        "script",
        "mutate,sensitive,file,network,script",
    ):
        with Client(cmd, BROWSER_ALLOW=grants, **config) as client:
            listing = client.call("tools/list")["tools"]
            names = {t["name"] for t in listing}
            assert len(listing) == len(names)
            assert extensions <= names and not names & gaps
            for item in listing:
                if item["name"] not in extensions:
                    assert schemas[item["name"]] == item["inputSchema"], item["name"]
            if not grants:
                assert len(listing) == 16
                assert names - extensions == {
                    name for name, status in matrix.items() if status == "Default"
                }
                for name in schemas.keys() - names:
                    assert client.tool(name).get("isError"), name
                for steps in (
                    [],
                    [{"name": "browser_batch"}],
                    [{"name": "list_pages"}] * 13,
                ):
                    assert client.tool("browser_batch", steps=steps)["isError"]
            elif "," in grants:
                expected = (schemas.keys() - gaps) | extensions
                if not os.environ.get("BROWSER_FFMPEG"):
                    expected -= encoder
                assert names == expected, names ^ expected
            else:
                assert ("click" in names) == (grants == "mutate")
                assert ("get_cookies" in names) == (grants == "sensitive")
                assert ("mock_network" in names) == (grants == "network")
                assert not names & {
                    "evaluate_script",
                    "set_cookie",
                    "set_extra_headers",
                    "upload_file",
                }
print("60 reference schemas mapped, discovery and permission checks passed")
