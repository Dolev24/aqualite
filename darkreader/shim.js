// Goes around Dark Reader's own code in every frame of a dark website, and stands in for what its extension has: a way
// to the background page (here `dark.rs`), and styles that a website's rules (CSP) can't forbid.
// KEY, SLOT and DARK are given by `dark.rs`; ENGINE by build.mjs.
const slot = Symbol.for(SLOT);
if (window[slot]) return window[slot]();
if (!/^(https?|file|ftp|about|blob|data):$/.test(location.protocol)) return;
// before the page can put something else in their place. The light check kept the first one, when the engine comes later
const post = window[Symbol.for(SLOT + '-post')] ?? window.chrome?.webview?.postMessage.bind(window.chrome.webview), nativeFetch = window.fetch;
if (!post) return;
const listed = Object.getOwnPropertyDescriptor(Document.prototype, 'styleSheets').get, allSheets = () => listed.call(document);
const adopted = [Document, ShadowRoot].map((c) => Object.getOwnPropertyDescriptor(c.prototype, 'adoptedStyleSheets').get);
const say = (o) => post(KEY + JSON.stringify(o)), top = window == window.top, heard = [], waiting = new Map();
let script = null, count = 0, last = null, next = null;
const tell = (m) => heard.forEach((f) => f(m));
const connect = () => say({t: 'on', d: script, u: location.href, top});

const show = (a) => tell({...chrome.make(a, location.href, top), scriptId: script});

/** Called by `dark.rs` with an answer, with nothing when it's time to ask again, or with only a theme while a slider moves. */
Object.defineProperty(window, slot, {value: (a) => {
    if (!a) {
        if (script) connect();
    } else if (a.id) {
        const done = waiting.get(a.id);
        waiting.delete(a.id);
        done?.(a);
    } else if (a.peek != null) {
        peek(a.peek);
    } else if (a.live) {
        // once for each picture at most: a page that takes longer skips the steps in between
        if (last && !next) requestAnimationFrame(() => {
            if (last && next) show({...last, theme: next, detect: false});
            next = null;
        });
        if (last) next = a.live;
    } else if (a.off || a.d == script) {
        next = null;
        last = a.theme ? a : null;
        window[Symbol.for(SLOT + '-base')]?.(); // the plain colours from `dark.rs`: they aren't the page's, and no picture is drawn before ours are there
        show(a);
    }
}});

const load = (url, kind) => new Promise((done, no) => {
    const id = ++count;
    waiting.set(id, (a) => a.data == null ? no(new Error('Not loaded')) : done(a.data));
    say({t: 'get', id, u: url, css: kind == 'text'});
});

const chrome = {
    extension: {inIncognitoContext: false},
    runtime: {
        onMessage: {addListener: (f) => heard.push(f)},
        async sendMessage(m) {
            if (m.type == 'cs-bg-document-connect' || m.type == 'cs-bg-document-resume') {
                script = m.scriptId;
                connect();
            } else if (m.type == 'cs-bg-dark-theme-detected') {
                say({t: 'own'});
            } else if (m.type == 'cs-bg-fetch') {
                load(m.data.url, m.data.responseType).then((data) => ({data}), (e) => ({error: e.message}))
                    .then((r) => tell({type: 'bg-cs-fetch-response', id: m.id, ...r}));
            }
        },
    },
    // an extension's requests aren't bound by the rules of the page
    async fetch(url, how) {
        try {
            return await nativeFetch.call(window, url, how);
        } catch (e) {
            await new Promise((f) => setTimeout(f)); // word of a refusal comes a moment later
            if (!refused.has(new URL(url).origin) || !/\.css$/i.test(new URL(url).pathname)) throw e;
            return new Response(await load(url, 'text'), {headers: {'Content-Type': 'text/css'}});
        }
    },
};
const refused = new Set;
document.addEventListener('securitypolicyviolation', (e) => {
    if (e.effectiveDirective == 'connect-src') try { refused.add(new URL(e.blockedURI).origin) } catch {}
}, true);

// Styles where the page's rules forbid <style>: the element stays as a mark of the place, a sheet that no rule forbids
// does the work. They come after the page's own, like Dark Reader's "away" mode.
const mine = new Set, sheets = new WeakSet, made = new WeakSet, roots = new Set;
let forbidden = null, planned = false;
// Dark Reader's colours for what a page says nothing about are in a layer that has to come before all layers of the page
const layer = () => {
    const first = [...allSheets()].find((s) => !s.ownerNode?.classList.contains('darkreader'));
    try {
        if (first && first.cssRules[0]?.nameList?.[0] != 'darkreader') first.insertRule('@layer darkreader;', 0);
    } catch {} // of another site
};
const arrange = () => {
    planned = false;
    if (mine.size) layer();
    const at = new Map;
    for (const m of mine) if (m.el.isConnected) {
        const root = m.el.getRootNode();
        at.has(root) || at.set(root, []);
        at.get(root).push(m);
        if (!roots.has(root)) roots.add(root), watch.observe(root, {childList: true, subtree: true});
    }
    for (const root of roots) {
        const ours = (at.get(root) || []).sort((a, b) => a.el.compareDocumentPosition(b.el) & 4 ? -1 : 1).map((m) => m.sheet);
        const now = root.adoptedStyleSheets, was = now.filter((s) => sheets.has(s));
        if (ours.length != was.length || ours.some((s, i) => s != was[i])) root.adoptedStyleSheets = [...ours, ...now.filter((s) => !sheets.has(s))];
        if (!root.isConnected) roots.delete(root);
    }
};
const plan = () => { if (!planned) planned = true, queueMicrotask(arrange) };
const watch = new MutationObserver(plan);
// What `dark.rs` lays over pages by itself isn't the page's either
const cover = Symbol.for(SLOT + '-cover'), isMine = (sheet) => sheets.has(sheet) || !!window[cover]?.s.includes(sheet);
const makeSheet = () => {
    const sheet = new CSSStyleSheet;
    made.add(sheet);
    return sheet;
};
// All that was added is out of use while somebody looks at the page's own colours
const peek = (on, root = document) => {
    for (const el of root.querySelectorAll('.darkreader')) if (el.sheet) el.sheet.disabled = on;
    for (const s of adopted[+(root != document)].call(root)) if (made.has(s) || sheets.has(s)) s.disabled = on;
    for (const el of root.querySelectorAll('*')) if (el.shadowRoot) peek(on, el.shadowRoot);
};
const makeStyle = (el) => {
    if (forbidden == null) {
        const probe = document.createElement('style');
        document.documentElement.append(probe);
        forbidden = !probe.sheet;
        probe.remove();
    }
    if (!forbidden) return el;
    if (!mine.size) document.addEventListener('load', (e) => { if (e.target.sheet) plan() }, true);
    const m = {el, sheet: new CSSStyleSheet({media: 'screen'})};
    let text = '';
    mine.add(m);
    sheets.add(m.sheet);
    Object.defineProperties(el, {
        sheet: {get: () => (plan(), el.isConnected ? m.sheet : null)},
        textContent: {get: () => text, set(v) { text = v; m.sheet.replaceSync(v); plan() }},
    });
    return el;
};

const start = () => {
ENGINE
};
if (document.documentElement) start();
else new MutationObserver((_, me) => { if (document.documentElement) me.disconnect(), start() }).observe(document, {childList: true});
