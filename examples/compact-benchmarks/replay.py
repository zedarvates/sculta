"""Rebuild two Sculta scenes from recorded numeric answers. Python 3.9+, no network."""
import argparse
import hashlib
import json
import os
import re
import statistics
import struct
import subprocess
import tempfile
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
ROLES = ("dev", "architecture", "rd")


def check(ok, message):
    if not ok:
        raise ValueError(message)


def sha(blob):
    return hashlib.sha256(blob).hexdigest()


def answers(task, route):
    return [task[route][k]["answer"] for k in ROLES]


def verify_inputs(tasks):
    """Expand the hub fragments and check the complete commands used in both scripts."""
    owl = tasks["Astror"]
    targets, (tip, pole), layers = answers(owl, "hub")
    curves, axes, weights = answers(owl, "direct")
    expected = [[12*i, round(1-b-c, 9), b, c] for i, (b, c) in enumerate(layers)]
    check(weights == expected and len(weights) == 5, "NLA weights")
    for side, sign in (("R", 1), ("L", -1)):
        def mirror(v):
            x, y, z = v
            return [sign*x, sign*y, z]
        check(axes[side] == dict(tip=mirror(tip), pole=mirror(pole)), "IK vectors")
        check(len(targets) == 5 and curves[side] ==
              [[12*i, *mirror(v)] for i, v in enumerate(targets)], "IK targets")

    def vector(v):
        return "(" + ",".join(format(x, ".9f").rstrip("0").rstrip(".") for x in v) + ")"

    def keys(rows):
        return "[" + ",".join(map(vector, rows)) + "]"

    tail = [f'nla("Bank",layers=["Hover","Flight","Strike"],keys={keys(weights)},loop=true)']
    for side in ("R", "L"):
        end, guide = (vector(axes[side][k]) for k in ("tip", "pole"))
        tail.append(f'ik("Bank",chain=["Wing_{side}","Tip_{side}","Wrist_{side}"],'
                    f'tip={end},pole={guide},keys={keys(curves[side])})')
    owl_script = (HERE / "astror.sculta").read_text(encoding="utf-8")
    check(owl_script.splitlines()[-3:] == tail, "Bank commands differ from answers")

    bridge = tasks["Bridge"]
    deck, supports, heights = answers(bridge, "hub")
    fields = ("span", "landing", "thick", "margin", "allowance", "spacing")
    params = dict(zip(fields, deck + supports))
    a, b, c = answers(bridge, "direct")
    check(params == {**a, **b} and len(deck) == len(supports) == 3, "Bridge parameters")
    check(heights == [c[k] for k in ("low", "medium", "high", "back")], "Mast heights")
    source = (HERE / "bridge.sculta").read_text(encoding="utf-8")
    header = "reactive(" + ",".join(f"{k}={v}" for k, v in
                                    dict(mast_height=heights[0], **params).items()) + ")"
    check(header in source.splitlines(), "Bridge header differs from answers")
    return source, heights, params["margin"]


def astror(cli, cwd):
    script = HERE / "astror.sculta"
    args = [cli, "eval", "--strict", "--scene", "--no-fs"]
    start = time.perf_counter()
    for extra in ([], ["--out", "astror.glb"]):
        p = subprocess.run([*args, *extra, script], cwd=cwd, capture_output=True, timeout=90)
        log = p.stdout + p.stderr
        check(p.returncode == 0 and log.count(b"WT=ok NM=0 B=0") == 81,
              "Astror strict evaluation failed: " + log[:500].decode(errors="replace"))
    elapsed = (time.perf_counter() - start) * 1000
    data = (cwd / "astror.glb").read_bytes()
    size = struct.unpack_from("<I", data, 12)[0]
    doc = json.loads(data[20:20+size])
    check({a["name"]: len(a["channels"]) for a in doc["animations"]} ==
          dict(Hover=20, Flight=20, Strike=20, Glide=20, Bank=22), "Animation tracks")
    check(len(doc["skins"]) == 2 and len(doc["meshes"]) == 81, "Rig or meshes")
    check(sum(len(p.get("targets", [])) for m in doc["meshes"]
              for p in m["primitives"]) == 20, "Morph targets")
    return data, elapsed


def bridge(server, cwd, recipe, rebuild):
    source, heights, margin = recipe
    messages = [dict(id=1, method="initialize", params=dict(
        protocolVersion="2024-11-05", capabilities={}, clientInfo=dict(name="bridge", version="1"))),
        dict(method="notifications/initialized")]

    def call(name, **args):
        idx = len(messages)
        messages.append(dict(id=idx, method="tools/call", params=dict(name=name, arguments=args)))
        return idx

    ids = []
    for i, h in enumerate(heights):
        if i and rebuild:
            call("tx", action="reset")
        code = (source.replace(f"mast_height={heights[0]}", f"mast_height={h}")
                if not i or rebuild else f"update(mast_height={h})")
        ids.append(call("eval", code=code, strict=True, scene=True))
        call("export", path=f"{i}.glb", scene=True)
    call("eval", code="graph()", strict=True)
    wire = "".join(json.dumps(dict(jsonrpc="2.0", **msg)) + "\n" for msg in messages)
    start = time.perf_counter()
    proc = subprocess.run([server], cwd=cwd, input=wire.encode(), capture_output=True,
                          timeout=90, check=True)
    elapsed = (time.perf_counter() - start) * 1000
    replies = {r["id"]: r for r in map(json.loads, proc.stdout.splitlines()) if "id" in r}
    for msg in messages:
        if "id" in msg:
            r = replies[msg["id"]]
            check("error" not in r and not r["result"].get("isError"), str(r)[:500])
    distances = []
    for i, idx in enumerate(ids):
        log = replies[idx]["result"]["content"][0]["text"]
        match = re.search(r"CLEAR min_dist=([0-9.]+)", log)
        check(match and float(match[1]) >= margin, "Insufficient clearance")
        distances.append(float(match[1]))
        if i and not rebuild:
            check("recomputed=7 " in log and "unchanged(2): east, west" in log, "Dirty set")
    blobs = [(cwd / f"{i}.glb").read_bytes() for i in range(len(ids))]
    check(blobs[1] == blobs[3] and len(set(blobs)) == 3, "Bridge return pose")
    return blobs, distances, elapsed


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bin-dir", type=Path, default=ROOT / "target/release")
    parser.add_argument("--out", type=Path, required=True, help="New directory for outputs")
    parser.add_argument("--pairs", type=int, default=6)
    parser.add_argument("--exact", action="store_true", help="Require the pinned portable SHA-256 values")
    args = parser.parse_args()
    check(1 <= args.pairs <= 100, "Use 1 to 100 pairs")
    suffix = ".exe" if os.name == "nt" else ""
    cli, server = [args.bin_dir.resolve() / (k + suffix) for k in ("sculta", "sculta-mcp")]
    check(cli.is_file() and server.is_file(), "Build sculta and sculta-mcp first")
    recipe = verify_inputs(json.loads((HERE / "tasks.json").read_bytes()))
    reference = json.loads((HERE / "portable.json").read_bytes())
    original = json.loads((ROOT / "docs/compact-benchmarks/results.json").read_bytes())
    timings = dict(astror=[], update=[], rebuild=[])
    assets = {}
    for trial in range(args.pairs):
        with tempfile.TemporaryDirectory() as tmp:
            owl, ms = astror(cli, Path(tmp))
        timings["astror"].append(ms)
        pair = {}
        for rebuild in ([False, True] if trial % 2 == 0 else [True, False]):
            with tempfile.TemporaryDirectory() as tmp:
                blobs, distances, ms = bridge(server, Path(tmp), recipe, rebuild)
            timings["rebuild" if rebuild else "update"].append(ms)
            pair[rebuild] = blobs, distances
        check(pair[True] == pair[False], "Rebuild and reactive results differ")
        current = {"astror.glb": owl, **{f"bridge-{i}.glb": b for i, b in enumerate(blobs)}}
        check(not assets or assets == current, "Non-deterministic GLB")
        assets = current
    hashes = {"Astror": [sha(owl)], "Bridge": [sha(b) for b in blobs]}
    matches = {k: v == reference["tasks"][k]["glb_sha256"] for k, v in hashes.items()}
    historical = {k: v == original["tasks"][k]["glb_sha256"] for k, v in hashes.items()}
    report = dict(pairs=args.pairs, clearance_m=distances, glb_sha256=hashes,
                  matches_historical_windows=historical,
                  matches_reference=matches, cli_sha256=sha(cli.read_bytes()),
                  mcp_sha256=sha(server.read_bytes()), samples_ms=timings,
                  median_ms={k: round(statistics.median(v), 3) for k, v in timings.items()})
    args.out.mkdir(parents=True, exist_ok=False)
    for name, blob in assets.items():
        (args.out / name).write_bytes(blob)
    (args.out / "replay.json").write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    print("GLB reference matches:", matches)
    print("Median milliseconds:", report["median_ms"])
    print("Clearance in metres:", distances)
    if args.exact and not all(matches.values()):
        raise SystemExit("Local equivalence passed but reference bytes differ")


if __name__ == "__main__":
    main()