#!/usr/bin/env node
// Blender processes flags in order. A Python error only sets the exit status
// when --python-exit-code was already in effect at --python-expr.
const { writeFileSync } = require("node:fs");
const args = process.argv.slice(2);
const expr = args.indexOf("--python-expr");
if (expr < 0) process.exit(2);
if (process.env.SCULTA_TEST_BLENDER_ERROR === "1") {
  const flag = args.indexOf("--python-exit-code");
  console.error("Simulated Blender Python exception");
  process.exit(flag >= 0 && flag < expr ? Number(args[flag + 1]) : 0);
}
const match = args[expr + 1].match(/save_as_mainfile\(filepath=(".*")\)/);
writeFileSync(JSON.parse(match[1]), "BLEND");
