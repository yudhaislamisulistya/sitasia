import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import test from 'node:test';

const viewPath = path.resolve('apps/web/src/lib/components/PaperDiscoveryView.svelte');
const cachePath = path.resolve('apps/web/src/lib/utils/search-cache.ts');

test('PaperDiscoveryView renders pagination controls with SearchableSelect and no native select', () => {
  const src = fs.readFileSync(viewPath, 'utf8');
  assert.match(src, /aria-label="Paper discovery pagination"/);
  assert.match(src, /\bPrevious\b/);
  assert.match(src, /\bNext\b/);
  assert.match(src, /\bperPage\b/);
  assert.match(src, /ariaLabel="Results per page"/);
  assert.match(src, /sitasia-shimmer/);
  assert.doesNotMatch(src, /<select\b/);
  assert.doesNotMatch(src, /\{@const\b/);
});

test('search-cache keys include page number for independent per-page PC caching', () => {
  const src = fs.readFileSync(cachePath, 'utf8');
  assert.match(src, /input\.page\s*\?\?\s*1/);
  assert.match(src, /page:\s*input\.page\s*\?\?\s*1/);
  assert.match(src, /limit:\s*input\.limit\s*\?\?\s*10/);
});
