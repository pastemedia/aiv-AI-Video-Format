"""Exercise the packaged Studio API on a real ephemeral loopback port."""
from pathlib import Path
import json
import os
import subprocess
import tempfile
from urllib.error import HTTPError
from urllib.parse import urlsplit
from urllib.request import Request, build_opener, ProxyHandler

root = Path(__file__).resolve().parents[1]
release = root / "target/release"
suffix = ".exe" if os.name == "nt" else ""
client = build_opener(ProxyHandler({}))
process = subprocess.Popen([str(release / ("aiv-studio" + suffix)), "--no-browser"],
                           stdout=subprocess.PIPE, text=True)
try:
    base = process.stdout.readline().split()[-1]
    address = urlsplit(base)
    assert address.hostname == "127.0.0.1"
    origin = f"http://{address.netloc}"

    def send(path, data=b"", sender=origin):
        request = Request(base + path, data, headers={"Origin": sender})
        with client.open(request, timeout=15) as response:
            return response.read()

    for path, data, sender, status in [
        ("state", b"", "https://example.com", 403),
        ("edit/0", b"Invalid draft", origin, 400),
        ("save/9", b"", origin, 400),
    ]:
        try:
            send(path, data, sender)
        except HTTPError as error:
            assert error.code == status
        else:
            raise AssertionError(path)

    initial = json.loads(send("state"))
    assert initial["revision"] == 0
    text = initial["source"].replace('"Orbit"', '"Eclipse"').encode()
    assert text != initial["source"].encode()
    updated = json.loads(send("edit/0", text))
    assert updated["revision"] == 1
    assert len(send("frame/1/10")) == 960 * 540 * 4
    with tempfile.TemporaryDirectory() as folder:
        package = Path(folder) / "edit.aiv"
        package.write_bytes(send("save/1"))
        subprocess.run([str(release / ("aiv" + suffix)), "validate", str(package), "--strict"], check=True)
        reopened = json.loads(send("open/1", package.read_bytes()))
        assert reopened["source"].encode() == text
finally:
    process.terminate()
    process.wait(timeout=10)
