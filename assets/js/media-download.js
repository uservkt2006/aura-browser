(()=>{try{
// Generic media download: collect direct video/audio file URLs on the page
// (no DRM, no stream-segment stitching) and hand them to Aura. Aura tries a
// blob download in-page; if the site blocks that, it opens the file instead.
const out=[];
const seen=new Set();
const add=(u,kind)=>{
  try{
    const abs=new URL(u,location.href).href;
    if(!/^https?:/i.test(abs)||seen.has(abs))return;
    if(/\.(m3u8|mpd)(\?|$)/i.test(abs))return; // segmented streams: not a single file
    seen.add(abs);out.push({url:abs,kind});
  }catch(e){}
};
document.querySelectorAll('video,audio').forEach(m=>{
  const kind=m.tagName.toLowerCase();
  if(m.currentSrc)add(m.currentSrc,kind);
  if(m.src)add(m.src,kind);
  m.querySelectorAll('source[src]').forEach(s=>add(s.src,kind));
});
document.querySelectorAll('a[href]').forEach(a=>{
  if(/\.(mp4|webm|mov|m4v|mp3|m4a|ogg|wav|flac)(\?|$)/i.test(a.href))add(a.href,'file');
});
chrome.webview.postMessage(JSON.stringify({__aura_media:out.slice(0,20),title:document.title}));
}catch(e){}})()
