// The chosen mouse cursor on a page. What the page asks for itself (none, text, grab, resize...) stays as it is: only its plain
// arrow and hand are swapped. Empty names switch it off again.
((key, arrow, link) => {
  if (!window[key]) {
    if (!arrow) return;
    const sheet = new CSSStyleSheet, animate = Element.prototype.animate, how = { capture: true, passive: true }, change = { attributeFilter: ['class', 'style'] };
    const look = e => getComputedStyle(e).cursor;
    let at, own, run, seen, late, path = [];
    const stop = () => { run?.cancel(); watch.disconnect(); run = own = null };
    // An animation that is over already: it beats the page's own rule for this one element and leaves no trace in the page.
    const fit = () => {
      const on = path[0];
      if (!(on instanceof Element) || own && path.includes(own) && (own == on || seen != 'text') && look(on) == seen) return;
      stop();
      const is = look(on), plain = is == 'auto' || is.includes(at);
      const words = plain && getComputedStyle(on).userSelect != 'none' && [].some.call(on.childNodes, n => n.nodeType == 3 && n.data.trim());
      const to = is == 'pointer' ? link : words ? 'text' : is == 'auto' || is == 'default' ? arrow : '';
      if (!to) return;
      own = on;
      // where it comes from, so that going around inside changes nothing
      if (!words) for (const e of path) if (e instanceof Element) { if (look(e) != is) break; own = e }
      run = animate.call(own, [{ cursor: to }], { duration: 0, fill: 'forwards' });
      seen = look(own);
      follow();
    };
    // a player hides the mouse, and shows it again: often with a class on something around what the mouse is on
    const follow = () => { for (const e of path) if (e instanceof Element) watch.observe(e, change) };
    // once for each picture on the screen, however often the page changes something
    const watch = new MutationObserver(() => { late ??= requestAnimationFrame(() => { late = null; stop(); fit(); if (arrow && !own) follow() }) });
    const over = e => { if (e.pointerType != 'touch') { path = e.composedPath(); fit() } };
    Object.defineProperty(window, key, { value: (a, l) => {
      stop();
      [arrow, link, at] = [a, l, a.split('"')[1]];
      sheet.replaceSync(a && `html{cursor:${a}}`);
      if (!document.adoptedStyleSheets.includes(sheet)) document.adoptedStyleSheets.push(sheet);
      (a ? addEventListener : removeEventListener)('pointerover', over, how);
      if (a) fit();
    } });
  }
  window[key](arrow, link);
})
