// Packs the page scripts Thoren Shields injects, and the stand-ins it serves for blocked files, into
// one file the ad-block engine reads: uBlock Origin's scriptlets and stand-ins (GPL-3.0,
// ublock-origin/) and Brave's resources (MPL-2.0, brave-adblock-resources/). Run it again after
// updating either folder:
//   node third_party/make-shields-scripts.mjs
import { readFileSync, writeFileSync } from 'node:fs';
import { builtinScriptlets } from './ublock-origin/src/js/resources/scriptlets.js';
import redirects from './ublock-origin/src/js/redirect-resources.js';

const here = new URL('./', import.meta.url);
const base64 = (text) => Buffer.from(text, 'utf8').toString('base64');

const ubo = builtinScriptlets.map((s) => ({
  name: s.name,
  aliases: s.aliases || [],
  // Helpers other scripts call have names ending in ".fn".
  kind: { mime: s.name.endsWith('.fn') ? 'fn/javascript' : 'application/javascript' },
  content: base64(s.fn.toString()),
  dependencies: s.dependencies || [],
  // Scripts that can change what a site sends or shows: only lists marked as trusted may use them.
  permission: s.requiresTrust ? 1 : 0,
}));
const brave = JSON.parse(readFileSync(new URL('brave-adblock-resources/resources.json', here), 'utf8'));
const taken = new Set(ubo.map((r) => r.name));
const all = ubo.concat(brave.filter((r) => !taken.has(r.name)));

// Stand-ins: what a list may answer a blocked file with (an empty script, a clear picture, a
// pretend copy of an ad kit), so pages that wait for the real one carry on.
const types = { js: 'application/javascript', gif: 'image/gif', png: 'image/png', txt: 'text/plain', html: 'text/html', css: 'text/css', mp3: 'audio/mp3', mp4: 'video/mp4', xml: 'text/xml', json: 'application/json' };
// uBlock Origin's own window, not a stand-in.
const skip = new Set(['click2load.html']);
const used = new Set(all.flatMap((r) => [r.name, ...(r.aliases || [])]));
let standIns = 0;
for (const [name, about] of redirects) {
  const aliases = [].concat(about.alias || []);
  if (skip.has(name) || [name, ...aliases].some((n) => used.has(n))) continue;
  const extension = name.includes('.') ? name.split('.').pop() : 'txt';
  all.push({ name, aliases, kind: { mime: types[extension] || 'text/plain' }, content: readFileSync(new URL(`ublock-origin/src/web_accessible_resources/${name}`, here)).toString('base64') });
  standIns += 1;
}

writeFileSync(new URL('shields-scripts.json', here), JSON.stringify(all));
console.log(`${ubo.length} scripts from uBlock Origin, ${all.length - ubo.length - standIns} from Brave, ${standIns} stand-ins`);
