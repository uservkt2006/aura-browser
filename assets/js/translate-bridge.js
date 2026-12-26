(()=>{
try{
if(window.__auraTrInit||window.top!==window||!/^https?:$/i.test(location.protocol)||!window.chrome||!window.chrome.webview)return;
window.__auraTrInit=true;
const CFG=__AURA_TR_CFG__;
const LANGS=CFG.langs||[];
const SKIP_TAG=new Set(['SCRIPT','STYLE','NOSCRIPT','TEXTAREA','INPUT','SELECT','OPTION','CODE','PRE','KBD','SAMP','VAR','SVG','MATH','CANVAS','IFRAME','AUDIO','VIDEO']);
const SKIP_ATTR='[contenteditable]:not([contenteditable="false"]),[translate="no"],.notranslate,#__aura_tr_host__';
const ST={on:false,busy:false,tl:CFG.tl||'en',quick:CFG.quick!==false,dark:!!CFG.dark,gen:0,rid:0,pending:new Map(),cache:new Map(),orig:new WeakMap(),nodes:new Set(),origTitle:null,obs:null,obsTimer:0,inflight:0,lastSel:'',lastRect:null,selTimer:0,toastTimer:0,btn:null,card:null,toast:null,host:null,shadow:null};
const post=m=>{try{window.chrome.webview.postMessage(m)}catch(e){}};
const sendState=()=>post({__aura_tr:true,kind:'state',on:ST.on,busy:ST.busy});
const langLabel=c=>{const h=LANGS.find(l=>l.c.toLowerCase()===(c||'').toLowerCase());return h?h.n:(c||'').toUpperCase();};
const shortCode=c=>(c||'').split('-')[0].toUpperCase()||'?';
function ensureUI(){
  if(ST.shadow)return ST.shadow;
  const host=document.createElement('div');
  host.id='__aura_tr_host__';
  host.style.cssText='all:initial;position:fixed;z-index:2147483647;top:0;left:0;width:0;height:0;pointer-events:none;';
  const shadow=host.attachShadow({mode:'closed'});
  // Không phải phần tử <style>: trang có CSP chặt sẽ chặn nó.
  const style=new CSSStyleSheet();
  style.replaceSync(`
    :host{all:initial;font-family:"Segoe UI",system-ui,-apple-system,sans-serif;}
    .wrap{font-family:"Be Vietnam Pro","Segoe UI",system-ui,sans-serif;--bg:#221f1a;--fg:#f3efe6;--dim:#a79e8f;--bd:rgba(243,239,230,.14);--hd:#2e2a24;--ac:#d3b578;--hv:rgba(243,239,230,.09);--sh:0 12px 32px rgba(16,15,13,.48);}
    .wrap.light{--bg:#faf7f0;--fg:#24211b;--dim:#71695b;--bd:rgba(36,33,27,.14);--hd:#f1ece1;--ac:#a87f3d;--hv:rgba(36,33,27,.06);--sh:0 10px 28px rgba(36,33,27,.16);}
    .btn{position:fixed;pointer-events:auto;width:30px;height:30px;border-radius:10px;border:1px solid var(--bd);background:var(--bg);color:var(--ac);box-shadow:var(--sh);display:none;align-items:center;justify-content:center;cursor:pointer;padding:0;transition:transform .12s ease;}
    .btn:hover{transform:scale(1.08);background:var(--hd);}
    .card{position:fixed;pointer-events:auto;width:320px;max-width:calc(100vw - 16px);max-height:min(360px,calc(100vh - 16px));border-radius:14px;border:1px solid var(--bd);background:var(--bg);color:var(--fg);box-shadow:var(--sh);display:none;flex-direction:column;overflow:hidden;font-size:13px;line-height:1.45;}
    .head{display:flex;align-items:center;gap:6px;padding:7px 9px;background:var(--hd);border-bottom:1px solid var(--bd);}
    .pair{font-size:11px;font-weight:600;color:var(--dim);white-space:nowrap;letter-spacing:.3px;}
    .sel{margin-left:auto;background:var(--bg);color:var(--fg);border:1px solid var(--bd);border-radius:7px;font-size:11px;padding:2px 5px;outline:none;cursor:pointer;max-width:110px;}
    .ib{width:24px;height:24px;border-radius:7px;border:0;background:transparent;color:var(--dim);display:inline-flex;align-items:center;justify-content:center;cursor:pointer;padding:0;flex:none;}
    .ib:hover{background:var(--hv);color:var(--fg);}
    .body{padding:11px 13px;overflow:auto;user-select:text;}
    .main{font-size:14px;font-weight:500;color:var(--fg);white-space:pre-wrap;word-break:break-word;}
    .ipa{margin-top:4px;font-size:12px;color:var(--ac);font-family:"Segoe UI",sans-serif;}
    .dict{margin-top:9px;padding-top:8px;border-top:1px solid var(--bd);display:flex;flex-direction:column;gap:5px;}
    .pos{font-size:11px;font-weight:700;color:var(--dim);text-transform:lowercase;margin-right:5px;}
    .terms{font-size:12px;color:var(--fg);}
    .err{color:#d98a76;font-size:12px;}
    .muted{color:var(--dim);font-size:12px;}
    .toast{position:fixed;pointer-events:auto;top:14px;right:14px;display:none;align-items:center;gap:8px;padding:7px 12px;border-radius:10px;border:1px solid var(--bd);background:var(--bg);color:var(--fg);box-shadow:var(--sh);font-size:12px;}
    .toast.err{color:#d98a76;}
  `);
  shadow.adoptedStyleSheets=[style];
  const wrap=document.createElement('div');
  wrap.className=ST.dark?'wrap':'wrap light';
  const btn=document.createElement('button');
  btn.className='btn';
  btn.type='button';
  btn.setAttribute('aria-label','Translate');
  btn.append(TR_ICON());
  const card=document.createElement('div');
  card.className='card';
  const toast=document.createElement('div');
  toast.className='toast';
  wrap.append(btn,card,toast);
  shadow.append(wrap);
  (document.documentElement||document.body).appendChild(host);
  const stop=e=>{e.stopPropagation();};
  btn.addEventListener('mousedown',stop);
  btn.addEventListener('mouseup',stop);
  card.addEventListener('mousedown',stop);
  card.addEventListener('mouseup',stop);
  btn.addEventListener('click',e=>{e.stopPropagation();e.preventDefault();openQuick(ST.lastSel,ST.lastRect,ST.tl,true);});
  ST.host=host;ST.shadow=shadow;ST.wrap=wrap;ST.btn=btn;ST.card=card;ST.toast=toast;
  return shadow;
}
function applyTheme(){if(ST.wrap)ST.wrap.className=ST.dark?'wrap':'wrap light';}
function showToast(msg,isErr,ms){
  ensureUI();
  clearTimeout(ST.toastTimer);
  ST.toast.className=isErr?'toast err':'toast';
  ST.toast.textContent=msg;
  ST.toast.style.display='flex';
  if(ms>0)ST.toastTimer=setTimeout(()=>{ST.toast.style.display='none';},ms);
}
function hideToast(){if(ST.toast)ST.toast.style.display='none';clearTimeout(ST.toastTimer);}
function hideBtn(){if(ST.btn)ST.btn.style.display='none';}
function hideQuick(){hideBtn();if(ST.card)ST.card.style.display='none';}
function clampPos(x,y,w,h){
  const vw=window.innerWidth,vh=window.innerHeight;
  return [Math.max(8,Math.min(x,vw-w-8)),Math.max(8,Math.min(y,vh-h-8))];
}
function request(kind,payload){
  return new Promise((resolve,reject)=>{
    const rid=++ST.rid;
    ST.pending.set(rid,{resolve,reject,gen:ST.gen});
    post(Object.assign({__aura_tr:true,kind,rid,gen:ST.gen},payload));
  });
}
function speak(text,lang){
  try{
    if(!window.speechSynthesis||!text)return;
    speechSynthesis.cancel();
    const u=new SpeechSynthesisUtterance(text);
    if(lang)u.lang=lang;
    speechSynthesis.speak(u);
  }catch(e){}
}
function copyText(text,btn){
  const ok=()=>{btn.replaceChildren(OK_ICON());setTimeout(()=>btn.replaceChildren(COPY_ICON()),1100);};
  if(navigator.clipboard&&navigator.clipboard.writeText){
    navigator.clipboard.writeText(text).then(ok).catch(()=>fallbackCopy(text,ok));
  }else{fallbackCopy(text,ok);}
}
function fallbackCopy(text,done){
  try{const ta=document.createElement('textarea');ta.value=text;ta.style.cssText='position:fixed;opacity:0;';document.body.appendChild(ta);ta.select();document.execCommand('copy');ta.remove();done();}catch(e){}
}
const svg=(size,...parts)=>{const N='http://www.w3.org/2000/svg',s=document.createElementNS(N,'svg');
  for(const [k,v] of Object.entries({width:size,height:size,viewBox:'0 0 24 24',fill:'none',stroke:'currentColor','stroke-width':2,'stroke-linecap':'round','stroke-linejoin':'round'}))s.setAttribute(k,v);
  for(const d of parts){const p=document.createElementNS(N,'path');p.setAttribute('d',d);s.appendChild(p);}
  return s;};
const TR_ICON=()=>svg(16,'m5 8 6 6','m4 14 6-6 2-3','M2 5h12','M7 2h1','m22 22-5-10-5 10','M14 18h6');
const SPK_ICON=()=>svg(14,'M11 5 6 9H2v6h4l5 4z','M15.54 8.46a5 5 0 0 1 0 7.07');
const COPY_ICON=()=>svg(14,'M11 9h9a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2h-9a2 2 0 0 1-2-2v-9a2 2 0 0 1 2-2z','M5 15H4a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v1');
const OK_ICON=()=>svg(14,'M20 6 9 17l-5-5');
const X_ICON=()=>svg(14,'M18 6 6 18','M6 6l12 12');
function placeCard(r){
  const w=Math.min(320,window.innerWidth-16);
  const h=ST.card.offsetHeight||120;
  let x=r?r.left:16;
  let y=r?(r.bottom+8):16;
  if(y+h>window.innerHeight-8&&r&&r.top>h+16)y=r.top-h-8;
  const [cx,cy]=clampPos(x,y,w,Math.min(h,360));
  ST.card.style.left=cx+'px';
  ST.card.style.top=cy+'px';
}
function renderCardHeader(pairText,tl,onSpeak,onCopy){
  const head=document.createElement('div');
  head.className='head';
  const pair=document.createElement('span');
  pair.className='pair';
  pair.textContent=pairText;
  const sel=document.createElement('select');
  sel.className='sel';
  for(const l of LANGS){
    const o=document.createElement('option');
    o.value=l.c;o.textContent=l.n;
    if(l.c.toLowerCase()===(tl||'').toLowerCase())o.selected=true;
    sel.appendChild(o);
  }
  sel.addEventListener('change',()=>openQuick(ST.lastSel,ST.lastRect,sel.value,false));
  const spk=document.createElement('button');
  spk.className='ib';spk.type='button';spk.title=CFG.listen;spk.append(SPK_ICON());
  spk.disabled=!onSpeak;
  if(onSpeak)spk.addEventListener('click',onSpeak);
  const cp=document.createElement('button');
  cp.className='ib';cp.type='button';cp.title=CFG.copy;cp.append(COPY_ICON());
  cp.disabled=!onCopy;
  if(onCopy)cp.addEventListener('click',()=>onCopy(cp));
  const cls=document.createElement('button');
  cls.className='ib';cls.type='button';cls.title=CFG.close;cls.append(X_ICON());
  cls.addEventListener('click',hideQuick);
  head.append(pair,sel,spk,cp,cls);
  return head;
}
function openQuick(text,rect,tl,autoFlip){
  if(!text)return;
  ensureUI();
  hideBtn();
  const reqToken=++ST.rid;
  ST.card.replaceChildren();
  const body=document.createElement('div');
  body.className='body';
  const m=document.createElement('div');m.className='muted';m.textContent='…';
  body.appendChild(m);
  ST.card.append(renderCardHeader('AUTO → '+shortCode(tl),tl,null,null),body);
  ST.card.style.display='flex';
  placeCard(rect);
  ST.pending.set(reqToken,{
    gen:ST.gen,
    resolve:msg=>{
      if(ST.card.style.display==='none')return;
      ST.card.replaceChildren();
      const r=msg.res;
      const b=document.createElement('div');b.className='body';
      const main=document.createElement('div');main.className='main';main.dir='auto';main.textContent=r.text;
      b.appendChild(main);
      if(r.phonetic){
        const ipa=document.createElement('div');ipa.className='ipa';ipa.textContent='/'+r.phonetic+'/';
        b.appendChild(ipa);
      }
      if(r.dict&&r.dict.length){
        const dbox=document.createElement('div');dbox.className='dict';
        for(const e of r.dict){
          const row=document.createElement('div');
          const pos=document.createElement('span');pos.className='pos';pos.textContent=e.pos;
          const terms=document.createElement('span');terms.className='terms';terms.textContent=e.terms.join(', ');
          row.append(pos,terms);
          dbox.appendChild(row);
        }
        b.appendChild(dbox);
      }
      const pair=shortCode(r.src)+' → '+shortCode(r.tl);
      ST.card.append(renderCardHeader(pair,r.tl,()=>speak(text,r.src),cp=>copyText(r.text,cp)),b);
      placeCard(rect);
    },
    reject:err=>{
      if(ST.card.style.display==='none')return;
      ST.card.replaceChildren();
      const b=document.createElement('div');b.className='body';
      const e=document.createElement('div');e.className='err';e.textContent=CFG.fail;
      b.appendChild(e);
      ST.card.append(renderCardHeader('! → '+shortCode(tl),tl,null,null),b);
      placeCard(rect);
    }
  });
  post({__aura_tr:true,kind:'quick',rid:reqToken,gen:ST.gen,text,tl,auto:!!autoFlip});
}
function isEditable(el){
  if(!el)return false;
  if(el.nodeType===3)el=el.parentElement;
  if(!el||!el.tagName)return false;
  const tag=el.tagName;
  return tag==='INPUT'||tag==='TEXTAREA'||tag==='SELECT'||el.isContentEditable||!!(el.closest&&el.closest('[contenteditable]:not([contenteditable="false"])'));
}
function checkSelection(ev){
  if(!ST.quick)return;
  if(ev&&ST.host&&ev.composedPath&&ev.composedPath().includes(ST.host))return;
  clearTimeout(ST.selTimer);
  ST.selTimer=setTimeout(()=>{
    const sel=window.getSelection&&window.getSelection();
    if(!sel||sel.rangeCount===0||sel.isCollapsed){hideBtn();return;}
    const node=sel.anchorNode||sel.focusNode;
    if(isEditable(node)||isEditable(document.activeElement)){hideBtn();return;}
    const text=(sel.toString()||'').trim();
    if(!text||text.length>1200||!/\p{L}/u.test(text)){hideBtn();return;}
    const r=sel.getRangeAt(0).getBoundingClientRect();
    if(r.width===0&&r.height===0){hideBtn();return;}
    ensureUI();
    ST.lastSel=text;ST.lastRect=r;
    const [bx,by]=clampPos(r.right+4,r.bottom+6,30,30);
    ST.btn.style.left=bx+'px';
    ST.btn.style.top=by+'px';
    ST.btn.style.display='flex';
  },12);
}
function shouldSkipNode(n){
  if(!n||!n.parentElement)return true;
  const p=n.parentElement;
  if(SKIP_TAG.has(p.tagName))return true;
  if(p.closest&&p.closest(SKIP_ATTR))return true;
  const raw=ST.orig.has(n)?ST.orig.get(n):n.nodeValue;
  if(!raw)return true;
  const t=raw.trim();
  if(!t||!/\p{L}/u.test(t))return true;
  return false;
}
function collectNodes(root){
  if(!root)return [];
  const vis=[],rest=[];
  const vh=window.innerHeight||900;
  const walker=document.createTreeWalker(root,NodeFilter.SHOW_TEXT);
  let n;
  while((n=walker.nextNode())){
    if(shouldSkipNode(n))continue;
    const r=n.parentElement.getBoundingClientRect();
    if(r.bottom>=0&&r.top<=vh&&r.width>0&&r.height>0)vis.push(n);else rest.push(n);
  }
  return vis.concat(rest);
}
function stopObserver(){if(ST.obs){ST.obs.disconnect();ST.obs=null;}clearTimeout(ST.obsTimer);}
function startObserver(){
  stopObserver();
  if(!document.body||typeof MutationObserver==='undefined')return;
  const dirty=new Set();
  ST.obs=new MutationObserver(muts=>{
    if(!ST.on)return;
    for(const m of muts){
      if(m.type==='characterData'){
        if(!ST.orig.has(m.target))dirty.add(m.target);
      }else{
        for(const n of m.addedNodes){
          if(n.id==='__aura_tr_host__')continue;
          dirty.add(n);
        }
      }
    }
    if(!dirty.size)return;
    clearTimeout(ST.obsTimer);
    ST.obsTimer=setTimeout(()=>{
      const nodes=[];
      for(const d of dirty){
        if(d.nodeType===3){if(!shouldSkipNode(d))nodes.push(d);}
        else if(d.nodeType===1&&d.isConnected){nodes.push(...collectNodes(d));}
      }
      dirty.clear();
      if(nodes.length&&ST.on)runNodes(nodes,ST.gen,ST.tl,false);
    },350);
  });
  ST.obs.observe(document.body,{childList:true,subtree:true,characterData:false});
}
async function runNodes(nodes,gen,tl,withTitle){
  const byText=new Map();
  if(withTitle){
    if(ST.origTitle===null)ST.origTitle=document.title;
    const tt=ST.origTitle.trim();
    if(tt&&/\p{L}/u.test(tt)){
      const ck=tl+'\0'+tt;
      if(ST.cache.has(ck)){document.title=ST.cache.get(ck);}
      else{byText.set(tt,[{title:true}]);}
    }
  }
  for(const n of nodes){
    if(!n.isConnected)continue;
    if(!ST.orig.has(n))ST.orig.set(n,n.nodeValue);
    ST.nodes.add(n);
    const orig=ST.orig.get(n);
    const ck=tl+'\0'+orig;
    if(ST.cache.has(ck)){n.nodeValue=ST.cache.get(ck);continue;}
    let list=byText.get(orig);
    if(!list){list=[];byText.set(orig,list);}
    list.push(n);
  }
  const unique=Array.from(byText.keys());
  if(!unique.length)return;
  ST.inflight++;
  ST.busy=true;
  sendState();
  showToast('… '+langLabel(tl),false,0);
  try{
    for(let i=0;i<unique.length;i+=32){
      if(gen!==ST.gen||!ST.on)return;
      const slice=unique.slice(i,i+32);
      const msg=await request('batch',{tl,texts:slice});
      if(gen!==ST.gen||!ST.on)return;
      const items=msg.items||[];
      for(let j=0;j<slice.length;j++){
        const orig=slice[j];
        const tr=items[j];
        if(typeof tr!=='string')continue;
        ST.cache.set(tl+'\0'+orig,tr);
        const targets=byText.get(orig)||[];
        for(const t of targets){
          if(t.title){document.title=tr;}
          else if(t.isConnected){t.nodeValue=tr;}
        }
      }
    }
    if(gen===ST.gen&&ST.inflight<=1)hideToast();
  }catch(err){
    if(gen===ST.gen)showToast(CFG.fail,true,4000);
  }finally{
    ST.inflight=Math.max(0,ST.inflight-1);
    if(gen===ST.gen&&ST.inflight===0){ST.busy=false;sendState();}
  }
}
function translatePage(tl){
  if(!document.body)return;
  ST.tl=tl||ST.tl;
  ST.on=true;
  ST.gen++;
  ST.inflight=0;
  sendState();
  const nodes=collectNodes(document.body);
  runNodes(nodes,ST.gen,ST.tl,true);
  startObserver();
}
function restorePage(){
  ST.on=false;
  ST.busy=false;
  ST.gen++;
  ST.inflight=0;
  stopObserver();
  hideToast();
  for(const n of ST.nodes){
    if(n.isConnected&&ST.orig.has(n))n.nodeValue=ST.orig.get(n);
  }
  ST.nodes.clear();
  if(ST.origTitle!==null){document.title=ST.origTitle;}
  for(const [rid,p] of ST.pending){if(p.gen!==ST.gen)ST.pending.delete(rid);}
  sendState();
}
window.chrome.webview.addEventListener('message',ev=>{
  const m=ev.data;
  if(!m||!m.__aura_tr)return;
  if(m.cmd==='translate'){translatePage(m.tl);return;}
  if(m.cmd==='restore'){restorePage();return;}
  if(m.cmd==='config'){
    if(m.tl)ST.tl=m.tl;
    if(typeof m.quick==='boolean'){ST.quick=m.quick;if(!ST.quick)hideQuick();}
    if(typeof m.dark==='boolean'){ST.dark=m.dark;applyTheme();}
    return;
  }
  const p=ST.pending.get(m.rid);
  if(!p)return;
  ST.pending.delete(m.rid);
  if(m.err)p.reject(m.err);else p.resolve(m);
});
window.addEventListener('pageshow',e=>{if(e.persisted)sendState();});
document.addEventListener('mouseup',checkSelection,true);
document.addEventListener('dblclick',checkSelection,true);
document.addEventListener('mousedown',e=>{
  if(ST.host&&e.composedPath&&e.composedPath().includes(ST.host))return;
  hideQuick();
},true);
document.addEventListener('keydown',e=>{if(e.key==='Escape')hideQuick();},true);
}catch(e){}
})()