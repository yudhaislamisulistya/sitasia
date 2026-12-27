import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { dirname, resolve } from 'node:path';
import { performance } from 'node:perf_hooks';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';

const __dirname = dirname(fileURLToPath(import.meta.url));
const webDir = resolve(__dirname, '..');
const require = createRequire(import.meta.url);
const ts = require(resolve(webDir, 'node_modules', 'typescript'));

function loadTsModule(relPath) {
  const source = readFileSync(resolve(webDir, relPath), 'utf8');
  const transpiled = ts.transpileModule(source, {
    compilerOptions: {
      module: ts.ModuleKind.CommonJS,
      target: ts.ScriptTarget.ES2022
    }
  }).outputText;
  const mod = { exports: {} };
  const fn = new Function('exports', 'require', 'module', transpiled);
  fn(mod.exports, require, mod);
  return mod.exports;
}

const formatMod = loadTsModule('src/lib/utils/format.ts');

test('formatAddedDateTime formats accurately without toLocaleString and scales to 10k calls', () => {
  const source = readFileSync(resolve(webDir, 'src/lib/utils/format.ts'), 'utf8');
  assert.doesNotMatch(source, /toLocaleString\s*\(/);

  assert.equal(formatMod.formatAddedDateTime('invalid-date'), '—');

  const sampleIso = '2026-07-09T04:05:00.000Z';
  const expectedDate = new Date(sampleIso);
  const months = ['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec'];
  const expected = `${String(expectedDate.getDate()).padStart(2, '0')} ${months[expectedDate.getMonth()]} ${expectedDate.getFullYear()}, ${String(expectedDate.getHours()).padStart(2, '0')}:${String(expectedDate.getMinutes()).padStart(2, '0')}`;
  assert.equal(formatMod.formatAddedDateTime(sampleIso), expected);

  const uniqueDates = Array.from({ length: 1000 }, (_, i) =>
    `2025-${String((i % 12) + 1).padStart(2, '0')}-${String((i % 28) + 1).padStart(2, '0')}T12:${String(i % 60).padStart(2, '0')}:00.000Z`
  );
  const t0 = performance.now();
  for (let round = 0; round < 10; round++) {
    for (const iso of uniqueDates) {
      formatMod.formatAddedDateTime(iso);
    }
  }
  const elapsedMs = performance.now() - t0;
  assert.ok(elapsedMs < 100, `Expected 10k formatAddedDateTime calls < 100ms, got ${elapsedMs.toFixed(2)}ms`);
});

test('formatItemType maps all item types in O(1)', () => {
  for (const opt of formatMod.ITEM_TYPE_OPTIONS) {
    assert.equal(formatMod.formatItemType(opt.value), opt.label);
  }
  assert.equal(formatMod.formatItemType('custom-unknown'), 'custom-unknown');
});

test('VirtualItemList breaks reactive scroll loop and uses paint containment', () => {
  const src = readFileSync(resolve(webDir, 'src/lib/components/VirtualItemList.svelte'), 'utf8');
  assert.match(src, /untrack\s*\(/);
  assert.match(src, /get\s*\(\s*virtualizer\s*\)\.setOptions\s*\(/);
  assert.doesNotMatch(src, /\$virtualizer\.setOptions\s*\(/);
  assert.match(src, /overscan:\s*4/);
  assert.match(src, /contain:\s*layout style paint/);
  assert.match(src, /translate3d\(0,/);
});

test('SlrMatrixView avoids per-row SearchableSelect mounts and native selects', () => {
  const src = readFileSync(resolve(webDir, 'src/lib/components/SlrMatrixView.svelte'), 'utf8');
  assert.doesNotMatch(src, /<select\b/);
  const tbodyStart = src.indexOf('<tbody');
  const tbodyEnd = src.indexOf('</tbody>');
  assert.ok(tbodyStart !== -1 && tbodyEnd > tbodyStart, 'tbody section must exist');
  const tbody = src.slice(tbodyStart, tbodyEnd);
  assert.doesNotMatch(tbody, /<SearchableSelect\b/);
  assert.match(src, /data-slr-cell-picker/);
});

test('Sidebar and Inspector reset Tailwind v4 translate property on desktop', () => {
  const sidebar = readFileSync(resolve(webDir, 'src/lib/components/Sidebar.svelte'), 'utf8');
  assert.match(sidebar, /lg:translate-none/);
  assert.match(sidebar, /max-lg:-translate-x-full/);
  assert.doesNotMatch(sidebar, /'-translate-x-full'/);

  const inspector = readFileSync(resolve(webDir, 'src/lib/components/Inspector.svelte'), 'utf8');
  assert.match(inspector, /lg:translate-none/);
  assert.match(inspector, /max-lg:translate-x-full/);
  assert.doesNotMatch(inspector, /'translate-x-full'/);
  assert.match(inspector, /hideInspector/);
  assert.match(inspector, /lg:hidden/);
});
