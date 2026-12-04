"""Verify an in-note image across isolated browser profiles and a native checkout."""

import json
import subprocess
from functools import partial
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from tempfile import TemporaryDirectory
from threading import Thread


WORKSPACE = Path(__file__).resolve().parents[2]
BIN = WORKSPACE / "target/debug"


class StaticSite(SimpleHTTPRequestHandler):
    def log_message(self, *_):
        pass


def cli(*args, output=None):
    subprocess.run([BIN / "arx-space", *args], stdout=output or subprocess.DEVNULL, check=True)


def check(directory, relay, site):
    owner = directory / "owner.json"
    peer = directory / "peer.json"
    address = directory / "address"
    public = directory / "public"
    cli("create", relay, owner)
    with address.open("wb") as stream:
        cli("address", owner, output=stream)
    with public.open("wb") as stream:
        cli("device", address, peer, output=stream)
    cli("grant", owner, public)

    vault = directory / "vault"
    vault.mkdir()
    blocks = [
        {"type": "paragraph", "attrs": {"arxId": "intro"}, "content": [{"type": "text", "text": "Карта для группы"}]},
        {"type": "image_block", "attrs": {"arxId": "photo", "width": 100}},
    ]
    name = "Маршрут.arx"
    (vault / name).write_text(json.dumps({"version": 1, "doc": {"type": "doc", "content": blocks}}), encoding="utf-8")
    cli("sync", owner, vault, directory / "author-device")
    subprocess.run(["node", Path(__file__).with_suffix(".mjs"), site, owner, peer], check=True)

    checkout = directory / "peer-vault"
    cli("sync", peer, checkout, directory / "peer-device")
    received = json.loads((checkout / name).read_text(encoding="utf-8"))
    assert received["doc"]["content"][1]["attrs"]["name"] == "Схема.png"
    assert len(list(checkout.rglob("Схема.png.arxlfs"))) == 1
    print("Independent Rust client received the page and its LFS pointer.")


if __name__ == "__main__":
    handler = partial(StaticSite, directory=WORKSPACE / "target/site")
    with TemporaryDirectory(prefix="arx-compose-room-") as tmp, ThreadingHTTPServer(("127.0.0.1", 0), handler) as http:
        directory = Path(tmp)
        Thread(target=http.serve_forever, daemon=True).start()
        with subprocess.Popen(
            [BIN / "arx-relay", "127.0.0.1:0", directory / "relay.json"], stdout=subprocess.PIPE, text=True
        ) as process:
            try:
                status = process.stdout.readline()
                if not status.startswith("Relay listening at "):
                    raise RuntimeError("The test relay did not start")
                check(directory, status.removeprefix("Relay listening at ").strip(), f"http://127.0.0.1:{http.server_port}/")
            finally:
                process.terminate()
                http.shutdown()
