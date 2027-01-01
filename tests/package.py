"""Assemble native desktop artifacts after the conformance checks pass."""
import hashlib
import json
from pathlib import Path
import platform
import shutil
import subprocess
import tempfile

staging = tempfile.TemporaryDirectory(dir="target")
root = Path(staging.name)
for name in ["examples", "spec", "docs"]:
    shutil.copytree(name, root / name)
for path in Path(".").glob("*.md"):
    shutil.copy(path, root)
notice = Path("crates/aiv-assets/fonts/NOTICE")
(root / notice.parent).mkdir(parents=True)
shutil.copy(notice, root / notice)
system = platform.system()
binary = "aiv.exe" if system == "Windows" else "aiv"
shutil.copy(Path("target/release") / binary, root)
player = "aiv-player.exe" if system == "Windows" else "aiv-player"
shutil.copy(Path("target/release") / player, root)
studio = "aiv-studio.exe" if system == "Windows" else "aiv-studio"
shutil.copy(Path("target/release") / studio, root)
metadata = json.loads(subprocess.check_output(
    ["cargo", "metadata", "--locked", "--format-version", "1"]))
for package in metadata["packages"]:
    if not package["source"]:
        continue
    crate = Path(package["manifest_path"]).parent
    dest = root / "licenses" / crate.name
    if package["name"] == "sdl2-sys":
        dest.mkdir(exist_ok=True, parents=True)
        shutil.copy(crate / "SDL/LICENSE.txt", dest / "SDL-LICENSE.txt")
    for f in crate.iterdir():
        if f.is_file() and f.name.upper().startswith(
                ("LICENSE", "COPYING", "NOTICE", "COPYRIGHT", "AUTHORS")):
            dest.mkdir(exist_ok=True, parents=True)
            shutil.copy(f, dest)
sysroot = Path(subprocess.check_output(["rustc", "--print", "sysroot"], text=True).strip())
for f in (sysroot / "share/doc/rust").glob("COPYRIGHT*"):
    shutil.copy(f, root / "licenses")
arch = {"AMD64":"x64", "x86_64":"x64"}.get(platform.machine(), platform.machine())
name = f"target/Omega-AIV-{system.replace('Darwin', 'macOS')}-{arch}"
archive = shutil.make_archive(name, "zip" if system == "Windows" else "gztar", root)
staging.cleanup()

# Exercise exactly what a user gets after unpacking, independent of the checkout.
with tempfile.TemporaryDirectory() as tmp:
    shutil.unpack_archive(archive, tmp)
    cli = str(Path(tmp) / binary)
    for exe in (binary, studio):
        subprocess.run([str(Path(tmp) / exe), "--version"], cwd=tmp, check=True)
    for project in ("sunrise", "replay", "focus", "ripple", "signal", "beacon", "ramble", "lagoon", "gust", "ferry", "ascent", "vigil", "avenue", "parade", "glance", "compass", "hurdles", "arrival", "together", "relay", "glow", "keepsake", "chime", "summit", "crew", "roundtable", "afterhours", "rendezvous", "crossing", "parcel", "keyring", "nightshift", "firefly", "cascade", "spotlight", "kindness", "starlight", "starparty", "promenade", "crosswind", "slipstream"):
        subprocess.run([cli, "validate", f"examples/output/{project}.aiv",
                        "--strict", "--json"], cwd=tmp, check=True)
    focus = "examples/output/focus.aiv"
    subprocess.run([cli, "render", focus, "--at", "7199s", "--out", "last.png"],
                   cwd=tmp, check=True)
    report = json.loads(subprocess.check_output(
        [cli, "benchmark", focus, "--samples", "3", "--json"], cwd=tmp))
    assert report["samples"] == 3 and report["frames"] == 14400

digest = hashlib.sha256(Path(archive).read_bytes()).hexdigest()
Path(archive + ".sha256").write_text(f"{digest}  {Path(archive).name}\n", encoding="ascii")
