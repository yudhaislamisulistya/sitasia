import { execFileSync } from 'node:child_process';
import { mkdirSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const scriptDir = dirname(fileURLToPath(import.meta.url));
const rootDir = resolve(scriptDir, '..');
const distDir = join(rootDir, 'dist');
const outFile = join(distDir, 'sitasia-writer.oxt');

mkdirSync(distDir, { recursive: true });

const pyScript = `
import os, sys, zipfile
root, out_path = sys.argv[1], sys.argv[2]
entries = ['META-INF/manifest.xml', 'description.xml', 'Addons.xcu', 'icon.png', 'python/sitasia_writer.py']
with zipfile.ZipFile(out_path, 'w', compression=zipfile.ZIP_DEFLATED) as zf:
    for rel in entries:
        zf.write(os.path.join(root, rel), arcname=rel)
print(out_path)
`;

const result = execFileSync('python3', ['-c', pyScript, rootDir, outFile], {
  encoding: 'utf8'
});
console.log(`Packaged LibreOffice extension: ${result.trim()}`);
