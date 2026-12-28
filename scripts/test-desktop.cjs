// Offline assembly and syntax check. The workbench integration test reuses this exact HTML.
"use strict";
const assert = require("node:assert/strict");
const {execFileSync} = require("node:child_process");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

const desktop = path.resolve(__dirname, "../desktop");
const html = execFileSync("pwsh", [
  "-NoProfile", "-NonInteractive", "-File", path.join(__dirname, "desktop-document.ps1")
], {encoding: "utf8", windowsHide: true, maxBuffer: 4 * 1024 * 1024});

const files = fs.readdirSync(desktop).filter(name => /\.(js|css)$/.test(name));
const blocks = [...html.matchAll(/<(script|style)>([\s\S]*?)<\/\1>/g)];
assert.equal(blocks.length, files.length, "Declare each desktop JS/CSS file once in index.html");
for (const name of files) {
  const content = fs.readFileSync(path.join(desktop, name), "utf8").replace(/^\uFEFF/, "");
  const tag = name.endsWith(".js") ? "script" : "style";
  assert.ok(blocks.some(([, kind, code]) => kind === tag && code === content), "Missing resource: " + name);
  if (tag === "script") new vm.Script(content, {filename: name});
}
// Classic script tags share lexical bindings. Check for collisions across files too.
const scripts = blocks.filter(([, tag]) => tag === "script").map(([, , code]) => code);
new vm.Script(scripts.join("\n;\n"));
assert.ok(html.includes("data:image/png;base64," + fs.readFileSync(path.resolve(desktop, "../docs/mOne.png")).toString("base64")));
if (require.main === module) console.log("PASS desktop document,", files.length, "local resources and logo");
module.exports = html;
