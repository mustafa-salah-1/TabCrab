"""Collect Linux dependency notices from the exact locked Cargo source tree."""

import json
import subprocess
from pathlib import Path

metadata = json.loads(
    subprocess.check_output(
        [
            "cargo",
            "metadata",
            "--locked",
            "--format-version",
            "1",
            "--filter-platform",
            "x86_64-unknown-linux-gnu",
        ]
    )
)
for package in sorted(metadata["packages"], key=lambda p: p["name"]):
    if not package["source"]:
        continue
    root = Path(package["manifest_path"]).parent
    files = sorted(
        p
        for p in root.iterdir()
        if p.is_file()
        and p.name.lower().startswith(("license", "licence", "notice", "copying"))
    )
    if (
        not files
        and package["name"] in ("vsimd", "uuid-simd")
        and package["version"] == "0.8.0"
    ):
        files = [Path("licenses/simd-MIT.txt")]
    if not files:
        raise ValueError("Missing notice for " + package["name"])
    print(
        package["name"],
        package["version"],
        package["license"],
        package["repository"] or "",
    )
    for path in files:
        print(path.name)
        print(path.read_text(encoding="utf-8"))
    print("-" * 72)
