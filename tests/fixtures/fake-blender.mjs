import { readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

// Only preload the interpreter shim in the Node process that calls the bridge.
export function fakeBlender(dir) {
  const fixture = fileURLToPath(new URL("./blender.cjs", import.meta.url));
  if (process.platform === "win32") {
    const launcher = fileURLToPath(new URL("./windows-blender-launcher.cjs", import.meta.url));
    return { bin: fixture, preload: ["--require", launcher] };
  }
  // Give the shebang LF line endings and execute permission even on a CRLF checkout.
  const bin = join(dir, "fake-blender.cjs");
  writeFileSync(bin, readFileSync(fixture, "utf8").replaceAll("\r\n", "\n"), { mode: 0o755 });
  return { bin, preload: [] };
}
