'use strict';
// This script runs first on every page. The service marks the pages it serves
// on Linux. Windows has drive letters, Linux has a folder for each drive.
const onLinux=document.documentElement?.dataset?.system==='linux';
const systemName=onLinux?'Linux':'Windows';
const slash=onLinux?'/':'\\';
const localPath=path=>onLinux?path:path.replaceAll('/','\\');
const joinPath=(base,...parts)=>[base.endsWith(slash)?base.slice(0,-1):base,...parts].join(slash);
const driveName=drive=>onLinux?drive:drive+':';
const driveOf=(path,drives)=>onLinux?
 drives.filter(d=>path===d||path.startsWith(d+'/')).sort((a,b)=>b.length-a.length)[0]:
 /^[a-z]:/i.test(path)?path[0].toUpperCase():undefined;
// Only the browser fallback returns this public marker. Never store the
// marker or the separate action key in a URL, cookie or browser storage.
const browserSession=(()=>{
 const header='X-Vault-Session';
 let marker='',ended=false,channel,strip,dialog,stop,check,blocked;
 const element=(tag,text)=>{
   const node=document.createElement(tag);
   node.textContent=text;
   return node
 };
 function end(reason){
   if(ended)return;
   ended=true;
   if(reason==='stopped'){
     try{channel?.postMessage('stopped')}catch{/* This tab must still finish closing. */}
   }
   channel?.close();
   document.body.classList.add('sessionEnded');
   for(const item of document.body.children)item.inert=true;
   const message=document.createElement('div');
   message.id='sessionEnd';
   message.tabIndex=-1;
   message.setAttribute('role','status');
   const changed=reason==='changed';
   document.title=changed?'Vault session changed':'Vault stop requested';
   message.append(element('small','OffNet Vault'),
     element('h2',changed?'This session has changed':'Stop requested'),
     element('p',changed?'This tab will not load a different library. Close it and use your Vault launcher to reopen.':
     'Close all Vault tabs. Wait for '+(onLinux?'Vault to end in its terminal':'the Vault command window to close')+' before unplugging your drive.'));
   document.body.append(message);
   for(const open of document.querySelectorAll('dialog[open]'))open.close();
   message.focus()
 }
 async function request(url,options){
   if(ended)throw Error('This Vault session has ended.');
   if(marker)options={...options,headers:{...options?.headers,[header]:marker}};
   let response;
   try{response=await fetch(url,options)}
   catch(error){
     if(strip)strip.querySelector('strong').textContent='Connection unconfirmed';
     throw error
   }
   const incoming=response.headers?.get(header);
   if(marker&&incoming!==marker){
     end('changed');
     throw Error('Vault session changed.')
   }
   if(ended)throw Error('This Vault session has ended.');
   if(!marker&&incoming&&/^[a-f0-9]{32}$/.test(incoming))marker=incoming;
   if(strip&&response.ok)strip.querySelector('strong').textContent=strip.dataset.label;
   return response
 }
 function mount({label,temporary=false,quit,status,busy}){
   if(!marker||strip||ended)return;
   stop=quit;check=status;blocked=busy;
   const main=document.querySelector('main');
   strip=document.createElement('div');
   strip.id='sessionStrip';
   strip.dataset.label=label;
   const text=document.createElement('div');
   text.append(element('strong',label),element('span','Closing this tab leaves Vault running on this PC.'));
   const review=element('button','Stop server');
   review.setAttribute('aria-haspopup','dialog');
   review.onclick=open;
   strip.append(text,review);
   const head=main.querySelector('header');
   if(head)head.after(strip);else main.prepend(strip);
   dialog=document.createElement('dialog');
   dialog.id='sessionStop';
   dialog.setAttribute('aria-labelledby','sessionTitle');
   dialog.innerHTML='<small>Browser session</small><h2 id="sessionTitle">Stop the Vault server?</h2>'+
     '<p>Your browser may remember access while Vault runs. Anyone using this browser profile may see your library, even in Offline mode.</p>'+
     '<p>Stopping disconnects every tab using this server. Save changes in other tabs first.</p>'+
     (temporary?'<p>Temporary Vault settings will be discarded. Your browser may keep site data.</p>':'')+
     '<p id="sessionNote" role="status"></p><div><button id="sessionKeep" autofocus>Keep running</button><button id="sessionConfirm">Stop server</button></div>';
   document.body.append(dialog);
   const keep=dialog.querySelector('#sessionKeep'),confirm=dialog.querySelector('#sessionConfirm');
   const note=dialog.querySelector('#sessionNote');
   keep.onclick=()=>dialog.close();
   dialog.oncancel=event=>{if(keep.disabled)event.preventDefault()};
   confirm.onclick=async()=>{
     if(confirm.disabled||ended)return;
     const reason=blocked();
     if(reason){note.textContent=reason;return}
     const state=check();
     if(state!=='ready'&&confirm.dataset.warning!==state){
       note.textContent=state==='waiting'?'Changes are still saving. Wait and try again, or stop anyway and risk losing them.':
         'Some changes could not be saved. Keep running to retry, or stop anyway and lose unsaved changes.';
       confirm.dataset.warning=state;
       confirm.textContent='Stop anyway';
       keep.focus();
       return
     }
     keep.disabled=confirm.disabled=true;
     note.textContent='Requesting shutdown…';
     try{
       const result=await stop();
       if(!result?.ok)throw Error('Shutdown was not confirmed.');
       end('stopped')
     }catch(error){
       if(ended)return;
       keep.disabled=confirm.disabled=false;
       confirm.dataset.warning='';
       confirm.textContent='Stop server';
       note.textContent='Could not confirm shutdown. '+error.message;
       keep.focus()
     }
   };
   try{
     channel=new BroadcastChannel('offnet-vault-'+marker);
     channel.onmessage=event=>{if(event.data==='stopped')end('other')}
   }catch{/* Other tabs still check their marker on every API response. */}
 }
 function open(){
   if(ended||!dialog||dialog.open)return;
   const confirm=dialog.querySelector('#sessionConfirm');
   confirm.textContent='Stop server';
   confirm.dataset.warning='';
   dialog.querySelector('#sessionNote').textContent=blocked();
   dialog.showModal();
   dialog.querySelector('#sessionKeep').focus()
 }
 return {request,mount,open,get ended(){return ended}}
})();
