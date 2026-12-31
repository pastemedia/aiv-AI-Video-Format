"use strict";
const $ = (id) => document.getElementById(id),
  canvas = $("stageCanvas") || document.querySelector("canvas"),
  ctx = canvas.getContext("2d"),
  onionCanvas = $("onion"),
  onionCtx = onionCanvas ? onionCanvas.getContext("2d") : null;
const paths = {
  Group: "M3 3h8v8H3zM13 13h8v8h-8zM11 7h6v6",
  plus: "M12 4v16M4 12h16",
  folder: "M2 19V5h8l3 3h9v11zM2 10h20",
  save: "M4 4h13l3 3v13H4zM8 4v6h8V4M8 20v-6h8v6",
  camera: "M3 7h5l2-3h4l2 3h5v13H3zM16 13a4 4 0 1 1-8 0 4 4 0 1 1 8 0",
  undo: "M9 5 4 10l5 5M4 10h10q7 0 6 9",
  redo: "m15 5 5 5-5 5m5-5H10q-7 0-6 9",
  Text: "M4 7V4h16v3M12 4v16M8 20h8",
  Circle: "M21 12a9 9 0 1 1-18 0 9 9 0 1 1 18 0",
  Rect: "M4 4h16v16H4z",
  Image: "M3 3h18v18H3zM3 17l5-5 4 4 4-6 5 6M9 8h.1",
  Mesh: "M12 2 3 7v10l9 5 9-5V7zM3 7l9 5 9-5M12 12v10",
  up: "m5 15 7-7 7 7",
  down: "m5 9 7 7 7-7",
  copy: "M8 8h12v12H8zM4 15V4h11",
  trash: "M4 6h16M9 6V3h6v3M6 6l1 15h10l1-15M10 10v7m4-7v7",
  import: "M4 15v5h16v-5M12 3v12M7 8l5-5 5 5",
  eye: "M2 12Q12-4 22 12Q12 28 2 12M15 12a3 3 0 1 1-6 0 3 3 0 1 1 6 0",
  full: "M3 9V3h6M15 3h6v6m0 6v6h-6M9 21H3v-6",
  first: "M5 5v14M19 5 8 12l11 7z",
  prev: "M17 5 6 12l11 7z",
  next: "M7 5l11 7-11 7z",
  play: "M7 4l12 8-12 8z",
  pause: "M8 5v14m8-14v14",
  loop: "M3 12V7h17l-4-4M21 12v5H4l4 4",
  sound: "M3 9h4l6-5v16l-6-5H3zM17 9q3 3 0 6M20 6q5 6 0 12",
  props: "M4 6h5m4 0h7M4 17h10m4 0h2M9 4h4v4H9zM14 15h4v4h-4z",
  code: "M7 6l-5 6 5 6m10-12 5 6-5 6M14 4l-4 16",
  scene: "M3 5h18v14H3zM10 9l5 3-5 3z",
};
function icon(k) {
  const s = document.createElementNS("http://www.w3.org/2000/svg", "svg");
  s.setAttribute("viewBox", "0 0 24 24");
  s.setAttribute("width", "16");
  s.setAttribute("height", "16");
  s.setAttribute("stroke", "currentColor");
  s.setAttribute("fill", k === "play" ? "currentColor" : "none");
  s.setAttribute("stroke-width", k === "pause" ? "4" : "1.7");
  s.setAttribute("stroke-linejoin", "round");
  s.setAttribute("stroke-linecap", "round");
  const path = document.createElementNS("http://www.w3.org/2000/svg", "path");
  path.setAttribute("d", paths[k]);
  s.append(path);
  return s;
}
document.querySelectorAll("[data-i]").forEach((b) => {
  b.prepend(icon(b.dataset.i));
  if (b.title) b.setAttribute("aria-label", b.title);
});
function el(tag, parent, text, cls) {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text !== undefined) e.textContent = text;
  parent.append(e);
  return e;
}
function button(parent, text, fn, k, active = false) {
  let b = el("button", parent);
  if (k) b.append(icon(k));
  el("span", b, text);
  b.onclick = fn;
  b.classList.toggle("active", active);
  return b;
}
let doc,
  m,
  frame = 0,
  scene,
  selection = "",
  historyBack = [],
  historyAhead = [],
  saved = "",
  busy = false,
  invalid = false,
  timer,
  playing = false,
  loop = false,
  clean = false,
  zoom = 1,
  muted = false,
  audio = null,
  playingSince,
  playFrom,
  playKey = 0,
  renderKey = 0,
  rendering = false;
const fmt = (v) => String(+Number(v).toFixed(5)),
  hex = (v) => "#" + v.toString(16).padStart(6, "0"),
  frames = () => Math.ceil((m.duration * m.fps[0]) / (48000 * m.fps[1])),
  tick = () => (frame * 48000 * m.fps[1]) / m.fps[0],
  fps = () => m.fps[0] / m.fps[1],
  atTick = (t) => Math.ceil((t * fps()) / 48000),
  selected = () => scene?.nodes.find((n) => n.id === selection),
  kind = (n) => Object.keys(n.shape)[0],
  shape = (n) => n.shape[kind(n)];
function status(msg, error = false) {
  $("status").textContent = msg;
  $("status").title = msg;
  $("status").classList.toggle("error", error);
}
function fail(e) {
  status(e.message || String(e), true);
}
async function api(path, body = "") {
  let r = await fetch(path, { method: "POST", body });
  if (!r.ok) throw Error(await r.text());
  return r;
}
function sourceMode(on) {
  if (window.setRightTab) {
    window.setRightTab(on ? "code" : "props");
    return;
  }
  document.body.classList.toggle("source", on);
  $("code").classList.toggle("active", on);
  $("props").classList.toggle("active", !on);
  $("sourcePanel").hidden = !on;
  $("inspector").hidden = on;
}
$("code").onclick = () => {
  sourceMode(true);
  $("source").focus();
  const n = selected();
  if (n) {
    const start =
      $("source")
        .value.split("\n")
        .slice(0, n.line - 1)
        .join("\n").length + 1;
    $("source").setSelectionRange(start, start);
    $("source").scrollTop = (n.line - 3) * 20;
  }
};
$("props").onclick = () => sourceMode(false);
function guard() {
  return !doc || busy || invalid || !!timer;
}
function flags() {
  $("dirty").textContent = invalid
    ? "Invalid draft"
    : doc?.source !== saved || timer
      ? "Unsaved"
      : "";
  for (const id of [
    "story",
    "project",
    "export",
    "save",
    "png",
    "add",
    "import",
    "play",
    "addScene",
  ])
    $(id).disabled = guard();
  $("undo").disabled = guard() || !historyBack.length;
  $("redo").disabled = guard() || !historyAhead.length;
  $("inspector").inert = guard();
  $("left").inert = guard();
  $("hits").inert = guard();
  $("patch").disabled = guard();
}
function track(n, k, def) {
  const t = tick() - scene.start,
    curve = n.tracks?.[k];
  let value = curve?.initial ?? def;
  for (const key of curve?.keys || []) {
    if (t < key.start) break;
    let u = Math.min(1, (t - key.start) / (key.end - key.start));
    if (key.smooth) u = u * u * (3 - 2 * u);
    value = key.from + u * (key.to - key.from);
  }
  return value;
}
function center(n) {
  let v = n.center;
  for (const key of n.moves) {
    if (tick() - scene.start < key.start) break;
    let u = Math.min(
      1,
      (tick() - scene.start - key.start) / (key.end - key.start),
    );
    if (key.smooth) u = u * u * (3 - 2 * u);
    v = key.from.map((x, i) => x + u * (key.to[i] - x));
  }
  return v;
}
function dimensions(n) {
  const s = shape(n);
  switch (kind(n)) {
    case "Circle":
      return [2 * s, 2 * s];
    case "Text":
      return doc.sizes[n.line];
    case "Image":
    case "Mesh":
      return s.size;
    default:
      return s;
  }
}
function fit() {
  if (!m) return;
  const r = $("stage").getBoundingClientRect(),
    k = Math.min((r.width - 44) / m.size[0], (r.height - 36) / m.size[1]);
  $("paper").style.width = m.size[0] * k + "px";
  $("paper").style.height = m.size[1] * k + "px";
}
new ResizeObserver(fit).observe($("stage"));
let transient = "";
const frameCache = new Map();
const frameInflight = new Map();
let cachedRev = -1;
const FRAME_CACHE_MAX = 48;
let waveformData = null;

function clearFrameCache() {
  frameCache.clear();
  frameInflight.clear();
}

function cachePut(key, bytes) {
  if (frameCache.has(key)) frameCache.delete(key);
  frameCache.set(key, bytes);
  while (frameCache.size > FRAME_CACHE_MAX) {
    frameCache.delete(frameCache.keys().next().value);
  }
}

function fetchFrameBytes(f, rev = doc.revision) {
  const key = rev + ":" + f;
  if (frameCache.has(key)) return Promise.resolve(frameCache.get(key));
  if (frameInflight.has(key)) return frameInflight.get(key);
  const p = api("frame/" + rev + "/" + f)
    .then((r) => r.arrayBuffer())
    .then((buf) => {
      const bytes = new Uint8ClampedArray(buf);
      if (doc && doc.revision === rev) cachePut(key, bytes);
      frameInflight.delete(key);
      return bytes;
    })
    .catch((e) => {
      frameInflight.delete(key);
      throw e;
    });
  frameInflight.set(key, p);
  return p;
}

function prefetchAhead() {
  if (!doc || !m || transient) return;
  const rev = doc.revision;
  const total = frames();
  const lookahead = playing ? 5 : window.onionActive ? 2 : 0;
  for (let d = 1; d <= lookahead; d++) {
    const f = frame + d;
    if (f < total && !frameCache.has(rev + ":" + f) && !frameInflight.has(rev + ":" + f)) {
      fetchFrameBytes(f, rev).catch(() => {});
    }
  }
  if (!playing && window.onionActive && frame > 0) {
    const f = frame - 1;
    if (!frameCache.has(rev + ":" + f) && !frameInflight.has(rev + ":" + f)) {
      fetchFrameBytes(f, rev).catch(() => {});
    }
  }
}

let onionKey = 0;
async function renderOnion() {
  if (!onionCanvas || !onionCtx || !doc) return;
  const [w, h] = doc.preview;
  if (onionCanvas.width !== w || onionCanvas.height !== h) {
    onionCanvas.width = w;
    onionCanvas.height = h;
  }
  onionCtx.clearRect(0, 0, w, h);
  if (!window.onionActive || playing || transient) return;
  const myKey = ++onionKey;
  const rev = doc.revision;
  const cur = frame;
  const targets = [];
  if (cur > 0) targets.push([cur - 1, [56, 189, 248]]); // prev = cyan
  if (cur + 1 < frames()) targets.push([cur + 1, [244, 114, 182]]); // next = magenta
  if (!targets.length) return;
  try {
    const [curBytes, ...neighbors] = await Promise.all([
      fetchFrameBytes(cur, rev),
      ...targets.map(([f]) => fetchFrameBytes(f, rev)),
    ]);
    if (myKey !== onionKey || !window.onionActive || playing || doc.revision !== rev) return;
    const out = new Uint8ClampedArray(w * h * 4);
    neighbors.forEach((nb, idx) => {
      const [tr, tg, tb] = targets[idx][1];
      for (let i = 0; i < nb.length; i += 4) {
        const diff =
          Math.abs(nb[i] - curBytes[i]) +
          Math.abs(nb[i + 1] - curBytes[i + 1]) +
          Math.abs(nb[i + 2] - curBytes[i + 2]) +
          Math.abs(nb[i + 3] - curBytes[i + 3]);
        if (diff < 18) continue;
        const a = Math.min(96, Math.round((diff / 4) * 0.65));
        if (a > out[i + 3]) {
          out[i] = tr;
          out[i + 1] = tg;
          out[i + 2] = tb;
          out[i + 3] = a;
        }
      }
    });
    onionCtx.putImageData(new ImageData(out, w, h), 0, 0);
  } catch {
    // Ignore transient errors while scrubbing.
  }
}
window.renderOnion = renderOnion;

async function paint(draft = "") {
  transient = draft;
  renderKey++;
  if (rendering) return;
  rendering = true;
  try {
    for (;;) {
      let k = renderKey;
      const [w, h] = doc.preview;
      try {
        const bytes = transient
          ? new Uint8ClampedArray(
              await (
                await api("preview/" + doc.revision + "/" + frame, transient)
              ).arrayBuffer(),
            )
          : await fetchFrameBytes(frame, doc.revision);
        if (k === renderKey) {
          if (canvas.width !== w || canvas.height !== h) {
            canvas.width = w;
            canvas.height = h;
          }
          ctx.putImageData(new ImageData(bytes, w, h), 0, 0);
          prefetchAhead();
          if (window.onionActive) renderOnion();
          else if (onionCtx) onionCtx.clearRect(0, 0, onionCanvas.width, onionCanvas.height);
        }
      } catch (e) {
        if (k === renderKey) fail(e);
      }
      if (k === renderKey) break;
    }
  } finally {
    rendering = false;
  }
}
function clock(t) {
  const s = t / 48000;
  return [Math.floor(s / 60), Math.floor(s) % 60, Math.floor(s * 100) % 100]
    .map((x) => String(x).padStart(2, "0"))
    .join(":");
}
function seek(f, force = false) {
  frame = Math.max(0, Math.min(frames() - 1, Math.round(f)));
  const now = m.scenes.find((s) => s.start <= tick() && s.end > tick());
  if (scene !== now || force) {
    if (scene?.id !== now?.id && !force) selection = "";
    scene = now;
    panels();
  }
  $("time").textContent = clock(tick());
  $("counter").textContent = frame + 1 + " / " + frames();
  $("needle").style.left =
    "calc(var(--left) + (100% - var(--left)) * " + tick() / m.duration + ")";
  overlays();
  paint();
}
function pause() {
  playing = false;
  playKey++;
  if (audio) audio.pause();
  $("play").replaceChildren(icon("play"));
  if (window.onionActive) renderOnion();
}
function clearAudio() {
  pause();
  if (audio) {
    URL.revokeObjectURL(audio.src);
    audio = null;
  }
}
async function play() {
  if (playing) {
    pause();
    overlays();
    return;
  }
  if (guard()) return;
  const key = ++playKey;
  playing = true;
  if (onionCtx) onionCtx.clearRect(0, 0, onionCanvas.width, onionCanvas.height);
  $("play").replaceChildren(icon("pause"));
  if (frame === frames() - 1) seek(0);
  overlays();
  prefetchAhead();
  if (doc.audio && !muted) {
    try {
      if (!audio) {
        const b = await (await api("audio/" + doc.revision)).blob();
        if (key !== playKey) return;
        audio = new Audio(URL.createObjectURL(b));
      }
      audio.currentTime = tick() / 48000;
      await audio.play();
      if (key !== playKey) {
        audio.pause();
        return;
      }
    } catch (e) {
      if (key === playKey) {
        pause();
        fail(e);
      }
      return;
    }
  }
  playingSince = performance.now();
  playFrom = tick() / 48000;
  function run() {
    if (key !== playKey) return;
    const sec =
      audio && !muted
        ? audio.ended
          ? m.duration / 48000
          : audio.currentTime
        : playFrom + (performance.now() - playingSince) / 1000;
    if (sec * 48000 >= m.duration) {
      pause();
      seek(loop ? 0 : frames() - 1);
      if (loop) play();
      return;
    }
    const f = Math.floor(sec * fps());
    if (f !== frame) seek(f);
    requestAnimationFrame(run);
  }
  run();
}
$("play").onclick = play;
$("loop").onclick = () => {
  $("loop").classList.toggle("active", (loop = !loop));
};
$("mute").onclick = () => {
  let p = playing;
  pause();
  $("mute").classList.toggle("active", (muted = !muted));
  if (p) play();
};
$("first").onclick = () => {
  pause();
  seek(0);
};
$("prev").onclick = () => {
  pause();
  seek(frame - 1);
};
$("next").onclick = () => {
  pause();
  seek(frame + 1);
};
$("clean").onclick = () => {
  $("clean").classList.toggle("active", (clean = !clean));
  overlays();
};
$("fullscreen").onclick = () =>
  document.fullscreenElement
    ? document.exitFullscreen()
    : $("work").requestFullscreen();
function fetchWaveforms() {
  if (!doc?.audio) {
    waveformData = null;
    return;
  }
  const rev = doc.revision;
  api("waveform/" + rev + "/240")
    .then((r) => r.json())
    .then((wf) => {
      if (doc && doc.revision === rev) {
        waveformData = wf;
        timeline();
      }
    })
    .catch(() => {});
}
function load(state, reset = false) {
  clearAudio();
  if (state.revision !== cachedRev) {
    clearFrameCache();
    cachedRev = state.revision;
  }
  doc = state;
  m = doc.movie;
  invalid = false;
  if (reset) {
    historyBack = [];
    historyAhead = [];
    selection =
      m.scenes[0].nodes.find((n) => n.id === "title")?.id ||
      m.scenes[0].nodes.at(-1)?.id ||
      "";
    saved = doc.source;
    frame =
      m.title === "Orbit / Motion study"
        ? Math.floor(frames() / 2)
        : atTick(m.scenes[0].start);
    sourceMode(false);
  }
  $("title").textContent = m.title;
  document.title = m.title + " · Omega AIV Studio";
  $("size").textContent = m.size.join(" × ") + "   ·   " + fmt(fps()) + " fps";
  $("frameRate").textContent = fmt(m.duration / 48000) + " s";
  $("mute").disabled = !doc.audio;
  if (!timer && $("source").value !== doc.source.replace(/\r\n/g, "\n"))
    $("source").value = doc.source;
  fit();
  seek(frame, true);
  flags();
  $("recover").disabled = !doc.recover;
  status(
    doc.autosave || "Source synchronized",
    !!doc.autosave &&
      doc.autosave !== "Autosaved" &&
      doc.autosave !== "Synced to disk",
  );
  fetchWaveforms();
  if (window.directorOnLoad) window.directorOnLoad(doc);
}
function snapshot() {
  return { source: doc.source, selection, frame };
}
function record(stack, item) {
  stack.push(item);
  while (
    stack.length > 60 ||
    stack.reduce((v, i) => v + i.source.length, 0) > 32000000
  )
    stack.shift();
}
async function edit(source, options = {}) {
  if (busy || !doc) return;
  clearAudio();
  busy = true;
  flags();
  const prev = snapshot();
  try {
    const next = await (
      options.story
        ? await api("apply-story/" + doc.revision + "/files", options.story)
        : await api("edit/" + doc.revision, source)
    ).json();
    if (options.stack) {
      options.stack.pop();
      record(options.stack === historyBack ? historyAhead : historyBack, prev);
    } else if (source !== prev.source) {
      record(historyBack, prev);
      historyAhead = [];
    }
    selection = options.selection ?? selection;
    frame = options.frame ?? frame;
    load(next);
    return true;
  } catch (e) {
    invalid = !!options.draft;
    fail(e);
    seek(frame, true);
  } finally {
    busy = false;
    flags();
  }
}
function undo(stack) {
  if (guard() || !stack.length) return;
  const item = stack.at(-1);
  edit(item.source, { ...item, stack });
}
$("undo").onclick = () => undo(historyBack);
$("redo").onclick = () => undo(historyAhead);
$("source").oninput = () => {
  pause();
  clearTimeout(timer);
  timer = setTimeout(function apply() {
    if (busy) {
      timer = setTimeout(apply, 80);
      return;
    }
    timer = null;
    let v = $("source").value;
    if (doc.source.includes("\r\n")) v = v.replaceAll("\n", "\r\n");
    edit(v, { draft: true });
  }, 350);
  flags();
  status("Checking source…");
};
$("revert").onclick = () => {
  if (busy) return;
  clearTimeout(timer);
  timer = null;
  invalid = false;
  $("source").value = doc.source;
  flags();
  status("Draft reverted");
};

const lines = () => doc.source.split(/\r?\n/),
  join = (a) => a.join(doc.source.includes("\r\n") ? "\r\n" : "\n");
function code(line) {
  let q = false,
    escape = false;
  for (let i = 0; i < line.length; i++) {
    const c = line[i];
    if (escape) {
      escape = false;
      continue;
    }
    if (q && c === "\\") escape = true;
    else if (c === '"') q = !q;
    else if (!q && line.startsWith("//", i)) return line.slice(0, i);
  }
  return line;
}
function end(a, start) {
  let i = start;
  while (i < a.length && code(a[i]).trim().toLowerCase() !== "end") i++;
  return i;
}
function range(a, target = scene) {
  let start = a.findIndex((l) => {
    let w = code(l).trim().split(/\s+/);
    return w[0].toLowerCase() === "scene" && w[1] === target.id;
  });
  let stop = start + 1;
  while (stop < a.length) {
    let line = code(a[stop]).trim();
    if (/^object\s/i.test(line)) stop = end(a, stop + 1);
    else if (/^end$/i.test(line)) break;
    stop++;
  }
  return [start, stop];
}
function setProp(a, n, k, value) {
  const stop = end(a, n.line);
  for (let i = n.line; i < stop; i++) {
    let raw = code(a[i]),
      sep = raw.indexOf(":");
    if (sep < 0 || raw.slice(0, sep).trim().toLowerCase() !== k.toLowerCase())
      continue;
    const suffix = a[i].slice(raw.trimEnd().length);
    a[i] = raw.slice(0, sep + 1) + " " + value + suffix;
    return;
  }
  a.splice(stop, 0, "    " + k + ": " + value);
}
const VERB_TO_TRACK = {
  rotate: "rotation",
  scale: "scale",
  opacity: "opacity",
  scalex: "scale_x",
  scaley: "scale_y",
  shearx: "shear_x",
  sheary: "shear_y",
  blur: "blur",
  z: "z",
  rotx: "rot_x",
  roty: "rot_y",
};
const TRACK_TO_VERB = {
  rotation: "rotate",
  scale: "scale",
  opacity: "opacity",
  scale_x: "scalex",
  scale_y: "scaley",
  shear_x: "shearx",
  shear_y: "sheary",
  blur: "blur",
  z: "z",
  rot_x: "rotx",
  rot_y: "roty",
};
const ALL_TRACK_VERBS =
  /^(move|rotate|scale|scalex|scaley|shearx|sheary|opacity|blur|z|rotx|roty)$/i;
function commands(a, n, fn) {
  const [lo, hi] = range(a);
  for (let i = lo + 1; i < hi; i++) {
    let raw = code(a[i]),
      w = raw
        .trim()
        .replace(/\s*,\s*/g, ",")
        .split(/\s+/);
    if (w[1] === n.id && ALL_TRACK_VERBS.test(w[0])) {
      const next = fn(w, w[0].toLowerCase(), i);
      if (next)
        a[i] =
          raw.match(/^\s*/)[0] +
          next.join(" ") +
          a[i].slice(raw.trimEnd().length);
    }
  }
}
function prop(n, key, value, preview = false) {
  let a = lines();
  const verb = key === "Rotation" ? "rotate" : key.toLowerCase();
  let done = false;
  if (Object.hasOwn(VERB_TO_TRACK, verb))
    commands(a, n, (w, k) => {
      if (!done && k === verb) {
        w[3] = value;
        done = true;
        return w;
      }
    });
  setProp(a, n, key, value);
  if (preview) paint(join(a));
  else edit(join(a));
}
function move(n, x, y, preview = false) {
  let a = lines(),
    dx = x - n.center[0],
    dy = y - n.center[1];
  commands(a, n, (w, k) => {
    if (k === "move") {
      for (const i of [3, 5]) {
        let [u, v] = w[i].split(",").map(Number);
        w[i] = fmt(u + dx) + "," + fmt(v + dy);
      }
      return w;
    }
  });
  setProp(a, n, "Center", fmt(x) + ", " + fmt(y));
  if (preview) paint(join(a));
  else edit(join(a));
}
function choose(id) {
  pause();
  selection = id;
  panels();
  overlays();
}
function overlays() {
  const hits = $("hits");
  hits.replaceChildren();
  if (!scene || clean || playing) return;
  const local = tick() - scene.start;
  const byId = new Map(scene.nodes.map((n) => [n.id, n]));
  const poses = new Map();
  function rotate([x, y], angle, s) {
    const a = (angle * Math.PI) / 180,
      c = Math.cos(a),
      r = Math.sin(a);
    return [(x * c - y * r) * s, (x * r + y * c) * s];
  }
  const root = { x: 0, y: 0, s: 1, angle: 0, visible: true };
  function pose(n) {
    if (poses.has(n)) return poses.get(n);
    const p = n.parent ? pose(byId.get(n.parent)) : root;
    const [dx, dy] = rotate(center(n), p.angle, p.s);
    const world = {
      x: p.x + dx,
      y: p.y + dy,
      s: p.s * track(n, "scale", 1),
      angle: p.angle + track(n, "rotation", 0),
      visible:
        p.visible && (!n.span || (local >= n.span.start && local < n.span.end)),
      parent: p,
    };
    poses.set(n, world);
    return world;
  }
  for (const n of scene.nodes) {
    const group = kind(n) === "Group";
    const { x: jointX, y: jointY, s, angle, parent, visible } = pose(n);
    if (!visible || (group && n.id !== selection)) continue;
    const [px, py] = rotate(n.pivot || [0, 0], angle, s);
    const x = jointX - px,
      y = jointY - py;
    const [w, h] = group ? [26 / s, 26 / s] : dimensions(n);
    const own = track(n, "scale", 1);
    const hit = el(
      "div",
      hits,
      undefined,
      "hit" + (n.id === selection ? " selected" : ""),
    );
    hit.title = n.id;
    if (group) hit.classList.add("joint");
    if (n.id === selection && n.pivot) {
      const marker = el("div", hits, undefined, "pivotDot");
      marker.style.left = (jointX / m.size[0]) * 100 + "%";
      marker.style.top = (jointY / m.size[1]) * 100 + "%";
    }
    Object.assign(hit.style, {
      left: (x / m.size[0]) * 100 + "%",
      top: (y / m.size[1]) * 100 + "%",
      width: ((w * s) / m.size[0]) * 100 + "%",
      height: ((h * s) / m.size[1]) * 100 + "%",
      transform: "translate(-50%,-50%) rotate(" + angle + "deg)",
    });
    if (!group && n.id === selection && !window.pinModeActive) {
      if (!n.tracks?.scale?.keys.length || window.autoKeyActive)
        el("div", hit, undefined, "handle");
      const rh = el("div", hit, undefined, "rotHandle");
      rh.title = "Drag to rotate around pivot";
    }
    const ownRot = track(n, "rotation", 0);
    hit.onpointerdown = (e) => {
      if (guard() || e.button !== 0 || window.pinModeActive) return;
      const resize = e.target.classList.contains("handle");
      const rotating = e.target.classList.contains("rotHandle");
      selection = n.id;
      panels();
      hits
        .querySelectorAll(".hit")
        .forEach((h) => h.classList.toggle("selected", h === hit));
      const box = hits.getBoundingClientRect(),
        ratio = m.size[0] / box.width,
        dist = (v) =>
          Math.hypot(
            v.clientX - box.left - x / ratio,
            v.clientY - box.top - y / ratio,
          ),
        initial = dist(e),
        pivX = box.left + jointX / ratio,
        pivY = box.top + jointY / ratio,
        startDeg = (Math.atan2(e.clientY - pivY, e.clientX - pivX) * 180) / Math.PI;
      hit.setPointerCapture(e.pointerId);
      let dx = 0,
        dy = 0,
        factor = own,
        nextRot = ownRot;
      hit.onpointermove = (v) => {
        if (rotating) {
          const curDeg =
            (Math.atan2(v.clientY - pivY, v.clientX - pivX) * 180) / Math.PI;
          let delta = curDeg - startDeg;
          while (delta > 180) delta -= 360;
          while (delta < -180) delta += 360;
          nextRot = +(ownRot + delta).toFixed(2);
          hit.style.transform =
            "translate(-50%,-50%) rotate(" + (angle + delta) + "deg)";
          prop(n, "Rotation", fmt(nextRot), true);
          status("Rotation " + fmt(nextRot) + "°");
          return;
        }
        if (resize) {
          factor = Math.max(
            0.01,
            Math.min(100, (own * dist(v)) / Math.max(1, initial)),
          );
          hit.style.transform =
            "translate(-50%,-50%) rotate(" +
            angle +
            "deg) scale(" +
            factor / own +
            ")";
        } else {
          const mx = v.clientX - e.clientX,
            my = v.clientY - e.clientY;
          [dx, dy] = rotate([mx, my], -parent.angle, ratio / parent.s).map(
            (v) => +fmt(v),
          );
          hit.style.marginLeft = mx + "px";
          hit.style.marginTop = my + "px";
        }
        if (resize) prop(n, "Scale", fmt(factor), true);
        else move(n, n.center[0] + dx, n.center[1] + dy, true);
        status(
          resize
            ? "Scale " + fmt(factor)
            : "Center " + fmt(n.center[0] + dx) + ", " + fmt(n.center[1] + dy),
        );
      };
      hit.onpointerup = () => {
        hit.onpointermove = null;
        if (rotating && nextRot !== ownRot) {
          if (window.autoKeyActive && window.recordKeyframe)
            window.recordKeyframe(n, "Rotate", fmt(nextRot));
          else prop(n, "Rotation", fmt(nextRot));
        } else if (resize && factor !== own) {
          if (window.autoKeyActive && window.recordKeyframe)
            window.recordKeyframe(n, "Scale", fmt(factor));
          else prop(n, "Scale", fmt(factor));
        } else if (dx || dy) {
          const curPos = center(n);
          if (window.autoKeyActive && window.recordKeyframe)
            window.recordKeyframe(
              n,
              "Move",
              fmt(curPos[0] + dx) + "," + fmt(curPos[1] + dy),
            );
          else move(n, n.center[0] + dx, n.center[1] + dy);
        } else seek(frame);
      };
      hit.onpointercancel = () => seek(frame);
    };
  }
  if (window.renderNotePins) window.renderNotePins(hits);
}
function unique(base) {
  let i = 1;
  while (scene.nodes.some((n) => n.id === base + i)) i++;
  return base + i;
}
function insert(type, alias, sz) {
  if (!scene || guard()) return;
  const a = lines(),
    stop = range(a)[1],
    id = unique(type.toLowerCase()),
    [w, h] = m.size,
    layer = (scene.nodes.at(-1)?.layer ?? 0) + 1;
  let props =
    type === "Circle"
      ? ["Radius: " + Math.max(1, Math.round(h / 8)) + "px"]
      : type === "Text"
        ? [
            'Text: "New text"',
            "FontSize: " + Math.max(1, Math.round(h / 12)) + "px",
          ]
        : [
            "Size: " +
              (
                sz || [
                  Math.max(1, Math.round(w / 4)),
                  Math.max(1, Math.round(h / 4)),
                ]
              ).join(", "),
          ];
  if (type === "Group") props = [];
  else props.push(type === "Image" ? "Asset: " + alias : "Color: #71E4C5");
  a.splice(
    stop,
    0,
    "  Object " + id + " " + type.toLowerCase(),
    "    Center: " + Math.round(w / 2) + ", " + Math.round(h / 2),
    ...props.map((s) => "    " + s),
    "    Layer: " + layer,
    "  End",
  );
  edit(join(a), { selection: id });
}
$("add").onchange = (e) => {
  const v = e.target.value;
  e.target.selectedIndex = 0;
  if (v === "Image") $("asset").click();
  else if (v === "Mesh") {
    if (window.openOfflineGenDialog) window.openOfflineGenDialog("mesh");
    else $("asset").click();
  } else if (v) insert(v);
};
$("addScene").onclick = () => {
  let id = 1;
  while (m.scenes.some((s) => s.id === "scene" + id)) id++;
  const a = lines();
  a[a.findIndex((l) => /^\s*duration\s*:/i.test(l))] = a
    .find((l) => /^\s*duration\s*:/i.test(l))
    .replace(/(:\s*)[^\s/]+/, "$1" + fmt(m.duration / 48 + 3000) + "ms");
  a.push(
    "Scene scene" +
      id +
      " from " +
      fmt(m.duration / 48) +
      "ms to " +
      fmt(m.duration / 48 + 3000) +
      "ms",
    "  Background: #101B30",
    "End",
    "",
  );
  edit(join(a), { frame: atTick(m.duration), selection: "" });
};
function reorder(direction) {
  let a = lines(),
    n = selected(),
    order = scene.nodes.slice(),
    i = order.indexOf(n);
  if (i < 0 || !order[i + direction]) return;
  order.splice(i, 1);
  order.splice(i + direction, 0, n);
  for (const node of order.slice().sort((x, y) => y.line - x.line))
    setProp(a, node, "Layer", order.indexOf(node) + 1);
  edit(join(a));
}
$("up").onclick = () => reorder(1);
$("down").onclick = () => reorder(-1);
$("delete").onclick = () => {
  let a = lines(),
    n = selected();
  if (!n) return;
  commands(a, n, (_, k, i) => {
    a[i] = "";
  });
  a.splice(n.line - 1, end(a, n.line) - n.line + 2);
  edit(join(a), { selection: "" });
};
$("copy").onclick = () => {
  let n = selected(),
    a = lines(),
    id = unique(n.id),
    block = a.slice(n.line - 1, end(a, n.line) + 1);
  block[0] = block[0].replace(/(object\s+)\S+/i, "$1" + id);
  commands(a, n, (w) => {
    w[1] = id;
    block.push("  " + w.join(" "));
  });
  let index = range(a)[1];
  a.splice(index, 0, ...block);
  setProp(a, { line: index + 1 }, "Layer", scene.nodes.at(-1).layer + 1);
  edit(join(a), { selection: id });
};
function input(parent, name, value, onchange, type = "number") {
  let label = el("label", parent, name);
  let i = el("input", label);
  i.type = type;
  i.value = value;
  i.setAttribute("aria-label", name);
  if (type === "number") i.step = "any";
  i.onchange = () => {
    if (type === "number" && !i.value) {
      i.value = value;
      return;
    }
    onchange(type === "number" ? Number(i.value) : i.value);
  };
  return i;
}
function options(panel, label, choices, current, save) {
  const select = el("select", el("label", panel, label));
  select.setAttribute("aria-label", label);
  for (const name of choices) el("option", select, name);
  select.value = current;
  select.onchange = () => save(select.value);
}
function clearField(n, field) {
  const a = lines(),
    stop = end(a, n.line);
  for (let i = n.line; i < stop; i++) {
    if (code(a[i]).trim().split(":")[0].toLowerCase() === field) {
      a.splice(i, 1);
      break;
    }
  }
  edit(join(a));
}
function typeControls(p, n, row) {
  const t = n.typography || {};
  const s = shape(n);
  const update = (patch) =>
    prop(n, "Typography", JSON.stringify({ ...t, ...patch }));
  el("h4", p, "Typography");
  const fontChoices = [
    "@Latin",
    "@Bengali",
    "@Devanagari",
    "@MeeteiMayek",
    ...(doc.assets || []).filter(
      (a) => !Object.hasOwn(doc.durations || {}, a),
    ),
  ];
  const curFont = s.font || "@Latin";
  if (!fontChoices.includes(curFont)) fontChoices.push(curFont);
  options(p, "Font", fontChoices, curFont, (v) =>
    v === "@Latin" ? clearField(n, "font") : prop(n, "Font", v),
  );
  const r = row();
  input(r, "Tracking", t.tracking ?? 0, (v) => update({ tracking: v }));
  input(r, "Line height", t.leading ?? 1.15, (v) => update({ leading: v }));
  const style = row();
  button(style, t.bold ? "Regular weight" : "Bold", () =>
    update({ bold: !t.bold }),
  );
  button(style, t.italic ? "Upright" : "Italic", () =>
    update({ italic: !t.italic }),
  );
  options(
    p,
    "Alignment",
    ["center", "left", "right"],
    t.align ?? "center",
    (align) => update({ align }),
  );
  options(
    p,
    "Text animation",
    ["none", "rise", "wave", "typewriter"],
    t.reveal ?? "none",
    (reveal) =>
      update(
        reveal === "none"
          ? { reveal: undefined, seconds: undefined }
          : { reveal },
      ),
  );
  if (t.reveal)
    input(
      p,
      "Reveal seconds",
      t.seconds ??
        Math.min(
          1,
          (n.span ? n.span.end - n.span.start : scene.end - scene.start) /
            48000,
        ),
      (seconds) => update({ seconds }),
    );
}
function compositeControls(p, n, row) {
  el("h4", p, "Compositing");
  const isMask = scene.nodes.some((l) => l.mask === n.id);
  if (isMask) el("small", p, "This layer supplies an alpha mask.");
  else {
    options(
      p,
      "Blend mode",
      [
        "normal",
        "screen",
        "multiply",
        "overlay",
        "add",
        "difference",
        "soft-light",
        "hard-light",
        "darken",
        "lighten",
        "color-dodge",
      ],
      n.blend || "normal",
      (v) => (v === "normal" ? clearField(n, "blend") : prop(n, "Blend", v)),
    );
    const masks = scene.nodes.filter(
      (v) =>
        v !== n &&
        !v.mask &&
        !v.blend &&
        !v.shadow &&
        kind(v) !== "Group" &&
        v.form !== "light",
    );
    options(
      p,
      "Mask",
      ["No mask", ...masks.map((v) => v.id)],
      n.mask || "No mask",
      (v) => (v === "No mask" ? clearField(n, "mask") : prop(n, "Mask", v)),
    );
  }
  if (n.clip) {
    for (const i of [0, 2]) {
      const r = row();
      for (const j of [i, i + 1])
        input(
          r,
          ["Clip X", "Clip Y", "Clip width", "Clip height"][j],
          n.clip[j],
          (v) => {
            const box = n.clip.slice();
            box[j] = v;
            prop(n, "Clip", JSON.stringify(box));
          },
        );
    }
    button(p, "Remove clip", () => clearField(n, "clip"), "trash");
  } else
    button(
      p,
      "Add clip",
      () => prop(n, "Clip", JSON.stringify([0, 0, ...m.size])),
      "plus",
    );
  if (window.directorLayerCinema) window.directorLayerCinema(p, n, row);
}
function gradeControls(p, row) {
  const grade = scene.grade || {};
  const update = (patch) => {
    const a = lines(),
      [lo, hi] = range(a);
    const index = a.findIndex(
      (v, i) => i > lo && i < hi && /^\s*grade\s*:/i.test(v),
    );
    const line = "  Grade: " + JSON.stringify({ ...grade, ...patch });
    if (index >= 0) a.splice(index, 1, ...(patch ? [line] : []));
    else if (patch) a.splice(lo + 1, 0, line);
    edit(join(a));
  };
  options(
    p,
    "Film filter",
    [
      "none",
      "cinema",
      "ghibli",
      "golden",
      "moonlight",
      "anime",
      "sunset",
      "teal",
      "vintage",
      "noir",
    ],
    grade.filter || "none",
    (v) => update({ filter: v === "none" ? undefined : v }),
  );
  if (window.directorCinemaGrade) window.directorCinemaGrade(p, row);
  if (!scene.grade) {
    button(p, "Color grade", () => update({}), "plus");
    return;
  }
  for (const keys of [
    ["exposure", "contrast"],
    ["saturation", "vignette"],
    ["grain"],
  ]) {
    const r = row();
    for (const key of keys)
      input(
        r,
        key[0].toUpperCase() + key.slice(1),
        grade[key] ?? (["contrast", "saturation"].includes(key) ? 1 : 0),
        (v) => update({ [key]: v }),
      );
  }
  button(p, "Reset grade", () => update(null), "trash");
}
function inspector() {
  let p = $("inspector");
  p.replaceChildren();
  let n = selected();
  if (!scene) {
    el("h3", p, "Between scenes");
    return;
  }
  const row = () => el("div", p, undefined, "row");
  el("h3", p, n ? n.id : "Scene · " + scene.id);
  if (window.directorLockControl)
    window.directorLockControl(p, scene.id, n ? n.id : null);
  if (n) {
    const s = shape(n),
      k = kind(n);
    input(
      p,
      "Layer name",
      n.id,
      (name) => {
        if (
          !/^[A-Za-z][A-Za-z0-9_-]*$/.test(name) ||
          scene.nodes.some((o) => o !== n && o.id === name)
        ) {
          fail(Error("Use a unique identifier starting with a letter"));
          inspector();
          return;
        }
        const b = lines();
        commands(b, n, (w) => {
          w[1] = name;
          return w;
        });
        b[n.line - 1] = b[n.line - 1].replace(/(object\s+)\S+/i, "$1" + name);
        for (const child of scene.nodes) {
          if (child.parent === n.id) setProp(b, child, "Parent", name);
          if (child.mask === n.id) setProp(b, child, "Mask", name);
        }
        edit(join(b), { selection: name });
      },
      "text",
    );
    if (k === "Text") {
      const field = el("textarea", el("label", p, "Text"));
      field.setAttribute("aria-label", "Text");
      field.rows = 3;
      field.value = s.value;
      field.onchange = () => {
        const a = lines();
        setProp(a, n, "Text", JSON.stringify(field.value));
        if (field.value.includes("\n") && !n.typography)
          setProp(a, n, "Typography", "{}");
        edit(join(a));
      };
    }
    if (k === "Image" || k === "Mesh") {
      const ar = row();
      el("small", ar, (k === "Mesh" ? "3D Mesh / " : "Image / ") + s.asset);
      el("div", ar, undefined, "grow");
      if (window.swapAssetDialog)
        button(ar, k === "Mesh" ? "Swap Mesh" : "Swap Art", () =>
          window.swapAssetDialog(s.asset),
        );
    }
    let r = row();
    input(r, "Center X", n.center[0], (x) => move(n, x, n.center[1]));
    input(r, "Center Y", n.center[1], (y) => move(n, n.center[0], y));
    if (n.moves.length)
      el("small", p, "Center edits shift the entire motion path.");
    r = row();
    if (k === "Text")
      input(r, "Font size", s.size, (v) => prop(n, "FontSize", v + "px"));
    if (k === "Circle")
      input(r, "Radius", s, (v) => prop(n, "Radius", v + "px"));
    if (k === "Rect" || k === "Image" || k === "Mesh") {
      let [w, h] = dimensions(n);
      input(r, "Width", w, (v) => prop(n, "Size", v + ", " + h));
      input(r, "Height", h, (v) => prop(n, "Size", w + ", " + v));
      r = row();
    }
    input(r, "Layer", n.layer, (v) => prop(n, "Layer", v));
    if (k !== "Image" && k !== "Group" && k !== "Mesh")
      input(
        p,
        "Fill",
        hex(n.color),
        (v) => prop(n, "Color", v.toUpperCase()),
        "color",
      );
    if (k === "Rect") {
      const form = el("select", el("label", p, "Form"));
      for (const value of [
        "rect",
        "pill",
        "ellipse",
        "diamond",
        "triangle",
        "star",
        "hexagon",
        ...(n.gradient == null &&
        !n.shadow &&
        !n.mask &&
        !n.blend &&
        !n.clip &&
        !scene.nodes.some((v) => v.mask === n.id)
          ? ["light"]
          : []),
      ])
        el("option", form, value);
      form.value = n.form || "rect";
      form.onchange = () => prop(n, "Form", form.value);
    }
    if (k !== "Image" && k !== "Group" && k !== "Mesh" && n.form !== "light") {
      if (n.gradient != null) {
        input(
          p,
          "Gradient end",
          hex(n.gradient),
          (value) => prop(n, "Gradient", value),
          "color",
        );
        button(
          p,
          "Remove gradient",
          () => {
            const a = lines(),
              stop = end(a, n.line);
            for (let i = n.line; i < stop; i++)
              if (/^\s*gradient\s*:/i.test(a[i])) {
                a.splice(i, 1);
                break;
              }
            edit(join(a));
          },
          "trash",
        );
      } else
        button(
          p,
          "Add gradient",
          () => prop(n, "Gradient", n.color === 0 ? "#FFFFFF" : "#000000"),
          "plus",
        );
    }
    if (
      (k !== "Group" || n.composite) &&
      n.form !== "light" &&
      !scene.nodes.some((v) => v.mask === n.id)
    ) {
      if (n.shadow) {
        const sh = n.shadow;
        const update = (patch) => {
          const { offset, blur, opacity, color } = { ...sh, ...patch };
          prop(
            n,
            "Shadow",
            offset.join(",") +
              " " +
              blur +
              " " +
              (typeof color === "string" ? color : hex(color)) +
              " " +
              opacity,
          );
        };
        el("h4", p, "Shadow");
        let r = row();
        input(r, "Shadow X", sh.offset[0], (v) =>
          update({ offset: [v, sh.offset[1]] }),
        );
        input(r, "Shadow Y", sh.offset[1], (v) =>
          update({ offset: [sh.offset[0], v] }),
        );
        r = row();
        input(r, "Blur", sh.blur, (v) => update({ blur: v }));
        input(r, "Shadow opacity", sh.opacity, (v) => update({ opacity: v }));
        input(
          p,
          "Shadow color",
          hex(sh.color),
          (v) => update({ color: v }),
          "color",
        );
        button(
          p,
          "Remove shadow",
          () => {
            const a = lines(),
              stop = end(a, n.line);
            for (let i = n.line; i < stop; i++)
              if (/^\s*shadow\s*:/i.test(a[i])) {
                a.splice(i, 1);
                break;
              }
            edit(join(a));
          },
          "trash",
        );
      } else
        button(
          p,
          "Add shadow",
          () => prop(n, "Shadow", "6,9 10 #000000 0.45"),
          "plus",
        );
    }
    if (k === "Text") typeControls(p, n, row);
    if (n.form !== "light") {
      if (k !== "Group" || n.composite) compositeControls(p, n, row);
      else if (window.directorLayerCinema)
        window.directorLayerCinema(p, n, row);
    }
    el("h4", p, "Hierarchy");
    const parent = el("select", el("label", p, "Parent"));
    el("option", parent, "Scene root").value = "";
    for (const candidate of scene.nodes)
      if (candidate !== n) el("option", parent, candidate.id);
    parent.value = n.parent || "";
    parent.onchange = () => {
      if (parent.value) return prop(n, "Parent", parent.value);
      const a = lines(),
        last = end(a, n.line);
      for (let i = n.line; i < last; i++)
        if (/^\s*parent\s*:/i.test(a[i])) {
          a.splice(i, 1);
          break;
        }
      edit(join(a));
    };
    if (n.parent)
      button(p, "Select " + n.parent, () => choose(n.parent), "Group");
    if (k !== "Group") {
      const [x, y] = n.pivot || [0, 0];
      const pair = row();
      input(pair, "Pivot X", x, (v) => prop(n, "Pivot", v + "," + y));
      input(pair, "Pivot Y", y, (v) => prop(n, "Pivot", x + "," + v));
    }
    el("h4", p, "Transform");
    r = row();
    for (const key of ["Rotation", "Scale", "Opacity"]) {
      const t = n.tracks?.[key.toLowerCase()];
      let val = t?.initial ?? (key === "Rotation" ? 0 : 1);
      input(
        key === "Opacity" ? p : r,
        key + (t?.keys.length ? " start" : ""),
        val,
        (v) => prop(n, key, fmt(v)),
      );
    }
    el("h4", p, "Motion");
    let motion = row();
    const choice = el("select", motion);
    choice.setAttribute("aria-label", "Animation type");
    for (const name of [
      "Move",
      "Rotate",
      "Scale",
      "Opacity",
      "ScaleX",
      "ScaleY",
      "ShearX",
      "ShearY",
      "Blur",
      "Z",
      "RotX",
      "RotY",
    ])
      el("option", choice, name);
    button(motion, "Add animation", () => animate(n, choice.value), "plus");
    let a = lines();
    commands(a, n, (w, k, i) => {
      el("h4", p, w[0] + " · " + w[7] + " – " + w[9]);
      const change = (idx, value) => {
        let b = lines();
        if (idx === 5) {
          let linked = false;
          commands(b, n, (next, verb, j) => {
            if (j > i && !linked && verb === k) {
              linked = true;
              next[3] = value;
              return next;
            }
          });
        }
        w[idx] = value;
        const raw = code(b[i]);
        b[i] =
          raw.match(/^\s*/)[0] + w.join(" ") + b[i].slice(raw.trimEnd().length);
        edit(join(b));
      };
      const pair = row();
      input(pair, "Start", w[7], (v) => change(7, v), "text");
      input(pair, "End", w[9], (v) => change(9, v), "text");
      input(p, "End value", w[5], (v) => change(5, v), "text");
      button(p, "Split at playhead", () => splitKey(n, w, i), "plus");
      const actions = row(),
        ease = el("select", actions);
      ease.setAttribute("aria-label", "Easing");
      const eases = [
        "smooth",
        "linear",
        "hold",
        "ease-in",
        "ease-out",
        "ease-in-out",
        "overshoot",
        "bounce",
      ];
      const curEase = w[11].toLowerCase();
      if (!eases.includes(curEase)) eases.push(w[11]);
      for (const label of eases) el("option", ease, label);
      ease.value = eases.includes(curEase) ? curEase : w[11];
      ease.onchange = () => change(11, ease.value);
      if (window.openBezierEditor) {
        button(actions, "Curve…", () =>
          window.openBezierEditor(w[11], (expr) => change(11, expr)),
        );
      }
      button(
        actions,
        "Remove",
        () => {
          let b = lines(),
            linked = false;
          commands(b, n, (next, verb, j) => {
            if (j > i && !linked && verb === k) {
              linked = true;
              next[3] = w[3];
              return next;
            }
          });
          b.splice(i, 1);
          edit(join(b));
        },
        "trash",
      );
    });
  }
  el("h4", p, "Scene");
  sceneTools(p);
  transitionPanel(p);
  gradeControls(p, row);
  input(
    p,
    "Project title",
    m.title,
    (value) => {
      let b = lines(),
        i = b.findIndex((l) => /^\s*title\s*:/i.test(l));
      b[i] =
        "Title: " +
        JSON.stringify(value) +
        b[i].slice(code(b[i]).trimEnd().length);
      edit(join(b));
    },
    "text",
  );
  input(
    p,
    "Background",
    hex(scene.background),
    (v) => {
      let a = lines(),
        [start, stop] = range(a),
        i = a.findIndex(
          (l, j) => j > start && j < stop && /^\s*background\s*:/i.test(l),
        );
      if (i < 0) a.splice(start + 1, 0, "  Background: " + v);
      else a[i] = a[i].replace(/#[a-f0-9]{6}/i, v);
      edit(join(a));
    },
    "color",
  );
}

const collapsedLayers = new Set();
function panels() {
  const scenes = $("scenes"),
    layers = $("layers"),
    assets = $("assets"),
    node = selected(),
    scroll = layers.scrollTop;
  scenes.replaceChildren();
  layers.replaceChildren();
  assets.replaceChildren();
  for (const s of m.scenes) {
    const locked = window.isLocked?.(s.id, null);
    let b = button(
      scenes,
      (locked ? "🔒 " : "") + s.id,
      () => {
        pause();
        selection = "";
        sourceMode(false);
        seek(atTick(s.start), true);
        $("inspector").scrollTop = 0;
      },
      "scene",
      scene === s,
    );
    el("small", b, fmt((s.end - s.start) / 48000) + "s");
  }
  const nodes = scene?.nodes || [];
  const byId = new Map(nodes.map((n) => [n.id, n]));
  const childrenOf = new Map();
  const roots = [];
  for (const n of nodes.slice().reverse()) {
    if (n.parent && byId.has(n.parent)) {
      if (!childrenOf.has(n.parent)) childrenOf.set(n.parent, []);
      childrenOf.get(n.parent).push(n);
    } else {
      roots.push(n);
    }
  }
  const visited = new Set();
  function renderLayerRow(n, depth) {
    if (visited.has(n.id)) return;
    visited.add(n.id);
    const kids = childrenOf.get(n.id) || [];
    const hasKids = kids.length > 0;
    const isCollapsed = collapsedLayers.has(n.id);
    const locked = window.isLocked?.(scene.id, n.id);
    const wrap = el("div", layers, undefined, "layerRow");
    if (depth > 0) wrap.style.paddingLeft = Math.min(depth, 5) * 14 + "px";
    if (hasKids) {
      const tog = el("button", wrap, isCollapsed ? "▸" : "▾", "treeToggle");
      tog.title = isCollapsed ? "Expand children" : "Collapse children";
      tog.onclick = (ev) => {
        ev.stopPropagation();
        if (collapsedLayers.has(n.id)) collapsedLayers.delete(n.id);
        else collapsedLayers.add(n.id);
        panels();
      };
    } else if (depth > 0) {
      el("span", wrap, "", "treeSpacer");
    }
    let b = button(
      wrap,
      (locked ? "🔒 " : "") + n.id,
      () => choose(n.id),
      kind(n),
      n === node,
    );
    el("small", b, n.layer);
    if (hasKids && !isCollapsed) {
      for (const kid of kids) renderLayerRow(kid, depth + 1);
    }
  }
  for (const r of roots) renderLayerRow(r, 0);
  for (const n of nodes.slice().reverse()) {
    if (!visited.has(n.id)) renderLayerRow(n, 0);
  }
  for (const id of ["delete", "up", "down", "copy"]) $(id).disabled = !node;
  if (
    node &&
    scene.nodes.some((n) => n.parent === node.id || n.mask === node.id)
  ) {
    $("delete").disabled = true;
    $("copy").disabled = true;
  }
  $("up").disabled = !node || node === nodes.at(-1);
  $("down").disabled = !node || node === nodes[0];
  for (const name of doc.assets) {
    let b = button(assets, name, () => assetSheet(name), "folder");
    b.title = "Inspect or reuse asset";
  }
  if (!doc.assets.length) el("small", assets, "No imported files");
  layers.scrollTop = scroll;
  inspector();
  timeline();
}
function animate(n, verb) {
  const name = VERB_TO_TRACK[verb.toLowerCase()] || verb.toLowerCase();
  const tr = n.tracks?.[name],
    prev = (verb === "Move" ? n.moves : tr?.keys)?.at(-1);
  const defaultInit =
    verb === "Rotate" ||
    verb === "ShearX" ||
    verb === "ShearY" ||
    verb === "Blur" ||
    verb === "Z" ||
    verb === "RotX" ||
    verb === "RotY"
      ? 0
      : 1;
  const from =
    prev?.to ??
    (verb === "Move" ? n.center : (tr?.initial ?? defaultInit));
  const length = scene.end - scene.start,
    start = prev?.end ?? 0;
  if (start >= length) {
    fail(Error("Shorten the last " + verb + " animation first."));
    return;
  }
  const cursor = Math.round(tick() - scene.start);
  const stop = cursor > start ? Math.min(cursor, length) : length;
  const target =
    verb === "Move"
      ? [+fmt(from[0] + m.size[0] * 0.1), from[1]]
      : verb === "Rotate" || verb === "RotX" || verb === "RotY"
        ? +fmt(from + 20)
        : verb === "Z"
          ? +fmt(from - 120)
          : verb === "Scale" || verb === "ScaleX" || verb === "ScaleY"
            ? +fmt(from >= 1.5 ? 1 : from * 1.15)
            : verb === "ShearX" || verb === "ShearY"
              ? +fmt(from === 0 ? 0.15 : 0)
              : verb === "Blur"
                ? +fmt(from > 0 ? 0 : 8)
                : from > 0.5
                  ? 0
                  : 1;
  const b = lines();
  b.splice(
    range(b)[1],
    0,
    "  " +
      verb +
      " " +
      n.id +
      " from " +
      from +
      " to " +
      target +
      " from " +
      fmt(start / 48) +
      "ms to " +
      fmt(stop / 48) +
      "ms ease smooth",
  );
  edit(join(b), {
    frame: Math.min(atTick(scene.start + stop), atTick(scene.end) - 1),
  });
}
const ms = (t) => fmt(t / 48) + "ms";
function transitionPanel(p) {
  const index = m.scenes.indexOf(scene);
  if (index < 1 || m.scenes[index - 1].end !== scene.start) return;
  const a = lines(),
    [lo, hi] = range(a),
    line = a.findIndex(
      (l, i) => i > lo && i < hi && /^\s*transition\s*:/i.test(l),
    );
  const row = el("div", p, undefined, "row"),
    label = el("label", row, "Transition"),
    select = el("select", label);
  select.setAttribute("aria-label", "Transition");
  for (const name of [
    "Cut",
    "Dissolve",
    "Wipe",
    "Slide",
    "Iris",
    "Blinds",
    "Fade",
  ])
    el("option", select, name).value = name.toLowerCase();
  select.value = scene.transition?.kind || "cut";
  const duration =
    scene.transition?.duration ?? Math.min(24000, scene.end - scene.start);
  function set(d) {
    let value = "  Transition: " + select.value + " " + ms(d);
    if (line >= 0) {
      if (select.value === "cut") a.splice(line, 1);
      else a[line] = value + a[line].slice(code(a[line]).trimEnd().length);
    } else a.splice(lo + 1, 0, value);
    edit(join(a), {
      frame: atTick(scene.start + Math.min(d / 2, scene.end - scene.start - 1)),
    });
  }
  select.onchange = () => set(duration);
  input(row, "Duration (s)", fmt(duration / 48000), (s) =>
    set(Math.round(s * 48000)),
  ).disabled = !scene.transition;
}
function splitKey(n, w, i) {
  const verb = w[0].toLowerCase(),
    propName = VERB_TO_TRACK[verb] || verb;
  const t = Math.round(tick() - scene.start);
  const parse = (s) =>
    Math.round(parseFloat(s) * (/ms$/i.test(s) ? 48 : 48000));
  if (t <= parse(w[7]) || t >= parse(w[9]))
    return fail(Error("Place the playhead inside this animation."));
  const val =
    verb === "move" ? center(n).map(fmt).join(",") : fmt(track(n, propName, 0));
  const a = lines(),
    second = w.slice();
  second[3] = val;
  second[7] = ms(t);
  w[5] = val;
  w[9] = ms(t);
  a.splice(
    i,
    1,
    "  " + w.join(" ") + a[i].slice(code(a[i]).trimEnd().length),
    "  " + second.join(" "),
  );
  edit(join(a));
}
function dragTime(e, marker, lane, initial, min, max, update, commit) {
  e.stopPropagation();
  if (guard()) return;
  pause();
  const width = lane.getBoundingClientRect().width,
    scale = m.duration / width;
  let target = initial,
    dragged = false;
  marker.setPointerCapture(e.pointerId);
  marker.onpointermove = (v) => {
    const dx = v.clientX - e.clientX;
    if (!dragged && Math.abs(dx) < 3) return;
    dragged = true;
    const absolute = scene.start + initial + dx * scale;
    const snapped =
      Math.round((Math.round((absolute * fps()) / 48000) * 48000) / fps()) -
      scene.start;
    target = Math.max(min, Math.min(max, snapped));
    update(target);
    status("Time · " + clock(target + scene.start));
  };
  marker.onpointercancel = () => timeline();
  marker.onpointerup = () => {
    marker.onpointermove = null;
    if (target !== initial) commit(target);
    else {
      seek(Math.min(atTick(scene.start + initial), atTick(scene.end) - 1));
      timeline();
    }
  };
}
function keysFor(lane, n, verb, keys) {
  let times = [...new Set(keys.flatMap((k) => [k.start, k.end]))].sort(
    (a, b) => a - b,
  );
  for (const [i, v] of times.entries()) {
    const key = el("em", lane, undefined, "key");
    const position = (t) =>
      (key.style.left =
        "clamp(5px," +
        ((scene.start + t) / m.duration) * 100 +
        "%,100% - 6px)");
    position(v);
    key.title = verb + " · " + clock(scene.start + v) + " · drag to retime";
    key.onpointerdown = (e) =>
      dragTime(
        e,
        key,
        lane,
        v,
        i ? times[i - 1] + 1 : 0,
        i + 1 < times.length ? times[i + 1] - 1 : scene.end - scene.start,
        position,
        (t) => {
          let a = lines(),
            j = 0;
          commands(a, n, (w, k) => {
            if (k !== verb) return;
            const part = keys[j++];
            if (part.start !== v && part.end !== v) return;
            if (part.start === v) w[7] = ms(t);
            if (part.end === v) w[9] = ms(t);
            return w;
          });
          edit(join(a), {
            frame: Math.min(atTick(scene.start + t), atTick(scene.end) - 1),
          });
        },
      );
  }
}
function trimHandles(c, n, audioIndex) {
  const audio = audioIndex !== undefined,
    span = audio ? n : n.span || { start: 0, end: scene.end - scene.start };
  const { start, end, offset = 0 } = span,
    alias = audio ? n.asset : shape(n)?.asset;
  const limit =
      !n.mix?.loop && Object.hasOwn(doc.durations, alias)
        ? doc.durations[alias]
        : 0,
    minLength = Math.max(1, (n.fade_in || 0) + (n.fade_out || 0));
  for (const side of ["left", "right"]) {
    const left = side === "left",
      h = el("b", c, undefined, "trim " + side);
    h.title = "Trim " + (left ? "start" : "end");
    h.onpointerdown = (e) =>
      dragTime(
        e,
        h,
        c.parentElement,
        left ? start : end,
        left ? (limit ? Math.max(0, start - offset) : 0) : start + minLength,
        left
          ? end - minLength
          : Math.min(
              scene.end - scene.start,
              limit ? start + limit - offset : Infinity,
            ),
        (t) => {
          c.style.left =
            ((scene.start + (left ? t : start)) / m.duration) * 100 + "%";
          c.style.width =
            (((left ? end : t) - (left ? t : start)) / m.duration) * 100 + "%";
        },
        (t) => {
          const a = lines(),
            lo = left ? t : start,
            hi = left ? end : t,
            skip = limit ? offset + lo - start : n.mix?.loop ? offset : 0;
          if (audio) {
            const [first, last] = range(a);
            let j = 0;
            for (let i = first + 1; i < last; i++) {
              if (!/^\s*clip\s/i.test(a[i]) || j++ !== audioIndex) continue;
              const raw = code(a[i]),
                words = raw.trim().split(/\s+/);
              words[3] = ms(lo);
              words[5] = ms(hi);
              if (words[6]?.toLowerCase() === "offset") words.splice(6, 2);
              if (skip) words.splice(6, 0, "offset", ms(skip));
              a[i] = "  " + words.join(" ") + a[i].slice(raw.trimEnd().length);
              break;
            }
          } else {
            selection = n.id;
            setProp(
              a,
              n,
              "Span",
              ms(lo) + " " + ms(hi) + (limit ? " " + ms(skip) : ""),
            );
          }
          edit(join(a), {
            frame: left
              ? atTick(scene.start + lo)
              : atTick(scene.start + hi) - 1,
          });
        },
      );
  }
}

function renderWaveformSvg(clipEl, clipObj, color) {
  const wf = waveformData?.assets?.[clipObj.asset];
  if (!wf || !wf.peaks?.length || !wf.ticks) return;
  const peaks = wf.peaks;
  const srcTicks = wf.ticks;
  const clipLen = Math.max(1, clipObj.end - clipObj.start);
  const offset = clipObj.offset || 0;
  const looping = !!clipObj.mix?.loop;
  const samples = Math.min(160, Math.max(24, peaks.length));
  let d = "";
  for (let i = 0; i < samples; i++) {
    const t = offset + (i / (samples - 1)) * clipLen;
    let srcT = t;
    if (looping && srcTicks > 0) srcT = t % srcTicks;
    const amp =
      srcT >= 0 && srcT <= srcTicks
        ? peaks[Math.min(peaks.length - 1, Math.floor((srcT / srcTicks) * peaks.length))] || 0
        : 0;
    const x = ((i / (samples - 1)) * 100).toFixed(2);
    const h = Math.max(1.5, Math.min(9.5, amp * 9.5));
    d += `M${x} ${(10 - h).toFixed(2)}V${(10 + h).toFixed(2)}`;
  }
  const svgNS = "http://www.w3.org/2000/svg";
  const svg = document.createElementNS(svgNS, "svg");
  svg.setAttribute("viewBox", "0 0 100 20");
  svg.setAttribute("preserveAspectRatio", "none");
  svg.setAttribute("class", "waveSvg");
  const path = document.createElementNS(svgNS, "path");
  path.setAttribute("d", d);
  path.setAttribute("stroke", color);
  path.setAttribute("stroke-width", "0.75");
  path.setAttribute("vector-effect", "non-scaling-stroke");
  path.setAttribute("opacity", "0.82");
  svg.append(path);
  clipEl.append(svg);
}

function timeline() {
  const rail = $("rail");
  rail.replaceChildren();
  rail.style.width = zoom * 100 + "%";
  $("sceneLabel").textContent = scene?.id || "";
  function row(name, cls, k, fn) {
    let r = el("div", rail, undefined, "track " + cls);
    button(r, name, fn, k);
    return el("div", r, undefined, "lane");
  }
  let ruler = row("Project time", "ruler", "scene", () => {
    pause();
    seek(0);
  });
  const percent = (v) => (v / m.duration) * 100 + "%";
  for (let i = 0; i < 6 * zoom; i++) {
    let x = el(
      "small",
      ruler,
      +(((m.duration / 48000) * i) / (6 * zoom)).toFixed(2) + "s",
    );
    x.style.left = (i / (6 * zoom)) * 100 + "%";
  }
  function clip(lane, start, stop) {
    let c = el("div", lane, undefined, "clip");
    c.style.left = percent(start);
    c.style.width = percent(stop - start);
    return c;
  }
  const overview = row("Scenes", "", "scene", () => choose(""));
  for (let s of m.scenes) {
    let c = clip(overview, s.start, s.end);
    c.title = s.id;
    c.style.background = s === scene ? "#3e6474" : "#30394c";
  }
  for (const [movieAudioIdx, a] of (m.audio || []).entries()) {
    const lane = row("♪ " + a.asset, "audio audioMovie", "sound", () => {
      pause();
      seek(atTick(a.start));
      audioSheet(movieAudioIdx, true);
    });
    const c = clip(lane, a.start, a.end);
    c.title = `${a.asset} (movie-wide audio)`;
    renderWaveformSvg(c, a, "#d6bcfa");
  }
  if (scene) {
    for (const n of scene.nodes
      .slice()
      .reverse()
      .sort(
        (a, b) => Number(b.id === selection) - Number(a.id === selection),
      )) {
      const lane = row(n.id, n.id === selection ? "active" : "", kind(n), () =>
        choose(n.id),
      );
      lane.dataset.node = n.id;
      const c = clip(
        lane,
        scene.start + (n.span?.start || 0),
        scene.start + (n.span?.end ?? scene.end - scene.start),
      );
      trimHandles(c, n);
      const tracks = [
        ["move", n.moves],
        ...Object.entries(n.tracks || {}).map(([name, t]) => [
          TRACK_TO_VERB[name] || name,
          t.keys,
        ]),
      ];
      for (const [verb, keys] of tracks) {
        if (!keys.length) continue;
        if (n.id === selection) {
          const sub = row("    " + verb, "keyrow", "props", () => choose(n.id));
          keysFor(sub, n, verb, keys);
        } else {
          for (const t of new Set(keys.flatMap((k) => [k.start, k.end]))) {
            const marker = el("em", lane, undefined, "key passive");
            marker.style.left = percent(scene.start + t);
            marker.dataset.tick = scene.start + t;
          }
        }
      }
    }
    for (const [audioIndex, a] of (scene.audio || []).entries()) {
      const lane = row(a.asset, "audio", "sound", () => {
        pause();
        seek(atTick(scene.start + a.start));
        audioSheet(audioIndex, false);
      });
      const c = clip(lane, scene.start + a.start, scene.start + a.end);
      renderWaveformSvg(c, a, "#fde68a");
      trimHandles(c, a, audioIndex);
    }
  }
  const needle = el("div", rail);
  needle.id = "needle";
  needle.style.left =
    "calc(var(--left) + (100% - var(--left)) * " + tick() / m.duration + ")";
}
$("rail").onpointerdown = (e) => {
  const lane = e.target.closest(".lane");
  if (!lane || guard()) return;
  pause();
  const r = lane.getBoundingClientRect(),
    rail = $("rail");
  if (lane.dataset.node) selection = lane.dataset.node;
  const scrub = (v) => seek(((v.clientX - r.left) / r.width) * frames());
  rail.setPointerCapture(e.pointerId);
  if (e.target.dataset.tick) seek(atTick(+e.target.dataset.tick));
  else scrub(e);
  rail.onpointermove = scrub;
  rail.onpointerup = rail.onpointercancel = () => {
    rail.onpointermove = null;
    panels();
  };
};
$("minus").onclick = () => {
  zoom = Math.max(1, zoom - 1);
  timeline();
};
$("plus").onclick = () => {
  zoom = Math.min(8, zoom + 1);
  timeline();
};
async function openDoc(op, body = "") {
  if (busy || !doc) return;
  if (
    doc &&
    (invalid || timer || doc.source !== saved) &&
    !confirm("Discard the unsaved changes?")
  )
    return;
  if (timer) invalid = true;
  clearTimeout(timer);
  timer = null;
  pause();
  busy = true;
  flags();
  try {
    const next = await (await api(op + "/" + doc.revision, body)).json();
    window.resetStoryDraft?.();
    load(next, true);
    if (op === "new" || op === "recover") {
      saved = "";
      flags();
    }
  } catch (e) {
    fail(e);
  } finally {
    busy = false;
    flags();
  }
}
$("open").onclick = () => $("file").click();
$("file").onchange = (e) => {
  let f = e.target.files[0];
  if (f) openDoc("open", f);
  e.target.value = "";
};
$("recover").onclick = () => openDoc("recover");
$("new").onclick = () => openDoc("new");
document.ondragover = (e) => e.preventDefault();
document.ondrop = (e) => {
  e.preventDefault();
  if ($("sheet").open) return;
  const f = e.dataTransfer.files[0];
  if (f) openDoc("open", f);
};
$("import").onclick = () => $("asset").click();
$("asset").onchange = async (e) => {
  const f = e.target.files[0];
  e.target.value = "";
  if (!f || guard() || !scene) return;
  const alias = prompt(
    "Asset alias",
    f.name.split(".")[0].replace(/[^A-Za-z0-9_-]/g, "_"),
  );
  if (!alias) return;
  if (!/^[A-Za-z][A-Za-z0-9_-]*$/.test(alias)) {
    fail(Error("Use an alias starting with a letter"));
    return;
  }
  pause();
  busy = true;
  flags();
  try {
    let video = /\.(mp4|m4v|mov|webm|mkv)$/i.test(f.name);
    status(video ? "Converting video locally…" : "Importing…");
    const data = await (
      await api((video ? "video/" : "asset/") + doc.revision + "/" + alias, f)
    ).json();
    doc.revision = data.revision;
    doc.assets.push(alias);
    if (data.info.duration) doc.durations[alias] = data.info.duration;
    if (data.info.ticks) doc.durations[alias] = data.info.ticks;
    if (data.info.audio) {
      doc.assets.push(alias + "_audio");
      doc.durations[alias + "_audio"] = data.info.audio;
    }
    busy = false;
    panels();
    placeAsset(alias, data.info);
  } catch (e) {
    busy = false;
    fail(e);
  } finally {
    flags();
  }
};
function placeAsset(alias, info) {
  if (info.vertices !== undefined) {
    if (window.insertMeshObjectInScene) window.insertMeshObjectInScene(alias);
    else {
      const a = lines(),
        id = unique(alias);
      a.splice(
        range(a)[1],
        0,
        "  Object " + id + " mesh",
        "    Asset: " + alias,
        "    Center: " + m.size.map((v) => Math.round(v / 2)).join(", "),
        "    Size: 360, 360",
        "    Layer: " + ((scene.nodes.at(-1)?.layer || 0) + 1),
        "  End",
      );
      edit(join(a), { selection: id });
    }
  } else if (info.ext === "ttf" || info.ext === "otf") {
    status(
      `Imported font '${alias}' — select it in any Text layer's Font dropdown`,
    );
  } else if (info.duration) {
    const [w, h] = info.size,
      scale = Math.min(m.size[0] / w, m.size[1] / h);
    const length = Math.min(scene.end - scene.start, info.duration);
    const a = lines(),
      id = unique("video");
    const block = [
      "  Object " + id + " image",
      "    Asset: " + alias,
      "    Size: " + fmt(w * scale) + ", " + fmt(h * scale),
      "    Center: " + m.size.map((v) => v / 2).join(", "),
      "    Layer: " + ((scene.nodes.at(-1)?.layer || 0) + 1),
      "    Span: 0s " + ms(length),
      "  End",
    ];
    if (info.audio)
      block.push(
        "  Clip " +
          alias +
          "_audio from 0s to " +
          ms(Math.min(length, info.audio)),
      );
    a.splice(range(a)[1], 0, ...block);
    edit(join(a), { selection: id, frame: atTick(scene.start) });
  } else if (info.size) {
    let [w, h] = info.size,
      s = Math.min(1, (m.size[0] * 0.6) / w, (m.size[1] * 0.6) / h);
    insert("Image", alias, [
      Math.max(1, Math.round(w * s)),
      Math.max(1, Math.round(h * s)),
    ]);
  } else if (info.ticks) {
    let a = lines();
    a.splice(
      range(a)[1],
      0,
      "  Clip " +
        alias +
        " from 0s to " +
        fmt(Math.min(scene.end - scene.start, info.ticks) / 48) +
        "ms",
    );
    edit(join(a));
  }
}
async function download(png) {
  if (guard()) return;
  pause();
  busy = true;
  flags();
  try {
    const response = await api(
      (png ? "png/" : "save/") + doc.revision + (png ? "/" + frame : ""),
    );
    let a = document.createElement("a");
    a.href = URL.createObjectURL(await response.blob());
    a.download =
      (m.title.replace(/[^A-Za-z0-9_-]+/g, "-").slice(0, 60) || "studio") +
      (png ? "-" + frame + ".png" : ".aiv");
    a.click();
    setTimeout(() => URL.revokeObjectURL(a.href), 30000);
    if (!png) saved = doc.source;
    status(png ? "Frame exported" : "Validated AIV download started");
  } catch (e) {
    fail(e);
  } finally {
    busy = false;
    flags();
  }
}
$("save").onclick = () => download(false);
$("png").onclick = () => download(true);
document.onkeydown = (e) => {
  if ($("sheet").open) return;
  if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "s") {
    e.preventDefault();
    download(false);
    return;
  }
  if (e.target.closest("input,textarea,select") || guard()) return;
  if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "z") {
    e.preventDefault();
    undo(e.shiftKey ? historyAhead : historyBack);
  }
  if (e.code === "Space" && !e.target.closest("button")) {
    e.preventDefault();
    play();
  }
  if (e.key === "ArrowLeft") $("prev").click();
  if (e.key === "ArrowRight") $("next").click();
  if (e.key === "Delete") $("delete").click();
};
window.onbeforeunload = (e) => {
  if (doc && (busy || invalid || timer || doc.source !== saved)) {
    e.preventDefault();
    e.returnValue = true;
  }
};
api("state")
  .then((r) => r.json())
  .then((v) => load(v, true))
  .catch(fail);
