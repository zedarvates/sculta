// Opt-in integration test. Set BLENDER_BIN if Blender is not on PATH.
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

const cli = fileURLToPath(new URL("../bin/sculta.mjs", import.meta.url));
const tmp = mkdtempSync(join(tmpdir(), "sculta blend "));
const blender = process.env.BLENDER_BIN?.trim() || "blender";
const cases = [
  // start, end, fps, first and last key (including keys before playback)
  [0, 24, 24, 0, 24],
  [10, 70, 29.97, 20, 50],
  [10, 40, 30, 5, 35],
  [301, 370, 60, null, null],
];
const inspect = `
import bpy, json, math, sys
for path, start, end, fps, first, last in json.loads(sys.argv[-1]):
    bpy.ops.wm.open_mainfile(filepath=path, load_ui=False, use_scripts=False)
    scene = bpy.context.scene
    actual = (scene.frame_start, scene.frame_end, scene.frame_current)
    assert actual == (start, end, start), (path, actual)
    assert math.isclose(scene.render.fps / scene.render.fps_base, fps, rel_tol=1e-6)
    if first is None:
        assert not bpy.data.actions
        continue
    action = bpy.data.actions["Lift"]
    assert all(abs(a - b) < 1e-4 for a, b in zip(action.frame_range, (first, last)))
    for frame, z in [(first, 0), ((first + last) // 2, 1), (last, 2)]:
        scene.frame_set(frame)
        actual = scene.objects["pin"].matrix_world.translation.z
        assert abs(actual - z) < 1e-4, (path, frame, actual)
print("Playback verified")
`;

try {
  const files = cases.map(([start, end, fps, first, last], i) => {
    const path = join(tmp, `case ${i}.blend`);
    const input = [
      `scene(fps=${fps}, frame_range=(${start},${end}))`,
      "pin = box(1,1,1)",
      ...(first === null ? [] : [
        'action("Lift")',
        `fcurve("Lift","pin","location",keys=[(${first},0,0,0),(${last},0,0,2)],interp="linear")`,
      ]),
    ].join("\n");
    const log = execFileSync(process.execPath, [cli, "eval", "--strict", "--scene", "--out", path], {
      input, encoding: "utf8",
    });
    assert.match(log, /WT=ok NM=0 B=0/);
    return [path, start, end, fps, first, last];
  });
  const log = execFileSync(blender, [
    "--background", "--factory-startup", "--disable-autoexec", "--python-exit-code", "1",
    "--python-expr", inspect, "--", JSON.stringify(files),
  ], { encoding: "utf8" });
  assert.match(log, /Playback verified/);
  console.log(`PASS: ${files.length} Blender playback ranges and poses after reopening`);
} finally {
  rmSync(tmp, { recursive: true, force: true });
}
