"""End-to-end offline Studio release test. Requires Playwright, Chromium and FFmpeg."""
from pathlib import Path
import json
import os
import re
import shutil
import subprocess
import tempfile

from playwright.sync_api import sync_playwright, expect


def exercise(page, folder):
    errors = []
    page.on("pageerror", lambda error: errors.append(str(error)))
    page.on("dialog", lambda dialog: dialog.accept(dialog.default_value))
    source = page.locator("#source")
    modal = page.locator("#sheet")

    def press(name):
        page.get_by_role("button", name=name, exact=True).click()

    def fill(name, value):
        modal.get_by_label(name, exact=True).fill(value)

    def export(kind):
        press("Export")
        modal.get_by_label("Format").select_option(kind)
        with page.expect_download(timeout=90000) as download:
            press("Export file")
        path = folder / ("movie." + kind)
        download.value.save_as(path)
        return path

    expect(page.locator("#status")).to_have_text("Source synchronized")
    original = source.input_value()
    press("AI story")
    press("Effects demo")
    expect(modal.get_by_label("Storyboard JSON")).to_have_value(re.compile("Lantern Drift"))
    modal.get_by_role("button", name="Preview", exact=True).click()
    expect(modal.locator("canvas")).to_be_visible()
    press("Apply storyboard")
    expect(modal).to_be_hidden()
    expect(source).to_have_value(re.compile("Transition: iris 820ms"))
    page.locator("#layers button").filter(has_text="hero__layer2").first.click()
    expect(page.get_by_label("Blur", exact=True)).to_have_value("14")
    page.get_by_label("Blur", exact=True).fill("6")
    page.get_by_label("Blur", exact=True).press("Tab")
    expect(source).to_have_value(re.compile("Shadow: 4,9 6 "))
    press("Undo (Ctrl+Z)")
    expect(source).to_have_value(re.compile("Shadow: 4,9 14 "))
    press("Undo (Ctrl+Z)")
    expect(source).to_have_value(original)
    press("AI story")
    press("Dialogue demo")
    expect(modal.get_by_label("Storyboard JSON")).to_have_value(re.compile("A star for Pip"))
    modal.get_by_role("button", name="Preview", exact=True).click()
    expect(modal.locator("canvas")).to_be_visible()
    press("Apply storyboard")
    expect(modal).to_be_hidden()
    expect(source).to_have_value(re.compile("Clip thanks from 2950ms"))
    expect(source).to_have_value(re.compile("Move cameraPan"))
    expect(source).to_have_value(re.compile("Object stella__neck group"))
    press("Undo (Ctrl+Z)")
    expect(source).to_have_value(original)
    press("AI story")
    press("Voice demo")
    expect(modal.get_by_label("Storyboard JSON")).to_have_value(re.compile("Stella catches"))
    modal.get_by_role("button", name="Preview", exact=True).click()
    expect(modal.locator("canvas")).to_be_visible()
    press("Apply storyboard")
    expect(modal).to_be_hidden()
    expect(source).to_have_value(re.compile("Clip stella from 0ms"))
    expect(source).to_have_value(re.compile("Scale hero__face__mouth"))
    press("Undo (Ctrl+Z)")
    expect(source).to_have_value(original)
    press("AI story")
    press("Character demo")
    expect(modal.get_by_label("Storyboard JSON")).to_have_value(re.compile("Hello, Pip"))
    modal.get_by_role("button", name="Preview", exact=True).click()
    expect(modal.locator("canvas")).to_be_visible()
    press("Apply storyboard")
    expect(modal).to_be_hidden()
    expect(source).to_have_value(re.compile("Parent: pip__rightForearm"))
    page.locator("#layers button").filter(has_text="pip__rightHand").first.click()
    expect(page.get_by_role("combobox", name="Parent", exact=True)).to_have_value("pip__rightForearm")
    expect(page.locator(".pivotDot")).to_have_count(1)
    press("Undo (Ctrl+Z)")
    expect(source).to_have_value(original)
    press("AI story")
    fill("Storyboard JSON", '{"title":"Demo","scenes":[{"duration":3,"layers":[{"kind":"circle"}]}]}')
    modal.get_by_role("button", name="Preview", exact=True).click()
    expect(modal.locator(".error")).to_contain_text("missing radius")
    assert original == source.input_value()
    press("Try example")
    expect(modal.get_by_label("Storyboard JSON")).to_have_value(re.compile("Solar drift"))
    modal.get_by_role("button", name="Preview", exact=True).click()
    expect(modal.locator("canvas")).to_be_visible()
    assert original == source.input_value()
    with page.expect_download() as saved:
        press("Save reply")
    assert json.loads(saved.value.path().read_text()) == json.loads(Path("examples/story.json").read_text())
    press("Apply storyboard")
    expect(modal).to_be_hidden()
    expect(source).to_have_value(re.compile("Form: hexagon"))
    press("Undo (Ctrl+Z)")
    expect(source).to_have_value(original)
    press("AI story")
    press("SVG demo")
    expect(modal.get_by_label("Storyboard JSON")).to_have_value(re.compile("Paper flight"))
    modal.get_by_role("button", name="Preview", exact=True).click()
    expect(modal.locator("canvas")).to_be_visible()
    expect(page.locator("#assets")).not_to_contain_text("plane")
    press("Apply storyboard")
    expect(modal).to_be_hidden()
    expect(page.locator("#assets")).to_contain_text("plane")
    expect(source).to_have_value(re.compile("Asset: plane"))
    press("AI story")
    still = {"title":"Art test","scenes":[{"duration":2,"layers":[
        {"kind":"image","asset":"solar","size":[1280,720]}]}]}
    fill("Storyboard JSON", json.dumps(still))
    modal.get_by_role("button", name="Preview", exact=True).click()
    expect(modal.locator(".error")).to_contain_text("missing asset solar")
    page.locator("#storyImages").set_input_files("examples/output/solar.png")
    modal.get_by_role("button", name="Preview", exact=True).click()
    expect(modal.locator("canvas")).to_be_visible()
    press("Apply storyboard")
    expect(modal).to_be_hidden()
    expect(source).to_have_value(re.compile("Asset: solar"))
    press("Undo (Ctrl+Z)")
    expect(source).to_have_value(re.compile("Asset: plane"))
    press("New")
    expect(source).to_have_value(re.compile("Untitled"))
    press("Project")
    fill("Width", "640")
    fill("Height", "360")
    fill("Frame rate", "24")
    fill("Project title", "Offline test")
    press("Apply settings")
    expect(modal).to_be_hidden()
    assert "Size: 640x360" in source.input_value()
    press("Edit scene")
    fill("Scene name", "intro")
    fill("Scene length (s)", "2")
    press("Apply scene")
    expect(modal).to_be_hidden()
    press("Duplicate")
    expect(page.locator("#scenes button")).to_have_count(2)
    press("Earlier")
    expect(page.locator("#scenes button").first).to_contain_text("scene1")
    press("Later")
    expect(page.locator("#scenes button").first).to_contain_text("intro")
    press("Delete")
    expect(page.locator("#scenes button")).to_have_count(1)
    page.locator("#asset").set_input_files("examples/output/sync.mp4")
    expect(page.locator("#rail .audio")).to_be_visible(timeout=30000)
    page.locator("#rail .audio button").click()
    fill("Gain", "7")
    press("Apply audio")
    expect(modal.locator(".error")).to_be_visible()
    fill("Gain", "0.6")
    fill("Fade in (s)", "0.1")
    press("Apply audio")
    expect(modal).to_be_hidden()
    assert "gain 0.6 fade 100ms" in source.input_value()
    assert export("txt").read_text() == source.input_value()
    assert export("wav").stat().st_size == 44 + 48000 * 4 * 2
    press("Export")
    press("Export file")
    press("Cancel export")
    expect(modal).to_be_hidden(timeout=30000)
    movie = export("mp4")
    streams = json.loads(subprocess.check_output([
        "ffprobe", "-v", "error", "-show_streams", "-of", "json", movie
    ]))["streams"]
    video, audio = streams
    assert (video["width"], video["height"], video["nb_frames"]) == (640, 360, "48")
    assert audio["codec_name"] == "aac" and abs(float(audio["duration"]) - 2) < .02
    press("sync")
    press("Add to scene")
    expect(page.locator("#layers button")).to_have_count(2)
    press("Undo (Ctrl+Z)")
    expect(page.locator("#layers button")).to_have_count(1)
    page.locator("#file").set_input_files("examples/output/sunrise.aiv")
    expect(source).to_have_value(re.compile("A simple sunrise"))
    press("Source")
    page.locator("#patchFile").set_input_files("examples/sunrise/red.json")
    expect(modal.locator("canvas")).to_be_visible()
    press("Show original")
    assert "#F18B32" in source.input_value()
    press("Apply patch")
    expect(source).to_have_value(re.compile("#E34935"))
    page.locator("#patchFile").set_input_files("examples/sunrise/red.json")
    expect(page.locator("#status")).to_contain_text("patch conflict")
    expect(modal).to_be_hidden()
    assert not errors, errors


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as tmp, sync_playwright() as driver:
        process = subprocess.Popen(
            ["target/release/aiv-studio", "--no-browser"],
            stdout=subprocess.PIPE, text=True,
            env=dict(os.environ, AIV_RECOVERY_DIR=tmp),
        )
        try:
            browser = driver.chromium.launch(executable_path=shutil.which("google-chrome") or shutil.which("chromium"))
            page = browser.new_page(viewport={"width": 1280, "height": 800})
            page.goto(process.stdout.readline().split()[-1])
            exercise(page, Path(tmp))
            browser.close()
            print("Studio browser workflow passed")
        finally:
            process.terminate()
            process.wait(timeout=10)
