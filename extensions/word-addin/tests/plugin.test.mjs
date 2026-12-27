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

  const loDesc = readFileSync(resolve(root, 'extensions/libreoffice-writer/description.xml'), 'utf8');
  assert.match(loDesc, /org\.sitasia\.writer/);
  assert.match(loDesc, /0\.1\.1/);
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
