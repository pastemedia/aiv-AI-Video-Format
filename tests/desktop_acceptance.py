"""Exercise the portable CLI from a clean folder with only the compiled AIV."""
import json
from pathlib import Path
import shutil
import subprocess
import tempfile

repo = Path(__file__).resolve().parents[1]
cli = (repo / "target/release/aiv").resolve()
if not cli.exists():
    cli = cli.with_suffix(".exe")


def run(*args, success=True):
    result = subprocess.run([cli, *args], cwd=work, capture_output=True, timeout=180)
    assert (result.returncode == 0) == success, (args, result.stderr)
    return result.stdout


with tempfile.TemporaryDirectory() as folder:
    work = Path(folder)
    source = repo / "examples/sunrise"
    run("compile", source, "--out", "sample.aiv")
    playback = work / "offline"
    playback.mkdir()
    original = playback / "sample.aiv"
    shutil.copyfile(work / "sample.aiv", original)
    work = playback
    assert json.loads(run("validate", original, "--strict", "--json"))["frames"] == 300
    assert run("inspect", original, "--source") == (source / "video.txt").read_bytes()
    run("render", original, "--at", "5s", "--out", "before.png")
    run("edit", original, "--patch", source / "red.json", "--out", "red.aiv")
    run("render", "red.aiv", "--at", "5s", "--out", "after.png")
    before = (work / "before.png").read_bytes()
    assert before != (work / "after.png").read_bytes()
    run("render", "red.aiv", "--at", "5s", "--out", "before.png", success=False)
    assert (work / "before.png").read_bytes() == before
    manifest = json.loads(run("inspect", original, "--manifest"))
    assert manifest["assets"] == json.loads(run("inspect", "red.aiv", "--manifest"))["assets"]
    bad = bytearray(original.read_bytes())
    bad[len(bad) // 2] ^= 1
    (work / "bad.aiv").write_bytes(bad)
    run("validate", "bad.aiv", "--strict", success=False)

    if shutil.which("ffmpeg") and shutil.which("ffprobe"):
        run("render", original, "--out", "all.mp4")
        probe = json.loads(subprocess.check_output([
            "ffprobe", "-v", "error", "-of", "json", "-show_streams", work / "all.mp4"
        ]))["streams"][0]
        assert int(probe["nb_frames"]) == 300 and float(probe["duration"]) == 10
        assert [probe["width"], probe["height"]] == [1920, 1080]

    # Rebuild the older timeline project from extracted assets alone.
    timeline = repo / "examples/output/timeline.aiv"
    project = work / "timeline"
    project.mkdir()
    (project / "video.txt").write_bytes(run("inspect", timeline, "--source"))
    for alias, ext in [("sync", "aivmj"), ("sync_audio", "wav"), ("iris", "svg")]:
        media = work / ("extracted." + ext)
        run("extract", timeline, "--asset", alias, "--out", media)
        run("import", media, "--as", alias, "--project", project)
        assert (project / "assets" / f"{alias}.{ext}").read_bytes() == media.read_bytes()
    run("compile", project, "--out", "roundtrip.aiv")
    run("validate", "roundtrip.aiv", "--strict")
    for path, png in [(timeline, "legacy.png"), ("roundtrip.aiv", "rebuilt.png")]:
        run("render", path, "--at", "7s", "--out", png)
    assert (work / "legacy.png").read_bytes() == (work / "rebuilt.png").read_bytes()
    print("Portable authoring, recovery from media, edits and corruption checks passed")
