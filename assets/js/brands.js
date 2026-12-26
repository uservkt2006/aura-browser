(()=>{try{
const NP=Navigator.prototype,langs=Object.freeze(['$LANG','$BASE']);
Object.defineProperty(NP,'language',{get(){return '$LANG'},enumerable:true,configurable:true});
Object.defineProperty(NP,'languages',{get(){return langs},enumerable:true,configurable:true});
}catch(e){}
const d=navigator.userAgentData,P=self.NavigatorUAData&&NavigatorUAData.prototype;
if(!d||!P)return;
const need=l=>l.some(b=>/Edge|Aura/.test(b.brand))||!l.some(b=>/Google Chrome/.test(b.brand))||!l.some(b=>/Aura/.test(b.brand));
if(!need(d.brands))return;
const g=Object.getOwnPropertyDescriptor(P,'brands'),h=P.getHighEntropyValues,j=P.toJSON,
cv=l=>{const c=l.find(b=>/Chromium/.test(b.brand));return c?c.version:'$MAJOR'},
f=(l,v)=>{let o=l.filter(b=>!/Edge|Aura/.test(b.brand));
if(!o.some(b=>/Google Chrome/.test(b.brand)))o=o.concat({brand:'Google Chrome',version:cv(l)});
if(!o.some(b=>/Aura/.test(b.brand)))o=o.concat({brand:'Aura',version:v});return o},
w=o=>{if(o.brands)o.brands=f(o.brands,'$MAJOR');if(o.fullVersionList)o.fullVersionList=f(o.fullVersionList,'$FULL');return o};
Object.defineProperty(P,'brands',{...g,get(){return f(g.get.call(this),'$MAJOR')}});
P.getHighEntropyValues=function(x){return h.call(this,x).then(w)};P.toJSON=function(){return w(j.call(this))}})()