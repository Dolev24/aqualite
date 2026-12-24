// The small box under the selected words. `o`: n (which one it is), text or note, to (the language of the text), and from and langs when they can be chosen.
// Hands back what tells the language when the words are few: the page's own, and the text around them.
(o => {
  const KEY = Symbol.for('aqualite.translation');
  window[KEY]?.gone();
  const s = getSelection(), range = s.rangeCount && !s.isCollapsed ? s.getRangeAt(0) : null, r = range?.getBoundingClientRect();
  const dark = matchMedia('(prefers-color-scheme:dark)').matches, make = n => document.createElement(n), h = make('div'), d = make('div'), head = make('div'), body = make('div');
  h.style.cssText = 'all:initial;position:fixed;z-index:2147483647;max-width:min(420px,calc(100vw - 16px));visibility:hidden';
  d.style.cssText = `font:15px/1.45 "Segoe UI",sans-serif;padding:10px 14px;border-radius:10px;box-shadow:0 4px 18px #0006;color-scheme:${dark ? 'dark' : 'light'};color:${dark ? '#eef2f4' : '#1b2126'};background:${dark ? '#2b2d31' : '#fff'}`;
  head.style.cssText = 'display:none;align-items:center;gap:6px;margin:0 0 6px -4px;font-size:13px';
  body.style.cssText = 'max-height:45vh;overflow:auto;white-space:pre-wrap;overflow-wrap:anywhere;user-select:text';
  body.tabIndex = -1;
  body.setAttribute('role', 'status');
  const name = l => { try { return new Intl.DisplayNames(['en'], { type: 'language' }).of(l); } catch { return l; } };
  const pick = label => {
    const e = make('select');
    e.style.cssText = 'font:600 13px "Segoe UI",sans-serif;max-width:170px;padding:3px 4px;border:0;border-radius:6px;color:inherit;background:' + (dark ? '#3a3d43' : '#eef0f3');
    e.setAttribute('aria-label', label);
    e.onchange = () => from.value && to.value && chrome.webview.postMessage(`translate ${o.n} ${from.value} ${to.value}`);
    return e;
  };
  const from = pick('Translate from'), to = pick('Translate to'), arrow = make('span');
  arrow.textContent = '\u2192';
  head.append(from, arrow, to);
  d.append(head, body);
  h.attachShadow({ mode: 'closed' }).append(d);
  document.documentElement.append(h);
  const place = () => {
    const b = h.getBoundingClientRect(), keep = (v, most) => Math.max(8, Math.min(v, most - 8)), below = r ? r.bottom + 8 : innerHeight - b.height - 24;
    h.style.left = keep(r ? r.left : (innerWidth - b.width) / 2, innerWidth - b.width) + 'px';
    h.style.top = keep(below + b.height > innerHeight - 8 && r && r.top > b.height + 16 ? r.top - b.height - 8 : below, innerHeight - b.height) + 'px';
    h.style.visibility = 'visible';
  };
  const set = p => {
    if (p.langs && !from.length) {
      const all = p.langs.map(l => [name(l), l]).sort((a, b) => a[0].localeCompare(b[0]));
      for (const e of [from, to]) e.append(...all.map(([n, l]) => new Option(n, l)));
    }
    if (p.langs) {
      head.style.display = 'flex';
      [from.value, to.value] = [p.from, p.to];
    }
    body.textContent = p.text ?? p.note;
    // not 'auto': a Hebrew sentence can start with an English name. The notes are English
    body.dir = p.text != null && /^(ar|fa|he|ug|ur)\b/i.test(p.to) ? 'rtl' : 'ltr';
    body.style.opacity = p.text == null ? .75 : 1;
    place();
  };
  const off = new AbortController(), on = (n, f) => addEventListener(n, f, { capture: true, signal: off.signal });
  const gone = () => { off.abort(); h.remove(); delete window[KEY]; };
  on('pointerdown', e => e.target !== h && gone());
  on('keydown', e => !e.ctrlKey && (e.target !== h || e.key == 'Escape') && gone());
  on('scroll', e => e.target !== h && gone());
  Object.defineProperty(window, KEY, { value: { n: o.n, set, gone }, configurable: true });
  set(o);
  let near = range?.commonAncestorContainer;
  while (near?.parentElement && near.textContent.trim().length < 200) near = near.parentElement;
  return [near?.parentElement?.closest('[lang]')?.lang || document.documentElement.lang || '', (near?.textContent ?? '').trim().slice(0, 1000)];
})(WHAT)
