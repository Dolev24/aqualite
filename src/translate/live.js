// Shows this page in another language, in place, and keeps up with what loads or changes. `o`: n (which translation it is), from, to, and rtl.
// Only the words of text nodes are changed, never the nodes: React and the like lose their way in a page otherwise.
// shortcut: only the page itself and its open shadow roots, not the frames in it. Give each frame this script when people miss them.
(o => {
  const KEY = Symbol.for('aqualite.page'), old = window[KEY];
  if (old && old.from == o.from && old.to == o.to) return old.again(o.n);
  old?.off();
  // what stands around a piece that is translated on its own: the translator drops a comma at its start
  const EDGES = /^([\s\p{P}]*)([^]*?)([\s\p{P}]*)$/u;
  const post = chrome.webview.postMessage.bind(chrome.webview);
  const SKIP = 'script,style,noscript,template,input,textarea,select,datalist,code,pre,kbd,samp,svg,math,iframe,object,canvas,audio,video,[translate=no],.notranslate,[contenteditable]:not([contenteditable=false]),[class*=material-icons],[class*=material-symbols],[class*=google-symbols]';
  const BATCH = 1500, LONGEST = 20000, base = l => l.toLowerCase().split('-')[0];
  const shown = new WeakMap(); // text node: what it was, what it is now, and how often the page put the old words back
  const ways = new WeakMap(), seen = new WeakSet(), nests = new WeakSet(), waits = new WeakMap(), near = new Set(), known = new Map(), roots = new Set();
  let dirty = new Set(), planned = false, flight = null, count = 0, n = o.n;
  const LETTER = /\p{L}/u, NAME = /^\S*([/@_#\d]|\.\w)\S*$/; // an address, a user or a file

  const up = e => e.parentElement ?? (e.getRootNode().host || null);
  const inline = e => /^(inline|contents)$/.test(getComputedStyle(e).display);
  const skips = e => e.matches(SKIP) || e != document.body && e.hasAttribute('lang') && base(e.getAttribute('lang')) == base(o.to);
  const closed = e => { for (; e && e != document.body && e != document.documentElement; e = up(e)) if (skips(e)) return true; return false; };

  // ---- finding sentences: the text in a block, across the links and bold words in it ----

  const keep = u => {
    // words that were translated before count as what they were
    u.raw = u.nodes.map(t => t.nodeValue);
    u.was = u.nodes.map((t, i) => { const s = shown.get(t); return s?.now === u.raw[i] ? s.was : u.raw[i]; });
    if (u.nodes.every((t, i) => shown.get(t)?.now === u.raw[i]) || !LETTER.test(u.was.join('')) || NAME.test(u.was.join('').trim()) || u.was.join('').length > LONGEST) return;
    if (u.nodes.some(t => shown.get(t)?.times > 20)) return; // the page wants its own words there
    if (!waits.get(u.block)?.push(u)) waits.set(u.block, [u]);
    io.unobserve(u.block); // or it says nothing about one that it knows already
    io.observe(u.block);
  };
  /** The grey words in an empty field. */
  const hint = e => {
    const t = e.getAttributeNode('placeholder');
    if (!t) return;
    waits.delete(e);
    keep({ block: e, nodes: [t], gaps: [], hint: true });
  };
  const find = block => {
    let unit = null;
    const end = () => { if (unit) keep(unit); unit = null; };
    const walk = (from, block) => {
      for (const c of from.childNodes) {
        if (c.nodeType == 3) {
          const s = shown.get(c);
          if (c.data.trim() || s?.now === c.data && s.was.trim()) (unit ??= { block, nodes: [], gaps: [] }).nodes.push(c);
          else if (unit) unit.gaps[unit.nodes.length - 1] = ' ';
          continue;
        }
        if (c.nodeType != 1) continue;
        if (c.localName == 'br' || skips(c)) { end(); hint(c); continue; }
        if (inline(c)) { enter(c, block); continue; }
        end();
        nests.add(block);
        if (!seen.has(c)) { seen.add(c); waits.delete(c); enter(c, c); end(); }
      }
    };
    const enter = (e, block) => {
      if (e.shadowRoot) { end(); watch(e.shadowRoot); walk(e.shadowRoot, block); end(); }
      walk(e, block);
    };
    seen.add(block);
    waits.delete(block);
    enter(block, block);
    end();
  };
  const look = () => {
    planned = false;
    const starts = new Set();
    for (const t of dirty) {
      if (!t.isConnected) continue;
      let e = t.nodeType == 1 ? t : up(t);
      if (!e) continue;
      if (e == t && !closed(up(t))) hint(t);
      if (closed(e)) continue;
      if (t.nodeType == 1) { seen.delete(t); t.querySelectorAll('*').forEach(x => seen.delete(x)); }
      while (e != document.body && inline(e) && up(e)) e = up(e);
      if (document.body?.contains(e) || e.getRootNode() != document) starts.add(e);
    }
    dirty = new Set();
    starts.forEach(find);
    send();
  };
  const plan = () => { if (!planned) { planned = true; requestAnimationFrame(look); } };

  const io = new IntersectionObserver(list => {
    for (const e of list) e.isIntersecting ? near.add(e.target) : near.delete(e.target);
    send();
  }, { rootMargin: '60%' });
  const mo = new MutationObserver(list => {
    for (const m of list) {
      if (m.type == 'childList') { m.addedNodes.forEach(t => (t.nodeType == 1 || t.nodeType == 3) && dirty.add(t)); continue; }
      const t = m.type == 'attributes' ? m.target.getAttributeNode('placeholder') : m.target, s = t && shown.get(t);
      if (!t || s?.now === t.nodeValue) continue; // that was us
      if (s?.was === t.nodeValue) s.times++;
      dirty.add(m.type == 'attributes' ? m.target : t);
    }
    if (dirty.size) plan();
  });
  const watch = root => {
    if (roots.has(root)) return;
    roots.add(root);
    mo.observe(root, { childList: true, characterData: true, subtree: true, attributes: true, attributeFilter: ['placeholder'] });
  };

  // ---- to the translator and back ----

  const say = () => post('live ' + JSON.stringify([n, flight.seq, flight.texts]));
  /** What goes to the translator for a sentence: its text, or the pieces of it. */
  const text = u => {
    const keep = !u.hint && /^(pre|break)/.test(getComputedStyle(u.block).whiteSpace);
    const parts = u.was.map((t, i) => (keep ? t : t.replace(/\s+/g, ' ')) + (u.gaps[i] ?? ''));
    return parts.length > 1 ? parts : parts[0].trim();
  };
  const send = () => {
    if (flight) return;
    const texts = [], units = [], places = new Map();
    let size = 0;
    for (const b of near) {
      const list = waits.get(b) ?? [];
      while (list.length && size < BATCH) {
        const u = list.shift();
        if (!u.nodes.every((t, i) => t.nodeValue === u.raw[i])) continue; // changed meanwhile, and on its way here again
        const t = text(u), all = u.apart ? t.map(p => EDGES.exec(p)[2]) : [t];
        u.keys = all.map(t => JSON.stringify(t));
        if (u.keys.every(k => known.has(k))) { put(u); continue; }
        all.forEach((t, i) => {
          if (known.has(u.keys[i]) || places.has(u.keys[i])) return;
          places.set(u.keys[i], texts.length);
          texts.push(t);
          size += u.keys[i].length;
        });
        units.push(u);
      }
      if (list.length) break;
      near.delete(b);
      if (b.isConnected) io.unobserve(b);
    }
    if (!texts.length) return;
    flight = { seq: ++count, texts, units, keys: [...places.keys()] };
    say();
  };
  const answer = (seq, texts) => {
    if (flight?.seq != seq) return;
    const f = flight;
    flight = null;
    if (known.size > 3000) known.clear();
    f.keys.forEach((k, i) => known.set(k, texts[i]));
    // what was cleared a moment ago is asked for again
    f.units.forEach(u => u.keys.every(k => known.has(k)) ? put(u) : dirty.add(u.nodes[0]));
    if (dirty.size) plan();
    send();
  };
  /** Which piece of the sentence gets which words. The words keep their order, or it no longer reads well; so where the order changed, some go to the piece beside theirs. */
  const share = (got, u) => {
    const words = got.flatMap(([p, w]) => /^(\s*)([^]*?)(\s*)$/.exec(w).slice(1).filter(Boolean).map(w => [p, w]));
    const best = words.map(([, w]) => ({ v: w.trim().length, from: -1 }));
    let last = -1;
    words.forEach(([p], i) => {
      const own = best[i].v;
      for (let j = 0; j < i; j++) if (words[j][0] <= p && best[j].v + own > best[i].v) best[i] = { v: best[j].v + own, from: j };
      if (last < 0 || best[i].v > best[last].v) last = i;
    });
    const kept = new Set();
    for (let i = last; i >= 0; i = best[i].from) kept.add(i);
    const out = u.nodes.map(() => ''), link = u.nodes.map(t => (t.ownerElement ?? up(t)).closest('a'));
    let at = words[Math.min(...kept)]?.[0] ?? 0;
    let gap = '';
    words.forEach(([p, w], i) => {
      if (!w.trim()) { gap = w; return; }
      // no line under the space beside a link, and none before a comma
      if (!gap && at != p && p && /\p{L}$/u.test(out[at]) && LETTER.test(w[0]) && !/^(ja|zh|th)/.test(o.to) && !/^\p{L}\p{L}$/u.test(u.was[p - 1].slice(-1) + u.was[p][0])) gap = ' '; // the translator lost it
      if (/^[!?.,;:)]/.test(w)) gap = ''; else if (gap && !link[at]) { out[at] += gap; gap = ''; }
      if (kept.has(i)) at = p;
      out[at] += gap + w;
      gap = '';
    });
    return out;
  };
  const put = u => {
    if (!u.nodes.every((t, i) => t.nodeValue === u.raw[i])) return;
    const got = u.keys.map(k => known.get(k)), first = got[0];
    const words = u.apart || typeof first == 'string' ? got : share(first, u);
    // a link must not lose all its words: then each piece on its own
    if (!u.apart && words.some((w, i) => !w.trim() && LETTER.test(u.was[i]) && up(u.nodes[i])?.closest('a,button'))) {
      u.apart = true;
      if (!waits.get(u.block)?.unshift(u)) waits.set(u.block, [u]);
      near.add(u.block);
      return;
    }
    const end = u.nodes.length - 1;
    u.nodes.forEach((t, i) => {
      const [, a, core, b] = (u.apart ? EDGES : /^(\s*)([^]*?)(\s*)$/).exec(u.was[i]);
      let w = words[i];
      // it takes each piece for a sentence. German has capitals in the middle of one
      if (u.apart && o.to != 'de' && /^\p{Ll}/u.test(core) && !/^I\b/.test(w)) w = w.replace(/^\s*\p{Lu}(?!\p{Lu})/u, c => c.toLowerCase());
      if (u.apart) w = w.replace(/\.\s*$/, '');
      const now = (u.apart || end == 0) && !LETTER.test(w) ? u.was[i] : u.apart || end == 0 ? a + w.trim() + b : (i ? w : a + w.trimStart()) + (i == end ? b : '');
      shown.set(t, { was: u.was[i], now, times: shown.get(t)?.times ?? 0 });
      if (t.nodeValue !== now) t.nodeValue = now;
    });
    // only where nothing else is inside: a whole page must not turn around
    if (!u.hint && !nests.has(u.block) && u.block != document.body && (getComputedStyle(u.block).direction == 'rtl') != o.rtl) {
      if (!ways.has(u.block)) ways.set(u.block, u.block.getAttribute('dir'));
      u.block.setAttribute('dir', o.rtl ? 'rtl' : 'ltr');
    }
  };

  const back = root => {
    const w = document.createTreeWalker(root, NodeFilter.SHOW_ELEMENT | NodeFilter.SHOW_TEXT);
    for (let t = w.currentNode; t; t = w.nextNode()) {
      if (t.shadowRoot) back(t.shadowRoot);
      if (ways.has(t)) ways.get(t) == null ? t.removeAttribute('dir') : t.setAttribute('dir', ways.get(t));
      const x = t.nodeType == 1 ? t.getAttributeNode('placeholder') : t, s = x && shown.get(x);
      if (s && x.nodeValue === s.now) x.nodeValue = s.was;
    }
  };
  const off = () => {
    mo.disconnect();
    io.disconnect();
    near.clear();
    dirty.clear();
    flight = null;
    delete window[KEY];
    back(document.documentElement);
  };
  /** The translator is there (again), or the page came back with Back. */
  const again = m => { n = m; flight ? say() : send(); };
  Object.defineProperty(window, KEY, { value: { from: o.from, to: o.to, answer, again, off }, configurable: true });
  watch(document);
  if (document.body) { dirty.add(document.body); plan(); }
})(WHAT)
