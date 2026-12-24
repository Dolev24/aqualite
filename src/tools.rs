//! Page tools: scripts to run in the open page, and small helpers for the address bar.
//!
//! Every script is one expression that is safe to run again, builds the page only with DOM calls (so strict
//! CSP and Trusted Types let it through) and keeps its state in one hidden symbol on `window`.
use serde_json::{Value, json};

/// Shared by all scripts: state, style sheets, a box of our own above the page, and a search that also
/// looks inside open shadow roots and frames of the same site.
const BASE: &str = r#"
const K=Symbol.for('aq'),A=window[K]||Object.defineProperty(window,K,{value:{}})[K];
const css=(d,t)=>{const s=new CSSStyleSheet;s.replaceSync(t);d.adoptedStyleSheets=[...d.adoptedStyleSheets,s];return s};
const host=style=>{const h=document.createElement('div');for(const r of ('all:initial;display:block;'+style).split(';')){const i=r.indexOf(':');if(i>0)h.style.setProperty(r.slice(0,i),r.slice(i+1),'important')}return h};
const el=(tag,props,...kids)=>{const e=Object.assign(document.createElement(tag),props);e.append(...kids);return e};
const deep=(sel,root=document,out=[])=>{for(const e of root.querySelectorAll('*')){if(e.matches(sel))out.push(e);const r=e.shadowRoot||(e.localName=='iframe'&&e.contentDocument);if(r)deep(sel,r,out)}return out};
const voiceId=v=>[...v.name].reduce((h,c)=>(h*31+c.charCodeAt(0))%1000003,7);
const area=e=>e.offsetWidth*e.offsetHeight;
const video=()=>deep('video').filter(area).sort((a,b)=>!b.paused-!a.paused||area(b)-area(a))[0];
const words=t=>{const cjk=(t.match(/[\u3040-\u30ff\u3400-\u9fff]/g)||[]).length;return{cjk,all:cjk+(t.replace(/[\u3040-\u30ff\u3400-\u9fff]/g,' ').match(/[\p{L}\p{N}]+(?:['’.-][\p{L}\p{N}]+)*/gu)||[]).length}};
"#;

/// Finds the article and copies the readable parts of it; `null` when the page has none.
/// It goes to the smallest box that still holds nearly all running text, whatever the site calls it.
const ARTICLE: &str = r#"
const HARD='script,style,noscript,template,nav,aside,footer,button,input,select,textarea,iframe,object,embed,svg,canvas,video,audio,dialog,menu,[hidden],[role=navigation],[role=complementary],[role=contentinfo],[role=search],[role=dialog],[role=button],[role=toolbar]';
const JUNK=/(^|[-_ ])(ads?|advert\w*|adslot|breadcrumbs?|comments?|cookies?|consent|disqus\w*|editsection|newsletter|noprint|no-print|outbrain|paywall|popup|modal|promos?|promotion|recirc\w*|recommend\w*|related|share|sharing|sharebar|sidebar|social|sponsor\w*|subscribe|taboola|toolbar|toc)([-_ ]|$)/i;
const KEEP=/^(h[1-6]|p|ul|ol|li|dl|dt|dd|blockquote|q|a|em|strong|b|i|u|s|del|ins|mark|small|sub|sup|abbr|cite|time|code|kbd|samp|var|dfn|figure|figcaption|table|caption|thead|tbody|tfoot|tr|th|td|ruby|rt|rp|details|summary)$/;
const names=e=>((e.getAttribute('class')||'')+' '+e.id).replace(/([a-z])([A-Z])/g,'$1-$2').replace(/(^|\s)(has|with|no|without)-\S+/gi,'');
const shown=e=>{if(e.checkVisibility({visibilityProperty:true}))return true;const d=getComputedStyle(e).display;return d=='contents'||d!='none'&&!!e.closest('details')};
const linked=e=>[...e.querySelectorAll('a')].reduce((n,a)=>n+a.textContent.trim().length,0);
const article=()=>{
  if(!document.body)return null;
  let soft,root;const W=new Map,w=e=>W.get(e)||0;
  const ok=e=>!e.matches(HARD)&&!(soft&&(e.localName=='form'||JUNK.test(names(e))&&!e.querySelector('h1,main')))&&(e.localName=='math'||shown(e));
  for(soft of [true,false]){ // some old sites wrap the whole page in a form, or name it after its sidebar
    W.clear();
    const t=document.createTreeWalker(document.body,5,n=>n.nodeType==3||ok(n)?1:2);
    while(t.nextNode()){
      const n=t.currentNode,len=n.nodeType==3?n.data.trim().length:0;
      if(!len||len<20&&!n.parentElement.closest('p')||n.parentElement.closest('a,h1,h2,h3'))continue;
      for(let e=n.parentElement;e;e=e.parentElement)W.set(e,w(e)+len);
    }
    if(w(document.body)>=300)break;
  }
  const total=w(document.body);if(total<300)return null;
  root=[...document.querySelectorAll('article,main,[role=main],[itemprop=articleBody]')].filter(e=>w(e)>total*.5).sort((a,b)=>w(a)-w(b))[0]||document.body;
  for(let c;c=[...root.children].find(c=>w(c)>w(root)*.9&&!c.matches('p,pre,blockquote,ul,ol,li,dl'));)root=c;
  if(linked(root)>w(root)*1.5)return null; // a front page or a list of links
  const flat=t=>t.replace(/\s+/g,' ').trim(),h1=[...document.querySelectorAll('h1')].filter(h=>flat(h.textContent)&&shown(h));
  const meta=n=>document.querySelector(`meta[property="${n}"],meta[name="${n}"]`)?.content;
  const head=h1.find(h=>root.contains(h))||h1.find(h=>document.title.includes(flat(h.textContent)));
  const title=flat(head?head.innerText:meta('og:title')||document.title);
  const image=c=>{
    const lazy=c.dataset.src||c.dataset.lazySrc||c.dataset.original,now=c.currentSrc||c.src;
    const src=lazy&&(!now||now.startsWith('data:')||c.complete&&c.naturalWidth<3)?new URL(lazy,document.baseURI).href:now;
    if(!src||src==now&&(c.complete&&c.naturalWidth<3||c.width<40&&c.height<40&&!c.alt))return'';
    const x=el('img',{alt:c.alt,src});if(src==now&&c.width>1)x.width=c.width;return x;
  };
  const copy=(from,to)=>{
    for(const c of from.childNodes){
      if(c.nodeType==3){to.append(c.data);continue}
      if(c.nodeType!=1||c==head)continue;
      const tag=c.localName;
      if(tag=='math'){to.append(c.cloneNode(true));continue}
      if(!ok(c)||c.ariaHidden=='true'&&!c.querySelector('img')&&tag!='img')continue;
      if(tag=='img'){to.append(image(c));continue}
      if(tag=='br'||tag=='hr'||tag=='wbr'){to.append(el(tag));continue}
      if(tag=='pre'){ // highlighters lay lines out in many ways; what is on screen is right
        const k=c.cloneNode(true),extra=k.querySelectorAll('button');extra.forEach(b=>b.remove());
        to.append(el('pre',{},extra.length?k.textContent:c.innerText));continue;
      }
      if(/^(ul|ol|div|section|table)$/.test(tag)&&c.querySelectorAll('a').length>3&&linked(c)>c.textContent.trim().length*.7&&w(c)<w(root)*.3)continue;
      if(!KEEP.test(tag)&&/^(inline$|contents)/.test(getComputedStyle(c).display)){copy(c,to);continue}
      const x=el(KEEP.test(tag)?tag=='h1'?'h2':tag:'div');
      if(c.id)x.id=c.id;
      if(c.hasAttribute('dir'))x.dir=c.dir;
      if(c.lang)x.lang=c.lang;
      if(tag=='a'&&/^(https?|mailto):/.test(c.href))x.href=c.href;
      if(tag=='ol'&&c.hasAttribute('start'))x.start=c.start;
      if(tag=='details')x.open=true;
      if(tag=='td'||tag=='th'){x.colSpan=c.colSpan;x.rowSpan=c.rowSpan}
      copy(c,x);
      if(x.textContent.trim()||x.querySelector('img,math')||tag=='td'||tag=='th')to.append(x);
    }
  };
  const body=el('div');copy(root,body);
  const text=body.textContent,rtl=(text.match(/[\u0590-\u08ff]/g)||[]).length;
  return{title,body,by:meta('author')||'',rtl:rtl>text.length*.3,lang:document.documentElement.lang};
};
"#;

const READER: &str = r#"(back,ink,accent,keep,stay)=>{
  if(A.reader?.isConnected){if(stay)return'';A.close();return'off'}
  const a=article();if(!a)return'none';
  // size, font, width, colours, space between lines, one line at a time, speed and voice of reading aloud
  const K=A.keep=A.keep||keep,save=()=>window.chrome?.webview?.postMessage('reader '+K.join(' '));
  const h=host('position:static'),r=A.root=h.attachShadow({mode:'closed'}),n=words(a.body.textContent);
  css(r,`dialog{all:unset;direction:ltr;position:fixed;inset:0;overflow:auto;overscroll-behavior:contain;scrollbar-color:color-mix(in srgb,var(--i) 40%,var(--b)) var(--b);background:var(--b);color:var(--i);font:var(--size)/var(--gap) var(--face);overflow-wrap:break-word}
    dialog:not([open]){display:none}
    .bar{position:sticky;top:0;z-index:1;display:flex;gap:6px;justify-content:flex-end;padding:10px 16px;background:var(--b);font:600 14px 'Segoe UI',sans-serif}
    button{all:unset;box-sizing:border-box;min-width:36px;padding:7px 10px;text-align:center;border-radius:8px;cursor:pointer;background:color-mix(in srgb,var(--i) 10%,var(--b))}
    button:hover{background:color-mix(in srgb,var(--i) 20%,var(--b))} button:focus-visible,a:focus-visible{outline:2px solid var(--a);outline-offset:2px}
    .more{position:sticky;top:56px;z-index:1;display:grid;grid-template-columns:auto auto;gap:10px 14px;align-items:center;width:max-content;margin:0 16px 0 auto;padding:14px 16px;border-radius:12px;background:color-mix(in srgb,var(--i) 10%,var(--b));font:14px 'Segoe UI',sans-serif;float:right} .more[hidden]{display:none}
    select{font:inherit;color:var(--i);background:var(--b);border:1px solid color-mix(in srgb,var(--i) 45%,var(--b));border-radius:6px;padding:5px 8px;max-width:220px} select:focus-visible{outline:2px solid var(--a)}
    .line{position:fixed;left:0;right:0;height:calc(var(--size)*var(--gap)*2.2);pointer-events:none;box-shadow:0 0 0 200vmax color-mix(in srgb,var(--b) 82%,transparent)} .line[hidden]{display:none}
    article{max-width:var(--wide);margin:0 auto;padding:16px 24px 96px} .top{font-size:1.9em;line-height:1.25;margin:0 0 .4em;text-wrap:balance}
    .note{font:14px 'Segoe UI',sans-serif;color:color-mix(in srgb,var(--i) 72%,var(--b));margin:0 0 2em}
    h2,h3,h4,h5,h6{line-height:1.3;margin:1.6em 0 .5em} h2{font-size:1.4em} h3{font-size:1.2em} h4,h5,h6{font-size:1em}
    p,ul,ol,dl,blockquote,pre,figure,table{margin:0 0 1.1em} ul,ol{padding-inline-start:1.5em} li{margin:.3em 0}
    a{color:var(--a)} img{max-width:100%;height:auto;border-radius:6px} figure img{display:block;margin:0 auto}
    figcaption,caption{font-size:.85em;color:color-mix(in srgb,var(--i) 72%,var(--b));margin-top:.5em}
    blockquote{margin-inline:0;padding-inline-start:1em;border-inline-start:3px solid var(--a)}
    pre,code,kbd,samp{font-family:Consolas,monospace;font-size:.9em;background:color-mix(in srgb,var(--i) 8%,var(--b));border-radius:6px} code,kbd,samp{padding:.1em .3em}
    pre{padding:1em;overflow:auto;direction:ltr;text-align:left;white-space:pre;overflow-wrap:normal} table{display:block;overflow:auto;border-collapse:collapse;font-size:.9em}
    td,th{border:1px solid color-mix(in srgb,var(--i) 25%,var(--b));padding:.4em .6em;text-align:start;vertical-align:top}
    hr{border:0;border-top:1px solid color-mix(in srgb,var(--i) 25%,var(--b));margin:2em 0} sup,sub{line-height:0} mark{background:var(--a);color:var(--b)}`);
  const bar=el('div',{className:'bar'}),line=el('div',{className:'line',hidden:true});
  const d=el('dialog',{ariaLabel:'Reading view',tabIndex:-1,autofocus:true});
  const LOOKS=[[back,ink,accent],['#fff','#1a1a1a','#0b57d0'],['#f4ecd8','#4a3b2a','#8a4b08'],['#23252a','#d5d7dc','#8ab4f8'],['#000','#c4c4c4','#8ab4f8']];
  const show=()=>{
    const [b,i,a]=LOOKS[K[3]]||LOOKS[0],set={b,i,a,size:K[0]+'px',wide:['700px','520px','1000px'][K[2]]||'700px',gap:['1.65','2.1','1.35'][K[4]]||'1.65',
      face:["Georgia,'Times New Roman',serif","'Segoe UI',system-ui,sans-serif","Verdana,sans-serif","'Comic Sans MS',cursive"][K[1]]||'serif'};
    for(const k in set)d.style.setProperty('--'+k,set[k]);line.hidden=!K[5];
  };
  const change=(i,v)=>{K[i]=v;show();save()};
  const grow=by=>()=>change(0,Math.min(40,Math.max(12,K[0]+by)));
  const more=el('div',{className:'more',hidden:true}),choice=(name,i,list)=>{
    const s=el('select',{ariaLabel:name},...list.map(([t,v])=>el('option',{textContent:t,value:v})));
    s.value=K[i];if(s.selectedIndex<0)s.selectedIndex=0;s.onchange=()=>change(i,+s.value);more.append(el('span',{textContent:name}),s);
  };
  const of=(...t)=>t.map((t,i)=>[t,i]);
  const fill=()=>{
    more.replaceChildren();
    choice('Font',1,of('Serif','Sans','Verdana','Comic Sans'));choice('Width',2,of('Normal','Narrow','Wide'));choice('Colours',3,of('Like Aqualite','White','Paper','Grey','Black'));
    choice('Lines',4,of('Normal','Far apart','Close'));choice('Focus',5,of('Whole page','A few lines'));
    choice('Reading speed',6,[['Normal',100],['Slow',75],['Fast',130],['Faster',170],['Fastest',220]]);
    const v=speechSynthesis.getVoices();if(v.length)choice('Voice',7,[['Chosen by language',0],...v.map(v=>[v.name.replace(/^Microsoft /,''),voiceId(v)])]);
  };
  d.addEventListener('mousemove',e=>line.style.top=`calc(${e.clientY}px - var(--size)*var(--gap)*1.1)`);
  A.close=()=>{d.close();h.remove();A.reader=A.root=null};
  bar.append(el('button',{textContent:'A−',ariaLabel:'Smaller text',onclick:grow(-2)}),el('button',{textContent:'A+',ariaLabel:'Larger text',onclick:grow(2)}),el('button',{textContent:'Options',onclick:()=>{fill();more.hidden=!more.hidden}}),el('button',{textContent:'✕',ariaLabel:'Close reading view',onclick:()=>A.close()}));
  const min=Math.max(1,Math.round((n.all-n.cjk)/230+n.cjk/500));
  const note=el('p',{className:'note',dir:'ltr',textContent:[a.by,location.host,min+' min read'].filter(Boolean).join(' · ')});
  if(a.rtl)note.style.textAlign='right';
  const text=el('article',{dir:a.rtl?'rtl':'ltr',lang:a.lang},el('h1',{className:'top',textContent:a.title}),note,...a.body.childNodes);
  d.append(bar,more,text,line);r.append(d);show();
  // links to a footnote stay in this view instead of moving the page underneath
  text.addEventListener('click',e=>{const l=e.target.closest('a');if(l?.hash&&l.href.split('#')[0]==location.href.split('#')[0]){e.preventDefault();let id=l.hash.slice(1);try{id=decodeURIComponent(id)}catch{}r.getElementById(id)?.scrollIntoView()}});
  d.addEventListener('cancel',e=>{e.preventDefault();A.close()});
  // keys must not reach the page's own shortcuts
  for(const k of ['keydown','keyup','keypress'])h.addEventListener(k,e=>{e.stopPropagation();if(k=='keydown'&&e.key=='Escape'){e.preventDefault();A.close()}});
  document.documentElement.append(A.reader=h);d.showModal();d.focus({preventScroll:true});d.scrollTop=0;
  return'on';
}"#;

const READ_ALOUD: &str = r#"(lang,keep)=>{
  const S=window.speechSynthesis;if(!S)return'none';
  if(A.voice){A.voice=null;S.cancel();return'off'}
  const inline=/^(a|em|strong|b|i|u|s|del|ins|mark|small|sub|abbr|cite|time|code|kbd|samp|var|dfn|q|ruby|span)$/;
  const say=n=>n.nodeType==3?n.data:/^(pre|sup|rt|rp|math)$/.test(n.localName)?' ':[...n.childNodes].map(say).join('')+(inline.test(n.localName)?'':'\n');
  let text=(A.root?.getSelection?.()||getSelection()).toString().trim();
  if(!text){const a=article();if(!a)return'none';text=a.title+'\n'+say(a.body)}
  // the page's language is often wrong or missing, its letters aren't
  const script=[['he',/[\u0590-\u05ff]/g],['ar',/[\u0600-\u06ff]/g],['ru',/[\u0400-\u04ff]/g],['ja',/[\u3040-\u30ff]/g],['ko',/[\uac00-\ud7af]/g],['zh',/[\u4e00-\u9fff]/g]].find(([,r])=>(text.match(r)||[]).length>text.length*.3);
  const page=document.documentElement.lang;
  lang=lang||(script&&!page.startsWith(script[0])?script[0]:page)||navigator.language;
  let cut;try{cut=new Intl.Segmenter(lang,{granularity:'sentence'})}catch{lang=navigator.language;cut=new Intl.Segmenter(lang,{granularity:'sentence'})}
  // the engine goes silent in pieces longer than about 15 seconds
  const parts=text.split(/\n+/).flatMap(l=>[...cut.segment(l.replace(/\s+/g,' '))].flatMap(s=>s.segment.match(/\S.{0,219}(?=\s|$)|\S.{0,219}/g)||[])).filter(p=>/[\p{L}\p{N}]/u.test(p));
  if(!parts.length)return'none';
  const me=A.voice={},next=()=>{
    if(A.voice!=me)return;
    if(!parts.length){A.voice=null;return}
    const u=me.now=new SpeechSynthesisUtterance(parts.shift());u.lang=lang;const K=A.keep||keep,v=S.getVoices().find(v=>voiceId(v)==K[7]);if(v&&v.lang.slice(0,2)==lang.slice(0,2))u.voice=v;u.rate=K[6]/100;u.onend=next;u.onerror=()=>{if(A.voice==me)A.voice=null};S.speak(u);
  };
  addEventListener('pagehide',()=>{if(A.voice==me){A.voice=null;S.cancel()}},{once:true});
  S.cancel();next();return'on';
}"#;

/// Into the small window when its tab is left while it plays, and back.
const PIP_AUTO: &str = r#"async out=>{
  if(!out){if(A.small&&document.pictureInPictureElement==A.small)await document.exitPictureInPicture();A.small=null;return''}
  const v=video();if(!v||v.paused||v.muted||v.readyState<3||document.pictureInPictureElement)return'';
  try{await v.requestPictureInPicture();A.small=v}catch{}return'';
}"#;

const PLAY: &str = r#"()=>{
  const all=deep('video,audio'),on=all.filter(m=>!m.paused&&!m.ended);
  if(on.length){on.forEach(m=>m.pause());A.held=on;return'off'}
  const back=(A.held||[]).filter(m=>m.isConnected);if(!back.length){const m=video()||all[0];if(m)back.push(m)}
  back.forEach(m=>m.play());return back.length?'on':'none';
}"#;

/// Some seconds on or back, or with 0 to the end.
const SEEK: &str = r#"by=>{const v=video();if(!v)return'none';if(by)v.currentTime+=by;else if(isFinite(v.duration))v.currentTime=v.duration;else return'live';return'on'}"#;

const COLOUR: &str = r#"async()=>{if(!window.EyeDropper)return'none';try{return(await new EyeDropper().open()).sRGBHex}catch{return''}}"#;

/// Draw a box: left, top, width and height on the page.
const AREA: &str = r#"tip=>new Promise(done=>{
  const h=host('position:fixed;inset:0;width:100vw;height:100vh;background:transparent;cursor:crosshair;z-index:2147483647'),r=h.attachShadow({mode:'closed'});
  css(r,`i{position:fixed;display:none;box-sizing:border-box;border:2px solid #fff;outline:1px solid #000;box-shadow:0 0 0 200vmax #0006} b{position:fixed;left:8px;bottom:8px;padding:6px 10px;border-radius:8px;background:#111;color:#fff;font:600 13px 'Segoe UI',sans-serif}`);
  const box=el('i');r.append(box,el('b',{textContent:tip}));let from;
  const at=e=>[Math.min(from[0],e.clientX),Math.min(from[1],e.clientY),Math.abs(e.clientX-from[0]),Math.abs(e.clientY-from[1])];
  const end=v=>{h.remove();removeEventListener('keydown',key,true);requestAnimationFrame(()=>requestAnimationFrame(()=>done(v)))};
  const key=e=>{if(e.key=='Escape'){e.preventDefault();e.stopImmediatePropagation();end(null)}};
  h.onpointerdown=e=>{e.preventDefault();from=[e.clientX,e.clientY];h.setPointerCapture(e.pointerId)};
  h.onpointermove=e=>{if(!from)return;const [x,y,w,t]=at(e);Object.assign(box.style,{display:'block',left:x+'px',top:y+'px',width:w+'px',height:t+'px'})};
  h.onpointerup=e=>{if(!from)return;const [x,y,w,t]=at(e);end([x+scrollX,y+scrollY,w,t])};
  addEventListener('keydown',key,true);h.popover='manual';(document.querySelector('dialog:modal')||document.documentElement).append(h);h.showPopover();
})"#;

const PIP: &str = r#"async()=>{
  for(const d of new Set([document,...deep('video').map(v=>v.ownerDocument)]))if(d.pictureInPictureElement){await d.exitPictureInPicture();return'off'}
  const v=video();if(!v)return'none';
  v.disablePictureInPicture=false;
  try{await v.requestPictureInPicture();return'on'}catch{return'none'}
}"#;

const PICKER: &str = r#"()=>{
  if(A.pick){A.pick();return'off'}
  if(!document.body)return'none';
  const random=s=>s.length>40||/[^\w-]/.test(s)||s.split(/[-_]+/).some(t=>/\d{4}|\d[a-z]/i.test(t)||/^[^aeiouy\d]{5,}$/i.test(t)||(p=>p.length>2&&t.length/p.length<3)(t.match(/[A-Z]?[a-z]+|[A-Z]+/g)||[]));
  const state=/^(is|has|js)-|^(active|hover|focus|open|opened|visible|show|shown|selected|current|loaded|loading)$/;
  const only=(s,e)=>{const f=document.querySelectorAll(s);return f.length==1&&f[0]==e};
  const name=e=>{
    const id='#'+CSS.escape(e.id);if(e.id&&!random(e.id)&&only(id,e))return id;
    const tag=CSS.escape(e.localName),c=[...e.classList].filter(c=>!random(c)&&!state.test(c)).map(c=>'.'+CSS.escape(c));
    return c.map(c=>tag+c).find(s=>only(s,e))||tag+c.slice(0,3).join('');
  };
  const selector=e=>{
    let s='';
    for(let x=e;x!=document.body&&x!=document.documentElement;x=x.parentElement){
      let p=name(x);const rest=s&&' > '+s;
      if(only(p+rest,e))return p+rest;
      const kin=[...x.parentElement.children];
      if(kin.some(y=>y!=x&&y.matches(p)))p+=`:nth-of-type(${kin.filter(y=>y.localName==x.localName).indexOf(x)+1})`;
      s=p+rest;if(only(s,e))return s;
    }
    return(document.body.contains(e)?'body > ':'html > ')+s;
  };
  // our own layer takes the mouse, so the page can't react and frames can be picked too
  const h=host('position:fixed;inset:0;width:100vw;height:100vh;background:transparent;cursor:crosshair;z-index:2147483647'),r=h.attachShadow({mode:'closed'});
  css(r,`i{position:fixed;display:none;box-sizing:border-box;border:2px solid #e5484d;background:#e5484d33} b{position:fixed;left:8px;bottom:8px;max-width:90vw;padding:6px 10px;border-radius:8px;background:#111;color:#fff;font:600 13px 'Segoe UI',sans-serif;overflow-wrap:anywhere}`);
  const box=el('i'),tip=el('b',{textContent:'Click what you want to hide. Alt + wheel: larger or smaller. Esc: stop'});r.append(box,tip);
  let x=-1,y=-1,under,up=0,hit;
  const top=e=>!e||e==document.body||e==document.documentElement;
  const aim=()=>{
    let t=document.elementsFromPoint(x,y).find(e=>e!=h);
    while(t?.ownerSVGElement)t=t.ownerSVGElement;
    if(t!=under){under=t;up=0}
    for(let i=0;i<up;i++){if(top(t?.parentElement)){up=i;break}t=t.parentElement}
    hit=top(t)?null:t;box.style.display=hit?'block':'none';
    if(!hit)return;
    const b=hit.getBoundingClientRect();
    Object.assign(box.style,{left:b.left+'px',top:b.top+'px',width:b.width+'px',height:b.height+'px'});tip.textContent=selector(hit);
  };
  const block=e=>{e.preventDefault();e.stopImmediatePropagation()};
  const on={
    mousemove(e){x=e.clientX;y=e.clientY;aim()},
    scroll(){if(x>=0)aim()},
    wheel(e){if(!e.altKey)return;e.preventDefault();up=Math.max(0,up+(e.deltaY<0?1:-1));aim()},
    keydown(e){if(e.key=='Escape'){stop();block(e)}else if(e.key=='Alt')e.preventDefault()},
    click(e){block(e);x=e.clientX;y=e.clientY;aim();if(!hit)return;const s=selector(hit);stop();css(document,s+'{display:none!important}');window.chrome?.webview?.postMessage('hide '+s)},
  };
  for(const k of ['mousedown','mouseup','pointerdown','pointerup','contextmenu','auxclick','dblclick'])on[k]=block;
  const stop=A.pick=()=>{for(const k in on)removeEventListener(k,on[k],true);h.remove();A.pick=null};
  for(const k in on)addEventListener(k,on[k],{capture:true,passive:false});
  h.popover='manual';h.tabIndex=-1;
  (document.querySelector('dialog:modal')||document.documentElement).append(h); // outside an open dialog nothing can be clicked
  h.showPopover();h.focus({preventScroll:true});return'on';
}"#;

const ALLOW_COPY: &str = r#"()=>{
  if(A.copy)return'on';A.copy=true;
  css(document,'*,*::before,*::after{user-select:text!important;-webkit-user-select:text!important} button,button *{user-select:auto!important;-webkit-user-select:auto!important} ::selection{background:Highlight!important;color:HighlightText!important}');
  const quiet=e=>e.stopImmediatePropagation();
  for(const k of ['contextmenu','selectstart','copy','cut','dragstart'])addEventListener(k,quiet,true);
  for(const k of ['keydown','keypress','keyup'])addEventListener(k,e=>{if((e.ctrlKey||e.metaKey)&&/^[acx]$/i.test(e.key))quiet(e)},true);
  for(const o of [window,document,document.documentElement,document.body])if(o)for(const k of ['oncontextmenu','onselectstart','oncopy','oncut','ondragstart','onmousedown'])o[k]=null;
  return'on';
}"#;

const PAGE_INFO: &str = r#"()=>{
  const meta=(...n)=>n.map(n=>document.querySelector(`meta[name="${n}" i],meta[property="${n}" i],meta[http-equiv="${n}" i]`)?.content.trim()).find(Boolean)?.slice(0,1000)||'';
  const seen=Date.parse(document.lastModified),said=meta('article:modified_time','og:updated_time','last-modified');
  return{title:document.title.slice(0,500),address:location.href,description:meta('description','og:description'),words:words(document.body?.innerText||'').all,
    language:document.documentElement?.lang||meta('content-language'),
    // without a date from the server the engine answers with the current time
    modified:said||(Math.abs(Date.now()-seen)<3000?'':new Date(seen).toISOString()),
    canonical:document.querySelector('link[rel~=canonical i]')?.href||'',
    feeds:[...document.querySelectorAll('link[rel~=alternate i]')].filter(l=>/rss|atom|feed\+json/i.test(l.type)&&/^https?:/.test(l.href)).slice(0,20).map(l=>({title:l.title,address:l.href})),
    images:document.images.length,links:document.links.length};
}"#;

const UNSTICK: &str = r#"()=>{
  if(!document.body)return 0;
  const b=document.body,all=b.textContent.length,view=innerWidth*innerHeight;let n=0;
  for(const d of deep('dialog:modal')){d.close();n++}
  for(const e of deep('*')){
    if(e.ownerDocument!=document||e==b||!e.checkVisibility({visibilityProperty:true}))continue;
    const c=getComputedStyle(e);
    // a bar that no longer sticks covers nothing, and nothing is lost
    if(c.position=='sticky'){if(!/^(th|td|thead|tr)$/.test(e.localName)){e.style.setProperty('position','static','important');n++}continue}
    const cover=c.position=='absolute'&&c.zIndex>99&&area(e)>view*.5&&/cookie|consent|accept|agree|subscribe|sign up/i.test(e.textContent);
    if(c.position!='fixed'&&!cover)continue;
    // some sites put the whole page, or the player, in a fixed box
    if(e.textContent.length>Math.max(2000,all*.5)&&area(e)>view*.5||[...e.querySelectorAll('video')].some(v=>!v.paused&&!v.muted))continue;
    e.style.setProperty('display','none','important');n++;
  }
  const held=getComputedStyle(b).position=='fixed'?-parseFloat(getComputedStyle(b).top)||0:0;
  for(const e of [document.documentElement,b]){
    const c=getComputedStyle(e);
    if(/hidden|clip/.test(c.overflowY))e.style.setProperty('overflow','visible','important');
    if(c.position=='fixed')e.style.setProperty('position','static','important');
    if(c.touchAction=='none')e.style.setProperty('touch-action','auto','important');
  }
  if(held)scrollTo({top:held,behavior:'instant'});
  for(const e of b.children){e.inert=false;if(/blur/.test(getComputedStyle(e).filter))e.style.setProperty('filter','none','important')}
  return n;
}"#;

fn run(parts: &str, code: &str, args: &[Value]) -> String {
    let args: Vec<String> = args.iter().map(Value::to_string).collect();
    format!("(()=>{{{BASE}{parts}return({code})({})}})()", args.join(","))
}

/// Parameters for `CallDevToolsProtocolMethod("Runtime.evaluate")`: `ExecuteScript` neither waits for an
/// answer that comes later nor counts as a click, and picture in picture and speech need that.
pub fn evaluate(js: &str) -> String {
    json!({ "expression": js, "userGesture": true, "awaitPromise": true, "returnByValue": true }).to_string()
}

/// Reading view on or off: "on", "off", or "none" without an article. Colours like `#1b1b1b`.
/// With `stay` it only opens.
pub fn reader(back: &str, text: &str, accent: &str, keep: [u32; 8], stay: bool) -> String {
    run(ARTICLE, READER, &[back.into(), text.into(), accent.into(), json!(keep), stay.into()])
}

/// Read the selection or else the article aloud, or stop: "on", "off", "none". Run it through `evaluate`.
/// Windows speaks this itself, so muting the tab or `--mute-audio` may not silence it.
pub fn read_aloud(lang: Option<&str>, keep: [u32; 8]) -> String {
    run(ARTICLE, READ_ALOUD, &[lang.into(), json!(keep)])
}

/// How the user likes the reader view, from "19 0 0 0 0 0 100 0"; see `READER` for what is what.
pub fn reader_options(text: &str) -> Option<[u32; 8]> {
    let k: [u32; 8] = text.split(' ').map(|n| n.parse().ok()).collect::<Option<Vec<u32>>>()?.try_into().ok()?;
    ((12..=40).contains(&k[0]) && k[1..6].iter().all(|n| *n < 10) && (50..=400).contains(&k[6]) && k[7] < 1_000_003).then_some(k)
}

pub fn pip_auto(out: bool) -> String {
    run("", PIP_AUTO, &[out.into()])
}

pub fn play_pause() -> String {
    run("", PLAY, &[])
}

pub fn seek(by: i32) -> String {
    run("", SEEK, &[by.into()])
}

pub fn colour() -> String {
    run("", COLOUR, &[])
}

pub fn area(tip: &str) -> String {
    run("", AREA, &[tip.into()])
}

/// The main video in a small window of its own, and back: "on", "off", "none". Run it through `evaluate`.
pub fn pip() -> String {
    run("", PIP, &[])
}

/// Pick something to hide; posts "hide <selector>". Any page can post that too: only listen while picking.
pub fn picker() -> String {
    run("", PICKER, &[])
}

/// Let the user select, copy and right-click where a page blocks it. Lasts until the page is reloaded.
pub fn allow_copy() -> String {
    run("", ALLOW_COPY, &[])
}

/// An object, so `ExecuteScript` answers with its JSON: title, address, description, words, language,
/// modified, canonical, feeds [{title, address}], images, links. The text is the page's own: don't trust it.
pub fn page_info() -> String {
    run("", PAGE_INFO, &[])
}

/// Remove bars and overlays that cover the page and let it scroll again. Answers how many there were.
pub fn unstick() -> String {
    run("", UNSTICK, &[])
}

/// Set the speed of every video and sound on the page; answers the speed, or "none".
pub fn video_speed(speed: f64) -> String {
    let speed = if speed.is_finite() { speed.clamp(0.0625, 16.) } else { 1. }; // the engine throws outside this
    run("", "r=>{const l=deep('video,audio');for(const v of l)v.defaultPlaybackRate=v.playbackRate=r;return l.length?r:'none'}", &[speed.into()])
}

/// Where a page leads that only counts the click, or shows a copy of the real one.
pub fn skip_hops(url: &str) -> Option<String> {
    const HOPS: [(&str, &str, &[&str]); 13] = [("google.com", "/url", &["q", "url"]), ("l.facebook.com", "/l.php", &["u"]), ("lm.facebook.com", "/l.php", &["u"]), ("l.instagram.com", "/", &["u"]),
        ("out.reddit.com", "/", &["url"]), ("youtube.com", "/redirect", &["q"]), ("steamcommunity.com", "/linkfilter/", &["u", "url"]), ("duckduckgo.com", "/l/", &["uddg"]),
        ("vk.com", "/away.php", &["to"]), ("slack-redir.net", "/link", &["url"]), ("linkedin.com", "/safety/go", &["url"]), ("t.umblr.com", "/redirect", &["z"]), ("l.messenger.com", "/l.php", &["u"])];
    let mut at = url.to_string();
    for _ in 0..3 {
        let host = crate::store::host(&at).to_ascii_lowercase();
        let host = host.strip_prefix("www.").unwrap_or(&host);
        let Some(rest) = at.split_once("://").filter(|a| a.0.starts_with("http")).map(|a| &a.1[a.1.find('/').unwrap_or(a.1.len())..]) else { break };
        let (path, query) = rest.split('#').next().unwrap_or("").split_once('?').unwrap_or((rest, ""));
        let copy = if host.starts_with("google.") { rest.strip_prefix("/amp/s/") } else if host.ends_with(".cdn.ampproject.org") { rest.strip_prefix("/c/s/").or(rest.strip_prefix("/v/s/")) } else { None };
        let next = match copy {
            Some(real) if real.split('/').next().is_some_and(|h| h.contains('.')) => Some(format!("https://{real}")),
            _ => HOPS.iter().find(|h| h.0 == host && h.1.trim_end_matches('/') == path.trim_end_matches('/')).and_then(|h| {
                query.split('&').filter_map(|p| p.split_once('=')).find(|p| h.2.contains(&p.0)).and_then(|p| crate::store::unescape(p.1, true))
            }).filter(|u| u.starts_with("https://") || u.starts_with("http://")),
        };
        match next {
            Some(n) => at = n,
            None => break,
        }
    }
    (at != url).then_some(at)
}

/// The address without the parts that only follow people around. Everything else stays byte for byte.
pub fn clean_url(url: &str) -> String {
    const START: [&str; 9] = ["utm_", "oly_", "hsa_", "mtm_", "pk_", "piwik_", "__cft__", "pf_rd_", "pd_rd_"];
    const NAMES: [&str; 45] = ["fbclid", "gclid", "gclsrc", "gbraid", "wbraid", "msclkid", "dclid", "mc_eid", "mc_cid", "igshid", "igsh",
        "_hsenc", "_hsmi", "__hstc", "__hsfp", "__hssc", "hsctatracking", "yclid", "ysclid", "twclid", "ttclid", "vero_id", "vero_conv",
        "mkt_tok", "s_cid", "wickedid", "_openstat", "rb_clickid", "epik", "li_fat_id", "srsltid", "_gl", "ml_subscriber",
        "ml_subscriber_hash", "_kx", "_branch_match_id", "_branch_referrer", "irclickid", "guce_referrer", "guce_referrer_sig",
        "__tn__", "mibextid", "dm_i", "s_kwcid", "ef_id"];
    const SITES: [(&str, &[&str]); 6] = [("youtube.com", &["si", "pp", "feature"]), ("youtu.be", &["si", "feature"]), ("spotify.com", &["si"]),
        ("x.com", &["s", "t"]), ("twitter.com", &["s", "t"]), ("reddit.com", &["share_id", "rdt"])];
    if !url.get(..4).is_some_and(|s| s.eq_ignore_ascii_case("http")) {
        return url.into();
    }
    let (page, fragment) = url.split_at(url.find('#').unwrap_or(url.len()));
    let Some((path, query)) = page.split_once('?') else { return url.into() };
    let host = crate::store::host(url).to_ascii_lowercase();
    let site = SITES.iter().find(|(s, _)| host.strip_suffix(s).is_some_and(|h| h.is_empty() || h.ends_with('.'))).map_or(&[][..], |s| s.1);
    let tracks = |p: &str| {
        let name = p.split('=').next().unwrap_or_default().to_ascii_lowercase();
        START.iter().any(|s| name.starts_with(s)) || NAMES.contains(&name.as_str()) || site.contains(&name.as_str())
    };
    if !query.split('&').any(tracks) {
        return url.into();
    }
    let kept = query.split('&').filter(|p| !tracks(p)).collect::<Vec<_>>().join("&");
    format!("{path}{}{kept}{fragment}", if kept.is_empty() { "" } else { "?" })
}

/// Google Translate's own copy of a page, in `lang` (such as "he" or "en").
pub fn translate_url(url: &str, lang: &str) -> String {
    let enc = |s: &str| s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect::<String>();
    format!("https://translate.google.com/translate?sl=auto&tl={}&u={}", enc(lang), enc(url))
}

/// QR code of `text`, rows of dark = true, without the empty edge of 4 it needs around it.
/// `None` above 213 bytes, the most version 10 holds at level M.
pub fn qr(text: &str) -> Option<Vec<Vec<bool>>> {
    // for each version: check bytes in a block, blocks, data bytes in all
    const M: [(usize, usize, usize); 10] = [(10, 1, 16), (16, 1, 28), (26, 1, 44), (18, 2, 64), (24, 2, 86), (16, 4, 108), (18, 4, 124), (22, 4, 154), (22, 5, 182), (26, 5, 216)];
    let len_bits = |v: usize| if v < 10 { 8 } else { 16 };
    let v = (1..=10).find(|&v| 4 + len_bits(v) + text.len() * 8 <= M[v - 1].2 * 8)?;
    let ((check, blocks, room), n) = (M[v - 1], 17 + 4 * v);

    let mut bits = vec![];
    let mut put = |value: usize, count: usize| bits.extend((0..count).rev().map(|i| value >> i & 1 == 1));
    put(4, 4);
    put(text.len(), len_bits(v));
    text.bytes().for_each(|b| put(b as usize, 8));
    bits.resize((bits.len() + 4).min(room * 8).next_multiple_of(8), false);
    let mut data: Vec<u8> = bits.chunks(8).map(|c| c.iter().fold(0, |a, &b| a << 1 | b as u8)).collect();
    data.extend([0xEC, 0x11].iter().cycle().take(room - data.len()));

    let mul = |a: u8, b: u8| (0..8).rev().fold(0u8, |z, i| (z << 1) ^ ((z >> 7) * 0x1D) ^ ((b >> i & 1) * a));
    let mut divisor = vec![0u8; check];
    divisor[check - 1] = 1;
    let mut root = 1;
    for _ in 0..check {
        for j in 0..check {
            divisor[j] = mul(divisor[j], root) ^ divisor.get(j + 1).unwrap_or(&0);
        }
        root = mul(root, 2);
    }
    let (short, long) = (room / blocks, room % blocks); // the last `long` blocks hold one byte more
    let (mut parts, mut checks, mut at) = (vec![], vec![], 0);
    for b in 0..blocks {
        let part = &data[at..at + short + (b >= blocks - long) as usize];
        at += part.len();
        let mut rest = vec![0u8; check];
        for &d in part {
            let f = d ^ rest.remove(0);
            rest.push(0);
            rest.iter_mut().zip(&divisor).for_each(|(r, &d)| *r ^= mul(d, f));
        }
        parts.push(part);
        checks.push(rest);
    }
    let mut words: Vec<u8> = (0..=short).flat_map(|i| parts.iter().filter_map(move |p| p.get(i).copied())).collect();
    words.extend((0..check).flat_map(|i| checks.iter().map(move |c| c[i])));

    // `None`: still free for data
    let mut grid: Vec<Vec<Option<bool>>> = vec![vec![None; n]; n];
    for i in 0..n {
        grid[6][i] = Some(i % 2 == 0);
        grid[i][6] = Some(i % 2 == 0);
    }
    for (cx, cy) in [(3, 3), (n as i32 - 4, 3), (3, n as i32 - 4)] {
        for (dx, dy) in (-4i32..=4).flat_map(|x| (-4i32..=4).map(move |y| (x, y))) {
            let (x, y, ring) = (cx + dx, cy + dy, dx.abs().max(dy.abs()));
            if (0..n as i32).contains(&x) && (0..n as i32).contains(&y) {
                grid[y as usize][x as usize] = Some(ring != 2 && ring != 4);
            }
        }
    }
    let marks: &[usize] = [&[][..], &[6, 18], &[6, 22], &[6, 26], &[6, 30], &[6, 34], &[6, 22, 38], &[6, 24, 42], &[6, 26, 46], &[6, 28, 50]][v - 1];
    for (&x, &y) in marks.iter().flat_map(|x| marks.iter().map(move |y| (x, y))) {
        if (x, y) != (6, 6) && (x, y) != (6, n - 7) && (x, y) != (n - 7, 6) {
            for (dx, dy) in (0..5usize).flat_map(|x| (0..5usize).map(move |y| (x, y))) {
                grid[y + dy - 2][x + dx - 2] = Some(dx.abs_diff(2).max(dy.abs_diff(2)) != 1);
            }
        }
    }
    let remainder = |value: u32, by: u32, len: u32| (0..len).fold(value, |r, _| r << 1 ^ (r >> (len - 1)) * by);
    if v >= 7 {
        let bits = (v as u32) << 12 | remainder(v as u32, 0x1F25, 12);
        for i in 0..18 {
            let (a, b, dark) = (n - 11 + i % 3, i / 3, Some(bits >> i & 1 == 1));
            grid[a][b] = dark;
            grid[b][a] = dark;
        }
    }
    let format = |g: &mut Vec<Vec<Option<bool>>>, mask: u32| {
        let bits = (mask << 10 | remainder(mask, 0x537, 10)) ^ 0x5412; // level M is 00
        for i in 0..15 {
            let dark = Some(bits >> i & 1 == 1);
            let (x, y) = match i { 0..=5 => (8, i), 6 => (8, 7), 7 => (8, 8), 8 => (7, 8), _ => (14 - i, 8) };
            g[y][x] = dark;
            let (x, y) = if i < 8 { (n - 1 - i, 8) } else { (8, n - 15 + i) };
            g[y][x] = dark;
        }
        g[n - 8][8] = Some(true);
    };
    format(&mut grid, 0); // keeps its place free of data
    let mut free = vec![];
    for (turn, right) in (1..n).rev().step_by(2).map(|r| if r <= 6 { r - 1 } else { r }).enumerate() {
        for i in 0..n {
            let y = if turn % 2 == 0 { n - 1 - i } else { i };
            free.extend([(right, y), (right - 1, y)].into_iter().filter(|&(x, y)| grid[y][x].is_none()));
        }
    }
    let flips = |mask: u32, x: usize, y: usize| match mask {
        0 => (x + y) % 2,
        1 => y % 2,
        2 => x % 3,
        3 => (x + y) % 3,
        4 => (x / 3 + y / 2) % 2,
        5 => x * y % 2 + x * y % 3,
        6 => (x * y % 2 + x * y % 3) % 2,
        _ => ((x + y) % 2 + x * y % 3) % 2,
    } == 0;
    (0..8).map(|mask| {
        let mut g = grid.clone();
        format(&mut g, mask);
        for (i, &(x, y)) in free.iter().enumerate() {
            g[y][x] = Some(words.get(i / 8).is_some_and(|w| w >> (7 - i % 8) & 1 == 1) != flips(mask, x, y));
        }
        g.into_iter().map(|r| r.into_iter().map(|m| m == Some(true)).collect()).collect()
    }).min_by_key(penalty)
}

/// How hard a pattern is to scan, by the standard's four rules; the easiest one is used.
fn penalty(g: &Vec<Vec<bool>>) -> usize {
    const EYE: [bool; 11] = [true, false, true, true, true, false, true, false, false, false, false];
    let n = g.len();
    let mut total = 0;
    for turned in [false, true] {
        for a in 0..n {
            let line: Vec<bool> = (0..n).map(|b| if turned { g[b][a] } else { g[a][b] }).collect();
            total += line.chunk_by(|a, b| a == b).filter(|r| r.len() >= 5).map(|r| r.len() - 2).sum::<usize>();
            let line = [&[false; 4][..], &line, &[false; 4]].concat(); // the empty edge counts as light
            total += 40 * line.windows(11).filter(|w| w.iter().eq(&EYE) || w.iter().rev().eq(&EYE)).count();
        }
    }
    let square = |x: usize, y: usize| [g[y - 1][x], g[y][x - 1], g[y - 1][x - 1]] == [g[y][x]; 3];
    total += 3 * (1..n).map(|y| (1..n).filter(|&x| square(x, y)).count()).sum::<usize>();
    let dark = g.iter().flatten().filter(|&&d| d).count();
    total + 10 * (dark * 20).abs_diff(n * n * 10).div_ceil(n * n).saturating_sub(1)
}

/// The answer to a sum ("2*(3+4)", "80+15%") or a conversion ("10 km to mi"); `None` for anything that is
/// more likely a search, a date, a phone number or a version. A "=" at the end insists on a sum.
pub fn calc(input: &str) -> Option<String> {
    let s = input.trim().to_lowercase().replace(['×', '·'], "*").replace('÷', "/").replace('−', "-");
    if s.len() > 200 || !s.bytes().any(|b| b.is_ascii_digit()) {
        return None; // the length also bounds how deep brackets can go
    }
    if let Some(answer) = convert(&s) {
        return Some(answer);
    }
    let sum = s.strip_suffix('=');
    if sum.is_none() && ordinary(&s) {
        return None;
    }
    let mut p = Sum { s: sum.unwrap_or(&s).as_bytes(), at: 0, steps: 0 };
    let v = p.add()?;
    (p.peek().is_none() && p.steps > 0 && v.is_finite()).then(|| number(v, 12))
}

/// Numbers joined by - or / without spaces that people type for other reasons than sums.
fn ordinary(s: &str) -> bool {
    let sep = if s.contains('-') { '-' } else { '/' };
    let parts: Vec<&str> = s.split(sep).collect();
    if parts.len() < 2 || !parts.iter().all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit())) {
        return false;
    }
    let year = |p: &str| p.len() == 4 && (p.starts_with("19") || p.starts_with("20"));
    let phone = sep == '-' && parts[0].len() == 3 && parts[1].len() == 4;
    parts.len() > 2 || phone || parts.iter().any(|p| p.len() > 1 && p.starts_with('0')) || year(parts[0]) && (year(parts[1]) || parts[1].len() <= 2)
        || year(parts[1]) && parts[0].len() <= 2 || matches!(s, "24/7" | "9/11" | "7-11")
}

fn number(v: f64, digits: usize) -> String {
    let v: f64 = format!("{v:.*e}", digits - 1).parse().unwrap_or(v);
    if v != 0. && !(1e-6..1e15).contains(&v.abs()) { format!("{v:e}") } else { (v + 0.).to_string() }
}

/// Reads "1,234.5" too, but not "1,2" or "1.2.3".
fn parse_number(s: &str) -> Option<f64> {
    let whole = s.split('.').next()?;
    let grouped = whole.split(',').enumerate().all(|(i, g)| g.len() == 3 || i == 0 && (1..3).contains(&g.len()));
    if s.contains(',') && !(grouped && !s[whole.len()..].contains(',')) {
        return None;
    }
    s.replace(',', "").parse().ok()
}

struct Sum<'a> {
    s: &'a [u8],
    at: usize,
    steps: u32,
}

impl Sum<'_> {
    fn peek(&mut self) -> Option<u8> {
        while self.s.get(self.at) == Some(&b' ') {
            self.at += 1;
        }
        self.s.get(self.at).copied()
    }

    fn take(&mut self, any: &[u8]) -> Option<u8> {
        let c = self.peek().filter(|c| any.contains(c))?;
        self.at += 1;
        Some(c)
    }

    fn add(&mut self) -> Option<f64> {
        let mut v = self.times()?.0;
        while let Some(op) = self.take(b"+-") {
            self.steps += 1;
            let (r, percent) = self.times()?;
            let r = if percent { v * r } else { r }; // 80 + 15% is 92
            v = if op == b'+' { v + r } else { v - r };
        }
        Some(v)
    }

    /// The value, and whether it is a bare percentage.
    fn times(&mut self) -> Option<(f64, bool)> {
        let (mut v, mut percent) = self.signed()?;
        while let Some(op) = self.take(b"*/%") {
            self.steps += 1;
            percent = false;
            let r = self.signed()?.0;
            v = match op { b'*' => v * r, b'/' => v / r, _ => v % r };
        }
        Some((v, percent))
    }

    fn signed(&mut self) -> Option<(f64, bool)> {
        if self.take(b"-").is_some() {
            return self.signed().map(|(v, p)| (-v, p));
        }
        let mut v = if self.take(b"(").is_some() {
            let v = self.add()?;
            self.take(b")")?;
            v
        } else {
            self.peek()?;
            let len = self.s[self.at..].iter().take_while(|b| b.is_ascii_digit() || b".,".contains(b)).count();
            self.at += len;
            parse_number(std::str::from_utf8(&self.s[self.at - len..self.at]).ok()?)?
        };
        if self.take(b"^").is_some() {
            self.steps += 1;
            v = v.powf(self.signed()?.0);
        }
        let start = self.at;
        if self.take(b"%").is_some() {
            if !self.peek().is_some_and(|c| c.is_ascii_digit() || b"(.".contains(&c)) {
                return Some((v / 100., true));
            }
            self.at = start; // a number follows, so it is the remainder of a division
        }
        Some((v, false))
    }
}

/// "10 km to mi", "72f in c", "2 gb = mb".
fn convert(s: &str) -> Option<String> {
    /// Kind, how many of the kind's base unit, names; the first name is shown.
    const UNITS: [(u8, f64, &[&str]); 35] = [
        (0, 0.001, &["mm", "millimeter", "millimeters"]), (0, 0.01, &["cm", "centimeter", "centimeters"]), (0, 1., &["m", "meter", "meters", "metre", "metres"]),
        (0, 1000., &["km", "kilometer", "kilometers", "kilometre", "kilometres"]), (0, 0.0254, &["in", "inch", "inches"]), (0, 0.3048, &["ft", "foot", "feet"]),
        (0, 0.9144, &["yd", "yard", "yards"]), (0, 1609.344, &["mi", "mile", "miles"]),
        (1, 1e-6, &["mg"]), (1, 0.001, &["g", "gram", "grams"]), (1, 1., &["kg", "kgs", "kilo", "kilos", "kilogram", "kilograms"]), (1, 1000., &["t", "tonne", "tonnes"]),
        (1, 0.028349523125, &["oz", "ounce", "ounces"]), (1, 0.45359237, &["lb", "lbs", "pound", "pounds"]), (1, 6.35029318, &["st", "stone"]),
        (2, 0.001, &["ml", "milliliter", "milliliters"]), (2, 1., &["l", "liter", "liters", "litre", "litres"]), (2, 3.785411784, &["gal", "gallon", "gallons"]),
        (2, 0.946352946, &["qt", "quart", "quarts"]), (2, 0.473176473, &["pt", "pint", "pints"]), (2, 0.2365882365, &["cup", "cups"]),
        (3, 1., &["B", "byte", "bytes"]), (3, 1e3, &["KB"]), (3, 1e6, &["MB", "megabyte", "megabytes"]), (3, 1e9, &["GB", "gigabyte", "gigabytes"]),
        (3, 1e12, &["TB", "terabyte", "terabytes"]), (3, 1048576., &["MiB"]), (3, 1073741824., &["GiB"]), (3, 1099511627776., &["TiB"]),
        (4, 1., &["km/h", "kmh", "kph"]), (4, 1.609344, &["mph"]), (4, 3.6, &["m/s"]),
        (5, 1., &["°C", "c", "celsius"]), (5, 1., &["°F", "f", "fahrenheit"]), (5, 1., &["K", "kelvin"]),
    ];
    let split = s.char_indices().find(|&(i, c)| !(c.is_ascii_digit() || c == '.' || c == ',' || c == '-' && i == 0))?.0;
    let value = match s[..split].strip_prefix('-') {
        Some(digits) => -parse_number(digits)?,
        None => parse_number(&s[..split])?,
    };
    let words: Vec<&str> = s[split..].split_whitespace().collect();
    let [from, "to" | "in" | "as" | "=", to] = words[..] else { return None };
    let find = |name: &str| UNITS.iter().find(|u| u.2.iter().any(|n| n.to_lowercase() == name));
    let (from, to) = (find(from)?, find(to)?);
    if from.0 != to.0 {
        return None;
    }
    let result = if from.0 == 5 {
        let celsius = match from.2[0] { "°F" => (value - 32.) / 1.8, "K" => value - 273.15, _ => value };
        match to.2[0] { "°F" => celsius * 1.8 + 32., "K" => celsius + 273.15, _ => celsius }
    } else {
        value * from.1 / to.1
    };
    result.is_finite().then(|| format!("{} {}", number(result, 7), to.2[0]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_for_google() {
    }

    #[test]
    fn reader_choices() {
        assert_eq!(reader_options("19 0 1 2 0 1 130 77"), Some([19, 0, 1, 2, 0, 1, 130, 77]));
        assert!(["", "19", "19 0 0 0 0 0 100 0 0", "900 0 0 0 0 0 100 0", "19 0 0 0 0 0 100 x"].iter().all(|t| reader_options(t).is_none()));
    }

    #[test]
    fn hops() {
        let to = |u: &str| skip_hops(u).unwrap_or_default();
        assert_eq!(to("https://www.google.com/url?sa=t&q=https%3A%2F%2Fnews.com%2Fa%3Fb%3D1&x=2"), "https://news.com/a?b=1");
        assert_eq!(to("https://l.facebook.com/l.php?u=https%3A%2F%2Fwww.google.com%2Famp%2Fs%2Fnews.com%2Fstory&h=zz"), "https://news.com/story");
        assert_eq!(to("https://news-com.cdn.ampproject.org/c/s/news.com/story"), "https://news.com/story");
        for u in ["https://www.google.com/url?q=javascript%3Aalert(1)", "https://www.google.com/search?q=https://a.com", "https://evil.com/url?q=https://a.com", "https://www.google.com/amp/s/", "about:blank", "https://google.com/url?q=%zz"] {
            assert_eq!(skip_hops(u), None, "{u}");
        }
    }

    #[test]
    fn cleans_addresses() {
        for (from, to) in [
            ("https://a.com/p?utm_source=x&b=2&fbclid=9&a=%20+&a=1#top?utm_x=1", "https://a.com/p?b=2&a=%20+&a=1#top?utm_x=1"),
            ("https://a.com/?gclid=1", "https://a.com/"),
            ("https://a.com/?UTM_Medium=1#x", "https://a.com/#x"),
            ("https://www.youtube.com/watch?v=abc&si=1&t=30s&pp=x", "https://www.youtube.com/watch?v=abc&t=30s"),
            ("https://x.com/a/status/1?s=20&t=abc", "https://x.com/a/status/1"),
        ] {
            assert_eq!(clean_url(from), to);
        }
        for same in ["https://a.com/?si=1&s=2&t=3", "https://notyoutube.com/?si=1", "https://a.com/?&&a=&b", "https://a.com?", "https://a.com/?u=https%3A%2F%2Fb.com%3Futm_source%3D1",
            "https://a.com/utm_source=1", "https://a.com/#?utm_source=1", "about:blank?utm_source=1", "", "שלום?gclid=1", "https://a.com/?myutm_source=1"] {
            assert_eq!(clean_url(same), same);
        }
    }

    #[test]
    fn translates() {
        assert_eq!(translate_url("https://a.com/?q=1&b=é#x", "he"), "https://translate.google.com/translate?sl=auto&tl=he&u=https%3A%2F%2Fa.com%2F%3Fq%3D1%26b%3D%C3%A9%23x");
    }

    #[test]
    fn calculates() {
        for (sum, answer) in [("2+2", "4"), ("2+3*4", "14"), ("(1+2)*3", "9"), ("0.1+0.2", "0.3"), ("2^3^2", "512"), ("-2^2 + 1", "-3"), ("2^-1", "0.5"), ("80+15%", "92"), ("200*10%", "20"),
            ("17 % 5", "2"), ("1,000*3", "3000"), ("10/4", "2.5"), ("1/3", "0.333333333333"), ("6 ÷ 2 × 3 =", "9"), ("2026-12-23=", "1991"), ("100-50", "50"), ("2^70", "1.18059162072e21"), ("1-1", "0"),
            ("10 km to mi", "6.213712 mi"), ("10km in miles", "6.213712 mi"), ("5 kg to lb", "11.02311 lb"), ("72f to c", "22.22222 °C"), ("-40 °C in °F", "-40 °F"),
            ("10 cm in in", "3.937008 in"), ("10 in in cm", "25.4 cm"), ("1 gal to l", "3.785412 l"), ("2 GB = MB", "2000 MB"), ("1 GiB to MiB", "1024 MiB"), ("1,500 m to km", "1.5 km")] {
            assert_eq!(calc(sum).as_deref(), Some(answer), "{sum}");
        }
        for search in ["", "rust", "3.14", "1.2.3", "2026-12-23", "23/12/2026", "2026/12", "12/2026", "2020-2024", "2024-25", "555-1234", "050-123-4567", "050-1234567", "+972 50 123 4567", "(555) 123-4567",
            "1-800-555-1234", "192.168.1.1", "10.0.0.1/24", "24/7", "9/11", "7-11", "1920x1080", "covid-19", "c++", "50%", "42", "-5", "(5)", "5+", "1/0", "(((", "1,2+3", "10 km", "5 in 10", "10 km to kg",
            "windows 11", "iphone 15 + case", "2+2 lyrics", "16:9", "4 to 5 m", "c to f", "é+1"] {
            assert_eq!(calc(search), None, "{search}");
        }
        assert_eq!(calc(&"(".repeat(100_000)), None);
        assert_eq!(calc(&format!("{}1+1", "(".repeat(190))), None);
    }

    #[test]
    fn draws_qr_codes() {
        // from an encoder written separately, whose codes another decoder reads
        let known = "#######.#.#.#.#...#######/#.....#..##.###.#.#.....#/#.###.#.###..#..#.#.###.#/#.###.#..#..###...#.###.#/#.###.#..#.#..#...#.###.#/#.....#.##.##.#...#.....#/#######.#.#.#.#.#.#######/.........#..#.###......../#.#...##..#####.#..#..#.#/##.###..######.#.###.#.##/#..#.###.###...#.#..###.#/.#..##..######..#..#.#.../...######.#.##.##.##....#/.##.#...###.#..##.##...##/###.###.#...#######..##.#/.......#.#.##.#.##.###.../##..#.##.#...##.#####..#./........#....##.#...#...#/#######.#.##....#.#.#...#/#.....#......#.##...#..##/#.###.#..#.###.######..##/#.###.#..#..#....#..#.##./#.###.#.##..######.###.##/#.....#..#.##.#######..../#######.###..##.#.#..#..#";
        let g = qr("https://example.com").unwrap();
        let rows: Vec<String> = g.iter().map(|r| r.iter().map(|&d| if d { '#' } else { '.' }).collect()).collect();
        assert_eq!(rows.join("/"), known);
        assert_eq!(qr("").unwrap().len(), 21);
        assert_eq!(qr(&"a".repeat(213)).unwrap().len(), 57);
        assert!(qr(&"a".repeat(214)).is_none());
    }

    /// Writes the scripts and some codes to the folder AQUALITE_DUMP, for testing them in a real page.
    #[test]
    #[ignore]
    fn dump() {
        let dir = std::path::PathBuf::from(std::env::var_os("AQUALITE_DUMP").expect("AQUALITE_DUMP"));
        for (name, js) in [("reader", reader("#1b1d21", "#e8e8e8", "#5cc8ff", [19, 0, 0, 0, 0, 0, 100, 0], false)), ("read_aloud", read_aloud(None, [19, 0, 0, 0, 0, 0, 100, 0])), ("pip", pip()), ("picker", picker()),
            ("allow_copy", allow_copy()), ("page_info", page_info()), ("unstick", unstick()), ("video_speed", video_speed(1.5))] {
            std::fs::write(dir.join(format!("{name}.js")), js).unwrap();
        }
        let codes: Vec<Value> = (0..=200).map(|n| {
            let t: String = "https://aqualite.test/é?q=".chars().chain("aZ09-".chars().cycle()).take(n).collect();
            json!([t, qr(&t)])
        }).collect();
        std::fs::write(dir.join("qr.json"), json!(codes).to_string()).unwrap();
    }
}
