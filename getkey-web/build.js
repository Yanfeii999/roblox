const fs = require("node:fs");
const path = require("node:path");
const JavaScriptObfuscator = require("javascript-obfuscator");

const root = __dirname;
const output = path.join(root, "dist");
fs.rmSync(output, { recursive: true, force: true });
fs.mkdirSync(output, { recursive: true });

const html = fs.readFileSync(path.join(root, "index.html"), "utf8");
const source = fs.readFileSync(path.join(root, "src", "app.js"), "utf8");
const obfuscated = JavaScriptObfuscator.obfuscate(source, {
  compact: true,
  controlFlowFlattening: true,
  controlFlowFlatteningThreshold: 0.35,
  debugProtection: true,
  disableConsoleOutput: true,
  identifierNamesGenerator: "hexadecimal",
  renameGlobals: false,
  selfDefending: true,
  sourceMap: false,
  stringArray: true,
  stringArrayRotate: true,
  stringArrayShuffle: true
}).getObfuscatedCode();

fs.writeFileSync(path.join(output, "index.html"), html);
fs.writeFileSync(path.join(output, "app.js"), obfuscated);
