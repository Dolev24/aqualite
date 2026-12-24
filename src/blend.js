const say_=(o,k,v)=>k in o&&Object.defineProperty(o,k,{get:()=>v,configurable:true,enumerable:true}),N=Navigator.prototype;
say_(N,'hardwareConcurrency',4);say_(N,'deviceMemory',8);say_(N,'languages',Object.freeze([navigator.language]));delete N.getBattery;
let seed=SEED;for(const c of location.hostname)seed=Math.imul(seed^c.charCodeAt(0),16777619);
// one colour in about 40 dots is off by one, always the same ones on this site
const noise=d=>{let s=seed;for(let i=0;i<d.length;i+=4){s=(Math.imul(s,1103515245)+12345)|0;if((s>>>16)%40==0)d[i+(s>>>8)%3]^=1}};
const read=CanvasRenderingContext2D.prototype.getImageData;
CanvasRenderingContext2D.prototype.getImageData=function(...a){const r=read.apply(this,a);if(r.data.BYTES_PER_ELEMENT==1)noise(r.data);return r};
for(const k of['toDataURL','toBlob']){const save=HTMLCanvasElement.prototype[k];HTMLCanvasElement.prototype[k]=function(...a){
const t=document.createElement('canvas'),x=(t.width=this.width)*(t.height=this.height)?t.getContext('2d'):null;if(!x)return save.apply(this,a);
x.drawImage(this,0,0);const d=read.call(x,0,0,t.width,t.height);noise(d.data);x.putImageData(d,0,0);return save.apply(t,a)}}
for(const G of[self.WebGLRenderingContext,self.WebGL2RenderingContext])if(G){const ask=G.prototype.getParameter;
G.prototype.getParameter=function(k){return k==37445?'Google Inc. (Intel)':k==37446?'ANGLE (Intel, Intel(R) UHD Graphics Direct3D11 vs_5_0 ps_5_0, D3D11)':ask.call(this,k)}}
