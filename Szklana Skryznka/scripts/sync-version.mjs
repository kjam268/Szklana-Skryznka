#!/usr/bin/env node
/**
 * Syncs the app version across package.json, package-lock.json,
 * src-tauri/tauri.conf.json, and src-tauri/Cargo.toml.
 *
 * Usage:
 *   node scripts/sync-version.mjs          # syncs from latest git tag (vX.Y.Z)
 *   node scripts/sync-version.mjs 0.9.5    # syncs to an explicit semver version
 */
import { execSync } from "node:child_process";
import { readFileSync, writeFileSync, existsSync } from "node:fs";
import { resolve, dirname } from "node:path";
import { fileURLToPath } from "node:url";

const __dirname = dirname(fileURLToPath(import.meta.url));
const appRoot = resolve(__dirname, "..");

function resolveTargetVersion() {
  const arg = process.argv[2]?.trim();
  if (arg) {
    return arg.replace(/^v/, "");
  }
  if (process.env.GITHUB_REF?.startsWith("refs/tags/v") && process.env.GITHUB_REF_NAME) {
    return process.env.GITHUB_REF_NAME.trim().replace(/^v/, "");
  }
  try {
    const tags = execSync('git tag --list "v*" --sort=-v:refname', {
      cwd: appRoot,
      stdio: ["ignore", "pipe", "ignore"],
    })
      .toString()
      .trim()
      .split(/\r?\n/)
      .map((s) => s.trim())
      .filter(Boolean);
    if (tags[0]) {
      return tags[0].replace(/^v/, "");
    }
  } catch {
    // No git tags available (e.g., shallow tarball) — keep existing version
  }
  return null;
}

const version = resolveTargetVersion();
if (!version) {
  process.exit(0);
}

if (!/^\d+\.\d+\.\d+([-.+][0-9A-Za-z.-]+)?$/.test(version)) {
  console.error(`[sync-version] Invalid semver version: ${version}`);
  process.exit(1);
}

let changed = 0;

function updateJsonVersion(relPath, updateLockRoot = false) {
  const fullPath = resolve(appRoot, relPath);
  if (!existsSync(fullPath)) return;
  const raw = readFileSync(fullPath, "utf8");
  const data = JSON.parse(raw);
  let dirty = false;
  if (data.version !== version) {
    data.version = version;
    dirty = true;
  }
  if (updateLockRoot && data.packages?.[""] && data.packages[""].version !== version) {
    data.packages[""].version = version;
    dirty = true;
  }
  if (dirty) {
    writeFileSync(fullPath, JSON.stringify(data, null, 2) + "\n", "utf8");
    changed++;
  }
}

updateJsonVersion("package.json");
updateJsonVersion("package-lock.json", true);
updateJsonVersion("src-tauri/tauri.conf.json");

const cargoPath = resolve(appRoot, "src-tauri/Cargo.toml");
if (existsSync(cargoPath)) {
  const raw = readFileSync(cargoPath, "utf8");
  const updated = raw.replace(/^version\s*=\s*"[^"]*"/m, `version = "${version}"`);
  if (updated !== raw) {
    writeFileSync(cargoPath, updated, "utf8");
    changed++;
  }
}

if (changed > 0) {
  console.log(`[sync-version] Synced ${changed} manifest(s) to v${version}`);
}
