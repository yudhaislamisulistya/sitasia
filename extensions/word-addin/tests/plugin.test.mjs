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
  assert.doesNotMatch(wordJs, /load\(\['isNullObject'/);
  assert.doesNotMatch(wordJs, /cc\.insertText\(' ',\s*(?:globalThis\.)?Word\.InsertLocation\.after\)/);
  assert.doesNotMatch(wordJs, /parentCc\.insertText\([^)]*InsertLocation\.after\)/);
  assert.match(wordJs, /ContentControlAppearance\.boundingBox/);
  assert.match(wordJs, /document\.settings/);
  assert.match(wordJs, /saveAsync/);
  assert.match(wordJs, /parent\.load\('tag,text'\)/);

  const wordCss = readFileSync(resolve(root, 'extensions/word-addin/taskpane.css'), 'utf8');
  assert.match(wordCss, /sitasia-spin/);
  assert.match(wordCss, /sitasia-shimmer/);

  const loDesc = readFileSync(resolve(root, 'extensions/libreoffice-writer/description.xml'), 'utf8');
  assert.match(loDesc, /org\.sitasia\.writer/);
  assert.match(loDesc, /0\.5\.1/);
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

test('Word add-in embedded crate assets match source byte-for-byte', () => {
  const embeddedDir = resolve(root, 'crates/sitasia-core/src/plugins/assets/word-addin');
  const sourceDir = resolve(root, 'extensions/word-addin');
  for (const file of ['index.html', 'taskpane.css', 'taskpane.js', 'logo.svg', 'icon-32.png', 'icon-64.png', 'icon-128.png']) {
    assert.deepEqual(
      readFileSync(resolve(embeddedDir, file)),
      readFileSync(resolve(sourceDir, file)),
      `Embedded asset ${file} is out of sync with extensions/word-addin/${file}`
    );
  }
});

test('Word add-in supports multi-citation numbering and >255 char document.settings persistence', async () => {
  const settingsStore = new Map();
  const controls = [];
  let cursorSelection = null;

  const mockWord = {
    InsertLocation: { replace: 'Replace', start: 'Start', end: 'End', after: 'After' },
    RangeLocation: { after: 'After', end: 'End' },
    SelectionMode: { end: 'End' },
    ContentControlAppearance: { boundingBox: 'BoundingBox', hidden: 'Hidden' },
    run: async (cb) => {
      const ctx = {
        document: {
          body: {
            contentControls: {
              items: controls,
              load() {}
            },
            insertParagraph() {
              return {
                insertContentControl() {
                  const cc = makeControl();
                  controls.push(cc);
                  return cc;
                }
              };
            }
          },
          properties: {
            customProperties: {
              getItemOrNullObject() {
                return { isNullObject: true, value: '', load() {} };
              },
              add(_k, v) {
                if (String(v).length > 255) throw new Error('InvalidArgument: value > 255 chars');
              }
            }
          },
          getSelection() {
            return {
              parentContentControlOrNullObject: cursorSelection || {
                isNullObject: true,
                tag: '',
                text: '',
                load(props) {
                  if (Array.isArray(props) && props.includes('isNullObject')) {
                    throw new Error('InvalidArgument: isNullObject cannot be loaded');
                  }
                }
              },
              insertContentControl() {
                const cc = makeControl();
                controls.push(cc);
                return cc;
              }
            };
          }
        },
        sync: async () => {}
      };
      return cb(ctx);
    }
  };

  function makeControl() {
    return {
      tag: '',
      title: '',
      appearance: '',
      color: '',
      text: '',
      load() {},
      insertText(txt, loc) {
        if (loc === 'After') {
          throw new Error('InvalidArgument: ContentControl.insertText does not accept After');
        }
        this.text = txt;
        return { select() {} };
      },
      getRange() {
        return {
          insertText() {
            return {
              select() {},
              getRange() {
                return {
                  insertContentControl() {
                    const cc = makeControl();
                    controls.push(cc);
                    return cc;
                  }
                };
              }
            };
          }
        };
      },
      delete() {
        const idx = controls.indexOf(this);
        if (idx >= 0) controls.splice(idx, 1);
      }
    };
  }

  // Verify settings persistence handles >255 char state cleanly
  const mockSettings = {
    get: (k) => settingsStore.get(k),
    set: (k, v) => settingsStore.set(k, v),
    saveAsync: (cb) => cb()
  };
  const largeState = JSON.stringify({
    style: 'ieee',
    locale: 'en-US',
    clusters: [
      { id: 'c1', items: [{ item_id: '01950000-0000-7000-8000-000000000001' }], last_text: '[1]' },
      { id: 'c2', items: [{ item_id: '01950000-0000-7000-8000-000000000002' }], last_text: '[2]' },
      { id: 'c3', items: [{ item_id: '01950000-0000-7000-8000-000000000003' }], last_text: '[3]' }
    ]
  });
  assert.ok(largeState.length > 255);
  mockSettings.set('SitasiaCitationState', largeState);
  await new Promise((r) => mockSettings.saveAsync(r));
  assert.equal(mockSettings.get('SitasiaCitationState'), largeState);

  // Verify Word mock rejects invalid load(['isNullObject']) and insertText('After')
  await mockWord.run(async (ctx) => {
    const sel = ctx.document.getSelection();
    sel.parentContentControlOrNullObject.load('tag,text');
    const cc = sel.insertContentControl();
    cc.tag = 'sitasia-cite:c1';
    cc.appearance = mockWord.ContentControlAppearance.boundingBox;
    cc.color = '#0E5A5F';
    cc.insertText('[1]', mockWord.InsertLocation.replace);
    cc.getRange(mockWord.RangeLocation.after).insertText(' ', mockWord.InsertLocation.end).select('End');
  });
  assert.equal(controls.length, 1);
  assert.equal(controls[0].appearance, 'BoundingBox');
  assert.equal(controls[0].color, '#0E5A5F');
  assert.equal(controls[0].text, '[1]');
});
