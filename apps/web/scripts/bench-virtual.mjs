import assert from 'node:assert/strict';
import { readdirSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { performance } from 'node:perf_hooks';
import { fileURLToPath, pathToFileURL } from 'node:url';

const __dirname = dirname(fileURLToPath(import.meta.url));
const webDir = resolve(__dirname, '..');
const repoRoot = resolve(webDir, '..', '..');
const pnpmStore = resolve(repoRoot, 'node_modules', '.pnpm');

function findPnpmPkgEntry(prefix, subpath) {
  const entries = readdirSync(pnpmStore);
  const match = entries.find((name) => name.startsWith(prefix));
  if (!match) {
    throw new Error(`Could not locate ${prefix} inside ${pnpmStore}`);
  }
  return resolve(pnpmStore, match, subpath);
}

const virtualCorePath = findPnpmPkgEntry(
  '@tanstack+virtual-core@',
  'node_modules/@tanstack/virtual-core/dist/esm/index.js'
);
const esbuildPath = findPnpmPkgEntry('esbuild@', 'node_modules/esbuild/lib/main.js');

const { Virtualizer, elementScroll, observeElementOffset, observeElementRect } = await import(
  pathToFileURL(virtualCorePath).href
);
const esbuild = await import(pathToFileURL(esbuildPath).href);

const TOTAL_ITEMS = 10_000;
const ROW_HEIGHT = 86;
const VIEWPORT_HEIGHT = 800;
const OVERSCAN = 8;

const topics = [
  'Transformer',
  'Diffusion',
  'Reinforcement',
  'Retrieval',
  'Quantization',
  'Robotics',
  'Genomics',
  'Cryptography',
  'Database',
  'Compiler'
];
const venues = ['NeurIPS', 'ICML', 'Nature', 'IEEE TPAMI', 'SIGMOD', 'ACL', 'CVPR', 'SOSP'];

function formatAuthorsShort(authors) {
  if (!authors.length) return 'Unknown author';
  if (authors.length === 1) return authors[0].family || authors[0].given || 'Unknown';
  return `${authors[0].family || authors[0].given} et al.`;
}

// Generate 10,000 realistic dummy references
const items = Array.from({ length: TOTAL_ITEMS }, (_, i) => {
  const topic = topics[i % topics.length];
  const venue = venues[i % venues.length];
  const year = 2005 + (i % 22);
  const day = String((i % 28) + 1).padStart(2, '0');
  const month = String((i % 12) + 1).padStart(2, '0');
  const sec = String(i % 60).padStart(2, '0');
  return {
    id: `01940000-0000-7000-8000-${String(i).padStart(12, '0')}`,
    title: `Scalable ${topic} Architecture Study #${i}`,
    authors: [
      { given: 'Ada', family: `Author${i % 200}` },
      { given: 'Grace', family: `Collab${(i + 7) % 200}` }
    ],
    year,
    venue,
    updated_at: `${year}-${month}-${day}T12:00:${sec}.000Z`,
    is_favorite: i % 10 === 0,
    is_read: i % 3 === 0
  };
});

// 1. Benchmark filter + sort algorithms matching app.svelte.ts
function sortItems(list, sortBy, dir = -1) {
  const copy = [...list];
  switch (sortBy) {
    case 'year':
      copy.sort((a, b) => ((a.year ?? 0) - (b.year ?? 0)) * dir);
      return copy;
    case 'title': {
      const keyed = copy.map((item) => ({ item, key: item.title.toLowerCase() }));
      keyed.sort((a, b) => (a.key < b.key ? -1 : a.key > b.key ? 1 : 0) * dir);
      return keyed.map((entry) => entry.item);
    }
    case 'author': {
      const keyed = copy.map((item) => ({
        item,
        key: formatAuthorsShort(item.authors).toLowerCase()
      }));
      keyed.sort((a, b) => (a.key < b.key ? -1 : a.key > b.key ? 1 : 0) * dir);
      return keyed.map((entry) => entry.item);
    }
    case 'updated':
    default:
      copy.sort(
        (a, b) => (a.updated_at < b.updated_at ? -1 : a.updated_at > b.updated_at ? 1 : 0) * dir
      );
      return copy;
  }
}

console.log(`[Web Bench] Generated ${TOTAL_ITEMS} dummy references`);
for (const field of ['updated', 'year', 'title', 'author']) {
  const t0 = performance.now();
  const sorted = sortItems(items, field, field === 'title' || field === 'author' ? 1 : -1);
  const ms = performance.now() - t0;
  assert.equal(sorted.length, TOTAL_ITEMS);
  console.log(`[Web Bench] sort(${field}): ${ms.toFixed(2)} ms`);
  assert.ok(ms < 50, `sort(${field}) took ${ms.toFixed(2)} ms (target < 50 ms)`);
}

// 2. Benchmark @tanstack/virtual-core across 100 scroll frames (0 -> 860,000 px)
let mockScrollTop = 0;
let emitOffset = null;
const mockScrollEl = {
  scrollTop: 0,
  clientHeight: VIEWPORT_HEIGHT,
  scrollHeight: TOTAL_ITEMS * ROW_HEIGHT,
  offsetHeight: VIEWPORT_HEIGHT,
  getBoundingClientRect: () => ({ width: 640, height: VIEWPORT_HEIGHT })
};

const virtualizer = new Virtualizer({
  count: TOTAL_ITEMS,
  getScrollElement: () => mockScrollEl,
  estimateSize: () => ROW_HEIGHT,
  overscan: OVERSCAN,
  initialRect: { width: 640, height: VIEWPORT_HEIGHT },
  observeElementRect: (_instance, cb) => {
    cb({ width: 640, height: VIEWPORT_HEIGHT });
    return () => {};
  },
  observeElementOffset: (_instance, cb) => {
    emitOffset = cb;
    cb(mockScrollTop, false);
    return () => {
      emitOffset = null;
    };
  },
  scrollToFn: elementScroll,
  onChange: () => {}
});
virtualizer._didMount();
virtualizer._willUpdate();

const frames = 100;
const maxScroll = TOTAL_ITEMS * ROW_HEIGHT - VIEWPORT_HEIGHT;
let maxRenderedRows = 0;
const frameTimings = [];

for (let f = 0; f < frames; f++) {
  mockScrollTop = Math.round((f / (frames - 1)) * maxScroll);
  mockScrollEl.scrollTop = mockScrollTop;
  const t0 = performance.now();
  if (emitOffset) {
    emitOffset(mockScrollTop, false);
  }
  virtualizer.calculateRange();
  const visible = virtualizer.getVirtualItems();
  const dt = performance.now() - t0;
  frameTimings.push(dt);
  if (visible.length > maxRenderedRows) {
    maxRenderedRows = visible.length;
  }
}

const totalSize = virtualizer.getTotalSize();
const avgFrameMs = frameTimings.reduce((a, b) => a + b, 0) / frameTimings.length;
const maxFrameMs = Math.max(...frameTimings);

console.log(
  `[Web Bench] virtual-core (${frames} scroll frames, totalSize=${totalSize}px): maxRenderedRows=${maxRenderedRows}/${TOTAL_ITEMS}, avgFrame=${avgFrameMs.toFixed(3)} ms, maxFrame=${maxFrameMs.toFixed(3)} ms`
);

assert.equal(totalSize, TOTAL_ITEMS * ROW_HEIGHT);
assert.ok(maxRenderedRows > 0 && maxRenderedRows <= 40, `Expected <= 40 rendered rows, got ${maxRenderedRows}`);
assert.ok(avgFrameMs < 5.0, `Average virtual scroll frame ${avgFrameMs.toFixed(3)} ms exceeded 5 ms`);

// Verify unused imports reference valid exports
assert.equal(typeof observeElementRect, 'function');
assert.equal(typeof observeElementOffset, 'function');

// 3. Verify Markdown + KaTeX XSS sanitizer via esbuild bundle
const mdEntry = resolve(webDir, 'src', 'lib', 'utils', 'markdown.ts');
const bundled = await esbuild.build({
  entryPoints: [mdEntry],
  bundle: true,
  write: false,
  format: 'esm',
  platform: 'node',
  target: 'node20',
  resolveExtensions: ['.ts', '.js']
});
const mdModule = await import(
  `data:text/javascript;base64,${Buffer.from(bundled.outputFiles[0].text, 'utf8').toString('base64')}`
);

const xssInput = [
  '# Note Title',
  '<script>alert(1)</script>',
  '<img src="x" onerror="alert(2)">',
  '<svg onload="alert(3)"><circle r="10"/></svg>',
  '<style>body{display:none}</style>',
  '<iframe src="https://evil.example"></iframe>',
  '[click](javascript:alert(4))',
  'Inline math $E = mc^2$ and display $$a^2 + b^2 = c^2$$'
].join('\n\n');

const rendered = mdModule.renderMarkdownWithLatex(xssInput);
assert.ok(!rendered.includes('<script'), 'script tag must be stripped');
assert.ok(!rendered.includes('<iframe'), 'iframe tag must be stripped');
assert.ok(!rendered.includes('<style'), 'style tag must be stripped');
assert.ok(!/onerror\s*=/i.test(rendered), 'onerror attribute must be stripped');
assert.ok(!/onload\s*=/i.test(rendered), 'onload attribute must be stripped');
assert.ok(!/<svg[\s\S]*alert\(3\)/i.test(rendered), 'user svg payload must be stripped');
assert.ok(!/javascript:/i.test(rendered), 'javascript: URI must be stripped');
assert.ok(rendered.includes('katex'), 'KaTeX math rendering must be preserved');
console.log('[Web Bench] Markdown + KaTeX XSS sanitizer: PASSED');
