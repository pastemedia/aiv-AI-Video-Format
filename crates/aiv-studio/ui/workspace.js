// Modal edits use the same revision checks, history and compiler as source edits.
const sheet = $("sheet"),
  fields = $("fields"),
  actions = $("actions");
function message(text, error = false) {
  $("feedback").textContent = text;
  $("feedback").classList.toggle("error", error);
}
function dialog(title) {
  pause();
  fields.replaceChildren();
  actions.replaceChildren();
  $("sheetTitle").textContent = title;
  $("dismiss").disabled = false;
  $("dismiss").onclick = () => sheet.close();
  sheet.oncancel = null;
  message("");
  sheet.showModal();
}
function action(name, fn, primary = false) {
  const b = button(actions, name, async () => {
    try {
      await fn();
    } catch (e) {
      message(e.message, true);
    }
  });
  b.classList.toggle("primary", primary);
  return b;
}
function field(parent, label, value, type = "number") {
  const i = input(parent, label, value, () => {}, type);
  i.required = true;
  i.onchange = null;
  return i;
}
function numberValue(i) {
  if (!i.reportValidity())
    throw Error("Enter a valid " + i.getAttribute("aria-label"));
  return i.valueAsNumber;
}
async function commit(a, options = {}) {
  if (guard()) return;
  actions.inert = fields.inert = true;
  $("dismiss").disabled = true;
  sheet.oncancel = (e) => e.preventDefault();
  try {
    if (await edit(join(a), options)) sheet.close();
    else message($("status").textContent, true);
  } finally {
    actions.inert = fields.inert = false;
    $("dismiss").disabled = false;
    sheet.oncancel = null;
  }
}
function headerValue(a, name, value) {
  const i = a.findIndex((l) =>
    new RegExp("^\\s*" + name + "\\s*:", "i").test(l),
  );
  a[i] = name + ": " + value + a[i].slice(code(a[i]).trimEnd().length);
}
$("project").onclick = () => {
  if (guard()) return;
  dialog("Project settings");
  const title = field(fields, "Project title", m.title, "text");
  const row = el("div", fields, undefined, "row");
  const width = field(row, "Width", m.size[0]),
    height = field(row, "Height", m.size[1]);
  const fpsInput = field(
    fields,
    "Frame rate",
    m.fps[1] === 1 ? m.fps[0] : m.fps.join("/"),
    "text",
  );
  const length = field(fields, "Project duration (s)", fmt(m.duration / 48000));
  message(
    "Canvas size keeps layer coordinates unchanged. Project duration must cover every scene. Change individual scene lengths in Properties.",
  );
  action(
    "Apply settings",
    () => {
      const a = lines(),
        rate = fpsInput.value.trim();
      if (!/^\d+(?:\/\d+)?$/.test(rate))
        throw Error("Use a frame rate such as 30 or 30000/1001.");
      headerValue(a, "Title", JSON.stringify(title.value));
      headerValue(a, "Size", numberValue(width) + "x" + numberValue(height));
      headerValue(a, "FPS", rate);
      headerValue(a, "Duration", ms(Math.round(numberValue(length) * 48000)));
      const [n, d = 1] = rate.split("/");
      return commit(a, { frame: Math.floor((tick() * n) / d / 48000) });
    },
    true,
  );
};
function sceneTools(p) {
  const tools = el("div", p, undefined, "row sceneTools");
  button(tools, "Edit scene", () => sceneSheet(), "scene");
  button(tools, "Duplicate", () => arrange("copy"), "copy");
  const row = el("div", p, undefined, "row sceneTools");
  button(row, "Earlier", () => arrange("earlier"), "up").disabled =
    scene === m.scenes[0];
  button(row, "Later", () => arrange("later"), "down").disabled =
    scene === m.scenes.at(-1);
  button(
    row,
    "Delete",
    () => {
      if (confirm("Delete scene " + scene.id + " and its layers?"))
        arrange("delete");
    },
    "trash",
  ).disabled = m.scenes.length === 1;
  if (scene.audio?.length) {
    el("h4", p, "Audio clips");
    scene.audio.forEach((c, i) =>
      button(
        p,
        c.asset + " · " + fmt((c.end - c.start) / 48000) + "s",
        () => audioSheet(i),
        "sound",
      ),
    );
  }
}
function sceneSheet() {
  dialog("Edit scene");
  const name = field(fields, "Scene name", scene.id, "text");
  const duration = field(
    fields,
    "Scene length (s)",
    fmt((scene.end - scene.start) / 48000),
  );
  message(
    "Later scenes shift with this edit. Trim layers, motion and audio to fit before shortening.",
  );
  action(
    "Apply scene",
    () => {
      if (!/^[a-z][\w-]*$/i.test(name.value))
        throw Error(
          "Use a name starting with a letter, followed by letters, digits, _ or -.",
        );
      const length = Math.round(numberValue(duration) * 48000);
      if (length < 1) throw Error("Choose a positive length.");
      return arrange("edit", name.value, length);
    },
    true,
  );
}
// Keep gaps and comments in their original slots. Only scene headers, duration
// and transitions that no longer have an adjacent predecessor need rewriting.
function arrange(op, id, length) {
  const a = lines(),
    index = m.scenes.indexOf(scene);
  const slots = m.scenes.map((s, i) => {
    const [start, end] = range(a, s);
    return {
      start,
      end,
      gap: s.start - (m.scenes[i - 1]?.end || 0),
      block: a.slice(start, end + 1),
      id: s.id,
      length: s.end - s.start,
    };
  });
  const parts = slots.map((s) => ({ ...s }));
  let target = index;
  if (op === "edit") Object.assign(parts[index], { id, length });
  if (op === "copy") {
    let i = 1;
    while (parts.some((s) => s.id === "scene" + i)) i++;
    parts.splice(++target, 0, { ...parts[index], id: "scene" + i, gap: 0 });
  }
  if (op === "delete") {
    parts.splice(index, 1);
    target = Math.min(index, parts.length - 1);
  }
  if (op === "earlier" || op === "later") {
    target += op === "earlier" ? -1 : 1;
    [parts[target], parts[index]] = [parts[index], parts[target]];
    parts[target].gap = slots[target].gap;
    parts[index].gap = slots[index].gap;
  }
  let clock = 0,
    focus = 0;
  const blocks = parts.map((s, i) => {
    const start = clock + s.gap;
    if (i === target) focus = start;
    clock = start + s.length;
    const b = s.block.slice();
    b[0] =
      "Scene " +
      s.id +
      " from " +
      ms(start) +
      " to " +
      ms(clock) +
      b[0].slice(code(b[0]).trimEnd().length);
    if (!i || s.gap) return b.filter((l) => !/^\s*transition\s*:/i.test(l));
    return b;
  });
  headerValue(a, "Duration", ms(clock + m.duration - m.scenes.at(-1).end));
  const output = [];
  let cursor = 0;
  for (let i = 0; i < slots.length; i++) {
    const { start, end } = slots[i];
    const replacement =
      op === "copy" && i === index
        ? [...blocks[i], "", ...blocks[i + 1]]
        : op === "delete" && i === index
          ? []
          : blocks[
              i +
                (i > index ? (op === "copy" ? 1 : op === "delete" ? -1 : 0) : 0)
            ];
    for (; cursor < start; cursor++) output.push(a[cursor]);
    for (const line of replacement) output.push(line);
    cursor = end + 1;
  }
  const opts = { frame: atTick(focus), selection: "" };
  const result = output.concat(a.slice(cursor));
  return sheet.open ? commit(result, opts) : edit(join(result), opts);
}
function audioSheet(index, isMovie = false) {
  if (guard()) return;
  const clip = isMovie ? m.audio[index] : scene.audio[index],
    a = lines();
  let i = -1;
  if (isMovie) {
    let depth = 0;
    let k = 0;
    for (let lineIdx = 0; lineIdx < a.length; lineIdx++) {
      const t = code(a[lineIdx]).trim();
      if (/^scene\s/i.test(t) || /^object\s/i.test(t)) depth++;
      else if (/^end$/i.test(t) && depth > 0) depth--;
      else if (depth === 0 && /^clip\s/i.test(t) && k++ === index) {
        i = lineIdx;
        break;
      }
    }
  } else {
    const [start, stop] = range(a);
    let k = 0;
    for (let lineIdx = start + 1; lineIdx < stop; lineIdx++) {
      if (/^\s*clip\s/i.test(a[lineIdx]) && k++ === index) {
        i = lineIdx;
        break;
      }
    }
  }
  if (i < 0)
    return fail(Error("Audio source changed. Reselect the scene."));
  dialog((isMovie ? "Movie Audio · " : "Audio · ") + clip.asset);
  const row = () => el("div", fields, undefined, "row");
  let r = row();
  const from = field(r, "Start (s)", fmt(clip.start / 48000)),
    to = field(r, "End (s)", fmt(clip.end / 48000));
  r = row();
  const offset = field(r, "Source offset (s)", fmt((clip.offset || 0) / 48000)),
    gain = field(r, "Gain", clip.gain);
  r = row();
  const fadeIn = field(r, "Fade in (s)", fmt(clip.fade_in / 48000)),
    fadeOut = field(r, "Fade out (s)", fmt(clip.fade_out / 48000));
  r = row();
  const pan = field(r, "Pan", clip.mix?.pan ?? 0),
    duck = field(r, "Duck", clip.mix?.duck ?? 0);
  r = row();
  const reverb = field(r, "Reverb (0–1)", clip.mix?.reverb ?? 0),
    compress = field(r, "Compress (0–1)", clip.mix?.compress ?? 0);
  r = row();
  const lowpass = field(r, "Lowpass Hz (opt)", clip.mix?.lowpass ?? "", "number"),
    highpass = field(r, "Highpass Hz (opt)", clip.mix?.highpass ?? "", "number");
  lowpass.required = false;
  highpass.required = false;
  const role = choice("Voice trigger", [
      ["off", "Off"],
      ["on", "On"],
    ]),
    loop = choice("Loop source", [
      ["off", "Off"],
      ["on", "On"],
    ]);
  role.value = clip.mix?.voice ? "on" : "off";
  loop.value = clip.mix?.loop ? "on" : "off";
  message(
    "Source length " +
      fmt((doc.durations[clip.asset] || 0) / 48000) +
      " s · Gain 0–4 · Pan −1..1 · Duck 0–1 · Reverb/Compress 0–1 · Lowpass 80–20000 Hz · Highpass 20–12000 Hz.",
  );
  action("Remove", () => {
    const b = a.slice();
    b.splice(i, 1);
    return commit(b);
  });
  action("Duplicate", () => {
    const b = a.slice();
    b.splice(i, 0, a[i]);
    return commit(b);
  });
  action(
    "Apply audio",
    () => {
      const time = (x) => ms(Math.round(numberValue(x) * 48000)),
        b = a.slice();
      const mixObj = {
        pan: numberValue(pan),
        duck: numberValue(duck),
        voice: role.value === "on",
        loop: loop.value === "on",
      };
      const rev = numberValue(reverb);
      const comp = numberValue(compress);
      if (rev > 0) mixObj.reverb = rev;
      if (comp > 0) mixObj.compress = comp;
      if (lowpass.value.trim() !== "") mixObj.lowpass = Number(lowpass.value);
      if (highpass.value.trim() !== "") mixObj.highpass = Number(highpass.value);
      const hasMix =
        clip.mix ||
        mixObj.pan ||
        mixObj.duck ||
        mixObj.voice ||
        mixObj.loop ||
        mixObj.reverb ||
        mixObj.compress ||
        mixObj.lowpass !== undefined ||
        mixObj.highpass !== undefined;
      const indent = isMovie ? "" : "  ";
      b[i] =
        indent +
        "Clip " +
        clip.asset +
        " from " +
        time(from) +
        " to " +
        time(to) +
        " offset " +
        time(offset) +
        " gain " +
        numberValue(gain) +
        " fade " +
        time(fadeIn) +
        " " +
        time(fadeOut) +
        (hasMix ? " mix " + JSON.stringify(mixObj) : "") +
        a[i].slice(code(a[i]).trimEnd().length);
      return commit(b, {
        frame: atTick(
          (isMovie ? 0 : scene.start) + Math.round(numberValue(from) * 48000),
        ),
      });
    },
    true,
  );
}
function choice(label, options) {
  const name = el("label", fields, label),
    select = el("select", name);
  for (const [value, text] of options) el("option", select, text).value = value;
  return select;
}
$("export").onclick = () => {
  if (guard()) return;
  dialog("Export media");
  const type = choice("Format", [
    ["mp4", "MP4 · H.264 video"],
    ["wav", "WAV · Stereo PCM"],
    ["fcpxml", "FCPXML 1.10 · Final Cut / Resolve / Premiere"],
    ["otio", "OTIO · OpenTimelineIO (NLE / VFX)"],
    ["bible.json", "Show Bible · Reusable library (.json)"],
    ["sheet.png", "Contact Sheet · 6-panel debug grid (.png)"],
    ["txt", "TXT · Editable source"],
  ]);
  type.options[1].disabled = !doc.audio;
  const preset = choice("Resolution", [
    ["full", "Original · " + m.size.join(" × ")],
    ["1080", "Fit to 1080p"],
    ["720", "Fit to 720p"],
  ]);
  if (m.size.some((v) => v % 2)) preset.value = "1080";
  const bar = el("progress", fields);
  bar.hidden = true;
  bar.setAttribute("aria-label", "Export progress");
  type.onchange = () => {
    preset.parentElement.hidden = type.value !== "mp4";
    message(
      {
        mp4:
          "Uses local FFmpeg. " +
          frames() +
          " frames · " +
          fmt(fps()) +
          " fps" +
          (doc.audio ? " · AAC stereo" : " · Silent"),
        wav: "Full mix at 48 kHz, including fades and scene gaps.",
        fcpxml:
          "Apple FCPXML 1.10 timeline with exact scene ranges, transitions, and audio clips for Final Cut Pro, DaVinci Resolve, and Premiere Pro.",
        otio:
          "OpenTimelineIO JSON timeline for Pixar/VFX pipelines, Resolve, Nuke Studio, and Flame.",
        "bible.json":
          "Portable Show Bible JSON with all reusable characters, props, art assets, and cel animations for future episodes.",
        "sheet.png":
          "6-panel visual contact sheet PNG with bounding boxes, rig pivots, and 5% title-safe margins.",
        txt: "Source only. Save AIV to include assets.",
      }[type.value],
    );
  };
  type.onchange();
  action(
    "Export file",
    async () => {
      const revision = doc.revision;
      let cancelled = false;
      const cancel = async () => {
        if (cancelled) return;
        cancelled = true;
        message("Cancelling…");
        try {
          await api("cancel/" + revision);
        } catch (e) {
          message(e.message, true);
        }
      };
      const mp4 = type.value === "mp4";
      actions.inert = true;
      fields.inert = true;
      $("dismiss").disabled = !mp4;
      $("dismiss").onclick = cancel;
      $("dismiss").textContent = mp4 ? "Cancel export" : "×";
      $("dismiss").setAttribute(
        "aria-label",
        mp4 ? "Cancel export" : "Close dialog",
      );
      sheet.oncancel = (e) => {
        e.preventDefault();
        if (mp4) cancel();
      };
      busy = true;
      flags();
      try {
        let blob;
        if (mp4) {
          message("Preparing video…");
          await api("export/" + revision + "/" + preset.value);
          bar.hidden = false;
          while (true) {
            await new Promise((resolve) => setTimeout(resolve, 250));
            const data = await (await api("progress/" + revision)).json();
            bar.max = data.total;
            bar.value = data.frame;
            if (!cancelled)
              message(
                "Rendering " + data.frame + " of " + data.total + " frames",
              );
            if (data.ready) break;
          }
          if (cancelled) return;
          $("dismiss").disabled = true;
          sheet.oncancel = (e) => e.preventDefault();
          message("Preparing download…");
          blob = await (await api("movie/" + revision)).blob();
        } else if (type.value === "wav") {
          blob = await (await api("audio/" + revision)).blob();
        } else if (type.value === "fcpxml" || type.value === "otio") {
          blob = await (
            await api("export-nle/" + revision + "/" + type.value)
          ).blob();
        } else if (type.value === "bible.json") {
          blob = await (await api("library/" + revision + "/export")).blob();
        } else if (type.value === "sheet.png") {
          blob = await (await api("sheet/" + revision + "/overlay")).blob();
        } else blob = new Blob([doc.source], { type: "text/plain" });
        const a = document.createElement("a");
        a.download =
          (m.title.replace(/[^A-Za-z0-9_-]+/g, "-").slice(0, 60) || "studio") +
          "." +
          type.value;
        a.href = URL.createObjectURL(blob);
        a.click();
        setTimeout(() => URL.revokeObjectURL(a.href), 30000);
        sheet.close();
        status(type.value.toUpperCase() + " download started");
      } catch (e) {
        if (!cancelled) throw e;
      } finally {
        if (cancelled) {
          sheet.close();
          status("Export cancelled");
        }
        busy = false;
        flags();
        bar.hidden = true;
        actions.inert = fields.inert = false;
        $("dismiss").disabled = false;
        $("dismiss").textContent = "×";
        $("dismiss").setAttribute("aria-label", "Close dialog");
        $("dismiss").onclick = () => sheet.close();
        sheet.oncancel = null;
      }
    },
    true,
  );
};
async function assetSheet(name) {
  if (guard()) return;
  const revision = doc.revision;
  try {
    const info = await (await api("info/" + revision + "/" + name)).json();
    if (guard() || doc.revision !== revision || sheet.open) return;
    dialog(name);
    const kind =
      info.vertices !== undefined
        ? "3D Mesh"
        : info.ext === "ttf" || info.ext === "otf"
          ? "Font"
          : info.ext === "aivcel"
            ? "Cel Flipbook"
            : info.duration
              ? "Video"
              : info.ticks
                ? "Audio"
                : "Image";
    const uses = m.scenes.filter(
      (s) =>
        s.nodes.some(
          (n) => shape(n)?.asset === name || shape(n)?.font === name,
        ) || s.audio?.some((c) => c.asset === name),
    );
    const movieAudioUsed = (m.audio || []).some((c) => c.asset === name);
    el(
      "p",
      fields,
      [
        kind,
        info.ext.toUpperCase(),
        info.size?.join(" × "),
        info.triangles ? `${info.triangles} tris` : "",
        info.frames ? `${info.frames} frames` : "",
        info.duration || info.ticks
          ? fmt((info.duration || info.ticks) / 48000) + " s"
          : "",
      ]
        .filter(Boolean)
        .join(" · "),
    );
    message(
      uses.length || movieAudioUsed
        ? "Used in " +
            [
              ...(movieAudioUsed ? ["movie audio"] : []),
              ...uses.map((s) => s.id),
            ].join(", ")
        : "Unused. Save AIV includes referenced assets only.",
    );
    action("Copy alias", async () => {
      await navigator.clipboard.writeText(name);
      sheet.close();
      status("Copied " + name);
    });
    action("Extract", async () => {
      const blob = await (await api("extract/" + revision + "/" + name)).blob();
      const a = document.createElement("a");
      a.href = URL.createObjectURL(blob);
      a.download = name + "." + info.ext;
      a.click();
      setTimeout(() => URL.revokeObjectURL(a.href), 30000);
    });
    if (info.ext !== "ttf" && info.ext !== "otf") {
      action(
        "Add to scene",
        () => {
          sheet.close();
          placeAsset(name, info);
        },
        true,
      ).disabled = !scene;
    }
  } catch (e) {
    fail(e);
  }
}
async function reviewPatch(file) {
  if (guard() || !file) return;
  try {
    pause();
    if (file.size > 65536) throw Error("Patch exceeds 64 KiB");
    const revision = doc.revision;
    const patch = await (await api("patch/" + revision, file)).json();
    if (guard() || revision !== doc.revision || sheet.open) return;
    const s = m.scenes.find((s) => s.id === patch.scene),
      n = s.nodes.find((n) => n.id === patch.target);
    const lo = s.start + (n.span?.start || 0),
      hi = s.start + (n.span?.end ?? s.end - s.start);
    const f = Math.min(atTick(hi) - 1, atTick((lo + hi) / 2));
    if (f < atTick(lo)) throw Error("No visible frame in this layer span.");
    const [w, h] = doc.preview;
    const images = [];
    for (const content of ["", patch.source]) {
      const path = (content ? "preview/" : "frame/") + revision + "/" + f;
      const data = await (await api(path, content)).arrayBuffer();
      const c = document.createElement("canvas");
      c.width = w;
      c.height = h;
      c.getContext("2d").putImageData(
        new ImageData(new Uint8ClampedArray(data), w, h),
        0,
        0,
      );
      images.push(c);
    }
    if (guard() || revision !== doc.revision || sheet.open) return;
    dialog("Review patch");
    el("p", fields, s.id + " / " + n.id + " · " + clock((f * 48000) / fps()));
    const view = el("div", fields, undefined, "comparison");
    view.append(images[1]);
    const toggle = action("Show original", () => {
      const original = view.firstChild === images[0];
      view.replaceChildren(images[original ? 1 : 0]);
      toggle.textContent = original ? "Show original" : "Show proposal";
    });
    const before = lines(),
      after = patch.source.split(/\r?\n/),
      changed = before.findIndex((l, i) => l !== after[i]);
    message(
      changed < 0
        ? "No change"
        : before[changed].trim() + " → " + after[changed].trim(),
    );
    action(
      "Apply patch",
      () => commit(after, { selection: n.id, frame: f }),
      true,
    ).disabled = changed < 0;
  } catch (e) {
    fail(e);
  }
}
$("patch").onclick = () => $("patchFile").click();
$("patchFile").onchange = (e) => {
  reviewPatch(e.target.files[0]);
  e.target.value = "";
};

// Prompt and reply remain in the current tab. Never call a model automatically.
const attachments = new Map();
let storyDraft = "",
  storyBrief = "";
window.resetStoryDraft = () => {
  attachments.clear();
  storyDraft = "";
  storyBrief = "";
};
$("story").onclick = async () => {
  if (guard()) return;
  dialog("AI storyboard");
  const layout = el("div", fields, undefined, "storyLayout");
  const left = el("div", layout),
    right = el("div", layout);
  el("h3", left, "1   Describe your video");
  el(
    "p",
    left,
    "Attach images, cel flipbooks, 3D meshes, custom fonts, Show Bible JSON libraries, video clips, or 48 kHz WAV tracks. Copy the prompt into ChatGPT, Gemini, or Claude, then paste the JSON reply.",
  );
  const brief = el("textarea", left);
  brief.setAttribute("aria-label", "Video brief");
  brief.placeholder =
    "A 9-second sunset over rolling hills with a slow title reveal…";
  brief.value = storyBrief;
  brief.oninput = () => (storyBrief = brief.value);
  const upload = el("input", left);
  upload.hidden = true;
  upload.type = "file";
  upload.id = "storyImages";
  upload.multiple = true;
  upload.accept =
    ".png,.jpg,.jpeg,.svg,.wav,.aivmj,.aivcel,.aivmesh,.ttf,.otf,.json,.mp4,.mov,.mkv,.webm";
  const tools = el("div", left, undefined, "row");
  const list = el("div", left, undefined, "storyFiles");
  const promptMode = el("select", tools);
  promptMode.setAttribute("aria-label", "Prompt mode");
  for (const [val, lbl] of [
    ["cinema-prompt.txt", "Cinema 2D/3D prompt"],
    ["directions-prompt.txt", "Directions / Cast prompt"],
    ["prompt.txt", "Full specification prompt"],
  ]) {
    el("option", promptMode, lbl).value = val;
  }
  button(tools, "Use directions", () => {
    const directions = brief.value.trim();
    if (!directions)
      return message("Start with Scene forest at sunset in Video brief.", true);
    reply.value = JSON.stringify({ title: "My video", directions }, null, 2);
    reply.oninput();
  });
  button(tools, "Use script", () => {
    const screenplay = brief.value.trim();
    if (!screenplay)
      return message("Enter dialogue in Video brief first.", true);
    const script = /^cast\s/i.test(screenplay) ? { directions: screenplay } : { screenplay };
    reply.value = JSON.stringify({ title: "Screenplay", ...script }, null, 2);
    reply.oninput();
  });
  button(tools, "Add media", () => upload.click(), "Image");
  function refreshFiles() {
    list.replaceChildren();
    for (const [id, file] of attachments) {
      const remove = button(list, id + " ×", () => {
        attachments.delete(id);
        refreshFiles();
        reply.oninput();
      });
      remove.title = "Remove " + file.name;
    }
  }
  refreshFiles();
  upload.onchange = () => {
    const pending = new Map(attachments);
    for (const file of upload.files) {
      const stem = file.name
        .replace(/\.[^.]+$/, "")
        .replace(/[^A-Za-z0-9_-]/g, "_");
      const id = (/^[A-Za-z]/.test(stem) ? stem : "image_" + stem).slice(0, 64);
      if (pending.has(id)) {
        upload.value = "";
        return message(
          "Duplicate file name " +
            id +
            ". Remove the old attachment or rename the file.",
          true,
        );
      }
      pending.set(id, file);
    }
    upload.value = "";
    if (
      pending.size > 32 ||
      Array.from(pending.values()).reduce((n, f) => n + f.size, 0) >
        32 * 1024 * 1024
    )
      return message("Attach up to 32 files totalling 32 MiB.", true);
    for (const [id, file] of pending) attachments.set(id, file);
    refreshFiles();
    reply.oninput();
  };
  const instructions = () =>
    template +
    "\n" +
    brief.value +
    (attachments.size
      ? "\nAvailable local aliases: " +
        [...attachments]
          .map(
            ([id, file]) =>
              id +
              (/\.wav$/i.test(file.name)
                ? " (WAV)"
                : /\.aivmesh$/i.test(file.name)
                  ? " (3D mesh)"
                  : /\.aivcel$/i.test(file.name)
                    ? " (cel flipbook)"
                    : /\.(ttf|otf)$/i.test(file.name)
                      ? " (font)"
                      : /\.json$/i.test(file.name)
                        ? " (Show Bible library)"
                        : /\.(mp4|webm|mov|mkv|aivmj)$/i.test(file.name)
                          ? " (video)"
                          : " (asset)"),
          )
          .join(", ") +
        ". Use these names exactly as indicated."
      : "");
  const prompt = button(
    tools,
    "Copy prompt",
    async () => {
      try {
        await navigator.clipboard.writeText(instructions());
        message(
          "Prompt copied. Paste it into your model, then bring the JSON reply here.",
        );
      } catch {
        const fallback = el("textarea", left);
        fallback.value = instructions();
        fallback.select();
        message("Copy the selected instructions manually.");
      }
    },
    "copy",
  );
  let template = "";
  const loadPromptTemplate = async () => {
    prompt.disabled = true;
    try {
      const r = await fetch(promptMode.value);
      if (!r.ok) throw Error("Missing model prompt");
      template = await r.text();
      prompt.disabled = false;
    } catch (e) {
      if (layout.isConnected) message(e.message, true);
    }
  };
  promptMode.onchange = loadPromptTemplate;
  prompt.disabled = true;
  el("h3", right, "2   Paste the JSON reply");
  const reply = el("textarea", right);
  reply.setAttribute("aria-label", "Storyboard JSON");
  reply.placeholder = '{"title":"My video","scenes":[…]}';
  reply.spellcheck = false;
  reply.value = storyDraft;
  const row = el("div", right, undefined, "row");
  const file = el("input", row);
  file.hidden = true;
  file.type = "file";
  file.accept = ".json,.txt";
  file.onchange = async () => {
    const f = file.files[0];
    if (!f) return;
    if (f.size > 1048576) return message("Maximum file size is 1 MiB.", true);
    reply.value = await f.text();
    reply.oninput();
    file.value = "";
  };
  button(row, "Open JSON", () => file.click(), "folder");
  button(row, "Try example", () => loadStoryDemo("story", []));
  button(row, "SVG demo", () => loadStoryDemo("flight", []));
  button(row, "Character demo", () => loadStoryDemo("hello", []));
  async function loadStoryDemo(name, voices, videos = []) {
    const assets = [
      ...voices.map((id) => [id, ".wav", "audio/wav"]),
      ...videos.map((id) => [id, ".aivmj", "application/octet-stream"]),
    ];
    const [story, ...files] = await Promise.all(
      [name + ".json", ...assets.map(([id, ext]) => id + ext)].map((path) =>
        fetch(path),
      ),
    );
    if (!story.ok || files.some((r) => !r.ok))
      return message("Example unavailable", true);
    const pending = new Map(attachments);
    for (const [id, f] of pending) if (f.demo) pending.delete(id);
    for (const [i, [id, ext, type]] of assets.entries()) {
      if (pending.has(id))
        return message(
          "Remove the " + id + " attachment before loading this demo.",
          true,
        );
      const file = new File([await files[i].blob()], id + ext, {
        type,
      });
      file.demo = true;
      pending.set(id, file);
    }
    if (
      pending.size > 32 ||
      [...pending.values()].reduce((n, f) => n + f.size, 0) > 32 * 1024 * 1024
    )
      return message(
        "Remove some attachments to make room for this demo.",
        true,
      );
    attachments.clear();
    for (const [id, f] of pending) attachments.set(id, f);
    refreshFiles();
    reply.value = await story.text();
    reply.oninput();
  }
  button(row, "Media demo", () => loadStoryDemo("replay", [], ["ride"]));
  button(row, "Run demo", () => loadStoryDemo("slipstream", ["gift","thanks"]));
  button(row, "Path demo", () => loadStoryDemo("crosswind", ["gift","thanks"]));
  button(row, "Walk demo", () => loadStoryDemo("promenade", ["gift","thanks"]));
  button(row, "Circle demo", () => loadStoryDemo("starparty", ["gift","thanks"]));
  button(row, "Conversation demo", () => loadStoryDemo("starlight", ["gift","thanks"]));
  button(row, "Acting demo", () => loadStoryDemo("kindness", []));
  button(row, "Camera demo", () => loadStoryDemo("spotlight", []));
  button(row, "Timing demo", () => loadStoryDemo("cascade", []));
  button(row, "Switch demo", () => loadStoryDemo("firefly", []));
  button(row, "State demo", () => loadStoryDemo("nightshift", []));
  button(row, "Handoff demo", () => loadStoryDemo("keyring", []));
  button(row, "Object demo", () => loadStoryDemo("parcel", []));
  button(row, "Continuity demo", () => loadStoryDemo("crossing", []));
  button(row, "Layout demo", () => loadStoryDemo("rendezvous", []));
  button(row, "Indoor demo", () => loadStoryDemo("afterhours", []));
  button(row, "Seating demo", () => loadStoryDemo("roundtable", []));
  button(row, "Group demo", () => loadStoryDemo("crew", []));
  button(row, "Profile demo", () => loadStoryDemo("summit", []));
  button(row, "Multilingual demo", () => loadStoryDemo("chime", ["gift","thanks"]));
  button(row, "Cast script demo", () => loadStoryDemo("keepsake", []));
  button(row, "Auto camera demo", () => loadStoryDemo("glow", []));
  button(row, "Sequence demo", () => loadStoryDemo("relay", []));
  button(row, "Ensemble demo", () => loadStoryDemo("together", []));
  button(row, "Destination demo", () => loadStoryDemo("arrival", []));
  button(row, "Moves demo", () => loadStoryDemo("hurdles", []));
  button(row, "Turn demo", () => loadStoryDemo("compass", []));
  button(row, "Facial demo", () => loadStoryDemo("glance", []));
  button(row, "Wardrobe demo", () => loadStoryDemo("parade", []));
  button(row, "Props demo", () => loadStoryDemo("avenue", []));
  button(row, "Cinema demo", () => loadStoryDemo("vigil", []));
  button(row, "Lens demo", () => loadStoryDemo("ascent", []));
  button(row, "Director demo", () => loadStoryDemo("ferry", []));
  button(row, "Tween demo", () => loadStoryDemo("gust", []));
  button(row, "Puppet demo", () => loadStoryDemo("lagoon", []));
  button(row, "Rig demo", () => loadStoryDemo("ramble", []));
  button(row, "Art demo", () => loadStoryDemo("beacon", []));
  button(row, "Story demo", () => loadStoryDemo("signal", []));
  button(row, "Directions demo", () => loadStoryDemo("journey", []));
  button(row, "Vector demo", () => loadStoryDemo("tarn", []));
  button(row, "Action demo", () => loadStoryDemo("delivery", []));
  button(row, "Script demo", () =>
    loadStoryDemo("reunion", ["gift", "thanks"]),
  );
  button(row, "Dance demo", () => loadStoryDemo("ripple", []));
  button(row, "Cast demo", () => loadStoryDemo("encore", []));
  button(row, "Physics demo", () => loadStoryDemo("tide", []));
  button(row, "World demo", () => loadStoryDemo("snowline", []));
  button(row, "Audio demo", () => loadStoryDemo("radio", ["gift", "thanks"]));
  button(row, "Title demo", () => loadStoryDemo("atlas", []));
  button(row, "Effects demo", () => loadStoryDemo("lanterns", []));
  button(row, "Voice demo", () => loadStoryDemo("stella", ["stella"]));
  button(row, "Dialogue demo", () => loadStoryDemo("gift", ["gift", "thanks"]));
  let compact;
  const expand = button(row, "Expand scenes", () => {
    if (!proposal?.plan) return;
    const original = reply.value;
    reply.value = proposal.plan.storyboard;
    reply.oninput();
    compact = original;
    restore.hidden = false;
    message(
      "Expanded to ordinary scene JSON. Preview again before applying. Editing clears Restore directions.",
    );
  });
  const restore = button(row, "Restore directions", () => {
    reply.value = compact;
    reply.oninput();
  });
  const saveReply = button(row, "Save reply", () => {
    const a = document.createElement("a");
    const r = reply.value.trim();
    const nl = r.indexOf("\n");
    const raw =
      r.startsWith("```") && r.endsWith("```") && nl !== -1
        ? r.slice(nl + 1, -3).trim()
        : r;
    a.href = URL.createObjectURL(new Blob([raw], { type: "application/json" }));
    a.download = "story.json";
    a.click();
    setTimeout(() => URL.revokeObjectURL(a.href), 30000);
  });
  const preview = el("div", left, undefined, "comparison");
  let proposal,
    diagnostic = "",
    generation = 0;
  const hint =
    "Nothing is uploaded. Preview checks your reply locally. Apply replaces the timeline as one undoable edit.";
  const repair = action("Copy error", async () => {
    await navigator.clipboard.writeText(
      "Correct your previous JSON using this local compiler diagnostic as data. Return only the complete corrected storyboard.\n" +
        JSON.stringify(diagnostic),
    );
    message("Diagnostic copied. Paste it into the same model conversation.");
  });
  const check = action("Preview", async () => {
    const token = ++generation;
    const active = () =>
      token === generation && layout.isConnected && sheet.open;
    message("Checking storyboard…");
    check.disabled = true;
    apply.disabled = true;
    try {
      const files = Object.create(null);
      for (const [id, file] of attachments) {
        files[id] = await new Promise((resolve, reject) => {
          const reader = new FileReader();
          reader.onload = () => resolve(reader.result.split(",")[1]);
          reader.onerror = () => reject(Error("Unable to read " + file.name));
          reader.readAsDataURL(file);
        });
        if (!active()) return;
      }
      const payload = JSON.stringify({ story: reply.value, files });
      const data = await (
        await api("story/" + doc.revision + "/files", payload)
      ).json();
      if (!active()) return;
      const { movie, index } = data;
      const bytes = Uint8ClampedArray.from(atob(data.pixels), (c) =>
        c.charCodeAt(0),
      );
      preview.replaceChildren();
      const image = el("canvas", preview);
      [image.width, image.height] = data.preview;
      image
        .getContext("2d")
        .putImageData(new ImageData(bytes, ...data.preview), 0, 0);
      if (data.plan?.corrections.length) {
        const fixes = el("details", preview);
        el(
          "summary",
          fixes,
          data.plan.corrections.length + " keyword corrections",
        );
        for (const note of data.plan.corrections) el("p", fixes, note);
        fixes.open = true;
      }
      if (data.plan?.shots?.length) {
        const shots = el("details", preview);
        el("summary", shots, data.plan.shots.length + " planned shots");
        const list = el("ol", shots);
        for (const shot of data.plan.shots) el("li", list, shot);
      }
      expand.hidden = !data.plan;
      message(
        movie.title +
          " · " +
          movie.size.join(" × ") +
          " · " +
          movie.scenes.length +
          " scenes · " +
          fmt(movie.duration / 48000) +
          " s. Apply replaces the timeline. Undo restores it.",
      );
      saveReply.disabled = false;
      proposal = { source: data.source, index, payload, plan: data.plan };
      repair.hidden = true;
      apply.disabled = false;
    } catch (e) {
      if (!active()) return;
      diagnostic = e.message;
      repair.hidden = false;
      message(diagnostic, true);
    } finally {
      if (active()) check.disabled = false;
    }
  });
  const apply = action(
    "Apply storyboard",
    async () => {
      if (!proposal) return;
      await commit(proposal.source.split("\n"), {
        story: proposal.payload,
        frame: proposal.index,
        selection: "",
      });
      if (!sheet.open) sourceMode(false);
    },
    true,
  );
  reply.oninput = () => {
    generation++;
    storyDraft = reply.value;
    expand.hidden = true;
    restore.hidden = true;
    compact = undefined;
    saveReply.disabled = true;
    proposal = null;
    preview.replaceChildren();
    apply.disabled = true;
    check.disabled = !reply.value.trim();
    repair.hidden = true;
    message(hint);
  };
  reply.oninput();
  await loadPromptTemplate();
};
