import fs from 'node:fs';
import path from 'node:path';

const dist = path.resolve(process.cwd(), 'dist');
// Static single-page landing: serve index for unknown paths on GitHub Pages too.
fs.copyFileSync(path.join(dist, 'index.html'), path.join(dist, '404.html'));
console.log('postbuild: copied index.html -> 404.html');
