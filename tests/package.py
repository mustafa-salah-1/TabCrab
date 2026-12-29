"""Linux clean installation, restart and rollback check using rootless Podman."""

import os
import shutil
import subprocess
import tarfile
import tempfile
import time
from pathlib import Path

from client import Client
from live import ROOT, browser, start, workflow

IMAGE = "registry.fedoraproject.org/fedora-minimal:45"
ARTIFACTS = ROOT / "artifacts"


def verify():
    site = start()
    with tempfile.TemporaryDirectory() as tmp:
        profile = Path(tmp) / "profile"
        profile.mkdir()
        stage = Path(tmp) / "stage"
        stage.mkdir()
        package = max(
            ARTIFACTS.glob("browser-mcp-*-linux-x86_64.tar.gz"),
            key=lambda p: p.stat().st_mtime,
        )
        subprocess.run(
            ["sha256sum", "-c", package.name + ".sha256"], cwd=ARTIFACTS, check=True
        )
        with tarfile.open(package) as archive:
            archive.extractall(stage, filter="data")
        current = package.name.removesuffix(".tar.gz")
        previous = Path(os.environ["PREVIOUS_BIN"]).resolve()
        shutil.copy2(previous, stage / "previous")
        with browser(profile, site):
            shutil.copyfile(
                profile / "DevToolsActivePort", stage / "DevToolsActivePort"
            )
            # Only the local disposable port file and two builds are mounted.
            base = [
                "podman",
                "run",
                "--pull=never",
                "-i",
                "--rm",
                "--network=host",
                "--read-only",
                "--tmpfs",
                "/opt:rw,exec,size=64m",
                "--cap-drop=all",
                "--security-opt=no-new-privileges",
                "-v",
                f"{stage}:/install:ro,Z",
                IMAGE,
                "/bin/sh",
                "-ec",
            ]
            for before, candidate in (
                ("previous", current + "/browser-mcp"),
                (current + "/browser-mcp", "previous"),
            ):
                cmd = base + [
                    (
                        "! command -v node && ! command -v cargo || exit 1\n"
                        'cp /install/"$2" /opt/previous\n'
                        'cp /install/"$1" /opt/selected\n'
                        "chmod 755 /opt/previous /opt/selected\n"
                        "ln -s /opt/previous /opt/browser-mcp\n"
                        "ln -sfn /opt/selected /opt/browser-mcp\n"
                        "exec /opt/browser-mcp --userDataDir /install"
                    ),
                    "release",
                    candidate,
                    before,
                ]
                with Client(cmd) as client:
                    workflow(client, site)
                time.sleep(0.1)
                print("Clean Linux fixture passed", candidate)


if __name__ == "__main__":
    verify()
