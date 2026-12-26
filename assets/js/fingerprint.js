(()=>{try{
const SESSION=$SEED>>>0;
let hsh=SESSION^0x811c9dc5;const host=location.hostname||'';
for(let i=0;i<host.length;i++){hsh^=host.charCodeAt(i);hsh=Math.imul(hsh,0x01000193)>>>0}
const SEED=hsh>>>0;
const hash=n=>{let x=(SEED^Math.imul(n+1,0x9e3779b1))>>>0;x^=x>>>16;x=Math.imul(x,0x21f0aaad)>>>0;x^=x>>>15;return x>>>0};
const sign=n=>(hash(n)&1)?1:-1;
// Che Function.prototype.toString cho mọi hàm đã vá.
const cloaked=new WeakMap(),origTS=Function.prototype.toString;
const cloak=(fn,name)=>{try{Object.defineProperty(fn,'name',{value:name,configurable:true});cloaked.set(fn,name)}catch(e){}return fn};
const ts=function toString(){const n=cloaked.get(this);if(n!==undefined)return 'function '+n+'() { [native code] }';return origTS.call(this)};
cloak(ts,'toString');
try{Object.defineProperty(Function.prototype,'toString',{value:ts,writable:true,configurable:true})}catch(e){}
const patch=(obj,name,wrap)=>{try{const orig=obj[name];if(typeof orig!=='function')return;
 const fn=cloak(function(){return wrap.call(this,orig,arguments)},name);
 Object.defineProperty(obj,name,{value:fn,writable:true,configurable:true})}catch(e){}};
const def=(obj,name,get)=>{try{Object.defineProperty(obj,name,{get:cloak(get,'get '+name),enumerable:true,configurable:true})}catch(e){}};
// --- Canvas: nhiễu ±1 thưa trên kênh màu, khôi phục canvas gốc sau khi xuất ---
const farbleData=(data,step)=>{for(let i=0;i<data.length;i+=step){const v=data[i]+sign(i);data[i]=v<0?0:v>255?255:v}};
const withFarble=(canvas,run)=>{try{
 const w=canvas.width,h=canvas.height;
 if(!w||!h||w*h>4000000||typeof canvas.getContext!=='function')return run();
 const ctx=canvas.getContext('2d');if(!ctx)return run();
 const img=ctx.getImageData(0,0,w,h),copy=new ImageData(new Uint8ClampedArray(img.data),w,h);
 farbleData(copy.data, 997*4);ctx.putImageData(copy,0,0);
 try{return run()}finally{ctx.putImageData(img,0,0)}
}catch(e){return run()}};
patch(HTMLCanvasElement.prototype,'toDataURL',function(orig,args){const c=this;return withFarble(c,()=>orig.apply(c,args))});
patch(HTMLCanvasElement.prototype,'toBlob',function(orig,args){const c=this;return withFarble(c,()=>orig.apply(c,args))});
try{patch(CanvasRenderingContext2D.prototype,'getImageData',function(orig,args){
 const img=orig.apply(this,args);try{farbleData(img.data,997*4)}catch(e){}return img})}catch(e){}
try{if(self.OffscreenCanvas)patch(OffscreenCanvas.prototype,'convertToBlob',function(orig,args){
 const c=this;return withFarble(c,()=>orig.apply(c,args))})}catch(e){}
// --- WebGL: chuẩn hoá vendor/renderer, nhiễu readPixels ---
const glParam=function(orig,args){const p=args[0];
 if(p===37445)return 'Google Inc. (Intel)';
 if(p===37446)return 'ANGLE (Intel, Intel(R) UHD Graphics 630 Direct3D11 vs_5_0 ps_5_0, D3D11)';
 if(p===7936)return 'WebKit';if(p===7937)return 'WebKit WebGL';
 return orig.apply(this,args)};
try{patch(WebGLRenderingContext.prototype,'getParameter',glParam)}catch(e){}
try{if(self.WebGL2RenderingContext)patch(WebGL2RenderingContext.prototype,'getParameter',glParam)}catch(e){}
const glRead=function(orig,args){const r=orig.apply(this,args);
 try{const px=args[6];if(px&&px.length)for(let i=0;i<px.length;i+=997){const v=px[i]+sign(i);px[i]=v<0?0:v>255?255:v}}catch(e){}return r};
try{patch(WebGLRenderingContext.prototype,'readPixels',glRead)}catch(e){}
try{if(self.WebGL2RenderingContext)patch(WebGL2RenderingContext.prototype,'readPixels',glRead)}catch(e){}
// --- Audio: nhiễu cực nhỏ xác định, mỗi buffer chỉ farble một lần mỗi kênh ---
try{patch(AnalyserNode.prototype,'getFloatFrequencyData',function(orig,args){
 const r=orig.apply(this,args);try{const a=args[0];for(let i=0;i<a.length;i+=7)a[i]+=sign(i)*0.0001}catch(e){}return r})}catch(e){}
try{patch(AnalyserNode.prototype,'getByteFrequencyData',function(orig,args){
 const r=orig.apply(this,args);try{const a=args[0];for(let i=0;i<a.length;i+=7){const v=a[i]+sign(i);a[i]=v<0?0:v>255?255:v}}catch(e){}return r})}catch(e){}
try{const done=new WeakMap();
 patch(AudioBuffer.prototype,'getChannelData',function(orig,args){
  const ch=orig.apply(this,args);
  try{let s=done.get(this);if(!s){s=new Set();done.set(this,s)}
   if(!s.has(args[0])){s.add(args[0]);for(let i=0;i<ch.length;i+=997)ch[i]+=sign(i)*1e-7}}catch(e){}
  return ch})}catch(e){}
// --- Navigator / màn hình / mạng: giá trị phổ biến, giống nhau cho mọi máy Aura ---
try{const NP=Navigator.prototype;
 def(NP,'hardwareConcurrency',function(){return 8});
 if('deviceMemory' in NP)def(NP,'deviceMemory',function(){return 8});
 def(NP,'maxTouchPoints',function(){return 0});
 def(NP,'vendor',function(){return 'Google Inc.'});
 try{Object.defineProperty(NP,'getBattery',{value:undefined,enumerable:true,configurable:true})}catch(e){}
}catch(e){}
try{const SP=Screen.prototype;
 def(SP,'availWidth',function(){return this.width});
 def(SP,'availHeight',function(){return this.height});
 def(SP,'colorDepth',function(){return 24});
 def(SP,'pixelDepth',function(){return 24});
}catch(e){}
try{if(self.NetworkInformation){const IP=NetworkInformation.prototype;
 def(IP,'effectiveType',function(){return '4g'});
 def(IP,'rtt',function(){return 50});
 def(IP,'downlink',function(){return 10});
 def(IP,'saveData',function(){return false});
}}catch(e){}
}catch(e){}})()