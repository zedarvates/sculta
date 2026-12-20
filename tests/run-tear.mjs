import { spawnSync } from "node:child_process";
import { readdirSync } from "node:fs";
import { resolveTearBinaryPath } from "@anomaly/tear";

// cmd.exe passes wildcards literally. Match only tests/*.tear.ts, as on POSIX.
const files = readdirSync(new URL(".", import.meta.url), { withFileTypes: true })
  .filter(entry => entry.isFile() && entry.name.endsWith(".tear.ts"))
  .map(entry => "tests/" + entry.name)
  .sort();
if (!files.length) throw new Error("No tests/*.tear.ts files found");

const result = spawnSync(resolveTearBinaryPath(), ["test", ...files, ...process.argv.slice(2)], {
  cwd: new URL("../", import.meta.url),
  stdio: "inherit",
});
if (result.error) throw result.error;
process.exitCode = result.status ?? 1;
