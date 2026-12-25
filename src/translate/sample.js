// What the page says its language is, some of its text to tell it by, and the language it is being translated from already.
(() => {
  const w = document.createTreeWalker(document.body ?? document, NodeFilter.SHOW_TEXT);
  let long = '', short = '';
  for (let t, i = 0; i < 5000 && long.length < 1500 && (t = w.nextNode()); i++) {
    const s = t.data.trim();
    if (!s || t.parentElement?.closest('script,style,noscript,template,textarea,code,pre,[translate=no],.notranslate')) continue;
    if (s.length > 30) long += s + '\n'; else if (short.length < 1500) short += s + '\n';
  }
  return [WHICH, document.documentElement.lang || '', (long.length > 100 ? long : long + short).slice(0, 1500), window[Symbol.for('aqualite.page')]?.from ?? ''];
})()
