#!/usr/bin/env node
// One place for the names of the files a Qassa release ships, and the small
// jobs .github/workflows/release.yml needs done with them. No dependencies.
//
//   node scripts/release-assets.mjs collect   <from-dir> <to-dir> <version>
//       Finds the Tauri bundles under <from-dir> and copies them to <to-dir>
//       under the names below (the names the release notes, site and channel
//       manifests link to). Fails if a must-have file is missing.
//   node scripts/release-assets.mjs checksums <dir>
//       Writes <dir>/SHA256SUMS.txt.
//   node scripts/release-assets.mjs updater   <dir> <version>
//       Writes <dir>/latest.json for the Tauri updater from the .sig files.
//   node scripts/release-assets.mjs manifests <dir> <version> <out-dir>
//       Fills the placeholders in packaging/ (winget, Homebrew, AUR, snap,
//       Flatpak metainfo) with the version and SHA-256 sums; writes to <out-dir>.

import { createHash } from "node:crypto";
import { copyFileSync, existsSync, mkdirSync, readdirSync, readFileSync, statSync, writeFileSync } from "node:fs";
import { basename, dirname, join, relative } from "node:path";
import { fileURLToPath } from "node:url";

export const REPO = "yasserlhmd/Qassa";
export const ROOT = join(dirname(fileURLToPath(import.meta.url)), "..");

/** Release file names for a version (no leading "v"). */
export function assetNames(version) {
  return {
    exe: `Qassa_${version}_x64-setup.exe`,
    msi: `Qassa_${version}_x64_en-US.msi`,
    dmg: `Qassa_${version}_aarch64.dmg`,
    macUpdate: `Qassa_${version}_aarch64.app.tar.gz`,
    appimage: `Qassa_${version}_amd64.AppImage`,
    deb: `Qassa_${version}_amd64.deb`,
    rpm: `Qassa-${version}-1.x86_64.rpm`,
  };
}

export function downloadUrl(tag, name) {
  return `https://github.com/${REPO}/releases/download/${tag}/${name}`;
}

/** Which bundle file becomes which release file: [key, test on the file name, required]. */
const MATCHERS = [
  ["exe", (f) => f.endsWith("-setup.exe"), true],
  ["msi", (f) => f.endsWith(".msi"), true],
  ["dmg", (f) => f.endsWith(".dmg"), true],
  ["macUpdate", (f) => f.endsWith(".app.tar.gz"), false],
  ["appimage", (f) => f.endsWith(".AppImage"), true],
  ["deb", (f) => f.endsWith(".deb"), true],
  ["rpm", (f) => f.endsWith(".rpm"), true],
];

function walk(dir) {
  return readdirSync(dir).flatMap((name) => {
    const p = join(dir, name);
    return statSync(p).isDirectory() ? walk(p) : [p];
  });
}

function sha256(file) {
  return createHash("sha256").update(readFileSync(file)).digest("hex");
}

function collect(from, to, version) {
  const names = assetNames(version);
  const files = walk(from);
  mkdirSync(to, { recursive: true });
  const missing = [];
  for (const [key, test, required] of MATCHERS) {
    const hits = files.filter((f) => test(basename(f)));
    if (hits.length === 0) {
      if (required) missing.push(names[key]);
      continue;
    }
    if (hits.length > 1) throw new Error(`more than one file for ${key}: ${hits.join(", ")}`);
    copyFileSync(hits[0], join(to, names[key]));
    console.log(`${relative(from, hits[0])} -> ${names[key]}`);
    // Updater signature made next to the bundle (see release.yml).
    if (existsSync(`${hits[0]}.sig`)) copyFileSync(`${hits[0]}.sig`, join(to, `${names[key]}.sig`));
  }
  if (missing.length) throw new Error(`missing release files: ${missing.join(", ")}`);
}

function checksums(dir) {
  const lines = readdirSync(dir)
    .filter((f) => !f.endsWith(".sig") && f !== "SHA256SUMS.txt" && f !== "latest.json" && statSync(join(dir, f)).isFile())
    .sort()
    .map((f) => `${sha256(join(dir, f))}  ${f}`);
  writeFileSync(join(dir, "SHA256SUMS.txt"), lines.join("\n") + "\n");
  console.log(lines.join("\n"));
}

function updater(dir, version) {
  const tag = `v${version}`;
  const names = assetNames(version);
  // Tauri updater platform keys -> the file the app downloads to update itself.
  const targets = { "windows-x86_64": names.exe, "darwin-aarch64": names.macUpdate, "linux-x86_64": names.appimage };
  const platforms = {};
  for (const [platform, file] of Object.entries(targets)) {
    const sig = join(dir, `${file}.sig`);
    if (!existsSync(sig)) {
      console.warn(`no signature for ${file}: ${platform} will not update itself from this release`);
      continue;
    }
    platforms[platform] = { signature: readFileSync(sig, "utf8").trim(), url: downloadUrl(tag, file) };
  }
  if (Object.keys(platforms).length === 0) {
    console.warn("no signatures at all: latest.json not written (set the TAURI_SIGNING_PRIVATE_KEY secret)");
    return;
  }
  // Shown in the app's update prompt: kept short, the release page has the rest.
  const notes = `What's new: https://github.com/${REPO}/releases/tag/${tag}`;
  const json = { version, notes, pub_date: new Date().toISOString(), platforms };
  writeFileSync(join(dir, "latest.json"), JSON.stringify(json, null, 2) + "\n");
  console.log(`latest.json: ${Object.keys(platforms).join(", ")}`);
}

/** Templates under packaging/ that carry {{PLACEHOLDERS}}, and where they go in <out-dir>. */
const TEMPLATES = [
  ["packaging/winget/yasserlhmd.Qassa.yaml", "winget/yasserlhmd.Qassa.yaml"],
  ["packaging/winget/yasserlhmd.Qassa.installer.yaml", "winget/yasserlhmd.Qassa.installer.yaml"],
  ["packaging/winget/yasserlhmd.Qassa.locale.en-US.yaml", "winget/yasserlhmd.Qassa.locale.en-US.yaml"],
  ["packaging/homebrew/qassa.rb", "homebrew/Casks/qassa.rb"],
  ["packaging/aur/PKGBUILD", "aur/PKGBUILD"],
  ["packaging/aur/.SRCINFO", "aur/.SRCINFO"],
  ["packaging/aur-appimage/PKGBUILD", "aur-appimage/PKGBUILD"],
  ["packaging/aur-appimage/.SRCINFO", "aur-appimage/.SRCINFO"],
  ["packaging/snap/snapcraft.yaml", "snap/snapcraft.yaml"],
  ["packaging/flatpak/io.github.yasserlhmd.Qassa.metainfo.xml", "flatpak/io.github.yasserlhmd.Qassa.metainfo.xml"],
  // packaging/msix/AppxManifest.xml is filled by packaging/msix/build-msix.ps1.
];

export function fill(text, values) {
  return text.replace(/\{\{([A-Z0-9_]+)\}\}/g, (m, key) => (key in values ? values[key] : m));
}

function manifests(dir, version, out) {
  const names = assetNames(version);
  const sum = (key) => (existsSync(join(dir, names[key])) ? sha256(join(dir, names[key])) : "MISSING");
  const values = {
    VERSION: version,
    // MSIX wants four numbers; a pre-release tail (-beta.1) is dropped.
    VERSION_4: `${version.split("-")[0]}.0`,
    TAG: `v${version}`,
    DATE: new Date().toISOString().slice(0, 10),
    SHA256_EXE: sum("exe"),
    SHA256_MSI: sum("msi"),
    SHA256_DMG: sum("dmg"),
    SHA256_DEB: sum("deb"),
    SHA256_APPIMAGE: sum("appimage"),
    SHA256_RPM: sum("rpm"),
  };
  for (const [src, dst] of TEMPLATES) {
    const target = join(out, dst);
    mkdirSync(dirname(target), { recursive: true });
    const text = fill(readFileSync(join(ROOT, src), "utf8"), values);
    const left = text.match(/\{\{[A-Z0-9_]+\}\}/g);
    if (left) console.warn(`${dst}: placeholders left for you to fill: ${[...new Set(left)].join(" ")}`);
    writeFileSync(target, text);
    console.log(`wrote ${dst}`);
  }
}

if (process.argv[1] && fileURLToPath(import.meta.url) === process.argv[1]) {
  const [cmd, ...args] = process.argv.slice(2);
  const strip = (v) => (v || "").replace(/^v/, "");
  try {
    if (cmd === "collect" && args.length === 3) collect(args[0], args[1], strip(args[2]));
    else if (cmd === "checksums" && args.length === 1) checksums(args[0]);
    else if (cmd === "updater" && args.length === 2) updater(args[0], strip(args[1]));
    else if (cmd === "manifests" && args.length === 3) manifests(args[0], strip(args[1]), args[2]);
    else {
      console.error(readFileSync(fileURLToPath(import.meta.url), "utf8").split("\n").slice(1, 16).join("\n"));
      process.exit(2);
    }
  } catch (e) {
    console.error(`error: ${e.message}`);
    process.exit(1);
  }
}
