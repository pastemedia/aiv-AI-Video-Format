// Human + AI Co-Directing module for Omega AIV Studio:
// - Live --watch disk sync with MCP agents
// - Point-at-Frame Director Notes (click or drag region on canvas, Copy Prompt for Chat AI, Apply Semantic Patch)
// - Visual Cinema Grade presets, Lighting/FX controls, On-2s & Composite toggles, Rack Focus assistant
// - Auto-Key / Keyframe recording at playhead & Lint/Contact-Sheet inspector
"use strict";

let cinemaPresets = { styles: {}, lighting: {} };
window.pinModeActive = false;
window.autoKeyActive = false;
let syncInterval = null;

fetch("presets.json")
  .then((r) => (r.ok ? r.json() : null))
  .then((data) => {
    if (data) cinemaPresets = data;
    if (doc) inspector();
  })
  .catch(() => {});

function setRightTab(tab) {
  const isCode = tab === "code";
  const isNotes = tab === "notes";
  const isBible = tab === "bible";
  document.body.classList.toggle("source", isCode);
  $("props").classList.toggle("active", tab === "props");
  $("notesTab").classList.toggle("active", isNotes);
  $("bibleTab").classList.toggle("active", isBible);
  $("code").classList.toggle("active", isCode);
  $("inspector").hidden = tab !== "props";
  $("notesPanel").hidden = !isNotes;
  $("biblePanel").hidden = !isBible;
  $("sourcePanel").hidden = !isCode;
  if (isNotes) renderNotesPanel();
  if (isBible) renderBiblePanel();
}
window.setRightTab = setRightTab;

$("notesTab").onclick = () => setRightTab("notes");
$("bibleTab").onclick = () => setRightTab("bible");

$("pinMode").onclick = () => {
  window.pinModeActive = !window.pinModeActive;
  $("pinMode").classList.toggle("active", window.pinModeActive);
  document.body.classList.toggle("pinning", window.pinModeActive);
  status(
    window.pinModeActive
      ? "Pin Note mode: click or drag a box on the frame to leave direction for AI"
      : "Exited Pin Note mode",
  );
  overlays();
};

$("autoKey").onclick = () => {
  window.autoKeyActive = !window.autoKeyActive;
  $("autoKey").classList.toggle("active", window.autoKeyActive);
  status(
    window.autoKeyActive
      ? "Auto-Key ON: dragging or rotating on canvas keys at the current playhead"
      : "Auto-Key OFF: dragging edits base pose",
  );
};

$("sheetBtn").onclick = async () => {
  if (guard()) return;
  try {
    status("Rendering contact sheet with debug overlays…");
    const r = await api("sheet/" + doc.revision + "/overlay");
    const blob = await r.blob();
    const reader = new FileReader();
    reader.onload = () => {
      dialog("Contact sheet (with bounding boxes, pivots & 5% safe margin)");
      const img = el("img", fields, undefined, "sheetPreview");
      img.src = reader.result;
      img.alt = "Contact sheet preview";
      action("Close", () => sheet.close(), true);
      status("Contact sheet ready");
    };
    reader.readAsDataURL(blob);
  } catch (e) {
    fail(e);
  }
};

$("lintBadge").onclick = () => {
  if (!doc?.lint) return;
  const report = doc.lint;
  dialog("Spatial, Rig & Audio Linter");
  const summary =
    report.issues.length === 0
      ? "All checks passed: 0 errors, 0 warnings."
      : `${report.errors} error(s), ${report.warnings} warning(s) across ${report.scenes} scene(s).`;
  message(summary, report.errors > 0);
  if (report.audio?.has_audio) {
    el(
      "small",
      fields,
      `Audio: peak ${report.audio.peak_dbfs.toFixed(1)} dBFS · RMS ${report.audio.rms_dbfs.toFixed(1)} dBFS · clipped samples: ${report.audio.clipped_samples}`,
    );
  }
  if (!report.issues.length) {
    el("p", fields, "No disconnected rig joints, clipped titles, offscreen layers, or audio clipping detected.");
  } else {
    for (const issue of report.issues) {
      const card = el(
        "div",
        fields,
        undefined,
        "noteCard" + (issue.severity === "error" ? "" : " resolved"),
      );
      const meta = el("div", card, undefined, "noteMeta");
      el("b", meta, `${issue.severity.toUpperCase()} · ${issue.code}`);
      if (issue.scene) el("span", meta, issue.scene);
      if (issue.object) el("span", meta, issue.object);
      if (typeof issue.time_sec === "number")
        el("span", meta, issue.time_sec.toFixed(2) + "s");
      el("div", card, issue.message, "noteText");
      if (issue.suggestion)
        el("div", card, "Suggestion: " + issue.suggestion, "noteRes");
      const acts = el("div", card, undefined, "noteActions");
      if (typeof issue.time_sec === "number") {
        button(acts, "Jump to frame", () => {
          sheet.close();
          if (issue.object) selection = issue.object;
          seek(Math.min(frames() - 1, Math.round(issue.time_sec * fps())));
        });
      }
    }
  }
  action("Close", () => sheet.close(), true);
};

function updateHeaderBadges() {
  if (!doc) return;
  const wb = $("watchBadge");
  if (doc.watching) {
    wb.hidden = false;
    wb.textContent = "LIVE SYNC · " + doc.watching;
    wb.title = "Bidirectionally synced with " + doc.watching + " and its .notes.json sidecar";
  } else {
    wb.hidden = true;
  }
  const lb = $("lintBadge");
  const report = doc.lint;
  if (report) {
    lb.classList.remove("ok", "warn", "err");
    if (report.errors > 0) {
      lb.classList.add("err");
      lb.textContent = `Lint · ${report.errors} err`;
    } else if (report.warnings > 0) {
      lb.classList.add("warn");
      lb.textContent = `Lint · ${report.warnings} warn`;
    } else {
      lb.classList.add("ok");
      lb.textContent = "Lint OK";
    }
  }
  const openCount = (doc.notes || []).filter((n) => n.status === "open").length;
  $("notesCount").textContent = openCount ? `(${openCount})` : "";
}

function startWatchSync() {
  if (syncInterval) clearInterval(syncInterval);
  if (!doc?.watching) return;
  syncInterval = setInterval(async () => {
    if (!doc?.watching || busy || playing || timer || sheet.open) return;
    try {
      const res = await (await api("sync")).json();
      if (!res.changed) return;
      if (res.reason === "movie" && res.state) {
        const keepFrame = frame;
        const keepSel = selection;
        load(res.state, false);
        selection = keepSel;
        seek(Math.min(frames() - 1, keepFrame), true);
        status("Synced external AI update from " + doc.watching);
      } else if (res.reason === "notes" && Array.isArray(res.notes)) {
        doc.notes = res.notes;
        if (Array.isArray(res.locks)) doc.locks = res.locks;
        updateHeaderBadges();
        renderNotesPanel();
        panels();
        overlays();
        status("Director Notes & Locks updated by external agent");
      }
    } catch {
      // Ignore transient poll errors while server is busy.
    }
  }, 1500);
}

window.directorOnLoad = function (state) {
  updateHeaderBadges();
  renderNotesPanel();
  if (!$("biblePanel").hidden) renderBiblePanel();
  startWatchSync();
};

function openNoteComposer({ point = null, region = null, objectId = null }) {
  if (!scene || !doc) return;
  const nowSec = +((tick() / 48000)).toFixed(2);
  dialog("Pin Director Note for AI");
  const targetLabel = objectId
    ? `Scene "${scene.id}" at ${nowSec}s · Target: ${objectId}`
    : `Scene "${scene.id}" at ${nowSec}s`;
  message(
    targetLabel +
      (point ? ` · Point [${Math.round(point[0])}, ${Math.round(point[1])}]` : "") +
      (region
        ? ` · Box [${Math.round(region[0])}, ${Math.round(region[1])}, ${Math.round(region[2])}×${Math.round(region[3])}]`
        : ""),
  );
  const objInput = field(fields, "Target object (optional)", objectId || "", "text");
  objInput.required = false;
  const endInput = field(fields, "Optional end time (s) for range", "", "number");
  endInput.required = false;
  endInput.step = "0.1";
  const lbl = el("label", fields, "Direction for AI");
  const noteArea = el("textarea", lbl);
  noteArea.rows = 4;
  noteArea.placeholder =
    "e.g. Tilt Aya's head 12 degrees higher toward the lantern and make the warm rim stronger here.";
  setTimeout(() => noteArea.focus(), 20);

  action(
    "Save Note",
    async () => {
      const text = noteArea.value.trim();
      if (!text) throw Error("Enter your direction note.");
      const payload = {
        scene_id: scene.id,
        time_sec: nowSec,
        text,
      };
      if (endInput.value.trim() !== "") {
        payload.end_sec = Number(endInput.value);
      }
      if (point) payload.point = point;
      if (region) payload.region = region;
      if (objInput.value.trim() !== "") payload.object_id = objInput.value.trim();
      const res = await (
        await api("notes/" + doc.revision + "/add", JSON.stringify(payload))
      ).json();
      doc.notes = res.notes;
      updateHeaderBadges();
      overlays();
      setRightTab("notes");
      sheet.close();
      status(
        doc.watching
          ? `Pinned ${res.note.id} (synced to sidecar for MCP agents)`
          : `Pinned ${res.note.id} — click "Copy for AI" to paste into ChatGPT/Gemini/Claude`,
      );
    },
    true,
  );
}

// Canvas Point-at-Frame click or box-drag handler when Pin Note mode is enabled.
$("hits").addEventListener("pointerdown", (e) => {
  if (!window.pinModeActive || guard() || e.button !== 0 || !scene) return;
  if (e.target.classList.contains("notePin")) return;
  e.preventDefault();
  e.stopPropagation();
  const hits = $("hits");
  const box = hits.getBoundingClientRect();
  const toWorld = (ev) => [
    +(((ev.clientX - box.left) / box.width) * m.size[0]).toFixed(1),
    +(((ev.clientY - box.top) / box.height) * m.size[1]).toFixed(1),
  ];
  const startPx = [e.clientX - box.left, e.clientY - box.top];
  const startWorld = toWorld(e);
  let draftBox = null;
  let moved = false;

  const onMove = (ev) => {
    const curPx = [ev.clientX - box.left, ev.clientY - box.top];
    if (Math.hypot(curPx[0] - startPx[0], curPx[1] - startPx[1]) > 8) {
      moved = true;
      if (!draftBox) draftBox = el("div", hits, undefined, "noteDraftBox");
      const x = Math.min(startPx[0], curPx[0]);
      const y = Math.min(startPx[1], curPx[1]);
      const w = Math.abs(curPx[0] - startPx[0]);
      const h = Math.abs(curPx[1] - startPx[1]);
      Object.assign(draftBox.style, {
        left: x + "px",
        top: y + "px",
        width: w + "px",
        height: h + "px",
      });
    }
  };
  const onUp = async (ev) => {
    window.removeEventListener("pointermove", onMove);
    window.removeEventListener("pointerup", onUp);
    if (draftBox) draftBox.remove();
    const endWorld = toWorld(ev);
    let point = startWorld;
    let region = null;
    if (moved) {
      const rx = Math.min(startWorld[0], endWorld[0]);
      const ry = Math.min(startWorld[1], endWorld[1]);
      const rw = Math.max(4, Math.abs(endWorld[0] - startWorld[0]));
      const rh = Math.max(4, Math.abs(endWorld[1] - startWorld[1]));
      region = [+rx.toFixed(1), +ry.toFixed(1), +rw.toFixed(1), +rh.toFixed(1)];
      point = [+(rx + rw / 2).toFixed(1), +(ry + rh / 2).toFixed(1)];
    }
    let hitObject = null;
    try {
      const sec = +(tick() / 48000).toFixed(3);
      const layout = await (
        await api("layout/" + doc.revision + "/" + sec)
      ).json();
      for (let i = layout.nodes.length - 1; i >= 0; i--) {
        const node = layout.nodes[i];
        if (!node.visible || !node.bounds) continue;
        const { x: bx, y: by, w: bw, h: bh } = node.bounds;
        if (
          point[0] >= bx &&
          point[0] <= bx + bw &&
          point[1] >= by &&
          point[1] <= by + bh
        ) {
          if (node.kind !== "group") {
            hitObject = node.id;
            break;
          }
          if (!hitObject) hitObject = node.id;
        }
      }
    } catch {
      // Fallback gracefully if layout call fails.
    }
    openNoteComposer({ point, region, objectId: hitObject });
  };
  window.addEventListener("pointermove", onMove);
  window.addEventListener("pointerup", onUp);
});

window.renderNotePins = function (hits) {
  if (!doc?.notes?.length || !scene) return;
  const nowSec = tick() / 48000;
  doc.notes.forEach((note, idx) => {
    if (note.scene_id !== scene.id) return;
    const inSpan =
      note.end_sec != null
        ? nowSec >= note.time_sec - 0.25 && nowSec <= note.end_sec + 0.25
        : Math.abs(nowSec - note.time_sec) <= 1.25;
    if (!inSpan && !window.pinModeActive) return;
    if (note.region) {
      const [rx, ry, rw, rh] = note.region;
      const box = el(
        "div",
        hits,
        undefined,
        "noteBox" + (note.status === "resolved" ? " resolved" : ""),
      );
      Object.assign(box.style, {
        left: (rx / m.size[0]) * 100 + "%",
        top: (ry / m.size[1]) * 100 + "%",
        width: (rw / m.size[0]) * 100 + "%",
        height: (rh / m.size[1]) * 100 + "%",
      });
    }
    const pt =
      note.point ||
      (note.object_bounds
        ? [
            note.object_bounds[0] + note.object_bounds[2] / 2,
            note.object_bounds[1] + note.object_bounds[3] / 2,
          ]
        : null);
    if (pt) {
      const pin = el(
        "div",
        hits,
        String(idx + 1),
        "notePin" + (note.status === "resolved" ? " resolved" : ""),
      );
      pin.title = `${note.id}: ${note.text}`;
      pin.style.left = (pt[0] / m.size[0]) * 100 + "%";
      pin.style.top = (pt[1] / m.size[1]) * 100 + "%";
      pin.onclick = (ev) => {
        ev.stopPropagation();
        setRightTab("notes");
        if (note.object_id) choose(note.object_id);
      };
    }
  });
};

async function copyNotePrompt(noteId) {
  try {
    const res = await (
      await api("notes/" + doc.revision + "/brief", JSON.stringify({ id: noteId }))
    ).json();
    if (navigator.clipboard?.writeText) {
      await navigator.clipboard.writeText(res.prompt);
      status(`Copied AI director brief for ${noteId} to clipboard`);
    } else {
      dialog("Director Brief for AI (" + noteId + ")");
      const ta = el("textarea", fields);
      ta.rows = 12;
      ta.value = res.prompt;
      ta.readOnly = true;
      action("Close", () => sheet.close(), true);
    }
  } catch (e) {
    fail(e);
  }
}

function formatPatchOp(op, idx) {
  const head = op.op || "op";
  if (op.scene && op.object && op.property) {
    return `${idx + 1}. ${head} ${op.scene}/${op.object}.${op.property}` +
      (op.value !== undefined ? ` = ${op.value}` : "");
  }
  if (op.scene && op.object && op.command) {
    return `${idx + 1}. ${head} ${op.scene}/${op.object}: ${op.command}`;
  }
  if (op.scene && op.property) {
    return `${idx + 1}. ${head} ${op.scene}.${op.property} = ${op.value ?? ""}`;
  }
  if (op.property) {
    return `${idx + 1}. ${head} movie.${op.property} = ${op.value ?? ""}`;
  }
  return `${idx + 1}. ${JSON.stringify(op).slice(0, 80)}`;
}

function openApplyAiPatchDialog() {
  if (guard()) return;
  dialog("Visual AI Patch Review & Diff");
  message(
    `Current base_source_sha256: ${doc.source_sha256 || ""}\nPaste the JSON semantic patch returned by ChatGPT, Gemini, or Claude, then preview the Before/After wipe diff.`,
  );
  const ta = el("textarea", fields);
  ta.rows = 7;
  ta.placeholder = JSON.stringify(
    {
      version: 1,
      base_source_sha256: doc.source_sha256 || "<sha256>",
      ops: [
        {
          op: "set_object",
          scene: scene?.id || "scene1",
          object: selection || "hero",
          property: "Rotation",
          value: "-12",
        },
      ],
    },
    null,
    2,
  );
  const frameRow = el("div", fields, undefined, "row");
  const frameInput = field(frameRow, "Inspect frame", frame, "number");
  frameInput.min = "0";
  frameInput.max = String(Math.max(0, frames() - 1));

  const diffMount = el("div", fields);
  let parsedPatch = null;
  let checkedOps = [];

  const renderPreview = async () => {
    const activeOps = parsedPatch.ops.filter((_, i) => checkedOps[i]);
    if (!activeOps.length) {
      message("Select at least one operation to preview.", true);
      return;
    }
    const subPatch = { ...parsedPatch, ops: activeOps };
    const fIdx = Math.max(
      0,
      Math.min(frames() - 1, Math.round(Number(frameInput.value) || 0)),
    );
    message("Rendering Before / After diff…");
    const res = await (
      await api(
        "preview-semantic-patch/" + doc.revision + "/" + fIdx,
        JSON.stringify(subPatch),
      )
    ).json();
    const errs = res.lint?.errors ?? 0;
    const warns = res.lint?.warnings ?? 0;
    message(
      `Preview frame ${res.frame} (${res.patch.ops_applied ?? activeOps.length} op(s) selected) · Lint after patch: ${errs} err, ${warns} warn.`,
      errs > 0,
    );
    let wrap = diffMount.querySelector(".diffWrap");
    if (!wrap) {
      wrap = el("div", diffMount, undefined, "diffWrap");
      const stage = el("div", wrap, undefined, "diffStage");
      const imgBefore = el("img", stage);
      imgBefore.className = "diffBeforeImg";
      imgBefore.alt = "Before patch";
      const imgAfter = el("img", stage);
      imgAfter.className = "diffAfterImg";
      imgAfter.alt = "After patch";
      const line = el("div", stage, undefined, "diffLine");
      const labels = el("div", stage, undefined, "diffLabels");
      el("span", labels, "BEFORE");
      el("span", labels, "AFTER (AI PATCH)");
      const slider = el("input", wrap, undefined, "diffSlider");
      slider.type = "range";
      slider.min = "0";
      slider.max = "100";
      slider.value = "50";
      const updateWipe = (pct) => {
        imgAfter.style.clipPath = `inset(0 0 0 ${pct}%)`;
        line.style.left = pct + "%";
      };
      slider.oninput = () => updateWipe(Number(slider.value));
      updateWipe(50);
    }
    wrap.querySelector(".diffBeforeImg").src = res.before_png;
    wrap.querySelector(".diffAfterImg").src = res.after_png;
  };

  const buildChecklistAndPreview = async () => {
    parsedPatch = JSON.parse(ta.value);
    if (!Array.isArray(parsedPatch.ops) || !parsedPatch.ops.length) {
      throw Error("Patch JSON must include a non-empty ops array.");
    }
    checkedOps = parsedPatch.ops.map(() => true);
    diffMount.replaceChildren();
    el("small", diffMount, "Cherry-pick AI patch operations:");
    const list = el("div", diffMount, undefined, "opList");
    parsedPatch.ops.forEach((op, idx) => {
      const rowLbl = el("label", list, undefined, "opRow");
      const cb = el("input", rowLbl);
      cb.type = "checkbox";
      cb.checked = true;
      cb.onchange = () => {
        checkedOps[idx] = cb.checked;
        renderPreview().catch((e) => message(e.message, true));
      };
      el("span", rowLbl, formatPatchOp(op, idx));
    });
    await renderPreview();
  };

  frameInput.onchange = () => {
    if (parsedPatch) renderPreview().catch((e) => message(e.message, true));
  };

  action("Preview Visual Diff", buildChecklistAndPreview);
  action(
    "Accept Selected Ops",
    async () => {
      const patchToApply = parsedPatch
        ? {
            ...parsedPatch,
            ops: parsedPatch.ops.filter((_, i) => checkedOps[i]),
          }
        : JSON.parse(ta.value);
      if (!patchToApply.ops?.length) {
        throw Error("Select at least one operation to apply.");
      }
      const prev = snapshot();
      const next = await (
        await api(
          "apply-semantic-patch/" + doc.revision,
          JSON.stringify(patchToApply),
        )
      ).json();
      if (next.source !== prev.source) {
        record(historyBack, prev);
        historyAhead = [];
      }
      load(next);
      sheet.close();
      status(
        `Applied ${patchToApply.ops.length} AI semantic patch operation(s)`,
      );
    },
    true,
  );
}

function renderNotesPanel() {
  const panel = $("notesPanel");
  if (!panel || !doc) return;
  panel.replaceChildren();
  const top = el("div", panel, undefined, "row");
  button(top, "+ Pin here", () =>
    openNoteComposer({ objectId: selection || null }),
  );
  button(top, "Apply AI Patch", openApplyAiPatchDialog);
  const notes = doc.notes || [];
  if (!notes.length) {
    el(
      "small",
      panel,
      'No Director Notes yet. Click "Pin Note" in the canvas toolbar, then click or drag a box anywhere on the frame to direct an AI agent.',
    );
    return;
  }
  notes.forEach((note, idx) => {
    const card = el(
      "div",
      panel,
      undefined,
      "noteCard" + (note.status === "resolved" ? " resolved" : ""),
    );
    const meta = el("div", card, undefined, "noteMeta");
    el("b", meta, `#${idx + 1} ${note.id}`);
    el(
      "span",
      meta,
      `${note.scene_id} · ${note.time_sec.toFixed(2)}s` +
        (note.end_sec != null ? `–${note.end_sec.toFixed(2)}s` : ""),
    );
    if (note.object_id) el("span", meta, `@${note.object_id}`);
    el("div", card, note.text, "noteText");
    if (note.resolution) {
      el("div", card, "Resolved: " + note.resolution, "noteRes");
    }
    const acts = el("div", card, undefined, "noteActions");
    button(acts, "Jump", () => {
      if (note.object_id) selection = note.object_id;
      seek(Math.min(frames() - 1, Math.round(note.time_sec * fps())));
    });
    button(acts, "Copy for AI", () => copyNotePrompt(note.id));
    button(
      acts,
      note.status === "open" ? "Resolve" : "Reopen",
      async () => {
        try {
          const res = await (
            await api(
              "notes/" + doc.revision + "/resolve",
              JSON.stringify({
                id: note.id,
                reopen: note.status === "resolved",
                resolution: note.status === "open" ? "Resolved in Studio" : null,
              }),
            )
          ).json();
          doc.notes = res.notes;
          updateHeaderBadges();
          renderNotesPanel();
          overlays();
        } catch (e) {
          fail(e);
        }
      },
    );
    button(acts, "Delete", async () => {
      try {
        const res = await (
          await api(
            "notes/" + doc.revision + "/delete",
            JSON.stringify({ id: note.id }),
          )
        ).json();
        doc.notes = res.notes;
        updateHeaderBadges();
        renderNotesPanel();
        overlays();
      } catch (e) {
        fail(e);
      }
    });
  });
}

// Record a keyframe segment landing at the current playhead timestamp in video.txt.
window.recordKeyframe = function (n, verb, targetVal) {
  const localMs = Math.round(((tick() - scene.start) * 1000) / 48000);
  if (localMs <= 0) {
    // At scene start (0ms), update the initial static property directly.
    const propMap = {
      Move: "Center",
      Rotate: "Rotation",
      Scale: "Scale",
      Opacity: "Opacity",
      ScaleX: "ScaleX",
      ScaleY: "ScaleY",
      ShearX: "ShearX",
      ShearY: "ShearY",
      Blur: "Blur",
      Z: "Z",
      RotX: "RotX",
      RotY: "RotY",
    };
    prop(n, propMap[verb] || verb, targetVal);
    return;
  }
  const a = lines();
  const [, hi] = range(a);
  const vLow = verb.toLowerCase();
  let lastEndMs = 0;
  let lastVal =
    verb === "Move"
      ? fmt(n.center[0]) + "," + fmt(n.center[1])
      : fmt(
          track(
            n,
            {
              Rotate: "rotation",
              Scale: "scale",
              Opacity: "opacity",
              ScaleX: "scale_x",
              ScaleY: "scale_y",
              ShearX: "shear_x",
              ShearY: "shear_y",
              Blur: "blur",
              Z: "z",
              RotX: "rot_x",
              RotY: "rot_y",
            }[verb] || vLow,
            verb === "Scale" || verb === "ScaleX" || verb === "ScaleY" || verb === "Opacity"
              ? 1
              : 0,
          ),
        );
  let insertLine = hi;
  let replaced = false;
  const parseTimeMs = (tok) =>
    tok.endsWith("ms") ? parseFloat(tok) : parseFloat(tok) * 1000;

  commands(a, n, (w, k, idx) => {
    if (k !== vLow) return;
    const sMs = parseTimeMs(w[7]);
    const eMs = parseTimeMs(w[9]);
    if (Math.abs(eMs - localMs) <= 25) {
      w[5] = targetVal;
      const raw = code(a[idx]);
      a[idx] = raw.match(/^\s*/)[0] + w.join(" ") + a[idx].slice(raw.trimEnd().length);
      replaced = true;
    } else if (eMs < localMs && eMs >= lastEndMs) {
      lastEndMs = Math.round(eMs);
      lastVal = w[5];
      insertLine = idx + 1;
    }
  });
  if (!replaced) {
    a.splice(
      insertLine,
      0,
      `  ${verb} ${n.id} from ${lastVal} to ${targetVal} from ${lastEndMs}ms to ${localMs}ms ease ease-in-out`,
    );
  }
  edit(join(a));
};

// Visual Cinema Grade presets + RC56 sliders + Rack Focus assistant in Scene Properties.
window.directorCinemaGrade = function (p, row) {
  const grade = scene.grade || {};
  const writeGrade = (nextGrade) => {
    const a = lines();
    const [lo, hi] = range(a);
    const index = a.findIndex(
      (v, i) => i > lo && i < hi && /^\s*grade\s*:/i.test(v),
    );
    const line = nextGrade ? "  Grade: " + JSON.stringify(nextGrade) : null;
    if (index >= 0) a.splice(index, 1, ...(line ? [line] : []));
    else if (line) a.splice(lo + 1, 0, line);
    edit(join(a));
  };

  const styles = cinemaPresets.styles || {};
  const names = Object.keys(styles);
  if (names.length) {
    el("small", p, "Cinema Style presets");
    const chips = el("div", p, undefined, "chipRow");
    for (const name of names) {
      const b = el(
        "button",
        chips,
        name,
        grade.filter === styles[name].filter ? "active" : "",
      );
      b.onclick = () => writeGrade(styles[name]);
    }
  }

  if (scene.grade) {
    for (const keys of [
      ["bloom", "bloom_radius"],
      ["temperature", "tint"],
    ]) {
      const r = row();
      for (const key of keys) {
        const def = key === "bloom_radius" ? 18 : 0;
        input(
          r,
          key.replace("_", " "),
          grade[key] ?? def,
          (v) => writeGrade({ ...grade, [key]: v }),
        );
      }
    }
  }

  // Visual Rack Focus assistant
  if (scene.nodes.length >= 2) {
    el("h4", p, "Rack Focus Pull");
    const ids = scene.nodes.map((n) => n.id);
    const r1 = row();
    const fromSel = el("select", el("label", r1, "Sharp first (From)"));
    const toSel = el("select", el("label", r1, "Sharp next (To)"));
    for (const id of ids) {
      el("option", fromSel, id);
      el("option", toSel, id);
    }
    if (ids.length > 1) toSel.value = ids[1];
    const r2 = row();
    const atVal = input(
      r2,
      "At (s)",
      +((tick() - scene.start) / 48000).toFixed(2),
      () => {},
    );
    const durVal = input(r2, "Dur (s)", 1.0, () => {});
    const blurVal = input(p, "Max blur (px)", 8.0, () => {});
    atVal.onchange = durVal.onchange = blurVal.onchange = null;
    button(
      p,
      "Apply Rack Focus",
      () => {
        const fromId = fromSel.value;
        const toId = toSel.value;
        if (fromId === toId) {
          fail(Error("Pick two different layers for Rack Focus"));
          return;
        }
        const t0 = Math.max(0, Math.round(Number(atVal.value) * 1000));
        const dur = Math.max(100, Math.round(Number(durVal.value) * 1000));
        const maxBlur = Math.max(0.5, Math.min(48, Number(blurVal.value) || 8));
        const sceneMs = Math.round(((scene.end - scene.start) * 1000) / 48000);
        const t1 = Math.min(sceneMs, t0 + dur);
        if (t1 <= t0) {
          fail(Error("Rack Focus timing must fit inside the scene"));
          return;
        }
        const a = lines();
        const [lo, hi] = range(a);
        // Remove prior Blur commands for the two targets inside this scene.
        const filtered = a.filter((line, idx) => {
          if (idx <= lo || idx >= hi) return true;
          const t = code(line).trim();
          const mBlur = t.match(/^Blur\s+(\S+)\s+from\b/i);
          return !(mBlur && (mBlur[1] === fromId || mBlur[1] === toId));
        });
        const findNode = (id) => scene.nodes.find((n) => n.id === id);
        for (const [id, startB, endB] of [
          [fromId, 0, maxBlur],
          [toId, maxBlur, 0],
        ]) {
          const node = findNode(id);
          if (!node) continue;
          // Re-locate node header line in filtered array
          const headerIdx = filtered.findIndex(
            (l, idx) =>
              idx > lo &&
              new RegExp(`^\\s*Object\\s+${id}\\s+`, "i").test(code(l)),
          );
          if (headerIdx < 0) continue;
          const fakeNode = { ...node, line: headerIdx + 1 };
          if (kind(node) === "Group") setProp(filtered, fakeNode, "Composite", "true");
          setProp(filtered, fakeNode, "Blur", fmt(startB));
          const [, endScene] = range(filtered);
          const cmds = [];
          if (t0 > 0) {
            cmds.push(
              `  Blur ${id} from ${fmt(startB)} to ${fmt(startB)} from 0ms to ${t0}ms ease hold`,
            );
          }
          cmds.push(
            `  Blur ${id} from ${fmt(startB)} to ${fmt(endB)} from ${t0}ms to ${t1}ms ease ease-in-out`,
          );
          filtered.splice(endScene, 0, ...cmds);
        }
        edit(join(filtered));
      },
      "plus",
    );
  }

  // Phase A: Native 3D Perspective Camera (Camera3D)
  el("h4", p, "3D Perspective Camera");
  const writeCam3d = (nextCam) => {
    const a = lines();
    const [lo, hi] = range(a);
    const index = a.findIndex(
      (v, i) => i > lo && i < hi && /^\s*camera3d\s*:/i.test(v),
    );
    const line = nextCam ? "  Camera3D: " + JSON.stringify(nextCam) : null;
    if (index >= 0) a.splice(index, 1, ...(line ? [line] : []));
    else if (line) a.splice(lo + 1, 0, line);
    edit(join(a));
  };
  const c3 = scene.camera3d;
  const c3Row = el("div", p, undefined, "toggleRow");
  button(
    c3Row,
    c3 ? "3D Camera: ON" : "Enable 3D Camera",
    () =>
      c3
        ? writeCam3d(null)
        : writeCam3d({
            fov: 48,
            x: 0,
            y: 0,
            z: 0,
            yaw: 0,
            pitch: 0,
            roll: 0,
            dof_focus: Math.round((m.size[1] * 0.5) / Math.tan((24 * Math.PI) / 180)),
            dof_strength: 0,
          }),
    undefined,
    !!c3,
  );
  if (c3) {
    const camVal = (k, def) => {
      const v = c3[k];
      if (typeof v === "number" && Number.isFinite(v)) return v;
      if (v && typeof v.initial === "number") return v.initial;
      return def;
    };
    const camObj = () => ({
      fov: camVal("fov", 48),
      x: camVal("x", 0),
      y: camVal("y", 0),
      z: camVal("z", 0),
      yaw: camVal("yaw", 0),
      pitch: camVal("pitch", 0),
      roll: camVal("roll", 0),
      dof_focus: camVal("dof_focus", 800),
      dof_strength: camVal("dof_strength", 0),
    });
    const rFov = row();
    input(rFov, "FOV (°)", camVal("fov", 48), (v) =>
      writeCam3d({ ...camObj(), fov: Math.max(10, Math.min(150, v)) }),
    );
    input(rFov, "Cam Z", camVal("z", 0), (v) =>
      writeCam3d({ ...camObj(), z: v }),
    );
    const rPos = row();
    input(rPos, "Cam X", camVal("x", 0), (v) =>
      writeCam3d({ ...camObj(), x: v }),
    );
    input(rPos, "Cam Y", camVal("y", 0), (v) =>
      writeCam3d({ ...camObj(), y: v }),
    );
    const rRot = row();
    input(rRot, "Yaw (°)", camVal("yaw", 0), (v) =>
      writeCam3d({ ...camObj(), yaw: v }),
    );
    input(rRot, "Pitch (°)", camVal("pitch", 0), (v) =>
      writeCam3d({ ...camObj(), pitch: v }),
    );
    input(p, "Roll (°)", camVal("roll", 0), (v) =>
      writeCam3d({ ...camObj(), roll: v }),
    );
    const rDof = row();
    input(rDof, "DoF focus", camVal("dof_focus", 800), (v) =>
      writeCam3d({ ...camObj(), dof_focus: Math.max(1, v) }),
    );
    input(rDof, "DoF blur (0–4)", camVal("dof_strength", 0), (v) =>
      writeCam3d({ ...camObj(), dof_strength: Math.max(0, Math.min(4, v)) }),
    );
  }
};

// Visual Cinema Lighting / FX / Composite / On-2s / 3D Transform controls for any selected Layer.
window.directorLayerCinema = function (p, n, row) {
  el("h4", p, "3D Depth & Tilt");
  const zNow = track(n, "z", 0);
  const rxNow = track(n, "rot_x", 0);
  const ryNow = track(n, "rot_y", 0);
  const r3a = row();
  input(r3a, "Z Depth", zNow, (v) =>
    window.autoKeyActive
      ? window.recordKeyframe(n, "Z", fmt(v))
      : prop(n, "Z", fmt(v)),
  );
  input(r3a, "RotX (°)", rxNow, (v) =>
    window.autoKeyActive
      ? window.recordKeyframe(n, "RotX", fmt(v))
      : prop(n, "RotX", fmt(v)),
  );
  input(p, "RotY (°)", ryNow, (v) =>
    window.autoKeyActive
      ? window.recordKeyframe(n, "RotY", fmt(v))
      : prop(n, "RotY", fmt(v)),
  );

  el("h4", p, "Cinema Lighting & Feel");
  const isGroup = kind(n) === "Group";
  const tRow = el("div", p, undefined, "toggleRow");
  if (isGroup) {
    button(
      tRow,
      n.composite ? "Composite: ON" : "Composite: OFF",
      () =>
        n.composite
          ? clearField(n, "composite")
          : prop(n, "Composite", "true"),
      undefined,
      !!n.composite,
    );
  }
  const onTwos = (n.step_frames || 1) === 2;
  button(
    tRow,
    onTwos ? "On 2s (Step 2): ON" : "Animate on 2s",
    () => (onTwos ? clearField(n, "step") : prop(n, "Step", "2")),
    undefined,
    onTwos,
  );
  button(tRow, "Key @ playhead", () => {
    const pos = center(n);
    const rot = track(n, "rotation", 0);
    window.recordKeyframe(n, "Rotate", fmt(rot));
    status(`Keyed ${n.id} rotation (${fmt(rot)}°) at playhead`);
  });

  const applyFx = (fxObj) => {
    const a = lines();
    if (fxObj) {
      if (isGroup && !n.composite) setProp(a, n, "Composite", "true");
      setProp(a, n, "Fx", JSON.stringify(fxObj));
    } else {
      const i = a.findIndex(
        (v, idx) =>
          idx >= n.line &&
          idx < end(a, n.line - 1) &&
          /^\s*fx\s*:/i.test(v),
      );
      if (i >= 0) a.splice(i, 1);
    }
    edit(join(a));
  };

  const lighting = cinemaPresets.lighting || {};
  const presetNames = Object.keys(lighting);
  if (presetNames.length) {
    el("small", p, "Lighting presets");
    const chips = el("div", p, undefined, "chipRow");
    for (const name of presetNames) {
      const b = el("button", chips, name);
      b.onclick = () => applyFx(lighting[name]);
    }
    if (n.fx) {
      const clr = el("button", chips, "Clear FX");
      clr.onclick = () => applyFx(null);
    }
  }

  const fx = n.fx || {};
  const blurNow = track(n, "blur", 0);
  const r1 = row();
  input(r1, "Blur (px)", blurNow, (v) =>
    window.autoKeyActive
      ? window.recordKeyframe(n, "Blur", fmt(Math.max(0, v)))
      : prop(n, "Blur", fmt(Math.max(0, v))),
  );
  input(r1, "Step frames", n.step_frames || 1, (v) =>
    v <= 1 ? clearField(n, "step") : prop(n, "Step", String(Math.round(v))),
  );
  if (fx.rim) {
    const rr = row();
    input(rr, "Rim angle", fx.rim.angle, (v) =>
      applyFx({ ...fx, rim: { ...fx.rim, angle: v } }),
    );
    input(rr, "Rim intensity", fx.rim.intensity, (v) =>
      applyFx({ ...fx, rim: { ...fx.rim, intensity: v } }),
    );
    input(
      p,
      "Rim color",
      fx.rim.color || "#FFD982",
      (v) => applyFx({ ...fx, rim: { ...fx.rim, color: v } }),
      "color",
    );
  }
  if (fx.outline) {
    const ro = row();
    input(ro, "Ink width", fx.outline.width, (v) =>
      applyFx({ ...fx, outline: { ...fx.outline, width: v } }),
    );
    input(
      ro,
      "Ink color",
      fx.outline.color || "#171128",
      (v) => applyFx({ ...fx, outline: { ...fx.outline, color: v } }),
      "color",
    );
  }
  if (fx.glow) {
    const rg = row();
    input(rg, "Glow radius", fx.glow.radius, (v) =>
      applyFx({ ...fx, glow: { ...fx.glow, radius: v } }),
    );
    input(rg, "Glow intensity", fx.glow.intensity, (v) =>
      applyFx({ ...fx, glow: { ...fx.glow, intensity: v } }),
    );
  }
};

// --- Phase 4: Human Layer Locks (blocks AI MCP/patch overwrites) ---
window.isLocked = function (sceneId, objectId) {
  const locks = doc?.locks || [];
  return locks.some((l) => {
    if (l.scene_id !== sceneId) return false;
    if (!l.object_id) return true;
    if (!objectId) return false;
    return l.object_id === objectId || objectId.startsWith(l.object_id + "__");
  });
};

window.toggleLock = async function (sceneId, objectId) {
  if (guard()) return;
  try {
    const payload = { scene_id: sceneId };
    if (objectId) payload.object_id = objectId;
    const res = await (
      await api("locks/" + doc.revision + "/toggle", JSON.stringify(payload))
    ).json();
    doc.locks = res.locks || [];
    panels();
    status(
      (res.locked ? "Locked " : "Unlocked ") +
        (objectId ? `${sceneId}/${objectId}` : `scene ${sceneId}`) +
        (res.locked ? " — AI patches cannot modify it" : " — AI patches allowed"),
    );
  } catch (e) {
    fail(e);
  }
};

window.directorLockControl = function (p, sceneId, objectId) {
  const exactLocked = (doc?.locks || []).some(
    (l) => l.scene_id === sceneId && (l.object_id || null) === (objectId || null),
  );
  const inheritedLock = !exactLocked && window.isLocked(sceneId, objectId);
  const bar = el("div", p, undefined, "lockBar");
  const btn = el(
    "button",
    bar,
    exactLocked
      ? "🔒 Locked from AI (Unlock)"
      : inheritedLock
        ? "🔒 Locked via parent/scene"
        : "🔓 Lock from AI",
    "lockBtn" + (exactLocked || inheritedLock ? " locked" : ""),
  );
  btn.title =
    "When locked, MCP agents and AI semantic patches are blocked from editing this layer or scene.";
  btn.disabled = inheritedLock;
  btn.onclick = () => window.toggleLock(sceneId, objectId);
};

// --- Phase 3: Human Asset Swap (replace SVG/PNG/WAV/AIVMESH in-place across all shots) ---
window.swapAssetDialog = function (alias) {
  if (guard()) return;
  const picker = document.createElement("input");
  picker.type = "file";
  picker.accept = ".svg,.png,.jpg,.jpeg,.wav,.aivmesh";
  picker.onchange = async () => {
    const file = picker.files?.[0];
    if (!file) return;
    pause();
    busy = true;
    flags();
    status(`Swapping asset '${alias}'…`);
    try {
      const next = await (
        await api("asset-replace/" + doc.revision + "/" + alias, file)
      ).json();
      load(next);
      status(`Swapped '${alias}' across all scenes`);
    } catch (e) {
      fail(e);
    } finally {
      busy = false;
      flags();
    }
  };
  picker.click();
};

function insertMeshObjectInScene(alias) {
  if (!scene || !doc) return;
  const existing = new Set(scene.nodes.map((n) => n.id));
  let id = alias;
  let k = 1;
  while (existing.has(id)) id = `${alias}_${k++}`;
  const cx = Math.round(m.size[0] * 0.5);
  const cy = Math.round(m.size[1] * 0.52);
  const a = lines();
  a.splice(
    range(a)[1],
    0,
    `  Object ${id} mesh`,
    `    Asset: ${alias}`,
    `    Center: ${cx}, ${cy}`,
    `    Size: 360, 360`,
    `    RotY: 20`,
    `    Layer: 10`,
    `  End`,
  );
  edit(join(a), { selection: id });
}
window.insertMeshObjectInScene = insertMeshObjectInScene;

function openOfflineGenDialog(kind) {
  if (guard() || !scene) return;
  const titles = {
    sfx: "Generate Anime SFX (Offline)",
    music: "Generate BPM-Locked Score (Offline)",
    tts: "Generate Voice TTS + Lip-Sync (Offline)",
    mesh: "Generate Toon 3D Mesh (Offline)",
  };
  dialog(titles[kind] || "Generate Asset");
  const defaultAlias = {
    sfx: "sfx_slash",
    music: "bgm_adventure",
    tts: "voice_line1",
    mesh: "pirate_ship",
  }[kind];
  const aliasInput = field(fields, "Asset alias", defaultAlias, "text");

  let presetSel,
    moodSel,
    bpmInput,
    durInput,
    pitchInput,
    textArea,
    voiceSel,
    mouthInput,
    colorInput,
    accentInput;
  if (kind === "sfx") {
    presetSel = el("select", el("label", fields, "Anime SFX preset"));
    for (const p of [
      "sword-slash",
      "metal-clash",
      "whoosh",
      "punch-impact",
      "haki-boom",
      "explosion",
      "energy-charge",
      "taiko-hit",
      "ocean-waves",
      "wind-gust",
      "thunder",
      "sparkle",
      "riser",
      "heartbeat",
    ]) {
      el("option", presetSel, p);
    }
    pitchInput = field(fields, "Pitch multiplier", "1.0", "number");
    pitchInput.step = "0.05";
  } else if (kind === "music") {
    moodSel = el("select", el("label", fields, "Score mood"));
    for (const mName of [
      "pirate-adventure",
      "anime-battle",
      "emotional",
      "mystery",
      "victory",
    ]) {
      el("option", moodSel, mName);
    }
    bpmInput = field(fields, "Tempo (BPM)", "132", "number");
    durInput = field(fields, "Duration (sec)", "8", "number");
  } else if (kind === "tts") {
    const lbl = el("label", fields, "Spoken dialogue");
    textArea = el("textarea", lbl);
    textArea.rows = 3;
    textArea.value = "Set sail for the Grand Line! Nothing can stop our crew!";
    voiceSel = el("select", el("label", fields, "Voice profile"));
    for (const v of ["hero", "deep", "bright", "narrator"]) {
      el("option", voiceSel, v);
    }
    mouthInput = field(fields, "Optional anime mouth cel alias", "", "text");
    mouthInput.required = false;
    mouthInput.placeholder = "e.g. hero_mouth (auto-bakes 12fps lip-sync .aivcel)";
  } else if (kind === "mesh") {
    presetSel = el("select", el("label", fields, "3D Toon Mesh preset"));
    for (const mp of [
      "pirate-ship",
      "island",
      "sword",
      "treasure-chest",
      "lantern",
      "cube",
      "sphere",
      "cylinder",
      "cone",
      "torus",
    ]) {
      el("option", presetSel, mp);
    }
    colorInput = field(fields, "Primary color", "#9E5C30", "color");
    accentInput = field(fields, "Accent color", "#EEBC48", "color");
  }

  const placeRow = el("label", fields, undefined, "opRow");
  const placeCb = el("input", placeRow);
  placeCb.type = "checkbox";
  placeCb.checked = true;
  el(
    "span",
    placeRow,
    kind === "mesh"
      ? `Place 3D Mesh object in scene "${scene.id}"`
      : `Insert Clip in scene "${scene.id}" at playhead`,
  );

  action(
    "Generate",
    async () => {
      const alias = aliasInput.value.trim();
      if (!/^[A-Za-z][A-Za-z0-9_-]*$/.test(alias)) {
        throw Error("Alias must start with a letter and use only letters, digits, _ or -.");
      }
      const payload = { alias };
      if (kind === "sfx") {
        payload.preset = presetSel.value;
        payload.pitch = Number(pitchInput.value) || 1.0;
      } else if (kind === "music") {
        payload.mood = moodSel.value;
        payload.bpm = Number(bpmInput.value) || 132;
        payload.duration = Number(durInput.value) || 8;
      } else if (kind === "tts") {
        const text = textArea.value.trim();
        if (!text) throw Error("Enter spoken dialogue text.");
        payload.text = text;
        payload.voice = voiceSel.value;
        payload.engine = "auto";
        if (mouthInput.value.trim()) payload.mouthAlias = mouthInput.value.trim();
      } else if (kind === "mesh") {
        payload.preset = presetSel.value;
        payload.color = colorInput.value;
        payload.accent = accentInput.value;
      }
      const res = await (
        await api("gen/" + doc.revision + "/" + kind, JSON.stringify(payload))
      ).json();
      doc.revision = res.revision;
      if (Array.isArray(res.assets)) doc.assets = res.assets;
      else if (!doc.assets.includes(res.alias)) doc.assets.push(res.alias);
      if (res.info?.ticks) doc.durations[res.alias] = res.info.ticks;
      sheet.close();
      if (placeCb.checked) {
        if (kind === "mesh") {
          insertMeshObjectInScene(res.alias);
          status(
            `Generated 3D mesh '${res.alias}' (${res.info.triangles} tris) and placed in ${scene.id}`,
          );
        } else {
          insertAudioClipAtPlayhead(res.alias, res.info.ticks || 48000);
          status(
            `Generated ${kind.toUpperCase()} '${res.alias}' (${(res.info.duration_sec || 0).toFixed(2)}s) and inserted into ${scene.id}`,
          );
        }
      } else {
        panels();
        if (!$("biblePanel").hidden) renderBiblePanel();
        status(`Generated '${res.alias}' in asset pool`);
      }
    },
    true,
  );
}
window.openOfflineGenDialog = openOfflineGenDialog;

function insertAudioClipAtPlayhead(alias, ticks) {
  if (!scene || !doc) return;
  const sceneLen = scene.end - scene.start;
  let startTicks = Math.max(0, Math.round(tick() - scene.start));
  if (startTicks >= sceneLen - 2400) startTicks = 0;
  const endTicks = Math.min(sceneLen, startTicks + Math.max(2400, ticks));
  const a = lines();
  a.splice(
    range(a)[1],
    0,
    `  Clip ${alias} from ${ms(startTicks)} to ${ms(endTicks)}`,
  );
  edit(join(a));
}

// --- Phase 3: Human Voice Drop-In (Record Mic or Upload Audio -> 48 kHz WAV) ---
function openVoiceDropInDialog() {
  if (guard() || !scene) return;
  dialog("Voice / Audio Drop-In");
  message(
    "Record directly from your microphone or upload WAV, MP3, OGG, FLAC, or WebM. Studio normalizes audio to 48 kHz PCM16 stereo WAV.",
  );
  const aliasInput = field(fields, "Audio alias", "voice_take1", "text");
  const placeRow = el("label", fields, undefined, "opRow");
  const placeCb = el("input", placeRow);
  placeCb.type = "checkbox";
  placeCb.checked = true;
  el("span", placeRow, `Insert Clip into scene "${scene.id}" at playhead`);

  let recordedBlob = null;
  let mediaRecorder = null;
  let recChunks = [];
  let recTimer = null;
  let recSecs = 0;

  const recBar = el("div", fields, undefined, "row");
  const recBtn = el("button", recBar, "● Record Mic");
  const fileBtn = el("button", recBar, "Choose Audio File…");
  const fileStatus = el("small", fields, "No audio recorded or selected yet.");
  const filePicker = document.createElement("input");
  filePicker.type = "file";
  filePicker.accept = ".wav,.mp3,.ogg,.flac,.webm,.m4a";

  fileBtn.onclick = () => filePicker.click();
  filePicker.onchange = () => {
    const f = filePicker.files?.[0];
    if (!f) return;
    recordedBlob = f;
    const base = f.name
      .replace(/\.[^.]+$/, "")
      .replace(/[^A-Za-z0-9_-]/g, "_");
    if (/^[A-Za-z]/.test(base)) aliasInput.value = base;
    fileStatus.textContent = `Selected: ${f.name} (${(f.size / 1024).toFixed(1)} KB)`;
  };

  recBtn.onclick = async () => {
    if (mediaRecorder && mediaRecorder.state === "recording") {
      mediaRecorder.stop();
      clearInterval(recTimer);
      recBtn.textContent = "● Record Mic";
      recBtn.classList.remove("active");
      return;
    }
    if (!navigator.mediaDevices?.getUserMedia || typeof MediaRecorder === "undefined") {
      message("Microphone recording is unavailable in this browser; upload an audio file instead.", true);
      return;
    }
    try {
      const stream = await navigator.mediaDevices.getUserMedia({ audio: true });
      recChunks = [];
      mediaRecorder = new MediaRecorder(stream);
      mediaRecorder.ondataavailable = (ev) => {
        if (ev.data.size > 0) recChunks.push(ev.data);
      };
      mediaRecorder.onstop = () => {
        stream.getTracks().forEach((t) => t.stop());
        recordedBlob = new Blob(recChunks, {
          type: mediaRecorder.mimeType || "audio/webm",
        });
        fileStatus.textContent = `Recorded ${recSecs}s (${(recordedBlob.size / 1024).toFixed(1)} KB) — ready to ingest`;
      };
      mediaRecorder.start();
      recSecs = 0;
      recBtn.textContent = "■ Stop Recording (0s)";
      recBtn.classList.add("active");
      recTimer = setInterval(() => {
        recSecs += 1;
        recBtn.textContent = `■ Stop Recording (${recSecs}s)`;
      }, 1000);
    } catch (e) {
      message("Microphone error: " + e.message, true);
    }
  };

  sheet.addEventListener(
    "close",
    () => {
      if (recTimer) clearInterval(recTimer);
      if (mediaRecorder && mediaRecorder.state === "recording") {
        mediaRecorder.stop();
      }
    },
    { once: true },
  );

  action(
    "Ingest & Add Audio",
    async () => {
      const alias = aliasInput.value.trim();
      if (!/^[A-Za-z][A-Za-z0-9_-]*$/.test(alias)) {
        throw Error("Alias must start with a letter and contain only letters, digits, _ or -.");
      }
      if (!recordedBlob) {
        throw Error("Record from microphone or choose an audio file first.");
      }
      message("Normalizing to 48 kHz PCM16 stereo WAV…");
      const res = await (
        await api("ingest-audio/" + doc.revision + "/" + alias, recordedBlob)
      ).json();
      doc.revision = res.revision;
      if (!doc.assets.includes(res.alias)) doc.assets.push(res.alias);
      doc.durations[res.alias] = res.ticks;
      sheet.close();
      if (placeCb.checked) {
        insertAudioClipAtPlayhead(res.alias, res.ticks);
        status(`Ingested '${res.alias}' (${res.duration_sec.toFixed(2)}s) and inserted into ${scene.id}`);
      } else {
        panels();
        if (!$("biblePanel").hidden) renderBiblePanel();
        status(`Ingested '${res.alias}' (${res.duration_sec.toFixed(2)}s) into asset pool`);
      }
    },
    true,
  );
}

// --- Phase 3: Visual Show Bible Board ---
async function renderBiblePanel() {
  const panel = $("biblePanel");
  if (!panel || !doc) return;
  panel.replaceChildren();

  const bar = el("div", panel, undefined, "bibleActions");
  button(bar, "Import Bible", () => {
    const picker = document.createElement("input");
    picker.type = "file";
    picker.accept = ".json";
    picker.onchange = async () => {
      const f = picker.files?.[0];
      if (!f || guard()) return;
      try {
        status("Importing Show Bible…");
        const res = await (
          await api("library/" + doc.revision + "/import", f)
        ).json();
        doc.revision = res.revision;
        doc.assets = res.assets || doc.assets;
        panels();
        renderBiblePanel();
        status(
          `Imported Show Bible (${res.imported.imported_components} comp, ${res.imported.imported_art} art, ${res.imported.imported_cels} cels)`,
        );
      } catch (e) {
        fail(e);
      }
    };
    picker.click();
  });
  button(bar, "Export Bible", async () => {
    if (guard()) return;
    try {
      const blob = await (
        await api("library/" + doc.revision + "/export")
      ).blob();
      const a = document.createElement("a");
      a.download =
        (m.title.replace(/[^A-Za-z0-9_-]+/g, "-").slice(0, 60) || "show") +
        "-bible.json";
      a.href = URL.createObjectURL(blob);
      a.click();
      setTimeout(() => URL.revokeObjectURL(a.href), 30000);
      status("Show Bible JSON downloaded");
    } catch (e) {
      fail(e);
    }
  });
  button(bar, "Voice Drop-In", openVoiceDropInDialog);
  const genBar = el("div", panel, undefined, "bibleActions");
  button(genBar, "+ SFX", () => openOfflineGenDialog("sfx"));
  button(genBar, "+ Music", () => openOfflineGenDialog("music"));
  button(genBar, "+ TTS", () => openOfflineGenDialog("tts"));
  button(genBar, "+ 3D Mesh", () => openOfflineGenDialog("mesh"));

  const loading = el("small", panel, "Inspecting Show Bible…");
  let data;
  try {
    data = await (await api("library/" + doc.revision + "/inspect")).json();
  } catch (e) {
    loading.textContent = "Could not inspect Show Bible: " + e.message;
    return;
  }
  loading.remove();

  const summary = data.summary || {};
  const catalog = summary.catalog || {};
  const thumbs = data.thumbnails || {};
  const comps = catalog.components || [];
  const artList = catalog.art || [];
  const celList = catalog.cels || [];
  const audioList = data.audio_assets || [];
  const meshList = data.mesh_assets || [];

  // 1. Reusable Components
  el("div", panel, `Characters & Props (${comps.length})`, "bibleSection");
  if (!comps.length) {
    el(
      "small",
      panel,
      "No reusable component rigs yet. Import a Show Bible JSON or group layers in your project.",
    );
  } else {
    const grid = el("div", panel, undefined, "bibleGrid");
    for (const comp of comps) {
      const card = el("div", grid, undefined, "bibleCard");
      const thumbKey = Object.keys(thumbs).find(
        (k) =>
          k === comp.id ||
          k.startsWith(comp.id + "_") ||
          (comp.parts || []).some((pt) => k.includes(pt)),
      );
      if (thumbKey) {
        const img = el("img", card, undefined, "bibleThumb");
        img.src = thumbs[thumbKey];
        img.alt = comp.id;
      }
      el("div", card, comp.id, "bibleTitle");
      el(
        "div",
        card,
        `${(comp.parts || []).length} part(s)` +
          (comp.imported ? " · imported" : ""),
        "bibleMeta",
      );
      button(card, "+ Place in Scene", async () => {
        if (guard() || !scene) return;
        try {
          status(`Placing '${comp.id}' into ${scene.id}…`);
          const next = await (
            await api(
              "library/" + doc.revision + "/place/" + comp.id,
              JSON.stringify({ scene_id: scene.id }),
            )
          ).json();
          load(next);
          status(`Placed '${comp.id}' in ${scene.id}`);
        } catch (e) {
          fail(e);
        }
      });
    }
  }

  // 2. Art & Cel Assets (with 1-click Human Swap Art)
  const visualAliases = [
    ...new Set([
      ...artList.map((a) => (typeof a === "string" ? a : a.id)),
      ...celList.map((c) => (typeof c === "string" ? c : c.id)),
      ...Object.keys(thumbs),
    ]),
  ];
  el("div", panel, `Art & Cels (${visualAliases.length})`, "bibleSection");
  if (!visualAliases.length) {
    el("small", panel, "No SVG/PNG/cel artwork in the asset pool yet.");
  } else {
    const grid = el("div", panel, undefined, "bibleGrid");
    for (const alias of visualAliases) {
      const card = el("div", grid, undefined, "bibleCard");
      if (thumbs[alias]) {
        const img = el("img", card, undefined, "bibleThumb");
        img.src = thumbs[alias];
        img.alt = alias;
      }
      el("div", card, alias, "bibleTitle");
      button(card, "Swap Art", () => window.swapAssetDialog(alias));
    }
  }

  // 3. Toon 3D Meshes (.aivmesh)
  el("div", panel, `Toon 3D Meshes (${meshList.length})`, "bibleSection");
  if (!meshList.length) {
    el("small", panel, 'No 3D meshes yet. Click "+ 3D Mesh" above to generate a pirate ship, island, sword, or prop.');
  } else {
    for (const mi of meshList) {
      const card = el("div", panel, undefined, "bibleCard");
      const r = el("div", card, undefined, "row");
      el("div", r, mi.alias, "bibleTitle");
      el("div", r, undefined, "grow");
      el("small", r, `${mi.triangles} tris`);
      const acts = el("div", card, undefined, "noteActions");
      button(acts, "+ Place 3D Mesh", () => {
        insertMeshObjectInScene(mi.alias);
        status(`Placed 3D mesh '${mi.alias}' into ${scene.id}`);
      });
      button(acts, "Swap Mesh", () => window.swapAssetDialog(mi.alias));
    }
  }

  // 4. Audio & Voice Tracks
  el("div", panel, `Audio & Voice (${audioList.length})`, "bibleSection");
  if (!audioList.length) {
    el("small", panel, 'No voice/audio assets yet. Click "+ SFX", "+ Music", "+ TTS", or "Voice Drop-In" above.');
  } else {
    for (const alias of audioList) {
      const card = el("div", panel, undefined, "bibleCard");
      const r = el("div", card, undefined, "row");
      el("div", r, alias, "bibleTitle");
      el("div", r, undefined, "grow");
      const ticks = doc.durations?.[alias] || 48000;
      el("small", r, (ticks / 48000).toFixed(2) + "s");
      const acts = el("div", card, undefined, "noteActions");
      button(acts, "+ Insert Clip", () => {
        insertAudioClipAtPlayhead(alias, ticks);
        status(`Inserted audio clip '${alias}' into ${scene.id}`);
      });
      button(acts, "Swap WAV", () => window.swapAssetDialog(alias));
    }
  }
}

// --- Pro Animator: Onion Skinning toggle ---
window.onionActive = false;
if ($("onionBtn")) {
  $("onionBtn").onclick = () => {
    window.onionActive = !window.onionActive;
    $("onionBtn").classList.toggle("active", window.onionActive);
    status(
      window.onionActive
        ? "Onion Skinning ON (prev frame cyan · next frame magenta)"
        : "Onion Skinning OFF",
    );
    if (window.renderOnion) window.renderOnion();
  };
}

// --- Pro Animator: Interactive Cubic Bezier F-Curve Graph Editor ---
window.openBezierEditor = function (currentEase, onApply) {
  if (guard()) return;
  const presets = {
    linear: [0, 0, 1, 1],
    smooth: [0.42, 0, 0.58, 1],
    "ease-in": [0.42, 0, 1, 1],
    "ease-out": [0, 0, 0.58, 1],
    "ease-in-out": [0.42, 0, 0.58, 1],
    snappy: [0.16, 1, 0.3, 1],
    overshoot: [0.34, 1.56, 0.64, 1],
    anticipate: [0.36, -0.45, 0.66, 1],
  };
  let pts = [0.42, 0, 0.58, 1];
  const mBez = String(currentEase || "")
    .trim()
    .match(/^bezier\(\s*([^,]+),\s*([^,]+),\s*([^,]+),\s*([^)]+)\)$/i);
  if (mBez) {
    const parsed = mBez.slice(1).map(Number);
    if (parsed.every(Number.isFinite)) pts = parsed;
  } else if (presets[String(currentEase || "").toLowerCase()]) {
    pts = presets[String(currentEase).toLowerCase()].slice();
  }

  dialog("Cubic Bezier F-Curve Editor");
  const box = el("div", fields, undefined, "curveBox");
  const chips = el("div", box, undefined, "chipRow");
  const svgNS = "http://www.w3.org/2000/svg";
  const svg = document.createElementNS(svgNS, "svg");
  svg.setAttribute("viewBox", "0 0 260 260");
  svg.setAttribute("class", "curveSvg");
  box.append(svg);

  // Plot area: x in [30..230] -> t in [0..1]; y in [210..50] -> v in [0..1] (room above/below for overshoot!)
  const X0 = 30,
    W = 200,
    Y0 = 210,
    H = 160;
  const toSvg = (x, y) => [X0 + x * W, Y0 - y * H];
  const fromSvg = (sx, sy) => [
    Math.max(0, Math.min(1, (sx - X0) / W)),
    Math.max(-0.8, Math.min(1.8, (Y0 - sy) / H)),
  ];

  const mkSvg = (tag, attrs) => {
    const e = document.createElementNS(svgNS, tag);
    for (const [k, v] of Object.entries(attrs)) e.setAttribute(k, String(v));
    svg.append(e);
    return e;
  };
  // Grid lines
  mkSvg("rect", {
    x: X0,
    y: Y0 - H,
    width: W,
    height: H,
    fill: "none",
    stroke: "#263040",
    "stroke-width": 1,
  });
  for (const g of [0.25, 0.5, 0.75]) {
    mkSvg("line", {
      x1: X0 + g * W,
      y1: Y0 - H,
      x2: X0 + g * W,
      y2: Y0,
      stroke: "#1d2432",
    });
    mkSvg("line", {
      x1: X0,
      y1: Y0 - g * H,
      x2: X0 + W,
      y2: Y0 - g * H,
      stroke: "#1d2432",
    });
  }
  mkSvg("line", {
    x1: X0,
    y1: Y0,
    x2: X0 + W,
    y2: Y0 - H,
    stroke: "#2e394d",
    "stroke-dasharray": "4 4",
  });
  const arm1 = mkSvg("line", { stroke: "#f59e0b", "stroke-width": 1.5 });
  const arm2 = mkSvg("line", { stroke: "#38bdf8", "stroke-width": 1.5 });
  const path = mkSvg("path", {
    fill: "none",
    stroke: "#70e3c3",
    "stroke-width": 2.6,
    "stroke-linecap": "round",
  });
  mkSvg("circle", { cx: X0, cy: Y0, r: 4, fill: "#9da8b9" });
  mkSvg("circle", { cx: X0 + W, cy: Y0 - H, r: 4, fill: "#9da8b9" });
  const h1 = mkSvg("circle", {
    r: 7,
    fill: "#f59e0b",
    stroke: "#10141c",
    "stroke-width": 2,
    class: "curveHandle",
  });
  const h2 = mkSvg("circle", {
    r: 7,
    fill: "#38bdf8",
    stroke: "#10141c",
    "stroke-width": 2,
    class: "curveHandle",
  });

  const rail = el("div", box, undefined, "curvePreviewRail");
  const dot = el("div", rail, undefined, "curvePreviewDot");
  const readout = el("small", box, "");

  const evalCubic = (t, x1, y1, x2, y2) => {
    const cx = 3 * x1,
      bx = 3 * (x2 - x1) - cx,
      ax = 1 - cx - bx;
    const cy = 3 * y1,
      by = 3 * (y2 - y1) - cy,
      ay = 1 - cy - by;
    let u = t;
    for (let i = 0; i < 6; i++) {
      const f = ((ax * u + bx) * u + cx) * u - t;
      const d = (3 * ax * u + 2 * bx) * u + cx;
      if (Math.abs(d) < 1e-6) break;
      u = Math.max(0, Math.min(1, u - f / d));
    }
    return ((ay * u + by) * u + cy) * u;
  };

  const expr = () =>
    `bezier(${pts.map((v) => Number(v.toFixed(3))).join(",")})`;

  const redraw = () => {
    const [x1, y1, x2, y2] = pts;
    const [sx1, sy1] = toSvg(x1, y1);
    const [sx2, sy2] = toSvg(x2, y2);
    arm1.setAttribute("x1", X0);
    arm1.setAttribute("y1", Y0);
    arm1.setAttribute("x2", sx1);
    arm1.setAttribute("y2", sy1);
    arm2.setAttribute("x1", X0 + W);
    arm2.setAttribute("y1", Y0 - H);
    arm2.setAttribute("x2", sx2);
    arm2.setAttribute("y2", sy2);
    h1.setAttribute("cx", sx1);
    h1.setAttribute("cy", sy1);
    h2.setAttribute("cx", sx2);
    h2.setAttribute("cy", sy2);
    path.setAttribute(
      "d",
      `M ${X0} ${Y0} C ${sx1} ${sy1}, ${sx2} ${sy2}, ${X0 + W} ${Y0 - H}`,
    );
    readout.textContent = expr();
  };

  for (const [name, val] of Object.entries(presets)) {
    const b = el("button", chips, name);
    b.onclick = () => {
      pts = val.slice();
      redraw();
    };
  }

  let dragIdx = -1;
  const moveHandle = (ev) => {
    if (dragIdx < 0) return;
    const r = svg.getBoundingClientRect();
    const sx = ((ev.clientX - r.left) / r.width) * 260;
    const sy = ((ev.clientY - r.top) / r.height) * 260;
    const [nx, ny] = fromSvg(sx, sy);
    if (dragIdx === 0) {
      pts[0] = nx;
      pts[1] = ny;
    } else {
      pts[2] = nx;
      pts[3] = ny;
    }
    redraw();
  };
  h1.onpointerdown = (ev) => {
    dragIdx = 0;
    h1.setPointerCapture(ev.pointerId);
  };
  h2.onpointerdown = (ev) => {
    dragIdx = 1;
    h2.setPointerCapture(ev.pointerId);
  };
  svg.onpointermove = moveHandle;
  svg.onpointerup = svg.onpointercancel = () => {
    dragIdx = -1;
  };

  let animId = 0;
  const startT = performance.now();
  const loopDot = () => {
    if (!sheet.open || !box.isConnected) return;
    const phase = ((performance.now() - startT) % 1400) / 1400;
    const t = Math.min(1, phase / 0.78);
    const y = evalCubic(t, pts[0], pts[1], pts[2], pts[3]);
    const pct = Math.max(4, Math.min(96, 10 + y * 80));
    dot.style.left = pct + "%";
    animId = requestAnimationFrame(loopDot);
  };
  sheet.addEventListener("close", () => cancelAnimationFrame(animId), {
    once: true,
  });

  redraw();
  loopDot();
  action(
    "Apply Curve",
    () => {
      const value = expr();
      sheet.close();
      onApply(value);
    },
    true,
  );
};


