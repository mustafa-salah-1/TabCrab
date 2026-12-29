import hashlib
import json
import os
import subprocess
import sys
import tempfile
from pathlib import Path

from client import Client

root = Path(__file__).resolve().parents[1]
contracts = root / "contracts"
for line in (contracts / "SHA256SUMS").read_text().splitlines():
    digest, file = line.split()
    assert hashlib.sha256((root / file).read_bytes()).hexdigest() == digest

expected = {}
for source, version, count in [("extras", "1.0.0", 22), ("devtools", "1.17.0", 38)]:
    snapshot = json.loads((contracts / f"brave-{source}.json").read_text())
    assert snapshot["version"] == version
    expected[source] = {t["name"]: t["inputSchema"] for t in snapshot["tools"]}
    assert len(expected[source]) == count
combined = expected["extras"] | expected["devtools"]
assert len(combined) == 60
rows = [line.strip("|").split("|") for line in (root / "COMPATIBILITY.md").read_text().splitlines()
        if line.startswith("| ") and not line.startswith("| Tool ")]
assert len(rows) == 60 and all(len(row) == 8 for row in rows)
assert {row[0].strip(): row[1].strip() for row in rows} == {
    name: source for source, schema in expected.items() for name in schema
}


def check(client, schemas):
    tools = client.call("tools/list")["tools"]
    actual = {t["name"]: t["inputSchema"] for t in tools}
    assert len(tools) == len(actual)
    assert actual.keys() == schemas.keys(), actual.keys() ^ schemas.keys()
    assert actual == schemas, [k for k in actual if actual[k] != schemas[k]]


if __name__ == "__main__":
    print("60 frozen schemas OK")
    with tempfile.TemporaryDirectory() as tmp:
        if "--baseline" in sys.argv:
            backup = root.parent / "private-baseline"
            for src, command in [
                ("extras", ["node", backup / "index.js"]),
                ("devtools", [backup / "devtools/node_modules/.bin/chrome-devtools-mcp",
                              "--no-usage-statistics", "--no-performance-crux"]),
            ]:
                with Client(command, HOME=tmp, BRAVE_USER_DATA_DIR=tmp) as client:
                    check(client, expected[src])
                print(src, "stdio discovery OK")
        if "--rust" in sys.argv:
            with Client([root / "target/debug/brave-browser-mcp", "--userDataDir", tmp]) as client:
                check(client, {k: combined[k] for k in ["list_pages", "get_page_text"]})
                for name, args in [("get_page_text", {"maxLength": 0}), ("list_pages", {})]:
                    failure = client.tool(name, **args)
                    assert failure["isError"] and tmp not in str(failure)
            binary = root / "target/debug/brave-browser-mcp"
            for unsafe in ("ws://external.invalid:9999/devtools/browser/secret",
                           "ws://127.0.0.1:1234/devtools/page/secret"):
                attempt = subprocess.run(
                    [binary, "--userDataDir", tmp], env={**os.environ, "BRAVE_CDP_URL": unsafe},
                    input=b"", capture_output=True, timeout=5,
                )
                assert attempt.returncode and not attempt.stdout
                assert b"secret" not in attempt.stderr
            print("Rust stdio discovery, failure, URL validation and EOF OK")
