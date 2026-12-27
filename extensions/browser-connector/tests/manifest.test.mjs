import assert from "node:assert/strict";
import { access, readFile } from "node:fs/promises";
import { dirname, resolve } from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";

const __dirname = dirname(fileURLToPath(import.meta.url));
const rootDir = resolve(__dirname, "..");

const PNG_SIG = Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]);

async function assertExists(filePath) {
  await access(filePath);
}

async function assertValidPng(filePath, expectedSize) {
  const buf = await readFile(filePath);
  assert.ok(buf.length >= 24, `${filePath} is too small to be a PNG`);
  assert.deepEqual(buf.subarray(0, 8), PNG_SIG, `${filePath} lacks PNG signature`);
  const ihdrType = buf.subarray(12, 16).toString("ascii");
  assert.equal(ihdrType, "IHDR", `${filePath} missing IHDR chunk`);
  const width = buf.readUInt32BE(16);
  const height = buf.readUInt32BE(20);
  assert.equal(width, expectedSize, `${filePath} width mismatch`);
  assert.equal(height, expectedSize, `${filePath} height mismatch`);
}

async function validateManifestPackage(dir, mode) {
  const manifestPath = resolve(dir, "manifest.json");
  const manifest = JSON.parse(await readFile(manifestPath, "utf8"));

  assert.equal(manifest.manifest_version, 3, `${mode}: must be MV3`);
  assert.ok(manifest.name && manifest.version && manifest.description);
  assert.ok(manifest.permissions.includes("activeTab"));
  assert.ok(manifest.permissions.includes("storage"));
  assert.ok(manifest.permissions.includes("scripting"));
  assert.ok(manifest.host_permissions.includes("http://127.0.0.1:23119/*"));

  await assertExists(resolve(dir, manifest.action.default_popup));
  for (const cs of manifest.content_scripts) {
    for (const js of cs.js) {
      await assertExists(resolve(dir, js));
    }
  }

  for (const [size, rel] of Object.entries(manifest.icons)) {
    const iconPath = resolve(dir, rel);
    await assertValidPng(iconPath, Number(size));
  }

  if (mode === "firefox") {
    assert.ok(Array.isArray(manifest.background.scripts) && manifest.background.scripts.length > 0);
    assert.equal(manifest.background.service_worker, undefined);
    for (const s of manifest.background.scripts) {
      await assertExists(resolve(dir, s));
    }
    assert.equal(manifest.browser_specific_settings?.gecko?.id, "connector@sitasia.org");
  } else {
    assert.ok(typeof manifest.background.service_worker === "string");
    await assertExists(resolve(dir, manifest.background.service_worker));
  }

  if (mode === "chrome") {
    assert.equal(manifest.browser_specific_settings, undefined);
  }
}

test("root unpacked manifest and referenced assets are valid MV3", async () => {
  await validateManifestPackage(rootDir, "root");
});

test("dist/chrome bundle manifest and referenced assets are valid Chrome/Edge MV3", async () => {
  await validateManifestPackage(resolve(rootDir, "dist", "chrome"), "chrome");
});

test("dist/firefox bundle manifest and referenced assets are valid Firefox MV3", async () => {
  await validateManifestPackage(resolve(rootDir, "dist", "firefox"), "firefox");
});
