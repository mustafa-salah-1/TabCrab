"""Small newline JSON-RPC client for disposable fixture tests only."""

import json
import os
import queue
import subprocess
import threading


class Client:
    def __init__(self, command, **env):
        environment = os.environ.copy()
        environment.pop("BROWSER_CDP_URL", None)
        environment.pop("BROWSER_USER_DATA_DIR", None)
        environment.pop("BROWSER_ALLOW", None)
        environment.pop("BROWSER_ORIGIN", None)
        environment.pop("BROWSER_FILE_ROOT", None)
        environment.update(env)
        self.process = subprocess.Popen(
            command,
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.DEVNULL,
            text=True,
            env=environment,
        )
        self.lines = queue.Queue()
        self.seq = 0
        threading.Thread(target=self._read, daemon=True).start()

    def _read(self):
        for line in self.process.stdout:
            self.lines.put(line)
        self.lines.put(None)

    def __enter__(self):
        try:
            self.call(
                "initialize",
                protocolVersion="2025-06-18",
                capabilities={},
                clientInfo={"name": "fixture", "version": "1"},
            )
            self.send("notifications/initialized", {})
            return self
        except BaseException:
            self.close()
            raise

    def send(self, method, params, **fields):
        message = dict(jsonrpc="2.0", method=method, params=params, **fields)
        self.process.stdin.write(json.dumps(message) + "\n")
        self.process.stdin.flush()

    def call(self, method, **params):
        self.seq += 1
        self.send(method, params, id=self.seq)
        while True:
            line = self.lines.get(timeout=45)
            if line is None:
                raise RuntimeError("early EOF")
            response = json.loads(line)
            if response.get("id") == self.seq:
                if "error" in response:
                    raise RuntimeError("MCP protocol error")
                return response["result"]

    def tool(self, name, /, **arguments):
        return self.call("tools/call", name=name, arguments=arguments)

    def close(self):
        try:
            self.process.stdin.close()
            status = self.process.wait(timeout=5)
            if status != 0:
                raise RuntimeError("MCP server exited unsuccessfully")
        finally:
            if self.process.poll() is None:
                self.process.kill()
                self.process.wait()

    def __exit__(self, *_):
        self.close()
