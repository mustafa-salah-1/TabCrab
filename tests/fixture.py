from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from threading import Event, Thread

PAGE = Path(__file__).with_name("page.html").read_bytes()
MOTION = Path(__file__).with_name("motion.html").read_bytes()


class Fixture(BaseHTTPRequestHandler):
    def log_message(self, *_):
        pass

    def do_GET(self):
        path = self.path.split("?")[0]
        if path == "/cross":
            self.send_response(302)
            self.send_header("Location", self.server.other + "/echo")
            self.end_headers()
            return
        if path == "/redirect":
            self.send_response(302)
            self.send_header("Location", "/")
            self.end_headers()
            return
        pages = {
            "/": PAGE,
            "/motion": MOTION,
            "/frame": f'<iframe src="{self.server.other}/inner"></iframe>'.encode(),
            "/inner": b"<p>Nested fixture</p>",
            "/next": b"<title>Next</title><p>Replacement fixture</p>",
            "/download": b"fixture download",
            "/echo": self.headers.get("X-Fixture", "missing").encode(),
            "/probe": b"original",
        }
        if path not in pages:
            self.send_error(404)
            return
        self.send_response(200)
        self.send_header("Access-Control-Allow-Origin", "*")
        if path == "/download":
            self.send_header(
                "Content-Disposition", 'attachment; filename="fixture.txt"'
            )
        self.send_header("Content-Type", "text/html; charset=utf-8")
        self.send_header("Content-Length", str(len(pages[path])))
        self.end_headers()
        self.wfile.write(pages[path])


def start():
    servers = [ThreadingHTTPServer(("127.0.0.1", 0), Fixture) for _ in range(2)]
    for server, other in zip(servers, reversed(servers)):
        server.other = f"http://127.0.0.1:{other.server_port}"
        Thread(target=server.serve_forever, daemon=True).start()
    return f"http://127.0.0.1:{servers[0].server_port}"


if __name__ == "__main__":
    print(start(), flush=True)
    Event().wait()
