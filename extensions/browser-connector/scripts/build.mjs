import { copyFile, mkdir, readFile, rm, writeFile } from "node:fs/promises";
import { dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import * as esbuild from "esbuild";

const __dirname = dirname(fileURLToPath(import.meta.url));
const rootDir = resolve(__dirname, "..");
const distChrome = resolve(rootDir, "dist", "chrome");
const distFirefox = resolve(rootDir, "dist", "firefox");

const ICONS = ["icon-16.png", "icon-48.png", "icon-128.png"];
const POPUP_STATIC = ["popup.html", "popup.css"];

async function ensureDir(path) {
  await mkdir(path, { recursive: true });
}

function assertValidManifest(manifest, target) {
  if (manifest.manifest_version !== 3) {
    throw new Error(`${target}: manifest_version must be 3`);
  }
  if (!manifest.name || !manifest.version) {
    throw new Error(`${target}: name and version are required`);
  }
  if (!manifest.action?.default_popup) {
    throw new Error(`${target}: action.default_popup is required`);
  }
  if (target === "firefox") {
    if (!Array.isArray(manifest.background?.scripts) || manifest.background.scripts.length === 0) {
      throw new Error("firefox: background.scripts is required for Firefox MV3");
    }
    if (!manifest.browser_specific_settings?.gecko?.id) {
      throw new Error("firefox: browser_specific_settings.gecko.id is required");
    }
  } else {
    if (!manifest.background?.service_worker) {
      throw new Error(`${target}: background.service_worker is required`);
    }
  }
}

async function copyStaticAssets(outDir) {
  await ensureDir(resolve(outDir, "popup"));
  await ensureDir(resolve(outDir, "icons"));
  for (const file of POPUP_STATIC) {
    await copyFile(resolve(rootDir, "popup", file), resolve(outDir, "popup", file));
  }
  for (const icon of ICONS) {
    await copyFile(resolve(rootDir, "icons", icon), resolve(outDir, "icons", icon));
  }
}

async function bundleEntry(entry, outfile, format) {
  await ensureDir(dirname(outfile));
  await esbuild.build({
    entryPoints: [resolve(rootDir, entry)],
    bundle: true,
    format,
    target: ["chrome114", "edge114", "firefox121"],
    platform: "browser",
    outfile,
    sourcemap: false,
    minify: false,
    legalComments: "none",
    logLevel: "warning",
  });
}

async function main() {
  const baseManifest = JSON.parse(await readFile(resolve(rootDir, "manifest.json"), "utf8"));
  assertValidManifest(baseManifest, "root");

  await rm(resolve(rootDir, "dist"), { recursive: true, force: true });
  await ensureDir(resolve(rootDir, "scripts"));
  await ensureDir(resolve(rootDir, "popup"));

  // Build root artifacts so loading extensions/browser-connector unpacked also works
  await bundleEntry("src/content.ts", resolve(rootDir, "scripts/content.js"), "iife");
  await bundleEntry("src/background.ts", resolve(rootDir, "scripts/background.js"), "esm");
  await bundleEntry("src/popup.ts", resolve(rootDir, "popup/popup.js"), "esm");

  // Prepare Chrome / Edge MV3 target
  await copyStaticAssets(distChrome);
  await ensureDir(resolve(distChrome, "scripts"));
  await copyFile(resolve(rootDir, "scripts/content.js"), resolve(distChrome, "scripts/content.js"));
  await copyFile(
    resolve(rootDir, "scripts/background.js"),
    resolve(distChrome, "scripts/background.js"),
  );
  await copyFile(resolve(rootDir, "popup/popup.js"), resolve(distChrome, "popup/popup.js"));

  const chromeManifest = { ...baseManifest };
  delete chromeManifest.browser_specific_settings;
  assertValidManifest(chromeManifest, "chrome");
  await writeFile(
    resolve(distChrome, "manifest.json"),
    `${JSON.stringify(chromeManifest, null, 2)}\n`,
    "utf8",
  );

  // Prepare Firefox MV3 target (uses background.scripts + browser_specific_settings.gecko)
  await copyStaticAssets(distFirefox);
  await ensureDir(resolve(distFirefox, "scripts"));
  await copyFile(resolve(rootDir, "scripts/content.js"), resolve(distFirefox, "scripts/content.js"));
  await bundleEntry("src/background.ts", resolve(distFirefox, "scripts/background.js"), "iife");
  await copyFile(resolve(rootDir, "popup/popup.js"), resolve(distFirefox, "popup/popup.js"));

  const firefoxManifest = {
    ...baseManifest,
    background: {
      scripts: ["scripts/background.js"],
    },
  };
  assertValidManifest(firefoxManifest, "firefox");
  await writeFile(
    resolve(distFirefox, "manifest.json"),
    `${JSON.stringify(firefoxManifest, null, 2)}\n`,
    "utf8",
  );

  console.log("Built Sitasia Browser Connector:");
  console.log(`  - Root unpacked : ${rootDir}`);
  console.log(`  - Chrome / Edge : ${distChrome}`);
  console.log(`  - Firefox       : ${distFirefox}`);
}

main().catch((err) => {
  console.error(err);
  process.exit(1);
});
