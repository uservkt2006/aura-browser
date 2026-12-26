(()=>{try{
if(window.__auraGestures||!/^https?:$/.test(location.protocol)||!window.chrome||!chrome.webview)return;
window.__auraGestures=true;
const CFG=__AURA_GESTURE_CFG__;
const send=o=>{try{chrome.webview.postMessage(JSON.stringify(o))}catch(e){}};
// ---- Mouse gestures: hold right button and drag. L back, R forward,
// U top, D bottom, UD reload, DU new tab, DR close tab, UL reopen tab.
if(CFG.gestures){
  let pts=null,seq='',suppress=false,trail=null,ctx=null;
  const draw=()=>{
    if(!trail){trail=document.createElement('canvas');trail.style.cssText='position:fixed;inset:0;width:100%;height:100%;pointer-events:none;z-index:2147483647';document.documentElement.appendChild(trail);}
    trail.width=innerWidth;trail.height=innerHeight;ctx=trail.getContext('2d');
    ctx.strokeStyle='rgba(185,138,68,.9)';ctx.lineWidth=3;ctx.lineJoin='round';ctx.lineCap='round';
    ctx.beginPath();pts.forEach((p,i)=>i?ctx.lineTo(p[0],p[1]):ctx.moveTo(p[0],p[1]));ctx.stroke();
  };
  const clear=()=>{if(trail){trail.remove();trail=null;ctx=null;}};
  addEventListener('mousedown',e=>{
    if(e.button!==2)return;
    pts=[[e.clientX,e.clientY]];seq='';
  },true);
  addEventListener('mousemove',e=>{
    if(!pts)return;
    const last=pts[pts.length-1],dx=e.clientX-last[0],dy=e.clientY-last[1];
    if(Math.hypot(dx,dy)<18)return;
    const d=Math.abs(dx)>Math.abs(dy)?(dx>0?'R':'L'):(dy>0?'D':'U');
    if(seq[seq.length-1]!==d&&seq.length<4)seq+=d;
    pts.push([e.clientX,e.clientY]);
    if(seq)draw();
  },true);
  addEventListener('mouseup',e=>{
    if(e.button!==2||!pts)return;
    const s=seq;pts=null;seq='';clear();
    if(s){suppress=true;send({__aura_gesture:s});}
  },true);
  addEventListener('contextmenu',e=>{
    if(suppress){suppress=false;e.preventDefault();e.stopPropagation();}
  },true);
}
// ---- Super drag: drag a link/image/selected text and drop it on empty
// page area. Link/image opens in a new tab, text searches in a new tab.
if(CFG.superdrag){
  let drag=null;
  addEventListener('dragstart',e=>{
    const t=e.target;
    const a=t.closest?t.closest('a[href]'):null;
    const img=t.tagName==='IMG'?t:null;
    const sel=String(getSelection()||'').trim();
    if(a&&/^https?:/i.test(a.href))drag={kind:'link',url:a.href,x:e.clientX,y:e.clientY};
    else if(img&&(img.currentSrc||img.src))drag={kind:'image',url:img.currentSrc||img.src,x:e.clientX,y:e.clientY};
    else if(sel)drag={kind:'text',text:sel.slice(0,300),x:e.clientX,y:e.clientY};
    else drag=null;
  },true);
  addEventListener('dragend',e=>{
    if(!drag)return;
    const d=drag;drag=null;
    const far=Math.hypot(e.clientX-d.x,e.clientY-d.y)>60;
    // dropEffect 'none' = dropped outside any drop target on the page.
    if(far&&e.dataTransfer&&e.dataTransfer.dropEffect==='none'){
      send({__aura_drag:d});
    }
  },true);
}
}catch(e){}})()
