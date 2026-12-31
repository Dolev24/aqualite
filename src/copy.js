// A tiny copy button beside words that were just selected with the mouse. Nothing is made before that, and nothing is left behind.
if (location.protocol != 'chrome-extension:') {
  let icon, from, changed;
  const gone = () => { icon?.remove(); icon = null; };
  const show = (x, y) => {
    const dark = matchMedia('(prefers-color-scheme:dark)').matches, h = icon = document.createElement('div'), d = document.createElement('div');
    h.title = 'Copy';
    // the top right corner of what is selected; a field doesn't say where its words are, so there it is the mouse
    const s = getSelection(), box = s.rangeCount && s.getRangeAt(0).getBoundingClientRect(), at = box?.width ? box : { right: x, top: y - 10, bottom: y + 10 };
    const top = at.top < 32 ? Math.max(4, Math.min(at.bottom + 4, innerHeight - 30)) : Math.min(at.top - 28, innerHeight - 30);
    h.style.cssText = `all:initial;position:fixed;z-index:2147483647;cursor:pointer;left:${Math.max(4, Math.min(at.right + 2, innerWidth - 30))}px;top:${top}px`;
    d.style.cssText = `width:26px;height:26px;box-sizing:border-box;border-radius:7px;font:14px/24px "Segoe Fluent Icons","Segoe MDL2 Assets";text-align:center;user-select:none;border:1px solid ${dark ? '#4a4d53' : '#d5d9de'};color:${dark ? '#eef2f4' : '#1b2126'};background:${dark ? '#2b2d31' : '#fff'};box-shadow:0 2px 6px #0004`;
    d.textContent = '\uE8C8';
    h.attachShadow({ mode: 'closed' }).append(d);
    h.done = () => { d.textContent = '\uE73E'; setTimeout(() => icon == h && gone(), 700); };
    // inside a dialog of the page, which would close or be in front otherwise; as a popover it is above everything
    (document.fullscreenElement ?? from?.closest?.('dialog[open],[popover]') ?? document.documentElement).append(h);
    h.popover = 'manual';
    h.showPopover();
  };
  for (const n of ['pointerdown', 'mousedown', 'pointerup', 'mouseup', 'click', 'dblclick']) addEventListener(n, e => {
    if (icon && e.target == icon) { // the page hears nothing of it, and the words stay selected
      e.preventDefault();
      e.stopImmediatePropagation();
      if (n == 'click' && e.isTrusted && document.execCommand('copy')) icon.done();
    } else if (n == 'mousedown') {
      gone();
      from = e.target;
      changed = false;
      addEventListener('selectionchange', () => changed = true, { capture: true, once: true });
    } else if (n == 'mouseup' && e.isTrusted && !e.button) {
      // a click on selected words lets go of them only after this, and the news of a change can take a moment too
      setTimeout(() => changed && !icon && document.queryCommandEnabled('copy') && show(e.clientX, e.clientY), 50);
    }
  }, true);
  addEventListener('keydown', gone, true);
  addEventListener('blur', e => e.target == window && gone(), true);
  // not when something else scrolls, like a chat beside it
  addEventListener('scroll', e => icon && e.target.contains?.(getSelection().anchorNode) && gone(), { capture: true, passive: true });
}
