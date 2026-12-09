// Sets the app version everywhere it is stored. Usage: pnpm version:set 0.2.0
// The source of truth is [workspace.package] in Cargo.toml (Tauri reads it for the installers,
// the app shows it in Settings); package.json files are kept in sync only to avoid confusion.

import { execFileSync } from "node:child_process";
import { readFileSync, writeFileSync } from "node:fs";

const version = process.argv[2]?.replace(/^v/, "");
if (!version || !/^\d+\.\d+\.\d+(-[0-9A-Za-z.-]+)?$/.test(version)) {
  console.error("Usage: pnpm version:set <MAJOR.MINOR.PATCH>, e.g. pnpm version:set 0.2.0");
  process.exit(1);
}

const cargoToml = "Cargo.toml";
const cargo = readFileSync(cargoToml, "utf8");
const updated = cargo.replace(
  /(\[workspace\.package\][^[]*?\nversion = ")[^"]+(")/,
  `$1${version}$2`,
);
if (updated === cargo && !cargo.includes(`version = "${version}"`)) {
  console.error("Could not find version in [workspace.package] of Cargo.toml");
  process.exit(1);
}
writeFileSync(cargoToml, updated);

for (const file of ["apps/desktop/package.json", "packages/shared/package.json"]) {
  const json = JSON.parse(readFileSync(file, "utf8"));
  json.version = version;
  writeFileSync(file, `${JSON.stringify(json, null, 2)}\n`);
}

// Cargo.lock stores versions of the workspace crates too.
execFileSync("cargo", ["update", "--workspace"], { stdio: "inherit" });

console.log(`\nVersion set to ${version}. Next:
  git commit -am "Версия ${version}"
  git tag v${version}
  git push && git push origin v${version}`);
