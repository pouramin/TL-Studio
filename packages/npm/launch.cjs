#!/usr/bin/env node
// Downloads the program of this package's version once, checks it against the
// sum published with it, and runs it.
"use strict";
const fs = require("node:fs");
const path = require("node:path");
const os = require("node:os");
const crypto = require("node:crypto");
const { spawnSync } = require("node:child_process");
const { version } = require("./package.json");

const names = { "linux-x64": "tls-linux-x64", "darwin-arm64": "tls-macos-arm64", "win32-x64": "tls-windows-x64.exe" };

async function get(url) {
  const response = await fetch(url);
  if (!response.ok) throw new Error(`${url} answered ${response.status}`);
  return Buffer.from(await response.arrayBuffer());
}

async function main() {
  const name = names[`${process.platform}-${process.arch}`];
  if (!name) throw new Error(`there is no build for ${process.platform} on ${process.arch}`);
  const folder = path.join(os.homedir(), ".cache", "tl-studio", "bin", version);
  const program = path.join(folder, name);
  if (!fs.existsSync(program)) {
    const base = `https://github.com/pouramin/TL-Studio/releases/download/rust-v${version}/`;
    const [bytes, sum] = await Promise.all([get(base + name), get(base + name + ".sha256")]);
    const found = crypto.createHash("sha256").update(bytes).digest("hex");
    if (found !== sum.toString().trim().split(/\s+/)[0]) throw new Error("the download does not match its checksum");
    fs.mkdirSync(folder, { recursive: true });
    fs.writeFileSync(program + ".part", bytes, { mode: 0o755 });
    fs.renameSync(program + ".part", program);
  }
  const given = process.argv.slice(2);
  const run = spawnSync(program, given.length ? given : ["web"], { stdio: "inherit" });
  if (run.error) throw run.error;
  process.exit(run.status ?? 1);
}

main().catch((error) => {
  console.error("tl-studio: " + error.message);
  process.exit(1);
});
