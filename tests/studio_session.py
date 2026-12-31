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
recovery = tempfile.TemporaryDirectory()
process = subprocess.Popen([str(release / ("aiv-studio" + suffix)), "--no-browser"],
                           env=dict(os.environ, AIV_RECOVERY_DIR=recovery.name),
                           stdout=subprocess.PIPE, text=True)
try:
    base = process.stdout.readline().split()[-1]
    address = urlsplit(base)
    assert address.hostname == "127.0.0.1"
    origin = f"http://{address.netloc}"

    def send(path, data=b"", sender=origin, host=None):
        headers = {}
        if sender is not None:
            headers["Origin"] = sender
        if host is not None:
            headers["Host"] = host
        request = Request(base + path, data, headers=headers)
        with client.open(request, timeout=15) as response:
            assert response.headers.get("X-Content-Type-Options") == "nosniff"
            return response.read()

    corrupt_png = b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR\x00\x00\x00\x01\x00\x00\x00\x01"
    for path, data, sender, host, status in [
        ("state", b"", "https://example.com", None, 403),
        ("state", b"", None, None, 403),
        ("state", b"", origin, "evil.example", 403),
        ("edit/0", b"Invalid draft", origin, None, 400),
        ("asset/0/badpng", corrupt_png, origin, None, 400),
        ("save/9", b"", origin, None, 400),
    ]:
        try:
            send(path, data, sender, host)
        except HTTPError as error:
            assert error.code == status, (path, error.code, status)
        else:
            raise AssertionError(path)

    initial = json.loads(send("state"))
    assert initial["revision"] == 0
    assert "badpng" not in initial["assets"]
    assert not initial["recover"]
    text = initial["source"].replace('"Orbit"', '"Eclipse"').encode()
    assert text != initial["source"].encode()
    updated = json.loads(send("edit/0", text))
    assert updated["revision"] == 1
    assert updated["autosave"] == "Autosaved" and updated["recover"]
    try:
        send("edit/1", b"Invalid source")
    except HTTPError as error:
        assert error.code == 400
    else:
        raise AssertionError("invalid source accepted")
    assert len(send("frame/1/10")) == 960 * 540 * 4
    with tempfile.TemporaryDirectory() as folder:
        package = Path(folder) / "edit.aiv"
        package.write_bytes(send("save/1"))
        subprocess.run([str(release / ("aiv" + suffix)), "validate", str(package), "--strict"], check=True)
        reopened = json.loads(send("open/1", package.read_bytes()))
        assert reopened["source"].encode() == text
    blank = json.loads(send("new/2"))
    recovered = json.loads(send("recover/" + str(blank["revision"])))
    assert recovered["source"].encode() == text
    clip_rev = recovered["revision"]
    uploaded = json.loads(send(f"asset/{clip_rev}/rideclip", (root / "examples/ride.aivmj").read_bytes()))
    assert uploaded["info"]["duration"] > 0 and uploaded["info"]["size"]
finally:
    process.terminate()
    process.wait(timeout=10)
    recovery.cleanup()
