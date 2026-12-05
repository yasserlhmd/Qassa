#!/usr/bin/env node
// Fills packaging/release-notes/template.md for a version tag and prints the
// result (or writes it with --out FILE). No dependencies.
//
//   node scripts/release-notes.mjs v0.2.0
//   node scripts/release-notes.mjs v0.2.0 --out notes.md
//
// The "What's new" part is the CHANGELOG.md section whose heading names the
// version ("## [0.2.0]", "## [v0.2.0] - 2027-01-10", "## 0.2.0" ...). If there
// is none yet, the [Unreleased] section is used and a warning is printed.
//
// Environment (all optional; release.yml passes repository variables):
//   QASSA_STORE_URL         Microsoft Store page; the Store row is left out until set.
//   RELEASE_SKIP_CHANNELS   channels to leave out, e.g. "snap,aur" while not live yet.
//                           Names: winget store exe brew dmg appimage deb rpm snap aur flatpak

import { readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { ROOT, assetNames, downloadUrl, fill } from "./release-assets.mjs";

function changelogSection(changelog, version) {
  const lines = changelog.split("\n");
  const esc = version.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
  const wanted = new RegExp(`^##\\s+\\[?v?${esc}\\]?(\\s|$)`);
  const unreleased = /^##\s+\[?Unreleased\]?/i;
  const grab = (re) => {
    const start = lines.findIndex((l) => re.test(l));
    if (start < 0) return null;
    let end = lines.findIndex((l, i) => i > start && /^##\s/.test(l));
    if (end < 0) end = lines.length;
    return lines.slice(start + 1, end).join("\n").trim();
  };
  const found = grab(wanted);
  if (found) return found;
  const fallback = grab(unreleased);
  if (fallback) {
    console.error(`warning: CHANGELOG.md has no "## [${version}]" section; using [Unreleased]. Rename it before tagging.`);
    return fallback;
  }
  console.error(`warning: CHANGELOG.md has no section for ${version}`);
  return "See CHANGELOG.md.";
}

export function releaseNotes(tag, env = process.env) {
  const version = tag.replace(/^v/, "");
  tag = `v${version}`;
  const names = assetNames(version);
  const skip = new Set(
    (env.RELEASE_SKIP_CHANNELS || "")
      .split(",")
      .map((s) => s.trim())
      .filter(Boolean),
  );
  if (!env.QASSA_STORE_URL) skip.add("store");

  const values = {
    VERSION: version,
    TAG: tag,
    STORE_URL: env.QASSA_STORE_URL || "",
    CHANGELOG: changelogSection(readFileSync(join(ROOT, "CHANGELOG.md"), "utf8"), version),
  };
  for (const [key, file] of Object.entries(names)) {
    const k = key.replace(/[A-Z]/g, (c) => `_${c}`).toUpperCase(); // macUpdate -> MAC_UPDATE
    values[`URL_${k}`] = downloadUrl(tag, file);
    values[`FILE_${k}`] = file;
  }

  let text = readFileSync(join(ROOT, "packaging/release-notes/template.md"), "utf8");
  text = text.replace(/^<!--[\s\S]*?-->\n/, ""); // the explanation at the top
  text = text
    .split("\n")
    .filter((line) => {
      const m = line.match(/<!--\s*ch:([a-z]+)\s*-->\s*$/);
      return !(m && skip.has(m[1]));
    })
    .map((line) => line.replace(/\s*<!--\s*ch:[a-z]+\s*-->\s*$/, " |"))
    .join("\n");
  return fill(text, values);
}

if (process.argv[1] && process.argv[1].endsWith("release-notes.mjs")) {
  const args = process.argv.slice(2);
  const tag = args.find((a) => !a.startsWith("--") && args[args.indexOf(a) - 1] !== "--out");
  if (!tag || !/^v?\d+\.\d+\.\d+/.test(tag)) {
    console.error("usage: node scripts/release-notes.mjs v1.2.3 [--out FILE]");
    process.exit(2);
  }
  const notes = releaseNotes(tag);
  const out = args.includes("--out") ? args[args.indexOf("--out") + 1] : null;
  if (out) writeFileSync(out, notes);
  else process.stdout.write(notes);
}
