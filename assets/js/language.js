(()=>{try{
const NP=Navigator.prototype,langs=Object.freeze(['$LANG','$BASE']);
Object.defineProperty(NP,'language',{get(){return '$LANG'},enumerable:true,configurable:true});
Object.defineProperty(NP,'languages',{get(){return langs},enumerable:true,configurable:true});
}catch(e){}})()