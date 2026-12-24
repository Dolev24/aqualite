// Makes src/dark/engine.js and src/dark/*.config out of Dark Reader's source (MIT). Only needed for a newer version of it:
//   git clone https://github.com/darkreader/darkreader; npm install esbuild
//   node build.mjs <its folder>
import {build, transform} from 'esbuild';
import {cpSync, mkdirSync, readFileSync, writeFileSync} from 'node:fs';
import {dirname, join, relative} from 'node:path';
import {fileURLToPath} from 'node:url';

const dr = process.argv[2], here = dirname(fileURLToPath(import.meta.url)), out = join(here, '../src/dark');
const style = ["document.createElement('style')", "makeStyle(document.createElement('style'))"];
// all that differs from the original: file, what is there, what takes its place
const edits = [
    ['inject/style.ts', ...style],
    ['inject/fallback.ts', ...style],
    // known here before the page is asked, and not only with a dark Windows
    ['inject/fallback.ts', "matchMedia('(prefers-color-scheme: dark)').matches", 'DARK'],
    ['inject/dynamic-theme/index.ts', ...style],
    ['inject/dynamic-theme/style-manager.ts', "document.createElementNS('http://www.w3.org/2000/svg', 'style') :\n            document.createElement('style');", "makeStyle(document.createElementNS('http://www.w3.org/2000/svg', 'style')) :\n            makeStyle(document.createElement('style'));"],
    ['inject/dynamic-theme/adopted-style-manger.ts', 'let result = drSheetCheckResults.get(sheet);', 'let result = isMine(sheet) || drSheetCheckResults.get(sheet);'],
    ['inject/dynamic-theme/adopted-style-manger.ts', '    () => new CSSStyleSheet();', '    () => makeSheet();'],
    ['inject/dynamic-theme/stylesheet-proxy.ts', 'if (adoptedSheetOverrideCache.has(sheet)) {', 'if (isMine(sheet) || adoptedSheetOverrideCache.has(sheet)) {'],
    // the page gets a list without Dark Reader's own, and here the page's world is ours too
    ['inject/detector.ts', 'Array.from(document.styleSheets)', 'Array.from(allSheets())'],
    ['inject/detector.ts', '(s) => (s.cssRules', '(s) => isMine(s) || (s.cssRules'],
    // it can start here when a small page is already read but not yet complete, and would never hear of that
    ['inject/utils/dom.ts', 'if (!isDOMReady()) {', 'if (!isReadyStateComplete()) {'],
    // Pictures that never come into view kept every older version of a sheet in memory. This and the next two save 8 to 16 MB on theguardian.com
    ['inject/dynamic-theme/stylesheet-modifier.ts', 'varTypeChangeCleaners.clear();', 'varTypeChangeCleaners.clear();\n        varTypeChangeCleaners.add(() => {\n            asyncDeclarations.clear();\n            varDeclarations.clear();\n            rootReadyGroup.rules.length = 0;\n        });'],
    // a variable without a colour only needs its place in the list, not one in the page's styles
    ['inject/dynamic-theme/stylesheet-modifier.ts', "value: 'none', important: false, sourceValue, varKey}", 'value: null, important: false, sourceValue, varKey}'],
    // the canvas for looking at pictures is 4 MB
    ['inject/dynamic-theme/image.ts', 'function analyzeImage(image: ImageBitmap | HTMLImageElement) {', 'function analyzeImage(image: ImageBitmap | HTMLImageElement) {\n    clearTimeout(removeCanvas.timer);\n    removeCanvas.timer = setTimeout(removeCanvas, 2000);'],
    // another font leaves the words inside code alone too, also when a page marks them
    ['generators/text-style.ts', "'pre', 'pre *', 'code',", "'pre', 'pre *', ':is(code,kbd,samp)', ':is(code,kbd,samp) *',"],
    ['utils/network.ts', 'let response = await fetch(', 'let response = await chrome.fetch('],
];
const todo = new Set(edits);
const plugin = {
    name: 'dark-reader',
    setup(b) {
        b.onResolve({filter: /^dr\//}, (a) => b.resolve('./' + a.path.slice(3), {resolveDir: join(dr, 'src'), kind: 'import-statement'}));
        b.onResolve({filter: /^@plus\//}, (a) => b.resolve('./stubs/' + a.path.slice(6), {resolveDir: join(dr, 'src'), kind: 'import-statement'}));
        b.onLoad({filter: /\.ts$/}, ({path}) => {
            const file = relative(join(dr, 'src'), path).replaceAll('\\', '/');
            let contents = readFileSync(path, 'utf8').replaceAll('\r', '');
            for (const e of edits.filter((e) => e[0] == file)) {
                if (contents.split(e[1]).length != 2) throw new Error(`${file} has changed: ${e[1]}`);
                contents = contents.replace(e[1], () => e[2]);
                todo.delete(e);
            }
            return {contents, loader: 'ts'};
        });
    },
};
const off = Object.fromEntries(['DEBUG', 'CHROMIUM_MV2', 'FIREFOX_MV2', 'THUNDERBIRD', 'TEST', 'PLUS'].map((n) => [`__${n}__`, 'false']));
const common = {bundle: true, write: false, target: 'chrome120', charset: 'utf8', legalComments: 'none', define: {...off, __CHROMIUM_MV3__: 'true'}};
const engine = await build({...common, entryPoints: [join(here, 'engine.ts')], format: 'iife', minifySyntax: true, plugins: [plugin]});
if (todo.size) throw new Error(`Not found: ${[...todo].map((e) => e[0])}`);

mkdirSync(out, {recursive: true});
// one whole, so that the names in both are shortened together
const whole = `((KEY, SLOT, DARK) => {${readFileSync(join(here, 'shim.js'), 'utf8').replaceAll('\r', '').replace('\nENGINE\n', () => `\n${engine.outputFiles[0].text}\n`)}})`;
const {code} = await transform(`${whole}(0,0,0)`, {minify: true, target: 'chrome120', charset: 'utf8'});
const {version} = JSON.parse(readFileSync(join(dr, 'package.json'), 'utf8'));
writeFileSync(join(out, 'engine.js'), `// Dark Reader ${version}, (c) Dark Reader Ltd., MIT licence. Made by darkreader/build.mjs, don't edit.\n${code.trim().replace(/\(0,\s*0,\s*0\);?$/, '')}\n`);
for (const f of ['dark-sites', 'detector-hints', 'dynamic-theme-fixes', 'inversion-fixes', 'static-themes']) cpSync(join(dr, 'src/config', `${f}.config`), join(out, `${f}.config`));
