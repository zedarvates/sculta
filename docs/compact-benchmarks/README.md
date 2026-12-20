# Sculta with three parallel agents

[Français](README.fr.md) · [Aggregate measurements](results.json) · [Calculation script](report.py)

On 20 December 2026, three agents prepared numeric inputs for each of two Sculta tasks. With the same compact client, the hub reduced estimated cloud cost by **27.91% for Astror** and **19.98% for the bridge**. Each direct export matched the corresponding hub GLB byte for byte.

![Estimated cost per trio in USD, direct compact versus hub. Astror 0.017168 versus 0.012376. Bridge 0.007048 versus 0.005640.](compact.svg)

## What changed between runs?

1. **Full direct** used three fresh native agent sessions with the usual workspace context. Each returned complete named values.
2. **Compact direct** used the same direct tasks in three isolated calls without tools, conversation history or a skills catalogue.
3. **Compact hub** used the same compact transport and shorter output formats. The hub reconstructed derived values locally.

| Task | Route | Input | Cached input¹ | Output | Total tokens | Estimated USD | Trio time |
|---|---|---:|---:|---:|---:|---:|---:|
| Astror | Full direct | 88,445 | 26,496 | 268 | 88,713 | 0.5169104 | 8.181 s |
| Astror | Compact direct | 596 | 0 | 310 | 906 | 0.0171680 | 5.620 s |
| Astror | Compact hub | 582 | 0 | 193 | **775** | **0.0123760** | 5.183 s |
| Bridge | Full direct | 88,234 | 81,408 | 75 | 88,309 | 0.0901712 | 5.005 s |
| Bridge | Compact direct | 361 | 0 | 104 | 465 | 0.0070480 | 3.106 s |
| Bridge | Compact hub | 345 | 0 | 72 | **417** | **0.0056400** | 3.174 s |

¹ Cached input is included in input. The large difference in cache use explains why the full direct runs cost different amounts at similar token counts.

Against full direct, the combined change reduced tokens by 99.13% and estimated cost by 97.61% on Astror. The bridge reductions were 99.53% and 93.75%. **Most of the difference came from reducing initial context.** Against compact direct, the hub saved 131 tokens on Astror and 48 on the bridge.

## What the outputs contain

- **Astror** started with an existing four-clip mechanical owl. The agents supplied wing targets, pole vectors and blend weights for a fifth clip, Bank. The hub derived frame numbers, mirrored left-wing inputs and complementary weights. Local checks covered both three-bone IK chains at 49 frames. The result has 81 closed parts, 11 joints, 10 skinned meshes, 20 morph targets and 102 tracks.
- **Adaptive bridge** used the same parametric recipe in both routes. Agents converted dimensions, clearances and mast heights. The hub mapped arrays to named parameters. The four heights of 1.80, 2.40, 3.60 and 2.40 m yielded clearances of 25.28, 25.26, 25.22 and 25.26 cm at the center. This static check covers neither structural safety nor a travelling boat.

Khronos validation reported zero errors and warnings on the compared outputs. The benchmark reused earlier local supervisor decisions after checking matching outputs and measurements. No fresh model review was timed.

## Local time and trade-offs

Medians over six alternating pairs, excluding cloud requests and model review. The Astror measurements cover strict evaluation and export, with additional validation on the hub route. The bridge times cover a stateful MCP session with four exports and a graph query.

| Task | Direct | Hub | Hub with validated GLB cache |
|---|---:|---:|---:|
| Astror | 70.25 ms | 135.26 ms | 35.92 ms |
| Bridge | 190.80 ms | 197.06 ms | Unmeasured |

The first hub pass took longer for both tasks. An Astror cache hit skipped two Sculta invocations. This local file cache is independent of cloud input caching. Other local computation was active during the bridge test.

## Check the arithmetic

Run `python docs/compact-benchmarks/report.py` from the repository root with Python 3.9 or later. It recalculates both comparisons, prints timing medians and checks the chart. The JSON keys `native`, `control` and `hub` correspond to the three routes above.

The three roles used the same reported model, `gpt-6.3-astra`, and matching per-role reasoning settings. Each task had **one trio per route** in the order full direct, compact hub, compact direct. All three calls overlapped in every trio. The full bridge run preceded a transport repair. Three recovery probes and three rejected requests are outside these figures.

Estimated USD = `(8 × uncached input + 0.40 × cached input + 40 × output) / 1,000,000`. The rates are assumptions from the local benchmark. The estimate excludes the coordinator, hardware and energy. Actual invoices may differ.

These are two case studies on a local development build and an external orchestration hub. The [native replay](../../examples/compact-benchmarks/README.md) builds the GLBs and checks equivalent inputs locally. The external hub and private sessions are outside this repository. Historical token counts and costs can be recalculated from the published aggregates. The results describe bounded tasks on existing assets and do not establish savings for unrestricted generation or Blender comparisons.