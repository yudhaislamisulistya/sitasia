import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import test from 'node:test';

const root = resolve(import.meta.dirname, '..', '..', '..');

const xmlFiles = [
  'extensions/word-addin/manifest.xml',
  'extensions/libreoffice-writer/META-INF/manifest.xml',
  'extensions/libreoffice-writer/description.xml',
  'extensions/libreoffice-writer/Addons.xcu'
];

test('Word and LibreOffice XML manifests are well-formed', () => {
  const py = `
import sys, xml.etree.ElementTree as ET
for p in sys.argv[1:]:
    ET.parse(p)
print("ok")
`;
  const out = execFileSync(
    'python3',
    ['-c', py, ...xmlFiles.map((f) => resolve(root, f))],
    { encoding: 'utf8' }
  );
  assert.equal(out.trim(), 'ok');

  const wordManifest = readFileSync(resolve(root, 'extensions/word-addin/manifest.xml'), 'utf8');
  assert.match(wordManifest, /TaskPaneApp/);
  assert.match(wordManifest, /Sitasia Cite/);
  assert.match(wordManifest, /127\.0\.0\.1:23119/);
  assert.match(wordManifest, /<IconUrl /);
  assert.match(wordManifest, /<HighResolutionIconUrl /);

  const wordHtml = readFileSync(resolve(root, 'extensions/word-addin/index.html'), 'utf8');
  assert.match(wordHtml, /#0E5A5F/);
  assert.match(wordHtml, /scope-workspace-select/);
  assert.match(wordHtml, /scope-collection-select/);
  assert.match(wordHtml, /selected-tray/);
  assert.match(wordHtml, /tab-citation-settings/);
  assert.match(wordHtml, /style-search-input/);
  assert.doesNotMatch(wordHtml, /clear-cited-btn/);
  assert.match(wordHtml, /confirm-modal/);
  assert.match(wordHtml, /active-cite-banner/);

  const wordJs = readFileSync(resolve(root, 'extensions/word-addin/taskpane.js'), 'utf8');
  assert.match(wordJs, /DocumentSelectionChanged/);
  assert.match(wordJs, /Cited #/);
  assert.match(wordJs, /Uncited/);
  assert.match(wordJs, /expanded_with_prose/);

  const wordCss = readFileSync(resolve(root, 'extensions/word-addin/taskpane.css'), 'utf8');
  assert.match(wordCss, /sitasia-spin/);
  assert.match(wordCss, /sitasia-shimmer/);

  const loDesc = readFileSync(resolve(root, 'extensions/libreoffice-writer/description.xml'), 'utf8');
  assert.match(loDesc, /org\.sitasia\.writer/);
  assert.match(loDesc, /0\.4\.1/);
  assert.match(loDesc, /icon\.png/);
});

test('Word taskpane JS and LibreOffice packager pass node --check', () => {
  execFileSync(process.execPath, ['--check', resolve(root, 'extensions/word-addin/taskpane.js')]);
  execFileSync(process.execPath, [
    '--check',
    resolve(root, 'extensions/libreoffice-writer/scripts/package-oxt.mjs')
  ]);
});

test('LibreOffice Python module compiles and formats labels cleanly', () => {
  const pyFile = resolve(root, 'extensions/libreoffice-writer/python/sitasia_writer.py');
  execFileSync('python3', ['-m', 'py_compile', pyFile]);

  const smoke = `
import importlib.util, sys
spec = importlib.util.spec_from_file_location("sitasia_writer", sys.argv[1])
mod = importlib.util.module_from_spec(spec)
spec.loader.exec_module(mod)
label = mod.format_reference_label({
    "title": "Attention Is All You Need",
    "year": 2017,
    "authors": [{"family": "Vaswani"}, {"family": "Shazeer"}, {"family": "Parmar"}]
})
assert label == "Vaswani et al. (2017) — Attention Is All You Need", label
print(label)
`;
  const out = execFileSync('python3', ['-c', smoke, pyFile], { encoding: 'utf8' });
  assert.equal(out.trim(), 'Vaswani et al. (2017) — Attention Is All You Need');
});

test('Google Docs Apps Script add-on manifest, Code.gs, and Sidebar.html are valid', () => {
  const manifestRaw = readFileSync(
    resolve(root, 'extensions/google-docs-addon/appsscript.json'),
    'utf8'
  );
  const manifest = JSON.parse(manifestRaw);
  assert.equal(manifest.runtimeVersion, 'V8');
  assert.ok(Array.isArray(manifest.oauthScopes));
  assert.ok(
    manifest.oauthScopes.includes('https://www.googleapis.com/auth/documents.currentonly')
  );
  assert.ok(
    manifest.oauthScopes.includes('https://www.googleapis.com/auth/script.external_request')
  );

  const codeGs = readFileSync(resolve(root, 'extensions/google-docs-addon/Code.gs'), 'utf8');
  // Parse syntax via Function constructor (does not execute Apps Script globals)
  new Function(codeGs);
  assert.match(codeGs, /function onOpen\(/);
  assert.match(codeGs, /function insertCitationAtCursor\(/);
  assert.match(codeGs, /function insertBibliography\(/);

  const sidebar = readFileSync(
    resolve(root, 'extensions/google-docs-addon/Sidebar.html'),
    'utf8'
  );
  assert.match(sidebar, /Sitasia Cite/);
  assert.match(sidebar, /google\.script\.run/);
});
