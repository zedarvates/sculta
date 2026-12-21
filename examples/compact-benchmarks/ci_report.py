"""Render fixed Markdown from locally validated GitHub Actions replay artifacts."""
import hashlib
import json
import math
import os
import statistics
from pathlib import Path

START = "<!-- sculta-replay:start -->"
END = "<!-- sculta-replay:end -->"
RUNNERS = {"windows": "Windows", "ubuntu": "Linux", "macos": "macOS"}


def measure(folder, reference):
    report = json.loads((folder / "replay.json").read_bytes())
    if report["pairs"] != 6 or report["clearance_m"] != [0.2528, 0.2526, 0.2522, 0.2526]:
        raise ValueError("Unexpected pair count or clearance")
    times = []
    for metric in ("astror", "update", "rebuild"):
        values = report["samples_ms"][metric]
        if len(values) != 6 or not all(type(v) in (float, int) and math.isfinite(v)
                                      and 0 < v < 600000 for v in values):
            raise ValueError("Invalid timing samples")
        times.append(f"{statistics.median(values):.2f}")
    files = {"Astror": ["astror"], "Bridge": [f"bridge-{i}" for i in range(4)]}
    matches = 0
    for scene, names in files.items():
        hashes = [hashlib.sha256((folder / (name + ".glb")).read_bytes()).hexdigest()
                  for name in names]
        if hashes != report["glb_sha256"][scene]:
            raise ValueError("Artifact digest mismatch")
        if scene == "Bridge" and (hashes[1] != hashes[3] or len(set(hashes)) != 3):
            raise ValueError("Bridge return pose mismatch")
        matches += sum(a == b for a, b in zip(hashes, reference[scene]["glb_sha256"]))
    return times, matches


def render(folder, reference, url, revision, matrix):
    lines = [
        f"[Actions run]({url}) · Tested commit `{revision[:7]}` · Six pairs per platform",
        "",
        "| Runner | Replay | Astror (ms) | Bridge update (ms) | Bridge rebuild (ms) | Exact GLBs |",
        "|---|---|---:|---:|---:|---:|",
    ]
    complete = matrix == "success"
    for runner, label in RUNNERS.items():
        try:
            times, count = measure(folder / ("replay-" + runner), reference)
        except (OSError, KeyError, TypeError, ValueError, OverflowError) as error:
            print(f"{label} report unavailable ({type(error).__name__})")
            lines.append(f"| {label} | No valid report | — | — | — | — |")
            complete = False
        else:
            status = "Passed" if count == 5 else "Binary mismatch"
            complete = complete and count == 5
            lines.append(f"| {label} | {status} | {' | '.join(times)} | {count}/5 |")
    if not complete:
        lines.extend(["", "**Reproducibility check failed.** Inspect the reports and GLBs in the linked run."])
    return "\n".join(lines), complete


def replace(text, table):
    if text.count(START) != 1 or text.count(END) != 1 or text.index(START) >= text.index(END):
        raise ValueError("Expected one ordered benchmark block")
    return text.split(START)[0] + START + "\n" + table + "\n" + END + text.split(END)[1]


def main():
    env = os.environ
    url = f"{env['GITHUB_SERVER_URL']}/{env['GITHUB_REPOSITORY']}/actions/runs/{env['GITHUB_RUN_ID']}"
    reference = json.loads(Path(__file__).with_name("portable.json").read_bytes())
    table, complete = render(Path("reports"), reference["tasks"], url,
                             env["GITHUB_SHA"], env["MATRIX_RESULT"])
    if env.get("MACOS_INTEL") == "true":
        table += "\n\nThe macOS replay used the Intel runner (`macos-15-intel`)."
    with open(env["GITHUB_STEP_SUMMARY"], "a", encoding="utf-8") as summary:
        summary.write("## Astror and adaptive bridge\n\n" + table + "\n")
    readme = Path("README.md")
    readme.write_text(replace(readme.read_text(encoding="utf-8"), table), encoding="utf-8")
    with open(env["GITHUB_OUTPUT"], "a", encoding="utf-8") as output:
        output.write(f"complete={str(complete).lower()}\n")


if __name__ == "__main__":
    main()
