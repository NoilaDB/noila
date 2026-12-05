// The last step of a release run (ADR-0014): checks the draft's latest.json against its assets and writes the
// SHA256 checksum list. Run by .github/workflows/release.yml on the downloaded assets of the draft release.
// Usage: node scripts/release-assets.mjs <assets folder> --version <version> --tag <tag> --repository <owner/name>
// Writes SHA256SUMS.txt into the folder; exits 1 if latest.json is missing or incomplete.

import { createHash } from "node:crypto";
import { readFileSync, readdirSync, statSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { parseArgs } from "node:util";
import { CHECKSUMS_FILE, checkUpdaterManifest, formatChecksums } from "./lib/release-info.mjs";

/**
 * @param {string} message
 * @returns {never}
 */
function fail(message) {
  console.error(`FAIL release assets: ${message}`);
  process.exit(1);
}

const { values, positionals } = parseArgs({
  options: {
    version: { type: "string" },
    tag: { type: "string" },
    repository: { type: "string" },
  },
  allowPositionals: true,
  strict: true,
});
const [folder] = positionals;
const { version, tag, repository } = values;
if (
  positionals.length !== 1 ||
  version === undefined ||
  tag === undefined ||
  repository === undefined
) {
  fail(
    "usage: node scripts/release-assets.mjs <assets folder> --version <v> --tag <tag> --repository <owner/name>",
  );
}

const assets = readdirSync(folder)
  .filter((name) => statSync(join(folder, name)).isFile())
  .sort();
console.log(`${assets.length} assets in the draft release:`);
for (const name of assets) {
  console.log(`  ${name}`);
}

if (!assets.includes("latest.json")) {
  fail("the release has no latest.json");
}
const manifest = checkUpdaterManifest(
  JSON.parse(readFileSync(join(folder, "latest.json"), "utf8")),
  {
    version,
    tag,
    repository,
    assets,
  },
);
if (!manifest.ok) {
  fail(`latest.json: ${manifest.reasons.join("; ")}`);
}
console.log(`latest.json: version ${version}, platforms ${manifest.platforms.join(", ")}.`);

const checksums = formatChecksums(
  assets.map((name) => ({
    name,
    sha256: createHash("sha256")
      .update(readFileSync(join(folder, name)))
      .digest("hex"),
  })),
);
writeFileSync(join(folder, CHECKSUMS_FILE), checksums);
console.log(`${CHECKSUMS_FILE}:`);
console.log(checksums.trimEnd());
console.log("PASS release assets");
