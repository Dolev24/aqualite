// Tells how much room an extension's pop-up wants, in the pixels of the screen, as Chrome works it out: as narrow as its
// content allows, and as high as that is then. `fits` in web.rs reads it, `panel_fits` in app/tabs.rs follows it.
(()=>{if(location.protocol!='chrome-extension:'||window!=top)return;
const sheet=new CSSStyleSheet,bare=new CSSStyleSheet,scrolled=new Set,back=new Set,late=requestAnimationFrame.bind(window),wait=setTimeout.bind(window);
let begun=0,asked=0,changed=0,own=0,again=0,extra=0,wide=0,last=[0,0,0],before=[],swings=0;

function size(){
  const html=document.documentElement,body=document.body,quirks=document.compatMode!='CSS1Compat',
    // a size of its own counts; one that hangs on the window would only give back the size the window has now
    free=(e,k)=>e.computedStyleMap().get(k)?.unit!='px',
    kept=[...scrolled,html].filter(e=>e.isConnected).map(e=>[e,e.scrollLeft,e.scrollTop]);
  sheet.replaceSync(`html{${free(html,'width')?'width:min-content!important;':''}${free(html,'height')?'height:auto!important;':''}}`
    // without a doctype the body fills the window, unless it floats
    +`body{${quirks?'float:left!important;':''}${getComputedStyle(body).position=='static'?'position:relative!important':''}}`);
  const bar=innerWidth-html.clientWidth;
  document.adoptedStyleSheets.push(sheet);
  let r=html.getBoundingClientRect(),b=body.getBoundingClientRect(),h=quirks?b.bottom-r.top+parseFloat(getComputedStyle(body).marginBottom):Math.max(r.height,b.top-r.top+body.scrollHeight);
  const w=r.width,inside=document.createRange();
  inside.selectNodeContents(body);
  r=inside.getBoundingClientRect();
  document.adoptedStyleSheets=document.adoptedStyleSheets.filter(s=>s!=sheet);
  // a list that had more room for that moment is at its top now
  for(const[e,x,y]of kept)if(e.scrollLeft!=x||e.scrollTop!=y){back.add(e);e.scrollTo({left:x,top:y,behavior:'instant'})}
  return{w,h,bar,empty:!r.width||!r.height};
}

function measure(){
  changed=0;
  if(!document.body)return;
  let{w,h,bar,empty}=size();
  if(!last[0]&&empty&&performance.now()-begun<300)return void wait(measure,300);
  // "as high as the window" and a margin: a higher window would make it higher, for ever
  if(extra&&Math.abs(h-innerHeight-extra)<1)h=innerHeight;
  let now=[w,h,bar].map(v=>Math.min(Math.ceil(v*devicePixelRatio-.01),9999));
  const same=()=>now.every((v,i)=>v==last[i]);
  if(!same()){
    const t=performance.now();
    before=before.filter(x=>t-x[1]<500);
    if(before.some(x=>x[0]==now.join()))swings++;
    // back and forth between sizes: only larger from here, until the user does something
    if(swings>3)now=now.map((v,i)=>Math.max(v,last[i]));
    before.push([now.join(),t]);
  }
  if(same()&&!again)return;
  again=0;
  chrome.webview.postMessage('fit '+(last=now).join(' '));
}

const soon=()=>{asked||=late(()=>{asked=0;measure()})},content=()=>{changed=1;soon()};
function begin(){
  if(begun||!document.body)return;
  begun=performance.now();
  wide=innerWidth*devicePixelRatio;
  new MutationObserver(content).observe(document,{subtree:true,childList:true,characterData:true,attributes:true});
  // what the window's new height did to the page is no reason to change that height
  const o=new ResizeObserver(()=>{if(!own)soon()});
  o.observe(document.documentElement);
  o.observe(document.body);
  for(const n of['load','transitionend'])document.addEventListener(n,content,true);
  measure();
}
addEventListener('load',begin);
addEventListener('DOMContentLoaded',()=>wait(begin,500));
addEventListener('resize',()=>{
  if(!begun)return;
  if(Math.abs(wide-innerWidth*devicePixelRatio)>1){wide=innerWidth*devicePixelRatio;again=1;return soon()}
  const n=own=performance.now(),want=last[1]/devicePixelRatio;
  // one that waits would take what the height does to the page for content
  if(asked&&!changed){cancelAnimationFrame(asked);asked=0}
  late(()=>{
    // unless the page did something itself, which is measured as usual
    if(!changed){
      const{h}=size();
      extra=h-want>=1?Math.max(0,h-innerHeight):0;
      // Chrome has no scrollbar either where all there is room for is shown
      if(extra&&want<innerHeight+1&&!document.adoptedStyleSheets.includes(bare)){bare.replaceSync('html{scrollbar-width:none!important}');document.adoptedStyleSheets.push(bare)}
      measure();
    }
    late(()=>{if(own==n)own=0});
  });
});
addEventListener('scroll',e=>{const t=e.target==document?document.documentElement:e.target;if(back.delete(t))e.stopImmediatePropagation();else scrolled.add(t)},true);
for(const n of['pointerdown','keydown'])addEventListener(n,()=>swings=0,true);
})();
