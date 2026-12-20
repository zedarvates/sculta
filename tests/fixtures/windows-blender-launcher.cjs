// Windows execFile cannot follow a shebang. Supply the interpreter only for
// our fixture, leaving the child process, arguments and exit status intact.
const childProcess = require("node:child_process");
const { syncBuiltinESMExports } = require("node:module");
const { promisify } = require("node:util");
const { execFile } = childProcess;
const withNode = (run) => (file, args, ...rest) =>
  file === process.env.BLENDER_BIN
    ? run(process.execPath, [file, ...args], ...rest)
    : run(file, args, ...rest);
childProcess.execFile = withNode(execFile);
childProcess.execFile[promisify.custom] = withNode(promisify(execFile));
syncBuiltinESMExports();
