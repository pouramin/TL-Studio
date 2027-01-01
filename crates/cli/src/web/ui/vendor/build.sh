#!/bin/sh
# Rebuilds vendor.js.gz, vendor.css and LICENSES.txt. The results are kept in
# the repository, so building the program needs no Node.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
work=$(mktemp -d)
cp "$here/package.json" "$here/package-lock.json" "$here/entry.js" "$work/"
(cd "$work" && npm ci --ignore-scripts --no-audit --no-fund >/dev/null &&
  npx --yes esbuild@"$(node -p 'require("./package.json").devDependencies.esbuild')" \
    entry.js --bundle --minify --format=iife --legal-comments=none --outfile=vendor.js)
gzip -9 -n -c "$work/vendor.js" > "$here/vendor.js.gz"
cp "$work/node_modules/@xterm/xterm/css/xterm.css" "$here/vendor.css"
node - "$work" > "$here/LICENSES.txt" <<'JS'
const fs = require("fs"), path = require("path");
const root = path.join(process.argv[2], "node_modules");
const names = fs.readdirSync(root).flatMap((n) =>
  n.startsWith("@") ? fs.readdirSync(path.join(root, n)).map((m) => n + "/" + m) : [n]).sort();
console.log("Code of others inside vendor.js and vendor.css.\n");
for (const name of names) {
  if (name.startsWith("@esbuild/") || name === "esbuild") continue;
  const dir = path.join(root, name);
  if (!fs.existsSync(path.join(dir, "package.json"))) continue;
  const licence = fs.readdirSync(dir).find((f) => /^licen[cs]e/i.test(f));
  console.log("==== " + name + " ====");
  console.log(licence ? fs.readFileSync(path.join(dir, licence), "utf8") : require(path.join(dir, "package.json")).license);
}
JS
rm -rf "$work"
