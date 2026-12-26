(()=>{try{
if(window.__auraPw)return;window.__auraPw=1;
const post=o=>{try{chrome.webview.postMessage(o)}catch(e){}};
const visible=el=>{const r=el.getBoundingClientRect();const s=getComputedStyle(el);
  return r.width>0&&r.height>0&&s.visibility!=='hidden'&&s.display!=='none'&&!el.disabled};
const pwFields=()=>[...document.querySelectorAll('input[type=password]')].filter(visible);
const userField=pw=>{
  const scope=pw.form||document;
  const inputs=[...scope.querySelectorAll('input')].filter(visible);
  const before=inputs.slice(0,inputs.indexOf(pw)).reverse();
  return before.find(i=>['text','email','tel',''].includes((i.type||'').toLowerCase())
      &&!/search|otp|code|captcha/i.test((i.name||'')+(i.id||'')+(i.autocomplete||'')))
    ||inputs.find(i=>(i.autocomplete||'').includes('username')||(i.type||'')==='email')||null};
let reported=false;
const scan=()=>{if(!reported&&pwFields().length){reported=true;
  post({__aura_pw:'form',url:location.href})}};
let last='',lastAt=0;
const collect=()=>{
  for(const pw of pwFields()){
    if(!pw.value)continue;
    const u=userField(pw);
    const user=u?u.value:'';
    const key=user+'\n'+pw.value;
    const now=Date.now();
    if(key===last&&now-lastAt<3000)return;
    last=key;lastAt=now;
    post({__aura_pw:'submit',url:location.href,user:user,pass:pw.value});
    return;
  }};
document.addEventListener('submit',()=>collect(),true);
document.addEventListener('click',e=>{
  const b=e.target.closest&&e.target.closest('button,input[type=submit],input[type=image],[role=button]');
  if(b&&(b.type==='submit'||!b.type||b.getAttribute('role')==='button'))setTimeout(collect,0);
},true);
document.addEventListener('keydown',e=>{
  if(e.key==='Enter'&&e.target&&e.target.type==='password')collect();
},true);
if(document.readyState==='loading')document.addEventListener('DOMContentLoaded',scan);
else scan();
let tries=0;
const iv=setInterval(()=>{scan();if(reported||++tries>20)clearInterval(iv)},500);
try{let pend=0;const mo=new MutationObserver(()=>{if(pend)return;pend=setTimeout(()=>{pend=0;scan()},500)});mo.observe(document.documentElement,{childList:true,subtree:true});setTimeout(()=>mo.disconnect(),30000)}catch(e){}
}catch(e){}})()