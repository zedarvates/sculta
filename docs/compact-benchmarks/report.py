"""Recompute both comparisons and the README chart. Python 3.9+, standard library."""
import json
import statistics
import sys
from decimal import Decimal
from pathlib import Path
from xml.sax.saxutils import escape

HERE = Path(__file__).parent
DATA = json.loads((HERE / "results.json").read_text(encoding="utf-8"), parse_float=Decimal)
PRICES = DATA["usd_per_million"]


def cost(row):
    uncached = row["input"] - row["cached"]
    if min(uncached, row["cached"], row["output"]) < 0:
        raise ValueError("Invalid token counts")
    return (uncached * PRICES["input"] + row["cached"] * PRICES["cached"]
            + row["output"] * PRICES["output"]) / Decimal(1_000_000)


def reduction(a, b):
    return 100 * (1 - b / a)


def label(x, y, text, size=20, color="#e9f4fd", weight=400):
    return (f'<text x="{x}" y="{y}" fill="{color}" font-size="{size}" '
            f'font-weight="{weight}">{escape(text)}</text>')


def report():
    svg = [
        '<svg xmlns="http://www.w3.org/2000/svg" width="1000" height="434" '
        'viewBox="0 0 1000 434" font-family="Arial, Helvetica, sans-serif">',
        '<title>Estimated cost of three parallel agents using compact context</title>',
        '<rect width="1000" height="434" rx="18" fill="#101d32"/>',
        label(36, 44, "SCULTA    /    THREE AGENTS IN PARALLEL", 16, "#83e3d1", 700),
        label(36, 88, "Estimated cloud cost per task", 34, weight=700),
        label(36, 120, "Same compact client   ·   USD per trio   ·   One run per route", 19, "#b8cce1"),
    ]
    tasks = DATA["tasks"]
    peak = max(cost(task["runs"][k]) for task in tasks.values() for k in ("control", "hub"))
    for i, (name, task) in enumerate(tasks.items()):
        runs = task["runs"]
        costs = {k: cost(v) for k, v in runs.items()}
        tokens = {k: v["input"] + v["output"] for k, v in runs.items()}
        for k in ("native", "control", "hub"):
            print(f"{name} {k}: {tokens[k]:,} tokens, USD {costs[k]:.7f}")
        for k in ("native", "control"):
            print(f"  Hub vs {k}: {reduction(tokens[k], tokens['hub']):.2f}% fewer tokens, "
                  f"{reduction(costs[k], costs['hub']):.2f}% lower cost")
        rows = task["local_ms"]
        for k in rows[0]:
            print(f"  {k} median: {statistics.median(r[k] for r in rows)} ms")
        y = 188 + i * 122
        svg.append(label(36, y + 4, name, 25, weight=700))
        saving = reduction(costs["control"], costs["hub"])
        svg.append(label(36, y + 34, f"{saving:.2f}% less", 19, "#83e3d1"))
        for j, (key, title, color) in enumerate([
            ("control", "Direct", "#9db4d4"), ("hub", "Hub", "#59dcc4")
        ]):
            top = y - 25 + j * 42
            width = round(500 * costs[key] / peak)
            svg.extend([
                label(219, top + 20, title),
                f'<rect x="310" y="{top}" width="{width}" height="25" rx="5" fill="{color}"/>',
                label(831, top + 20, f"${costs[key]:.6f}", 21, color, 700),
            ])
    svg.extend([label(36, 405, "Direct sends complete values. The hub reconstructs derived values locally.",
                      18, "#b8cce1"), "</svg>"])
    return "\n".join(svg) + "\n"


if __name__ == "__main__":
    chart = HERE / "compact.svg"
    content = report()
    if "--write" in sys.argv:
        chart.write_text(content, encoding="utf-8")
    elif content != chart.read_text(encoding="utf-8"):
        raise SystemExit("Chart differs. Run report.py --write to regenerate.")
