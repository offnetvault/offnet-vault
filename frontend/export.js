'use strict';
// Only the six settings written by the original library are read here.
// Browser storage stays on this origin. Nothing is posted to the listener.
const total=document.querySelector('#total'),save=document.querySelector('#export');
try{
 const data={format:'offline-vault/3'};
 for(const key of ['saved','articles','pick','lastQueue']){
   data[key]=JSON.parse(localStorage.getItem(key)??'[]');
   if(!Array.isArray(data[key]))throw Error('Unsupported browser data');
 }
 for(const key of ['light','view']){
   const raw=localStorage.getItem(key);
   if(raw==null)continue;
   const value=JSON.parse(raw);
   if(key==='light'?typeof value!=='boolean':!['grid','list','compact'].includes(value))throw Error('Unsupported display settings');
   data[key]=value
 }
 const counts=[data.saved.length+' favorites',data.articles.length+' articles',data.pick.length+' draft items',data.lastQueue.length+' last queue items'];
 if('light' in data)counts.push(data.light?'Light theme':'Dark theme');
 if('view' in data)counts.push(data.view+' view');
 total.textContent=counts.join(' · ');
 save.disabled=!(data.saved.length+data.articles.length+data.pick.length+data.lastQueue.length||'light' in data||'view' in data);
 save.onclick=()=>{
   const file=new Blob([JSON.stringify(data)],{type:'application/json'});
   const link=document.createElement('a');
   link.href=URL.createObjectURL(file);link.download='old-vault-favorites.json';link.click();
   setTimeout(()=>URL.revokeObjectURL(link.href),3000)
 };
}catch{total.textContent='Could not read the old library. Check browser permissions and profile.'}
