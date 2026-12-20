# Replay the Astror and adaptive bridge benchmarks

This directory contains two self-contained Sculta-Pipe scenes, the agent tasks and numeric answers, and a Python standard-library runner. Build the CLI and the MCP server from this fork. The replay needs no Blender installation, agent credentials or external hub.

## Quick start

Use a recent stable Rust toolchain and Python 3.9 or later. Run these commands from the repository root. Cargo needs access to its dependencies on the first build.

```sh
git clone https://github.com/zedarvates/sculta.git
cd sculta
cargo build --locked --release -p sculta-cli -p sculta-mcp
python examples/compact-benchmarks/replay.py --out sculta-replay
python docs/compact-benchmarks/report.py
```

Use a new output directory for each run. Pass `--bin-dir PATH` if you use a custom Cargo target directory. The default is `target/release`. Use `--pairs 1` for a smoke test or `--pairs 6 --exact` to require all five reference GLB hashes. All platforms use the same [portable reference](portable.json).

The runner writes `astror.glb`, `bridge-0.glb` through `bridge-3.glb` and `replay.json`. The JSON includes executable hashes, reference matches, raw timing samples, medians and clearances. Repeated local exports must be deterministic and reactive updates must match full rebuilds even without `--exact`. A successful run with a reference mismatch warrants inspection before claiming byte parity.

## Astror

Open [astror.sculta](astror.sculta) or build the animated owl directly.

```sh
target/release/sculta eval --strict --scene --out astror.glb examples/compact-benchmarks/astror.sculta
```

In a glTF viewer, play Bank to see the fifth action. The script combines Hover, Flight and Strike, then solves a three-bone IK chain for each wing. Glide demonstrates planar IK. Look for 81 closed parts, two skins, 20 morph targets, five animation clips and 102 tracks. The replay checks the number of tracks per clip, skin count, morph targets and strict geometry reports.

## Adaptive bridge

Load [bridge.sculta](bridge.sculta) once with strict scene evaluation in a new MCP session. Send each of the following statements in a separate eval call in that same session.

```text
update(mast_height=2.4)
update(mast_height=3.6)
update(mast_height=2.4)
graph()
```

The runner exports the initial state and each update. It repeats the sequence with a reset and full evaluation at each change. The two supports stay fixed, seven public statements run per update and the two 2.4 m exports must match. The centered mast is a static clearance gauge. It does not simulate a moving vessel or structural loads.

| Mast height | Minimum clearance |
|---|---|
| 1.8 m | 0.2528 m |
| 2.4 m | 0.2526 m |
| 3.6 m | 0.2522 m |
| 2.4 m | 0.2526 m |

## Agent and timing protocol

[Tasks and answers](tasks.json) contains the original French task messages and reference values for three roles per route. The offline runner reconstructs the missing frame indices, mirror transforms and blend weights, checks agreement with the complete answers, and compares the resulting commands to the scripts.

For a new cloud experiment, give each role only its own prompt. Withhold the answer. Start dev, architecture and rd together, record each response and close each session on completion. Run three separate trios in this order.

1. Use the direct prompts with the full client context.
2. Use the hub prompts in fresh calls without tools, history or a skills catalogue.
3. Use the direct prompts with that same reduced context.

Keep the provider, model and per-role reasoning settings fixed across routes. The original run used high for dev and medium for architecture and rd. Record total input, the cached subset, output including reasoning, elapsed time and overlap. Compare numeric responses with the fixtures before comparing costs. Context, provider caching and generated answers can change the measured usage.

The replay measures direct CLI evaluation plus export for Astror, and MCP sessions with four exports and a graph query for the bridge. It alternates full and incremental order over six pairs. The external hub, its validation cache and hosted agents are outside this runner. [The historical report](../../docs/compact-benchmarks/README.md) includes those measurements and the pricing assumptions. The report script checks the original arithmetic without contacting a model.

## Reproduction en français

Depuis la racine du dépôt, lancez les commandes de démarrage ci-dessus. Sous Windows, vous pouvez remplacer `python` par `py -3`. Le script génère les cinq GLB, vérifie le retour à 2,4 m après le passage à 3,6 m et enregistre les mesures dans `replay.json`. Ajoutez `--exact` pour imposer les cinq [empreintes portables](portable.json). Les quatre fichiers du pont gardent leurs empreintes Windows historiques. Celle d’Astror a changé avec la stabilisation des calculs géométriques. Les mesures cloud restent historiques. Pour les renouveler, utilisez les consignes de chaque rôle dans `tasks.json` sans transmettre les réponses.

[Animation and rigging](../../docs/reference/animation-and-rigging-language.md) · [Reactive recipes](../../docs/reference/language-scope.md#reactive-recipes)
## GitHub Actions

[Native benchmarks](https://github.com/zedarvates/sculta/actions/workflows/compact-benchmarks.yml) runs on relevant pushes to main and on manual dispatch. The Windows, Linux and macOS jobs each build locked release binaries and run six pairs without a cloud model. The report job publishes only from main, checks the five artifact hashes against the run metadata, and skips the README commit if main has advanced. README-only commits do not trigger this workflow.

The Actions summary and README distinguish missing or invalid reports from successful replays. Every job runs with `--exact`. A single differing byte fails the job. The report independently hashes each downloaded artifact and requires five matches on each runner. Inspect the downloadable replay-windows, replay-ubuntu and replay-macos artifacts for the five scenes, hashes, raw timings and clearances. Artifact retention is 14 days.

The hosted jobs measure the native engine. The historical agent costs in the separate table remain unchanged. To test the renderer offline, run `python examples/compact-benchmarks/test_ci_report.py`.

## Binary reproducibility

The [initial run](https://github.com/zedarvates/sculta/actions/runs/50684566307) exposed small differences in normals, bounds, color conversion and triangulation. The relevant rotations, circular samples, angle weights, animation calculations and sRGB transfer functions now use pinned Rust libm routines with architecture-specific features disabled. The exporter still emits full geometry and animation data. SHA-256 covers the entire file without any tolerance or post-processing.

The portable baseline was generated locally before the hosted runs. The four bridge files retain their [historical Windows digests](../../docs/compact-benchmarks/results.json). Astror changed from `a8b09e6e…` to `5002f226…`. Positions, weights, morph targets and animation tracks stayed byte-identical. Ten normal buffers, five index buffers and two size metadata values changed. The historical comparison remains visible in `matches_historical_windows` in each replay report.

This guarantee covers these two fixtures and the tested runners. When making intentional geometry changes, inspect the raw differences and validate the model before proposing any reference change. CI never writes the pinned hashes.
