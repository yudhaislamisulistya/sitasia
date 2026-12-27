import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { resolve } from 'node:path';
import test from 'node:test';

const require = createRequire(import.meta.url);
const ts = require(resolve(import.meta.dirname, '..', 'node_modules', 'typescript'));

const srcPath = resolve(import.meta.dirname, '..', 'src', 'lib', 'utils', 'smart-collections.ts');
const tsCode = readFileSync(srcPath, 'utf8');
const { outputText } = ts.transpileModule(tsCode, {
  compilerOptions: {
    module: ts.ModuleKind.ESNext,
    target: ts.ScriptTarget.ES2022
  }
});
const mod = await import(`data:text/javascript;base64,${Buffer.from(outputText).toString('base64')}`);

const {
  evaluateSmartCollection,
  filterItemsBySmartRule,
  hasExplicitSmartCriteria,
  generateSmartCollectionSuggestions
} = mod;

const baseCtx = {
  pdfItemIds: new Set(['p1']),
  tagItemIds: { t1: ['p1', 'p2'] },
  collectionItemIds: { c1: ['p1'] }
};

function makeItem(overrides) {
  return {
    id: 'p1',
    workspace_id: 'w1',
    item_type: 'article-journal',
    citation_key: 'key2025',
    title: 'Sample Paper',
    abstract_text: '',
    authors: [{ family: 'Sulistya', given: 'Yudha' }],
    year: 2025,
    venue: 'Jurnal Informatika',
    publisher: null,
    doi: '10.1234/test',
    is_favorite: false,
    is_read: false,
    is_trashed: false,
    version: 1,
    created_at: '2025-01-01T00:00:00Z',
    updated_at: '2025-01-01T00:00:00Z',
    csl_json: {},
    extra_json: {},
    ...overrides
  };
}

const netPaper = makeItem({
  id: 'p1',
  title: 'Implementasi Jaringan Komputer Modern di Kampus',
  abstract_text: 'Penelitian routing dan keamanan.'
});
const aiPaper = makeItem({
  id: 'p2',
  title: 'Analisis Sentimen Menggunakan Deep Learning',
  abstract_text: 'Model berbasis komputer untuk klasifikasi teks.'
});
const reversedPaper = makeItem({
  id: 'p3',
  title: 'Keamanan Komputer pada Infrastruktur Jaringan',
  abstract_text: ''
});

test('strict phrase matching includes only exact phrase and rejects unrelated papers', () => {
  const rule = {
    name: 'Jaringan Komputer',
    query: 'Jaringan Komputer',
    match_mode: 'phrase',
    search_scope: 'title_abstract'
  };
  assert.equal(evaluateSmartCollection(netPaper, rule, baseCtx), true);
  assert.equal(evaluateSmartCollection(aiPaper, rule, baseCtx), false);
  assert.equal(evaluateSmartCollection(reversedPaper, rule, baseCtx), false);
});

test('all_words and any_word modes behave distinctly', () => {
  const andRule = {
    name: 'JK',
    query: 'Jaringan Komputer',
    match_mode: 'all_words',
    search_scope: 'title_abstract'
  };
  assert.equal(evaluateSmartCollection(netPaper, andRule, baseCtx), true);
  assert.equal(evaluateSmartCollection(reversedPaper, andRule, baseCtx), true);
  assert.equal(evaluateSmartCollection(aiPaper, andRule, baseCtx), false);

  const orRule = {
    name: 'JK',
    query: 'Jaringan Komputer',
    match_mode: 'any_word',
    search_scope: 'title_abstract'
  };
  assert.equal(evaluateSmartCollection(aiPaper, orRule, baseCtx), true);
});

test('legacy empty-criteria Smart Collection falls back to matching its name strictly', () => {
  const legacyRule = { name: 'Jaringan Komputer' };
  assert.equal(hasExplicitSmartCriteria(legacyRule), false);
  assert.equal(evaluateSmartCollection(netPaper, legacyRule, baseCtx), true);
  assert.equal(evaluateSmartCollection(aiPaper, legacyRule, baseCtx), false);
  assert.equal(evaluateSmartCollection(reversedPaper, legacyRule, baseCtx), false);
});

test('collection_id, tag_id, and has_pdf filters combine accurately', () => {
  const rule = {
    name: 'With PDF in c1',
    collection_id: 'c1',
    tag_id: 't1',
    has_pdf: true
  };
  assert.equal(evaluateSmartCollection(netPaper, rule, baseCtx), true);
  assert.equal(evaluateSmartCollection(aiPaper, rule, baseCtx), false);
});

test('generateSmartCollectionSuggestions returns up to 20 deduplicated chips excluding existing rules', () => {
  const library = [];
  for (let i = 0; i < 30; i += 1) {
    library.push(
      makeItem({
        id: `lib-${i}`,
        title: i % 2 === 0
          ? `Transformer Architecture Optimization Study ${i}`
          : `Graph Neural Networks Benchmark ${i}`,
        venue: i % 3 === 0 ? 'Nature Machine Intelligence' : 'IEEE Transactions on AI',
        year: i % 4 === 0 ? 2025 : 2022,
        is_favorite: i === 0,
        extra_json: { keywords: ['Deep Learning', 'Explainable AI', `Topic${i % 8}`] }
      })
    );
  }
  const existing = [{ id: 'sc-existing', name: 'Deep Learning', query: 'Deep Learning' }];
  const suggestions = generateSmartCollectionSuggestions(library, existing, new Set(['lib-0', 'lib-1']), 20);
  assert.ok(suggestions.length > 0 && suggestions.length <= 20, `unexpected count ${suggestions.length}`);
  assert.ok(!suggestions.some((s) => s.rule.name.toLowerCase() === 'deep learning'));
  const uniqueNames = new Set(suggestions.map((s) => s.rule.name.toLowerCase()));
  assert.equal(uniqueNames.size, suggestions.length);
  assert.ok(suggestions.every((s) => s.matchCount >= 1));
});

test('filterItemsBySmartRule caches normalized item text across 2000 items x 20 rules', () => {
  const largeLibrary = Array.from({ length: 2000 }, (_, i) =>
    makeItem({
      id: `perf-${i}`,
      title: `Studi ${i % 2 === 0 ? 'Jaringan Komputer' : 'Deep Learning'} dan Optimasi ${i}`,
      abstract_text: `Penelitian tentang ${i % 3 === 0 ? 'keamanan siber' : 'pemrosesan bahasa alami'} pada sistem terdistribusi.`,
      venue: i % 4 === 0 ? 'IEEE Access' : 'Jurnal Informatika',
      year: 2018 + (i % 9)
    })
  );
  const rules = Array.from({ length: 20 }, (_, i) => ({
    name: `Rule ${i}`,
    query: i % 3 === 0 ? 'Jaringan Komputer' : i % 3 === 1 ? 'Deep Learning' : 'keamanan siber',
    match_mode: i % 2 === 0 ? 'phrase' : 'all_words',
    search_scope: 'title_abstract',
    year_from: 2020
  }));
  const ctx = {
    pdfItemIds: new Set(['perf-0']),
    tagItemIds: {},
    collectionItemIds: {}
  };

  const t0 = performance.now();
  const coldCounts = rules.map((r) => filterItemsBySmartRule(largeLibrary, r, ctx).length);
  const coldMs = performance.now() - t0;

  const t1 = performance.now();
  const warmCounts = rules.map((r) => filterItemsBySmartRule(largeLibrary, r, ctx).length);
  const warmMs = performance.now() - t1;

  assert.deepEqual(warmCounts, coldCounts);
  assert.ok(coldCounts.every((c) => c > 0));
  assert.ok(coldMs < 500, `Expected cold pass < 500ms, got ${coldMs.toFixed(1)}ms`);
  assert.ok(warmMs < 150, `Expected warm pass < 150ms, got ${warmMs.toFixed(1)}ms`);
});
