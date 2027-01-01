"""Independent structural check of the small, trusted example fixtures."""
from hashlib import sha256
import json
from pathlib import Path
import struct
import sys

import jsonschema
import zstandard

root = Path(__file__).resolve().parents[1]
schemas = root / "spec/schemas"

sample = Path(sys.argv[1]) if len(sys.argv)>1 else root / "examples/output/sunrise.aiv"
data = sample.read_bytes()
orbit = sample.name == "orbit.aiv"
sync = sample.name == "sync.aiv"
source = root / "examples" / ("orbit" if orbit else "sync" if sync else "sunrise") / "video.txt"


video = sample.name == "timeline.aiv"
story = sample.name == "solar.aiv"
flight = sample.name == "flight.aiv"
hello = sample.name == "hello.aiv"
stella = sample.name == "stella.aiv"
gift = sample.name == "gift.aiv"
lanterns = sample.name == "lanterns.aiv"
slipstream = sample.name == "slipstream.aiv"
crosswind = sample.name == "crosswind.aiv"
promenade = sample.name == "promenade.aiv"
starparty = sample.name == "starparty.aiv"
starlight = sample.name == "starlight.aiv"
kindness = sample.name == "kindness.aiv"
spotlight = sample.name == "spotlight.aiv"
cascade = sample.name == "cascade.aiv"
firefly = sample.name == "firefly.aiv"
nightshift = sample.name == "nightshift.aiv"
keyring = sample.name == "keyring.aiv"
parcel = sample.name == "parcel.aiv"
crossing = sample.name == "crossing.aiv"
rendezvous = sample.name == "rendezvous.aiv"
afterhours = sample.name == "afterhours.aiv"
roundtable = sample.name == "roundtable.aiv"
crew = sample.name == "crew.aiv"
summit = sample.name == "summit.aiv"
chime = sample.name == "chime.aiv"
keepsake = sample.name == "keepsake.aiv"
glow = sample.name == "glow.aiv"
relay = sample.name == "relay.aiv"
together = sample.name == "together.aiv"
arrival = sample.name == "arrival.aiv"
hurdles = sample.name == "hurdles.aiv"
compass = sample.name == "compass.aiv"
glance = sample.name == "glance.aiv"
parade = sample.name == "parade.aiv"
avenue = sample.name == "avenue.aiv"
vigil = sample.name == "vigil.aiv"
ascent = sample.name == "ascent.aiv"
ferry = sample.name == "ferry.aiv"
gust = sample.name == "gust.aiv"
lagoon = sample.name == "lagoon.aiv"
ramble = sample.name == "ramble.aiv"
beacon = sample.name == "beacon.aiv"
signal = sample.name == "signal.aiv"
ripple = sample.name == "ripple.aiv"
focus = sample.name == "focus.aiv"
replay = sample.name == "replay.aiv"
journey = sample.name == "journey.aiv"
tarn = sample.name == "tarn.aiv"
delivery = sample.name == "delivery.aiv"
reunion = sample.name == "reunion.aiv"
encore = sample.name == "encore.aiv"
tide = sample.name == "tide.aiv"
snowline = sample.name == "snowline.aiv"
radio = sample.name == "radio.aiv"
atlas = sample.name == "atlas.aiv"
if video or story or flight or hello or stella or gift or lanterns or atlas or radio or snowline or tide or encore or reunion or delivery or tarn or journey or replay or focus or ripple or signal or beacon or ramble or lagoon or gust or ferry or ascent or vigil or avenue or parade or glance or compass or hurdles or arrival or together or relay or glow or keepsake or chime or summit or crew or roundtable or afterhours or rendezvous or crossing or parcel or keyring or nightshift or firefly or cascade or spotlight or kindness or starlight or starparty or promenade or crosswind or slipstream:
    source = sample.with_suffix(".txt")


def schema(name, value):
    jsonschema.validate(value, json.loads((schemas / (name + ".json")).read_bytes()))


def decode(offset):
    kind, flags, codec, length, decoded, ident, digest = struct.unpack_from("<4sHHQQQ32s", data, offset)
    assert decoded <= 64 * 1024 ** 2 and codec in (0, 1)
    start = offset + 64
    end = start + length
    aligned = (end + 7) & ~7
    assert not any(data[end:aligned])
    raw = data[start:end]
    if codec:
        raw = zstandard.ZstdDecompressor().decompress(raw, max_output_size=decoded)
    assert len(raw) == decoded and sha256(raw).digest() == digest
    entry = dict(type=kind.decode(), flags=flags, codec=codec, id=str(ident), offset=str(offset),
                 encoded_length=str(length), decoded_length=str(decoded), sha256=digest.hex())
    return aligned, entry, raw


magic, major, minor, size, flags, reserved, length, first, index, span, tail = struct.unpack_from("<8sHHIIIQQQQQ", data)
assert (magic, major, minor, size, flags, reserved, length, first, tail) == (b"AIV\0\r\n\x1a\n", 1, 0, 64, 0, 0, len(data), 64, 0)
stop, header, raw = decode(index)
assert header["type"] == "INDX" and stop == length - 64 == index + span
assert struct.unpack_from("<8sQQQ32s", data, stop) == (b"AIVEND10", index, span, length, sha256(raw).digest())
entries = json.loads(raw)
schema("index", entries)
offset = first
chunks = {}
for e in entries:
    offset, actual, payload = decode(offset)
    assert actual == e and e["id"] not in chunks
    chunks[e["id"]] = payload
assert offset == index and chunks["2"] == source.read_bytes()
manifest, ir, timeline = (json.loads(chunks[k]) for k in ("1","3","4"))
schema("manifest", manifest)
schema("ir", ir)
schema("time-map", timeline)
if slipstream:
    schema("story", json.loads(sample.with_suffix(".json").read_bytes()))
    for name in ["quick-run", "slipstream"]:
        schema("story", json.loads((root / f"examples/{name}.json").read_bytes()))
    scene = ir["movie"]["scenes"][0]
    nodes = {n["id"]: n for n in scene["nodes"]}
    assert [(t["asset"], t["start"], t["end"]) for t in scene["audio"]] == [
        ("gift", 76800, 191280), ("thanks", 211920, 338880)]
    stella_node, jo, pip = [nodes[f"subject{i}"] for i in range(3)]
    def position(node, second):
        return next(m["to"] for m in node["moves"] if m["end"] == second * 48000)
    assert position(stella_node, 2)[0] > position(jo, 2)[0]
    assert position(stella_node, 1)[1] < stella_node["center"][1]
    for node in [stella_node, jo]:
        assert abs(position(node, 4)[0] - position(node, 2)[0] - 64) < 0.01
    assert position(pip, 3)[1] != pip["center"][1]
    assert position(pip, 4) == position(pip, 5)
    assert abs(position(pip, 7)[0] - 870.4) < 0.01
    for i in range(3):
        actor = nodes[f"subject{i}"]
        shadow = nodes[f"subject{i}Shadow"]
        assert len(actor["moves"]) == len(shadow["moves"])
        for a, b in zip(actor["moves"], shadow["moves"]):
            assert a["end"] == b["end"] and a["to"][0] == b["to"][0]
            assert abs((a["to"][1]-actor["center"][1]) - (b["to"][1]-shadow["center"][1])) < 0.01
    assert len(nodes["cameraPan"]["moves"]) > 30
if crosswind:
    schema("story", json.loads(sample.with_suffix(".json").read_bytes()))
    for name in ["quick-approach", "crosswind"]:
        schema("story", json.loads((root / f"examples/{name}.json").read_bytes()))
    scene = ir["movie"]["scenes"][0]
    nodes = {n["id"]: n for n in scene["nodes"]}
    assert [(t["asset"], t["start"], t["end"]) for t in scene["audio"]] == [
        ("gift", 76800, 191280), ("thanks", 211920, 338880)]
    stella_node, jo, pip = [nodes[f"subject{i}"] for i in range(3)]
    assert stella_node["moves"][-1]["to"][0] == jo["center"][0]
    assert jo["moves"][-1]["to"][0] == stella_node["center"][0]
    assert stella_node["moves"][0]["to"][1] < stella_node["center"][1]
    assert stella_node["moves"][-1]["to"][1] == stella_node["center"][1]
    assert pip["moves"][-1]["to"][0] > 1280
    for i in range(3):
        actor = nodes[f"subject{i}"]
        shadow = nodes[f"subject{i}Shadow"]
        assert len(actor["moves"]) == len(shadow["moves"])
        for a, b in zip(actor["moves"], shadow["moves"]):
            assert a["end"] == b["end"] and a["to"][0] == b["to"][0]
            assert abs((a["to"][1]-actor["center"][1]) - (b["to"][1]-shadow["center"][1])) < 0.01
    assert len(nodes["cameraPan"]["moves"]) > 30
if promenade:
    schema("story", json.loads(sample.with_suffix(".json").read_bytes()))
    for name in ["quick-walk", "promenade"]:
        schema("story", json.loads((root / f"examples/{name}.json").read_bytes()))
    scene = ir["movie"]["scenes"][0]
    nodes = {n["id"]: n for n in scene["nodes"]}
    assert [(t["asset"], t["start"], t["end"]) for t in scene["audio"]] == [
        ("gift", 76800, 191280), ("thanks", 211920, 338880)]
    assert nodes["subject0"]["center"][0] < 0
    assert nodes["subject2"]["moves"][-1]["to"][0] > 1280
    for i in range(3):
        actor = f"subject{i}"
        def path(key):
            return [(k["end"], k["to"][0]) for k in nodes[key]["moves"]]
        assert path(actor) == path(actor + "Shadow")
        assert any(k["end"] == 316800 for k in nodes[actor + "__leftShin"]["tracks"]["rotation"]["keys"])
    assert len(nodes["cameraPan"]["moves"]) > 50
if starparty:
    schema("story", json.loads(sample.with_suffix(".json").read_bytes()))
    for name in ["quick-circle", "starparty"]:
        schema("story", json.loads((root / f"examples/{name}.json").read_bytes()))
    scene = ir["movie"]["scenes"][0]
    nodes = {n["id"]: n for n in scene["nodes"]}
    assert [(t["asset"], t["start"], t["end"]) for t in scene["audio"]] == [
        ("gift", 19680, 134160), ("thanks", 154800, 281760)]
    gaze = nodes["subject1__face__gaze"]
    assert gaze["center"][0] < 0 and any(m["to"][0] > 0 for m in gaze["moves"])
    for actor, start in [(0, 7160), (2, 7190), (3, 7220)]:
        hands = [n["span"]["start"] for name, n in nodes.items() if name.startswith(f"subject{actor}__rightHand") and "span" in n]
        assert start * 48 in hands
    keys = nodes["cameraView"]["tracks"]["scale"]["keys"]
    assert any(k["end"] == 7050 * 48 and k["to"] == 1 for k in keys)
if starlight:
    schema("story", json.loads(sample.with_suffix(".json").read_bytes()))
    for name in ["quick-talk", "starlight"]:
        schema("story", json.loads((root / f"examples/{name}.json").read_bytes()))
    scene = ir["movie"]["scenes"][0]
    nodes = {n["id"]: n for n in scene["nodes"]}
    assert [(t["asset"], t["start"], t["end"]) for t in scene["audio"]] == [
        ("gift", 19680, 134160), ("thanks", 154800, 281760)]
    for i, track in enumerate(scene["audio"]):
        span = nodes[f"caption{i+1}"]["span"]
        assert all(span[k] == track[k] for k in ["start", "end"])
        sounds = [n["span"] for name, n in nodes.items() if name.startswith(f"subject{i}__face__sound")]
        assert sounds and all(track["start"] <= s["start"] < s["end"] <= track["end"] for s in sounds)
    keys = nodes["cameraView"]["tracks"]["scale"]["keys"]
    assert {19680, 118800, 154800, 266400} <= {k["end"] for k in keys}
if kindness:
    schema("story", json.loads(sample.with_suffix(".json").read_bytes()))
    for name in ["quick-acting", "kindness"]:
        schema("story", json.loads((root / f"examples/{name}.json").read_bytes()))
    assert len(ir["movie"]["scenes"]) == 3
    for i, scene in enumerate(ir["movie"]["scenes"]):
        nodes = {n["id"]: n for n in scene["nodes"]}
        assert nodes["subject0__face__gaze"]["center"][0] > 0 > nodes["subject1__face__gaze"]["center"][0]
        for actor, start in [("subject0", 24480), ("subject1", 55680)]:
            assert nodes[actor + "__rightHand2"]["span"]["start"] == start
            assert nodes[actor + "__rightArm"]["tracks"]["rotation"]["keys"]
        if i == 1:
            keys = nodes["cameraView"]["tracks"]["scale"]["keys"]
            assert {19200, 50400, 105600, 136800} <= {k["end"] for k in keys}
if spotlight:
    schema("story", json.loads(sample.with_suffix(".json").read_bytes()))
    for name in ["quick-camera", "spotlight"]:
        schema("story", json.loads((root / f"examples/{name}.json").read_bytes()))
    assert len(ir["movie"]["scenes"]) == 4
    for i, scene in enumerate(ir["movie"]["scenes"]):
        nodes = {n["id"]: n for n in scene["nodes"]}
        assert "cameraPan" in nodes
        keys = nodes["cameraView"]["tracks"]["scale"]["keys"]
        if i in (1, 2):
            assert [track["start"] for track in scene["audio"]] == [19200, 52800]
            assert {19200, 52800, 86400} <= {k["end"] for k in keys}
        if i == 3:
            assert keys[-1]["to"] == 1
if cascade:
    schema("story", json.loads(sample.with_suffix(".json").read_bytes()))
    for name in ["quick-delay", "cascade"]:
        schema("story", json.loads((root / f"examples/{name}.json").read_bytes()))
    assert len(ir["movie"]["scenes"]) == 4
    for scene in ir["movie"]["scenes"][1:]:
        nodes = {n["id"]: n for n in scene["nodes"]}
        assert [track["start"] for track in scene["audio"]] == [19200, 52800]
        assert nodes["roomWallsBefore"]["span"]["end"] == nodes["roomWalls"]["span"]["start"] == 52800
        assert nodes["visitor0__faceRight__lips2"]["span"]["start"] == 67200
        if "priorWeather0" in nodes:
            assert nodes["priorWeather0"]["span"]["end"] == nodes["roomDim"]["span"]["end"] == 52800
        else:
            assert nodes["weather0"]["span"]["start"] == nodes["roomDim"]["span"]["start"] == 52800
        for item, start in [("remote", 19200), ("beacon", 52800)]:
            keys = nodes["object_" + item]["tracks"]["opacity"]["keys"]
            assert keys[-1]["end"] == start + 23040 and keys[-1]["to"] == 1
            assert keys[0]["end"] == start and keys[0]["to"] == 0
if firefly:
    schema("story", json.loads(sample.with_suffix(".json").read_bytes()))
    for name in ["quick-switch", "firefly"]:
        schema("story", json.loads((root / f"examples/{name}.json").read_bytes()))
    assert len(ir["movie"]["scenes"]) == 4
    for i, scene in enumerate(ir["movie"]["scenes"]):
        nodes = {n["id"]: n for n in scene["nodes"]}
        dark = i % 2 == 0
        assert ("roomDim" in nodes) == ("weather0" in nodes) == dark
        assert nodes["object_remote"]["parent"] == "visitor0"
        for j, (item, off, on) in enumerate([("beacon", "asleep", "glowing"), ("remote", "idle", "active")]):
            node = nodes["object_" + item]
            assert node["shape"]["Image"]["asset"] == (off if dark else on)
            if i:
                prior = nodes[f"prior{j}"]
                assert prior["shape"]["Image"]["asset"] == (on if dark else off)
                for layer, goal in [(node, 1), (prior, 0)]:
                    key = layer["tracks"]["opacity"]["keys"][0]
                    assert key["end"] == 23040 and key["to"] == goal
if nightshift:
    schema("story", json.loads(sample.with_suffix(".json").read_bytes()))
    for name in ["quick-state", "nightshift"]:
        schema("story", json.loads((root / f"examples/{name}.json").read_bytes()))
    locked, unlock, leave, dark, read, final = [
        {n["id"]: n for n in scene["nodes"]} for scene in ir["movie"]["scenes"]
    ]
    assert "item_hall__open6" not in locked and "item_hall__open6" in leave
    assert locked["item_hall"]["shape"] == unlock["prior0"]["shape"]
    assert unlock["prior0"]["span"]["end"] == unlock["item_hall"]["span"]["start"] == 36000
    assert "roomDim" in dark and "roomDim" not in read and "roomDim" not in final
    assert dark["object_book"]["shape"] == read["prior0"]["shape"]
    assert read["object_book"]["shape"] != read["prior0"]["shape"]
    assert read["object_book"]["shape"] == final["object_book"]["shape"]
    assert read["object_key"]["moves"][-1]["to"] == final["object_key"]["center"]
if keyring:
    schema("story", json.loads(sample.with_suffix(".json").read_bytes()))
    for name in ["quick-pass", "keyring"]:
        schema("story", json.loads((root / f"examples/{name}.json").read_bytes()))
    shots = [{n["id"]: n for n in scene["nodes"]} for scene in ir["movie"]["scenes"]]
    spare = [shot["object_spare"] for shot in shots]
    original = [shot["object_original"] for shot in shots[:3]]
    assert len({n["shape"]["Image"]["asset"] for n in spare + original}) == 1
    assert all(n["center"] == original[0]["center"] for n in original)
    assert all("object_original" not in shot for shot in shots[3:])
    assert spare[0]["parent"] == "visitor1"
    assert len(spare[1]["moves"]) == 24
    assert spare[1]["center"][0] < spare[1]["moves"][11]["to"][0] < spare[1]["moves"][-1]["to"][0]
    assert spare[2]["parent"] == "visitor2" and spare[3]["parent"] == "visitor1"
    assert spare[4]["moves"][-1]["to"] == spare[5]["center"]
if parcel:
    schema("story", json.loads(sample.with_suffix(".json").read_bytes()))
    for name in ["quick-object", "parcel"]:
        schema("story", json.loads((root / f"examples/{name}.json").read_bytes()))
    items = [next(n for n in scene["nodes"] if n["id"] == "object_gift")
             for scene in ir["movie"]["scenes"]]
    start, take, leave, arrive, put, end = items
    assert len({n["shape"]["Image"]["asset"] for n in items}) == 1
    assert start["center"] == take["center"]
    assert leave["parent"] == "visitor0" and arrive["parent"] == "visitor1"
    assert len(take["moves"]) == len(put["moves"]) == 16
    assert put["moves"][-1]["to"] == end["center"]
if crossing:
    schema("story", json.loads(sample.with_suffix(".json").read_bytes()))
    for name in ["quick-continue", "crossing"]:
        schema("story", json.loads((root / f"examples/{name}.json").read_bytes()))
    cafe, leaving, library, held = [
        {n["id"]: n for n in scene["nodes"]} for scene in ir["movie"]["scenes"]
    ]
    for before, after, visitor in [(cafe, leaving, "visitor0"), (library, held, "visitor1")]:
        for a, b in zip(before[visitor]["moves"][-1]["to"], after[visitor]["center"]):
            assert abs(a - b) < 1e-5
    assert leaving["visitor0"]["moves"][-1]["to"][0] == leaving["item_hall"]["center"][0]
    assert library["visitor1"]["center"][0] == library["item_hall"]["center"][0]
    assert library["item_hall"]["shape"] == leaving["item_hall__open6"]["shape"]
if rendezvous:
    schema("story", json.loads(sample.with_suffix(".json").read_bytes()))
    for name in ["quick-layout", "rendezvous"]:
        schema("story", json.loads((root / f"examples/{name}.json").read_bytes()))
    assert len(ir["movie"]["scenes"]) == 2
    for scene in ir["movie"]["scenes"]:
        nodes = {n["id"]: n for n in scene["nodes"]}
        assert "roomDoor" not in nodes and "roomTable" not in nodes
        west, east = nodes["visitor0"], nodes["visitor2"]
        x = nodes["item_desk"]["center"][0]
        assert west["center"][0] < nodes["item_west"]["center"][0] < x < nodes["item_east"]["center"][0] < east["center"][0]
        for actor, seat in [(west, "item_west"), (east, "item_east")]:
            assert abs(actor["moves"][-1]["to"][0] - nodes[seat]["center"][0]) < 1e-6
            assert actor["moves"][-1]["to"][1] > actor["center"][1]
            assert all((move["to"][0] - x) * (actor["center"][0] - x) > 0 for move in actor["moves"])
if afterhours:
    schema("story", json.loads(sample.with_suffix(".json").read_bytes()))
    for name in ["quick-room", "afterhours"]:
        schema("story", json.loads((root / f"examples/{name}.json").read_bytes()))
    nodes = {n["id"]: n for n in ir["movie"]["scenes"][0]["nodes"]}
    assert {"roomDoor", "roomView", "roomWalls", "roomTable"} <= nodes.keys()
    assert nodes["roomTable"]["center"][0] < nodes["subject0"]["moves"][-1]["to"][0] < nodes["subject0"]["center"][0]
    cafe, library = [{n["id"]: n for n in scene["nodes"]} for scene in ir["movie"]["scenes"][1:]]
    seated = cafe["subject0"]["moves"][-1]["to"]
    assert abs(seated[0] - cafe["roomSeat"]["center"][0]) < 1e-6
    assert seated[1] > cafe["subject0"]["center"][1]
    assert library["subject0"]["moves"][-1]["end"] == library["roomDoor"]["span"]["end"]
    assert library["roomDoor__open6"]["span"]["start"] == 177600
    order = list(library)
    assert order.index("roomView") < order.index("weather0") < order.index("roomWalls")
if roundtable:
    schema("story", json.loads(sample.with_suffix(".json").read_bytes()))
    for name in ["quick-seat", "roundtable"]:
        schema("story", json.loads((root / f"examples/{name}.json").read_bytes()))
    nodes = {n["id"]: n for n in ir["movie"]["scenes"][0]["nodes"]}
    assert {"cameraView", "Ari__body", "Bea__body", "Max__body", "seat1", "seat2", "seat3"} <= nodes.keys()
    night = {n["id"]: n for n in ir["movie"]["scenes"][1]["nodes"]}
    for actor in ["Ari", "Bea", "Max", "parcel"]:
        assert nodes[actor]["moves"][-1]["to"] == night[actor]["center"]
    assert nodes["Bea__face__gaze"]["moves"][-1]["to"][0] < 0
    assert night["Bea__face__gaze"]["moves"][-1]["to"][0] > 0
    star = night["parcel"]["moves"]
    assert star[15]["to"][0] < star[31]["to"][0] == 640 < star[47]["to"][0]
if crew:
    schema("story", json.loads(sample.with_suffix(".json").read_bytes()))
    for name in ["quick-group", "crew"]:
        schema("story", json.loads((root / f"examples/{name}.json").read_bytes()))
    nodes = {n["id"]: n for n in ir["movie"]["scenes"][0]["nodes"]}
    assert {"cameraView", "Ivy__body", "Kai__body", "Zoe__body"} <= nodes.keys()
    night = {n["id"]: n for n in ir["movie"]["scenes"][1]["nodes"]}
    assert nodes["Zoe"]["center"][0] > 1280
    assert 0 < night["Ivy"]["center"][0] < night["Kai"]["center"][0] < night["Zoe"]["center"][0] < 1280
    for actor in ["Ivy", "Kai", "Zoe"]:
        assert nodes[actor]["moves"][-1]["to"] == night[actor]["center"]
        assert not 0 <= night[actor]["moves"][-1]["to"][0] <= 1280
    assert night["Ivy"]["moves"][-1]["to"][0] < night["Kai"]["moves"][-1]["to"][0]
    assert nodes["cameraPan"]["moves"][-1]["to"][0] < -640
    assert night["cameraPan"]["moves"][-1]["to"] == [-640, -360]
if summit:
    schema("story", json.loads(sample.with_suffix(".json").read_bytes()))
    for name in ["quick-profile", "summit"]:
        schema("story", json.loads((root / f"examples/{name}.json").read_bytes()))
    nodes = {n["id"]: n for n in ir["movie"]["scenes"][0]["nodes"]}
    assert {"cameraView", "Sol__body", "Rae__body"} <= nodes.keys()
    shots = [{n["id"]: n["shape"] for n in scene["nodes"]}
             for scene in ir["movie"]["scenes"]]
    assert ["Rae__hat" in shot for shot in shots] == [False, True, True]
    for actor in ["Rae", "Sol"]:
        heads = [shot[f"{actor}__headView0"] for shot in shots]
        bodies = [shot[f"{actor}__bodyView0"] for shot in shots]
        assert heads[0] == heads[1] == heads[2]
        assert bodies[0] != bodies[1] == bodies[2]
if chime:
    schema("story", json.loads(sample.with_suffix(".json").read_bytes()))
    for name in ["quick-voice", "chime"]:
        schema("story", json.loads((root / f"examples/{name}.json").read_bytes()))
    nodes = {n["id"]: n for n in ir["movie"]["scenes"][0]["nodes"]}
    assert {"cameraView", "Pip__body", "parcel"} <= nodes.keys()
    tracks = ir["movie"]["scenes"][0]["audio"]
    assert [(t["asset"], t["start"], t["end"]) for t in tracks] == [
        ("gift", 76800, 191280), ("thanks", 275760, 402720)]
    for i, font in enumerate(["@Devanagari", "@Bengali"], 1):
        first, second = nodes[f"caption{i}"], nodes[f"caption{i}__run2"]
        assert first["shape"]["Text"]["font"] == "@Latin"
        assert second["shape"]["Text"]["font"] == font
        assert first["center"][1] < second["center"][1]
        for key in ["start", "end"]:
            assert first["span"][key] == second["span"][key] == tracks[i-1][key]
if keepsake:
    schema("story", json.loads(sample.with_suffix(".json").read_bytes()))
    for name in ["quick-cast", "keepsake"]:
        schema("story", json.loads((root / f"examples/{name}.json").read_bytes()))
    nodes = {n["id"]: n for n in ir["movie"]["scenes"][0]["nodes"]}
    assert {"cameraView", "Bo__body", "parcel"} <= nodes.keys()
if glow:
    for name in ["quick-cut", "glow"]:
        schema("story", json.loads((root / f"examples/{name}.json").read_bytes()))
    nodes = {n["id"]: n for n in ir["movie"]["scenes"][0]["nodes"]}
    assert {"cameraView", "cameraPan", "spark"} <= nodes.keys()
if relay:
    for name in ["quick-chain", "relay"]:
        schema("story", json.loads((root / f"examples/{name}.json").read_bytes()))
    nodes = {n["id"]: n for n in ir["movie"]["scenes"][0]["nodes"]}
    assert {"Ana__leftShin", "Leo__rightFoot", "Ana__body"} <= nodes.keys()
if together:
    for name in ["quick-pair", "together"]:
        schema("story", json.loads((root / f"examples/{name}.json").read_bytes()))
    nodes = {n["id"]: n for n in ir["movie"]["scenes"][0]["nodes"]}
    assert {"Mira__leftShin", "Jay__rightFoot", "Mira__body"} <= nodes.keys()
if arrival:
    for name in ["quick-go", "arrival"]:
        schema("story", json.loads((root / f"examples/{name}.json").read_bytes()))
    nodes = {n["id"]: n for n in ir["movie"]["scenes"][0]["nodes"]}
    assert {"guest__leftShin", "guest__rightFoot", "guest__body"} <= nodes.keys()
if hurdles:
    for name in ["quick-moves", "hurdles"]:
        schema("story", json.loads((root / f"examples/{name}.json").read_bytes()))
    nodes = {n["id"]: n for n in ir["movie"]["scenes"][0]["nodes"]}
    assert {"runner__leftShin", "runner__rightFoot", "runner__body"} <= nodes.keys()
if compass:
    for name in ["quick-turn", "compass"]:
        schema("story", json.loads((root / f"examples/{name}.json").read_bytes()))
    nodes = {n["id"]: n for n in ir["movie"]["scenes"][0]["nodes"]}
    assert {"west__headView0", "center__faceRightGate", "east__headView0"} <= nodes.keys()
if glance:
    for name in ["quick-face", "glance"]:
        schema("story", json.loads((root / f"examples/{name}.json").read_bytes()))
    nodes = {n["id"]: n for n in ir["movie"]["scenes"][0]["nodes"]}
    assert {"rae__face__gaze", "rae__face__brows1", "sol__face__blink"} <= nodes.keys()
if parade:
    for name in ["quick-wardrobe", "parade"]:
        schema("story", json.loads((root / f"examples/{name}.json").read_bytes()))
    nodes = {n["id"]: n for n in ir["movie"]["scenes"][0]["nodes"]}
    assert {"mira__hat", "uma__glasses", "dev__body"} <= nodes.keys()
if avenue:
    for name in ["quick-prop", "avenue"]:
        schema("story", json.loads((root / f"examples/{name}.json").read_bytes()))
    nodes = {n["id"]: n for n in ir["movie"]["scenes"][0]["nodes"]}
    assert {"express", "coupe", "seat"} <= nodes.keys()
if vigil:
    for name in ["quick-cinema", "vigil"]:
        schema("story", json.loads((root / f"examples/{name}.json").read_bytes()))
    nodes = {n["id"]: n for n in ir["movie"]["scenes"][0]["nodes"]}
    assert nodes["nearLamp__focus2"]["parent"] == "nearLamp"
    assert nodes["farLamp__focus2"]["parent"] == "farLamp"
    assert "lensFog" in nodes and "lensRays" in nodes
    assert "flock_3__focus1" in nodes
if ascent:
    for name in ["quick-lens", "ascent"]:
        schema("story", json.loads((root / f"examples/{name}.json").read_bytes()))
    nodes = {n["id"]: n for n in ir["movie"]["scenes"][0]["nodes"]}
    assert nodes["lead"]["parent"] == "lensPlane0"
    assert nodes["lead__shade"]["parent"] == "lead"
    assert "scale" in nodes["lensPlane0"]["tracks"]
    assert "lensLight" in nodes
    assert len([key for key in manifest["assets"] if key.startswith("Lens_")]) == 5
if ferry:
    for name in ["quick-director", "ferry"]:
        schema("story", json.loads((root / f"examples/{name}.json").read_bytes()))
    scenes = ir["movie"]["scenes"]
    assert [s["id"] for s in scenes] == ["shot1_wide", "shot2_reverse", "shot3_shift", "shot4_shift", "shot5_pair"]
    nodes = {n["id"]: n for n in scenes[3]["nodes"]}
    assert "actor_0__face__look2" in nodes and "actor_1__face__sound1" in nodes
    assert "caption1" in nodes and "scale" in nodes["cameraView"]["tracks"]
if gust:
    for name in ["quick-tween", "gust"]:
        schema("story", json.loads((root / f"examples/{name}.json").read_bytes()))
    nodes = {n["id"]: n for n in ir["movie"]["scenes"][0]["nodes"]}
    for part, parent in [("pony","head"), ("tuft","pony"), ("cape","body"), ("hem","cape")]:
        assert nodes["aya__"+part]["parent"] == "aya__"+parent
        assert "rotation" in nodes["aya__"+part]["tracks"]
    assert "wish__frame88" in nodes and "echo__frame88" in nodes
if lagoon:
    for name in ["quick-puppet", "lagoon"]:
        schema("story", json.loads((root / f"examples/{name}.json").read_bytes()))
    nodes = {n["id"]: n for n in ir["movie"]["scenes"][0]["nodes"]}
    for part in ["pearl__fin", "pearl__tail"]:
        assert nodes[part]["parent"] == "pearl__body"
        assert "rotation" in nodes[part]["tracks"]
    assert len([a for a in manifest["assets"] if a.startswith("Bend_")]) == 8
    assert "fern__frame32" in nodes
if ramble:
    for name in ["quick-rig", "ramble"]:
        schema("story", json.loads((root / f"examples/{name}.json").read_bytes()))
    nodes = {n["id"]: n for n in ir["movie"]["scenes"][0]["nodes"]}
    assert nodes["bird__wing"]["parent"] == "bird__body"
    assert nodes["camper__bag"]["parent"] == "camper__body"
    for moving in ["bird__wing", "camper__frontWheel", "pup__tail", "mill__rotor"]:
        assert "rotation" in nodes[moving]["tracks"]
if beacon:
    for name in ["quick-art", "beacon", "output/beacon"]:
        schema("story", json.loads((root / f"examples/{name}.json").read_bytes()))
    paint = [a for key, a in manifest["assets"].items() if key.startswith("Paint_")]
    assert len(paint) == 1
    cap = chunks[paint[0]["chunks"][0]]
    assert b"#FC6948" in cap and b"{{" not in cap
    assert sum(key.startswith("Harbor_") for key in manifest["assets"]) == 5
    for scene in ir["movie"]["scenes"]:
        nodes = {n["id"]: n for n in scene["nodes"]}
        assert nodes["subject1__headwear"]["parent"] == "subject1__head"
if signal:
    for name in ["quick-story", "signal", "output/signal"]:
        schema("story", json.loads((root / f"examples/{name}.json").read_bytes()))
    board = json.loads(sample.with_suffix(".json").read_bytes())
    assert len(board["scenes"]) == len(timeline) == 6
    assert board["scenes"][0]["layers"][1]["walkPath"][1] == board["scenes"][1]["layers"][1]["center"]
    assert board["scenes"][3]["dialogue"][0]["text"] == "We made it."
if ripple:
    for name in ["quick-dance", "ripple"]:
        schema("story", json.loads((root / f"examples/{name}.json").read_bytes()))
    for scene in ir["movie"]["scenes"]:
        nodes = {n["id"]: n for n in scene["nodes"]}
        assert nodes["Jay__glasses"]["parent"] == "Jay__face"
        assert nodes["Jay__fringe"]["parent"] == "Jay__scarf"
        assert nodes["Rue__badge"]["parent"] == "Rue__body"
if focus:
    schema("story", json.loads((root / "examples/focus.json").read_bytes()))
    assert len(timeline) == len(ir["movie"]["scenes"]) == 120
    assert timeline[-1]["end"] == manifest["duration_ticks"] == str(7200 * 48000)
if replay:
    for name in ["quick-media", "replay"]:
        schema("story", json.loads((root / f"examples/{name}.json").read_bytes()))
    assert "mjpeg30" in manifest["required_features"]
    videos = [a for a in manifest["assets"].values() if a["mime"] == "video/x-aiv-mjpeg"]
    assert len(videos) == 2
    assert all(a["duration_ticks"] == "307200" for a in videos)
    nodes = {n["id"]: n for n in ir["movie"]["scenes"][0]["nodes"]}
    assert nodes["inset"]["shape"] != nodes["streetView"]["shape"]
    assert nodes["arrows__frame1"]["span"]["start"] == 12000
if journey:
    for name in ["quick-directions", "journey", "output/journey"]:
        schema("story", json.loads((root / f"examples/{name}.json").read_bytes()))
    shots = ir["movie"]["scenes"]
    assert len(shots) == 3
    assert shots[0]["end"] == 172800 and shots[2]["end"] == 489600
    assert all(any(n["id"] == "subject0__body" for n in scene["nodes"]) for scene in shots)
if tarn:
    for name in ["quick-vector", "tarn"]:
        schema("story", json.loads((root / f"examples/{name}.json").read_bytes()))
    shot = ir["movie"]["scenes"][0]
    assert shot["grade"]["saturation"] == 1.08
    nodes = {n["id"]: n for n in shot["nodes"]}
    assert nodes["ridge__frame0"]["shape"] != nodes["ridge__frame95"]["shape"]
    assert nodes["ridge__frame95"]["span"]["end"] == 192000
    assert nodes["airGlow1"]["moves"]
    assert any(n.get("mask") == "disc" for n in nodes.values())
if delivery:
    for name in ["quick-action", "delivery"]:
        schema("story", json.loads((root / f"examples/{name}.json").read_bytes()))
    shots = ir["movie"]["scenes"]
    assert [s["id"] for s in shots] == [
        "shot1_change", "shot2_drive", "shot3_pick", "shot4_give", "shot5_reaction", "shot6_place"]
    actors = [{n["id"]: n for n in s["nodes"]} for s in shots]
    assert actors[0]["actor_0__body"]["shape"] == actors[3]["actor_0__body"]["shape"]
    assert actors[1]["front"]["tracks"]["rotation"]["keys"]
    assert actors[3]["prop_parcel"]["moves"]
if reunion:
    for name in ["quick-script", "reunion"]:
        schema("story", json.loads((root / f"examples/{name}.json").read_bytes()))
    shots = ir["movie"]["scenes"]
    assert [s["id"] for s in shots] == [
        "shot1_enter", "shot2_close", "shot3_reverse", "shot4_reaction", "shot5_exit"]
    assert {"caption1", "shoulder", "actor_1__body"} <= {n["id"] for n in shots[2]["nodes"]}
if encore:
    for name in ["quick-human", "encore"]:
        schema("story", json.loads((root / f"examples/{name}.json").read_bytes()))
    walk, bow = [{n["id"]: n for n in s["nodes"]} for s in ir["movie"]["scenes"]]
    assert walk["mira__leftShin"]["tracks"]["rotation"]["keys"]
    assert bow["remy__rightHand2"]["span"]["start"] == 36480
    assert walk["mira__body"]["shape"] == bow["mira__body"]["shape"]
    assert bow["mira__body"]["shape"] != bow["remy__body"]["shape"]
if tide:
    for name in ["quick-physics", "tide"]:
        schema("story", json.loads((root / f"examples/{name}.json").read_bytes()))
    nodes = {n["id"]: n for n in ir["movie"]["scenes"][0]["nodes"]}
    assert 2 < len(nodes["ball"]["moves"]) <= 128
    assert nodes["rod0"]["tracks"]["rotation"]["keys"]
    assert nodes["pip__torsoMotion"]["moves"] and nodes["flag__layer20"]["moves"]
    assert "waterPool" in nodes and "splash1_0" in nodes
if snowline:
    for name in ["quick-world", "snowline"]:
        schema("story", json.loads((root / f"examples/{name}.json").read_bytes()))
    first, second = [{n["id"]: n for n in s["nodes"]} for s in ir["movie"]["scenes"]]
    for name in ["pip", "stella", "crowd0", "weather0"]:
        assert first[name]["moves"][-1]["to"] == second[name]["center"]
    assert first["scenery1"]["center"] == second["scenery1"]["center"]
if radio:
    for name in ["quick-audio", "radio"]:
        schema("story", json.loads((root / f"examples/{name}.json").read_bytes()))
    assert "mix_audio" in manifest["required_features"]
    scene = ir["movie"]["scenes"][0]
    tracks = scene["audio"]
    assert len(tracks) == 7 and tracks[0]["mix"]["duck"] == 0.75
    assert tracks[0]["mix"]["loop"] and tracks[3]["mix"]["voice"]
    assert tracks[2]["start"] == 24000 and tracks[3]["start"] == 48000
    assert any(n["id"] == "subtitle2" for n in scene["nodes"])
if atlas:
    for name in ["quick-title", "atlas"]:
        schema("story", json.loads((root / f"examples/{name}.json").read_bytes()))
    assert "composite2d" in manifest["required_features"]
    first, second = ir["movie"]["scenes"]
    assert first["grade"]["filter"] == "sunset" and second["grade"]["filter"] == "noir"
    nodes = {n["id"]: n for n in first["nodes"]}
    assert nodes["headline"]["typography"]["reveal"] == "rise"
    assert any(n.get("mask") == "window" for n in first["nodes"])
if lanterns:
    for name in ["quick-effects", "lanterns"]:
        schema("story", json.loads((root / f"examples/{name}.json").read_bytes()))
    assert "effects2d" in manifest["required_features"]
    first, second = ir["movie"]["scenes"]
    assert second["transition"] == {"kind":"iris", "duration":39360}
    nodes = {n["id"]: n for n in first["nodes"]}
    assert nodes["hero__layer2"]["shadow"]["blur"] == 14
    assert nodes["hero__layer1"]["form"] == "light"
    assert any(n.startswith("cameraPlane") for n in nodes)
if gift:
    schema("story", json.loads((root / "examples/quick-dialogue.json").read_bytes()))
    schema("story", json.loads((root / "examples/gift.json").read_bytes()))
    scene = ir["movie"]["scenes"][0]
    assert [c["asset"] for c in scene["audio"]] == ["gift", "thanks"]
    for alias in ("gift", "thanks"):
        voice = manifest["assets"][alias]
        assert b"".join(chunks[c] for c in voice["chunks"]) == (root / f"examples/{alias}.wav").read_bytes()
    assert "AivBot_round" in manifest["assets"]
if stella:
    schema("story", json.loads((root / "examples/stella.json").read_bytes()))
    scene = ir["movie"]["scenes"][0]
    assert scene["audio"][0]["asset"] == "stella"
    assert any(n["id"] == "hero__face__mouth" for n in scene["nodes"])
    voice = manifest["assets"]["stella"]
    assert b"".join(chunks[c] for c in voice["chunks"]) == (root / "examples/stella.wav").read_bytes()
if hello:
    schema("story", json.loads((root / "examples/hello.json").read_bytes()))
    assert "hierarchy2d" in manifest["required_features"]
    nodes = {n["id"]: n for n in ir["movie"]["scenes"][0]["nodes"]}
    assert nodes["pip__rightHand"]["parent"] == "pip__rightForearm"
    assert nodes["pip"]["parent"] == "cameraPan"
    assert manifest["assets"]["AivBot_blink"]["mime"] == "image/svg+xml"
if story:
    schema("story", json.loads((root / "examples/story.json").read_bytes()))
    assert "vector-styles" in manifest["required_features"]
    assert len(ir["movie"]["scenes"][0]["nodes"]) == 29
if flight:
    raw = json.loads((root / "examples/flight.json").read_bytes())
    schema("story", raw)
    for art in raw["art"]:
        descriptor = manifest["assets"][art["id"]]
        assert descriptor["mime"] == "image/svg+xml"
        assert chunks[descriptor["chunks"][0]] == art["svg"].encode()
if not sync and not orbit and not video and not story and not flight and not hello and not stella and not gift and not lanterns and not atlas and not radio and not snowline and not tide and not encore and not reunion and not delivery and not tarn and not journey and not replay and not focus and not ripple and not signal and not beacon and not ramble and not lagoon and not gust and not ferry and not ascent and not vigil and not avenue and not parade and not glance and not compass and not hurdles and not arrival and not together and not relay and not glow and not keepsake and not chime and not summit and not crew and not roundtable and not afterhours and not rendezvous and not crossing and not parcel and not keyring and not nightshift and not firefly and not cascade and not spotlight and not kindness and not starlight and not starparty and not promenade and not crosswind and not slipstream:
    schema("color-patch", json.loads((source.parent / "red.json").read_bytes()))
assert manifest["build"] == ir["build"]
assert manifest["build"]["source_sha256"] == sha256(chunks["2"]).hexdigest()
for asset in manifest["assets"].values():
    blob = b"".join(chunks[c] for c in asset["chunks"])
    assert sha256(blob).hexdigest() == asset["sha256"] and len(blob) == int(asset["bytes"])
if video:
    assert manifest["required_features"][-2:] == ["mjpeg30", "timeline2"]
    scene = ir["movie"]["scenes"][1]
    assert scene["transition"] == {"kind":"dissolve", "duration":24000}
    assert scene["audio"][0]["offset"] == scene["nodes"][0]["span"]["offset"] == 17600
    data = chunks[manifest["assets"]["sync"]["chunks"][0]]
    assert data[:8] == b"AIVMJPG1"
    count, = struct.unpack_from("<I", data, 8)
    offsets = struct.unpack_from(f"<{count+1}I", data, 12)
    assert count == 90 and offsets[0] == 16 + 4*count and offsets[-1] == len(data)
    for a,b in zip(offsets, offsets[1:]):
        assert a < b and data[a:a+2] == b"\xff\xd8" and data[b-2:b] == b"\xff\xd9"
elif orbit:
    assert timeline == [{"id":"orbit","start":"0","end":"288000"}]
    assert manifest["required_features"] == ["omega-2d-alpha1","svg-basic","transform2d"]
    iris = manifest["assets"]["iris"]
    assert chunks[iris["chunks"][0]] == (source.parent / "assets/iris.svg").read_bytes()
elif sync:
    assert timeline == [{"id":"test", "start":"0", "end":"144000"}]
    assert manifest["required_features"][-1] == "pcm_audio"
    click = manifest["assets"]["click"]
    assert chunks[click["chunks"][0]] == (source.parent / "assets/click.wav").read_bytes()
    assert ir["movie"]["scenes"][0]["audio"][0]["start"] == 72000
elif not story and not flight and not hello and not stella and not gift and not lanterns and not atlas and not radio and not snowline and not tide and not encore and not reunion and not delivery and not tarn and not journey and not replay and not focus and not ripple and not signal and not beacon and not ramble and not lagoon and not gust and not ferry and not ascent and not vigil and not avenue and not parade and not glance and not compass and not hurdles and not arrival and not together and not relay and not glow and not keepsake and not chime and not summit and not crew and not roundtable and not afterhours and not rendezvous and not crossing and not parcel and not keyring and not nightshift and not firefly and not cascade and not spotlight and not kindness and not starlight and not starparty and not promenade and not crosswind and not slipstream:
    assert timeline == [{"id":"sunrise", "start":"0", "end":"480000"}]
print(sample.name, "verified:", len(entries), "chunks,", len(data), "bytes")
