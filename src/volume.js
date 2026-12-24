// Runs in every frame before the page's own scripts. Scales what the page plays by `f` (0 to 8), while
// the page keeps reading and writing its own volume. Functions are wrapped in Proxy so they still look native.
(() => {
  const S = Symbol.for('TOKEN'); // the browser's way in; pages don't know the name
  if (window[S]?.call) return;
  let f = window[S] ?? 1, tone = f / 10 | 0, own; f %= 10; // own: our AudioContext, made once something has to be louder than 100%
  const { apply } = Reflect, M = HTMLMediaElement.prototype, N = AudioNode.prototype;
  const want = new WeakMap, routed = new WeakMap, gains = new WeakMap, limits = new WeakMap, tried = new WeakMap, refs = new Set;
  const wrap = (fn, by) => new Proxy(fn, { apply: by });
  const vol = Object.getOwnPropertyDescriptor(M, 'volume'), auto = Object.getOwnPropertyDescriptor(M, 'autoplay');
  const get = el => apply(vol.get, el, []), put = (el, v) => apply(vol.set, el, [v]);
  const listen = EventTarget.prototype.addEventListener;

  const live = () => { const out = []; for (const r of refs) { const x = r.deref(); x ? out.push(x) : refs.delete(r); } return out; };
  const keep = x => { refs.add(new WeakRef(x)); if (refs.size % 256 == 0) live(); };

  // ---- players ----

  // sound that goes through Web Audio is scaled there, not twice
  const scale = el => routed.has(el) ? 1 : Math.min(f, 1);
  const fit = el => { const v = want.get(el) * scale(el); if (get(el) != v) put(el, v); };
  const see = el => {
    if (!(el instanceof HTMLMediaElement)) return;
    if (!want.has(el)) {
      want.set(el, get(el));
      keep(el);
      for (const e of ['volumechange', 'playing']) apply(listen, el, [e, e => look(e.target)]);
    } else if (Math.abs(get(el) - want.get(el) * scale(el)) > 1e-6) {
      want.set(el, Math.min(1, get(el) / scale(el))); // moved by the browser's own video controls
    }
    fit(el);
  };
  const look = el => { see(el); boost(el); };

  Object.defineProperty(M, 'volume', { ...vol,
    get: wrap(vol.get, (g, el) => { if (!want.has(el)) return apply(g, el, []); see(el); return want.get(el); }),
    set: wrap(vol.set, (s, el, a) => {
      if (!(el instanceof HTMLMediaElement) || !(a[0] >= 0 && a[0] <= 1)) return apply(s, el, a); // throws what it should
      see(el); want.set(el, +a[0]); fit(el);
    }) });
  // a player that was never put in the page can only be noticed here
  M.play = wrap(M.play, (p, el, a) => { see(el); return apply(p, el, a); });
  Object.defineProperty(M, 'autoplay', { ...auto, set: wrap(auto.set, (s, el, a) => { see(el); return apply(s, el, a); }) });
  for (const e of ['loadstart', 'play', 'playing']) apply(listen, window, [e, e => look(e.target), true]);

  // ---- Web Audio ----

  // more bass, clear voices, more treble, softer for the night
  const TONES = [[], [['lowshelf', 150, 9]], [['lowshelf', 200, -8], ['peaking', 2500, 6]], [['highshelf', 4000, 8]], [['lowshelf', 150, -9], ['highshelf', 5000, -5]]];
  // the last node before the speakers, one for each AudioContext
  const level = g => {
    const ctx = g.context, loud = f > 1 || tone > 0, kind = loud ? 1 + tone : 0;
    if (kind != (limits.get(g) ?? 0)) {
      apply(cut, g, []);
      if (loud) {
        let last = g;
        for (const [type, frequency, gain] of TONES[tone]) {
          const b = new BiquadFilterNode(ctx, { type, frequency, gain });
          apply(connect, last, [b]);
          last = b;
        }
        const l = new DynamicsCompressorNode(ctx, { threshold: -1, knee: 0, ratio: 20, attack: .001, release: .1 });
        apply(connect, last, [l]);
        apply(connect, l, [ctx.destination]);
        limits.set(g, kind);
      } else {
        g.gain.cancelScheduledValues(0);
        g.gain.value = f; // at once: nothing holds the peaks back any more
        apply(connect, g, [ctx.destination]);
        limits.delete(g);
      }
    }
    // the limiter makes everything 1.068 times louder by itself
    g.gain.setTargetAtTime(loud ? f / 1.068 : f, ctx.currentTime, .015);
  };

  const connect = N.connect, cut = N.disconnect;
  const join = N.connect = wrap(connect, (c, node, a) => {
    if (node instanceof MediaElementAudioSourceNode) {
      const el = node.mediaElement;
      see(el);
      if (!routed.has(el)) routed.set(el, null);
      fit(el);
    }
    const out = a[0];
    if (!(out instanceof AudioDestinationNode) || out.context instanceof OfflineAudioContext) return apply(c, node, a);
    let g = gains.get(out);
    if (!g) {
      g = new GainNode(out.context, { gain: Math.min(f, 1) });
      apply(connect, g, [out]);
      gains.set(out, g);
      keep(g);
      if (f > 1 || tone) level(g);
    }
    apply(c, node, [g, ...a.slice(1)]);
    return out;
  });
  N.disconnect = wrap(cut, (d, node, a) => apply(d, node, gains.has(a[0]) ? [gains.get(a[0]), ...a.slice(1)] : a));

  // ---- louder than 100% ----

  // Would Web Audio be allowed to hear it? If not it turns silent there for good, so ask first.
  const open = el => {
    const src = el.currentSrc, old = tried.get(el);
    if (el.srcObject || el.mediaKeys || el.sinkId) return false;
    if (el.crossOrigin != null || /^(blob|data):/.test(src)) return true;
    if (old?.src == src) return old.ok;
    let ok = true;
    try { // both of these refuse media from another site, also behind a redirect
      if (el.videoWidth) {
        const c = new OffscreenCanvas(1, 1).getContext('2d');
        c.drawImage(el, 0, 0, 1, 1);
        c.getImageData(0, 0, 1, 1);
      } else el.captureStream().getTracks().forEach(t => t.stop());
    } catch { ok = false; }
    tried.set(el, { src, ok });
    return ok;
  };
  const sounds = el => !el.paused && !el.muted && el.readyState > 1 && want.get(el) > 0;
  // this can't be undone for a player, so only once it is needed
  const boost = el => {
    if (f <= 1 && !tone || !want.has(el) || routed.has(el) || !sounds(el) || !open(el)) return;
    own ??= new AudioContext;
    // a player in a context that doesn't run would stop
    if (own.state != 'running') return void own.resume().then(() => boost(el));
    const node = new MediaElementAudioSourceNode(own, { mediaElement: el });
    routed.set(el, node);
    apply(join, node, [own.destination]);
  };
  // the page wants a player for itself that we already took: hand over its sound
  const A = AudioContext.prototype;
  A.createMediaElementSource = wrap(A.createMediaElementSource, (c, ctx, a) => {
    const node = routed.get(a[0]);
    if (!node) return apply(c, ctx, a);
    const to = new MediaStreamAudioDestinationNode(own);
    apply(cut, node, []);
    apply(connect, node, [to]);
    routed.set(a[0], null);
    return new MediaStreamAudioSourceNode(ctx, { mediaStream: to.stream });
  });

  // With a number: set the volume. Without: 1 if all that plays here can't be boosted, 2 if it can, 0 if nothing plays.
  Object.defineProperty(window, S, { configurable: false, enumerable: false, writable: false, value: v => {
    const all = live(), players = all.filter(x => want.has(x));
    if (v == null) {
      const on = players.filter(sounds);
      return on.some(x => routed.has(x) || open(x)) ? 2 : +(on.length > 0);
    }
    players.forEach(see); // with the old volume
    f = v % 10, tone = v / 10 | 0;
    for (const x of all) want.has(x) ? (fit(x), boost(x)) : level(x);
  } });
})()
