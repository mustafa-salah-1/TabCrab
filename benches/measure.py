"""Linux-only local benchmark. Raw browser data never leaves the fixture process."""

import argparse
import concurrent.futures
import json
import math
import os
import statistics
import sys
import tempfile
import threading
import time
from contextlib import ExitStack
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "tests"))
from client import Client
from live import browser, start

OUT = ROOT / "artifacts"
BACKUP = OUT / "private-baseline"
CLOCK = os.sysconf("SC_CLK_TCK")


def sample(pids):
    seen, rss, pss, ticks = set(), 0, 0, 0
    pending = list(pids)
    while pending:
        pid = pending.pop()
        if pid in seen:
            continue
        seen.add(pid)
        proc = Path("/proc") / str(pid)
        try:
            for children in (proc / "task").glob("*/children"):
                pending.extend(map(int, children.read_text().split()))
            stat = (proc / "stat").read_text().rsplit(")", 1)[1].split()
            ticks += int(stat[11]) + int(stat[12])
            for line in (proc / "smaps_rollup").read_text().splitlines():
                if line.startswith("Rss:"):
                    rss += int(line.split()[1])
                elif line.startswith("Pss:"):
                    pss += int(line.split()[1])
        except (FileNotFoundError, ProcessLookupError):
            continue
    return {
        "processes": len(seen),
        "rss_kib": rss,
        "pss_kib": pss,
        "cpu_s": ticks / CLOCK,
    }


def calls(pair, site, batch=False):
    dev, read = pair
    steps = [
        {"name": "list_pages"},
        {"name": "get_page_text", "arguments": {"selector": "#known"}},
        {"name": "get_page_text", "arguments": {"selector": "main", "format": "text"}},
        {"name": "get_page_text", "arguments": {"selector": "#absent"}},
    ]
    if batch:
        result = dev.tool("browser_batch", steps=steps)
        payload = json.loads(result["content"][0]["text"])
        assert result.get("isError") and payload["failedStep"] == 3
        pages, scoped, main = payload["completed"]
        results = [result]
    else:
        results = [
            (dev if i == 0 else read).tool(step["name"], **step.get("arguments", {}))
            for i, step in enumerate(steps)
        ]
        pages = results[0]
        scoped, main = [json.loads(r["content"][0]["text"]) for r in results[1:3]]
        assert results[3].get("isError")
    assert site in json.dumps(pages)
    assert scoped["content"] == "Read this page" and "Local fixture" in main["content"]
    return sum(
        len(json.dumps(r, separators=(",", ":"), ensure_ascii=False).encode())
        for r in results
    )


def summary(xs):
    return {
        "median": round(statistics.median(xs), 3),
        "p95": round(sorted(xs)[math.ceil(len(xs) * 0.95) - 1], 3),
    }


def trial(site, implementation, count, args):
    with tempfile.TemporaryDirectory() as home, ExitStack() as stack:
        profile = Path(home)
        bench = stack.enter_context(browser(profile, site))
        port = int((profile / "DevToolsActivePort").read_text().splitlines()[0])
        time.sleep(0.35)
        begin = time.monotonic()
        clients = []
        for _ in range(count):
            if implementation == "node":
                dev = stack.enter_context(
                    Client(
                        [
                            BACKUP / "devtools/node_modules/.bin/chrome-devtools-mcp",
                            "--no-usage-statistics",
                            "--no-performance-crux",
                            "--browserUrl",
                            f"http://127.0.0.1:{port}",
                        ],
                        HOME=home,
                    )
                )
                read = stack.enter_context(
                    Client(
                        ["node", BACKUP / "index.js", "--userDataDir", home], HOME=home
                    )
                )
            else:
                dev = read = stack.enter_context(
                    Client([ROOT / "target/release/browser-mcp", "--userDataDir", home])
                )
            clients.append((dev, read))
        startup = time.monotonic() - begin
        pids = {c.process.pid for pair in clients for c in pair}
        samples = []
        stop = threading.Event()

        def monitor():
            while not stop.is_set():
                samples.append(sample(pids))
                stop.wait(0.1)

        thread = threading.Thread(target=monitor, daemon=True)
        thread.start()
        try:
            with concurrent.futures.ThreadPoolExecutor(count) as pool:

                def simultaneous(fn):
                    barrier = threading.Barrier(count)

                    def synchronized(pair):
                        barrier.wait(timeout=30)
                        return fn(pair)

                    start_time = time.monotonic()
                    data = list(pool.map(synchronized, clients))
                    return (time.monotonic() - start_time) * 1000, sum(data)

                def first(pair):
                    assert site in json.dumps(pair[0].tool("list_pages"))
                    read = pair[1].tool("get_page_text", selector="#known")
                    assert (
                        json.loads(read["content"][0]["text"])["content"]
                        == "Read this page"
                    )
                    return 0

                initial, _ = simultaneous(first)
                idle_start = sample(pids)
                offset = len(samples)
                time.sleep(args.idle)
                idle_end = sample(pids)
                idle = samples[offset:] or [idle_end]
                result = {
                    "implementation": implementation,
                    "clients": count,
                    "startup_ms": round(1000 * startup, 3),
                    "first_ms": round(initial, 3),
                    "idle_s": args.idle,
                    "idle_cpu_s": round(idle_end["cpu_s"] - idle_start["cpu_s"], 3),
                    "processes": idle_end["processes"],
                    "idle_rss_kib": round(statistics.mean(s["rss_kib"] for s in idle)),
                    "idle_pss_kib": round(statistics.mean(s["pss_kib"] for s in idle)),
                }
                for batch in [False, True] if implementation == "rust" else [False]:

                    def run(pair, batch=batch):
                        return sum(calls(pair, site, batch) for _ in range(args.repeat))

                    for _ in range(args.warmup):
                        simultaneous(run)
                    cpu = sample(pids)["cpu_s"]
                    times, sizes = zip(*(simultaneous(run) for _ in range(args.trials)))
                    result["batch" if batch else "ordinary"] = {
                        "wall_ms": summary(times),
                        "bytes": summary(sizes),
                        "successes": len(times),
                        "calls_per_trial": (1 if batch else 4) * count * args.repeat,
                        "cpu_s": round(sample(pids)["cpu_s"] - cpu, 3),
                    }
                result["peak_rss_kib"] = max(s["rss_kib"] for s in samples)
                result["peak_pss_kib"] = max(s["pss_kib"] for s in samples)
                return result
        finally:
            stop.set()
            thread.join()
            bench.terminate()
            bench.wait(timeout=8)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--idle", type=int, default=60)
    parser.add_argument("--warmup", type=int, default=5)
    parser.add_argument("--trials", type=int, default=30)
    parser.add_argument("--repeat", type=int, default=20)
    parser.add_argument("--rust-only", action="store_true")
    parser.add_argument("--clients", type=int, nargs="+", default=[1, 3])
    args = parser.parse_args()
    OUT.mkdir(exist_ok=True)
    site = start()
    for count in args.clients:
        for implementation in (
            ["rust"]
            if args.rust_only
            else ["rust", "node"]
            if count == 1
            else ["node", "rust"]
        ):
            print("Starting", implementation, count, flush=True)
            result = trial(site, implementation, count, args)
            (OUT / f"bench-{implementation}-{count}.json").write_text(
                json.dumps(result, indent=2) + "\n"
            )
            print(result, flush=True)
