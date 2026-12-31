import fs from 'node:fs';
import path from 'node:path';

const dist = path.resolve(process.cwd(), 'dist');
const index = path.join(dist, 'index.html');
const notFound = path.join(dist, '404.html');
// GitHub Pages serves 404.html for unknown paths; copying the SPA shell keeps
// deep links (/details, /player, /settings) working on a hard refresh.
fs.copyFileSync(index, notFound);
console.log('postbuild: copied index.html -> 404.html');
