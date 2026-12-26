// Runs in a page before anything of its own. shield.rs puts `css`, `generic` and `rules` in front.
try {
    const sheet = new CSSStyleSheet;
    sheet.replaceSync(css);
    if (css) document.adoptedStyleSheets.push(sheet);
    const watch = (f, idle) => {
        let timer = 0;
        const todo = new Set;
        const flush = () => { timer = 0; f(todo); todo.clear(); };
        const sched = idle && window.requestIdleCallback ? () => requestIdleCallback(flush, { timeout: 150 }) : () => setTimeout(flush, 100);
        new MutationObserver(l => {
            for (const m of l) for (const n of m.addedNodes) if (n.nodeType == 1) todo.add(n);
            if (todo.size) timer ||= sched();
        }).observe(document, { childList: true, subtree: true });
    };
    const bridge = window.chrome?.webview;
    if (generic && self == top && bridge) {
        const post = bridge.postMessage.bind(bridge), seen = new Set;
        const covered = (n, todo) => { for (let p = n.parentNode; p; p = p.parentNode) if (todo.has(p)) return true; return false; };
        watch(todo => {
            const classes = [], ids = [];
            const add = (list, mark, w) => { if (w && !seen.has(mark + w)) seen.add(mark + w), list.push(w); };
            const look = e => {
                add(ids, '#', e.getAttribute('id')); // e.id of a form can be a field in it that is called "id"
                if (e.classList?.length) for (const c of e.classList) add(classes, '.', c);
            };
            for (const n of todo) if (n.isConnected && !covered(n, todo)) look(n), n.querySelectorAll('[class],[id]').forEach(look);
            if (classes.length || ids.length) post('aqualite-look' + JSON.stringify([classes, ids]));
            // some sites replace the whole list of style sheets
            if (css && !document.adoptedStyleSheets.includes(sheet)) document.adoptedStyleSheets.push(sheet);
        }, true);
    }
    if (rules.length) {
        const test = t => { const r = /^\/(.+)\/([imsu]*)$/.exec(t); return r ? s => new RegExp(r[1], r[2]).test(s) : s => s.includes(t); };
        const place = e => ':scope > :nth-child(' + (1 + [...e.parentNode.children].indexOf(e)) + ')';
        const looks = pseudo => (e, a) => {
            const [, k, v] = /^\s*([\w-]+)\s*:\s*(.*)$/s.exec(a), now = getComputedStyle(e, pseudo).getPropertyValue(k);
            return (v[0] == '/' ? test(v)(now) : now == v) ? [e] : [];
        };
        const steps = {
            'css-selector': (e, a) => e == document ? [...e.querySelectorAll(a)] : e.parentNode ? [...e.parentNode.querySelectorAll(place(e) + a)] : [],
            'has-text': (e, a) => test(a)(e.textContent) ? [e] : [],
            'min-text-length': (e, a) => e.textContent.length >= +a ? [e] : [],
            'matches-path': (e, a) => test(a)(location.pathname + location.search) ? [e] : [],
            'matches-css': looks(), 'matches-css-before': looks('::before'), 'matches-css-after': looks('::after'),
            'upward': (e, a) => { if (+a) for (let i = +a; i-- && e;) e = e.parentElement; else e = e.parentElement?.closest(a); return e ? [e] : []; },
            'xpath': (e, a) => { const r = document.evaluate(a, e, null, 7), out = []; for (let i = 0; i < r.snapshotLength; i++) out.push(r.snapshotItem(i)); return out; },
        };
        const style = (e, text) => { for (const d of text.split(';')) { const [k, v] = d.split(/:(.*)/s); if (v) e.style.setProperty(k.trim(), v.replace(/!important/, '').trim(), 'important'); } };
        const acts = { remove: e => e.remove(), style, 'remove-attr': (e, a) => e.removeAttribute(a), 'remove-class': (e, a) => e.classList.remove(a) };
        // a rule with a step this doesn't know is left out: half a rule would hide too much
        const known = rules.filter(r => r.selector.every(s => steps[s.type]));
        const run = () => { for (const r of known) try {
            let on = [document];
            for (const s of r.selector) on = [...new Set(on.flatMap(e => steps[s.type](e, s.arg)))];
            for (const e of on) if (e != document) r.action ? acts[r.action.type](e, r.action.arg) : e.style?.setProperty('display', 'none', 'important');
        } catch {} };
        if (known.length) watch(run);
    }
} catch {}
