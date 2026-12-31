'use strict';
const $=id=>document.getElementById(id);
const choices={
 create:['Create a Vault','Where should we save your files?','Choose a drive and name a new folder, or browse to an empty one. Already have a Vault? Choose its folder to open it. You can change the download folders later.','Create Vault'],
 open:['Open a Vault','Find your Vault folder','Choose the folder containing Kit, not the Kit folder itself. Keep the drive connected while you use it.','Open Vault'],
 restore:['Restore a backup','Choose a new home for your files','Select a new or empty destination. You’ll choose the backup drive and review missing files in the next step.','Continue to Restore files']
};
let config,op,current,review,busy=false;
const driveRoot=drive=>onLinux?drive:drive+':\\';
function screen(id,focus){
 for(const name of ['intro','select','summary','privacy'])$(name).hidden=name!==id;
 $('error').textContent='';
 if(focus)$(focus).focus();
}
function buttons(list,caption,action){
 return list.map(name=>{
  const b=document.createElement('button');
  b.textContent=caption(name);b.onclick=()=>action(name);return b
 })
}
async function task(fn){
 if(busy)return;
 busy=true;$('error').textContent='';
 document.querySelector('main').inert=true;
 try{await fn()}catch(e){$('error').textContent=e.message}
 finally{busy=false;document.querySelector('main').inert=false;
  const heading=document.querySelector('section:not([hidden]) h2');
  if($('error').textContent){$('error').focus();$('error').scrollIntoView({block:'nearest'})}
  else if(heading&&$('tree').hidden)heading.focus()
  else if(!$('intro').hidden&&config) {
   if(!$('forgotten').hidden)$('forgotten').focus();
   else if(!$('recent').hidden&&!$('forget').hidden&&review===null)$('forget').focus()
  }
 }
}
async function call(action,data){
 const r=await browserSession.request('/api/setup',{method:'POST',headers:{'Content-Type':'application/json','X-Vault':config.key},body:JSON.stringify({action,...data})});
 if(r.status===404){location.reload();throw Error('Reopening your Vault…')}
 const v=await r.json();
 if(!r.ok)throw Error(v.error||'Review your folder and try again.');
 return v
}
// Keep a pasted path intact so a long name cannot become a different folder.
const folderPath=()=>{
 const path=$('path').value.trim();
 return onLinux?path.replace(/^~(?=\/|$)/,()=>config.drives[0]||'~').replace(/\/+$/,''):path.replace(/\\$/,'')
};
function checkPath(){
 const length=folderPath().length;
 const long=length>180;
 $('path').setAttribute('aria-invalid',String(long));
 $('review').disabled=long;
 $('pathHint').textContent=long
    ?'This path is too long. Shorten it or choose a folder closer to the drive root. '+length+' / 180'
    :length>=150?'Folder path length · '+length+' / 180':'';
 return !long
}
function setPath(path){
 $('path').value=path;$('tree').hidden=true;
 $('error').textContent='';checkPath();
 const own=driveOf(path,config.drives);
 for(const button of $('drives').children)button.setAttribute('aria-pressed',String(own!==undefined&&button.textContent===driveRoot(own)))
}
function begin(kind,path){
 $('forgotten').hidden=true;
 op=kind;
 const [label,title,info]=choices[op];
 $('operation').textContent=label;$('title').textContent=title;
 $('instructions').textContent=info;
 const first=onLinux?config.drives[0]||'/home':config.drives.includes('C')?'C':config.drives[0]||'C';
 const initial=path||driveRoot(config.last&&driveOf(config.last,config.drives)||first);
 setPath(path||(op==='open'?initial:joinPath(initial,op==='restore'?'Recovered Vault':'My Vault')));
 screen('select','title')
}
function browse(path){
 task(async()=>{
   const data=await call('browse',{path});
   current=path;
   $('parent').textContent=current;
   $('up').hidden=!data.parent;
   $('up').onclick=()=>browse(data.parent);
   $('use').hidden=!data.parent;
   $('new').hidden=op==='open';
   $('folders').replaceChildren(...buttons(data.folders,n=>n,n=>browse(joinPath(current,n))));
   if(!data.folders.length)$('folders').textContent='No visible subfolders.';
   $('folders').scrollTop=0;$('tree').hidden=false;
   $('tree').scrollIntoView({block:'nearest'})
 })
}
function reviewFolder(){
 if(!checkPath())return;
 task(async()=>{
  review=await call('review',{choice:{op,path:folderPath()}});
  // Create on a folder that already is a Vault comes back as one to open.
  const kind=review.op;
  $('heading').textContent=kind==='open'?'Open this Vault?':kind==='create'?'Create your Vault here?':'Use this restore destination?';
  $('finish').textContent=choices[kind][3];
  $('chosen').textContent=review.path;
  $('space').textContent=(review.existing?'Existing folder':'New folder')+(review.free==null?'':' · '+(review.free/1e9).toLocaleString(undefined,{maximumFractionDigits:1})+' GB free on this drive');
  $('explain').textContent=kind==='open'?(kind===op?'':'This folder already is a Vault. Nothing has to be deleted. ')+'It opens offline, and your files stay where they are.':
   kind==='create'?'We’ll save a small catalog here. Your library starts empty. Browse the catalog and choose what to download whenever you’re ready.':
   'We’ll create an empty Vault here and open Restore files. You’ll choose a backup set and approve the files before anything is copied.';
  $('added').hidden=kind!=='open'||review.known;
  $('remember').hidden=!config.standalone;
  if(!config.standalone)$('hint').textContent='This session has separate settings. A normal launch returns to your original library.';
  $('tree').hidden=true;
  screen('summary','heading')
 })
}
function showRecent(){
 $('recent').hidden=!config.last&&!config.unavailable;
 $('resume').hidden=!config.last||config.unavailable;
 $('forget').hidden=!config.canForget;
 $('notice').textContent=!config.last
   ?(config.unavailable?'Setup can’t read the saved location safely. Check the app settings folder.':'')
   :(config.unavailable?'Recent Vault unavailable or changed. Reconnect its drive and use Open a Vault.':'Recent · '+config.last)
    +(config.canForget?'':' The saved location is read-only.');
}
function endForget(){
 review=null;
 $('savedPath').textContent='';$('opening').textContent='';
 screen('intro')
}
$('forget').onclick=()=>task(async()=>{
 review=await call('reviewForget');
 $('savedPath').textContent=review.path;
 $('opening').textContent=!config.standalone?'Your original library will still open normally.':
   (review.automatic?'Automatic opening will stop.':'Automatic opening is already off.')+
   ' Preview will need you to open a Vault in the regular app first.';
 screen('privacy')
});
$('cancelForget').onclick=()=>task(async()=>{
 try{await call('cancel',{token:review.token})}finally{endForget()}
});
$('confirmForget').onclick=()=>task(async()=>{
 try{
  await call('confirmForget',{token:review.token,approved:true});
  config.last=null;config.unavailable=false;config.canForget=false;
  // Clear earlier folder drafts too, including a browse tree hidden by Back.
  current=null;setPath('');$('auto').checked=false;
  $('chosen').textContent='';$('parent').textContent='';
  $('folders').replaceChildren();$('up').onclick=null;
  $('forgotten').hidden=false
 }catch(e){
  config.last=null;config.unavailable=true;config.canForget=false;
  const response=await browserSession.request('/api/setup');
  if(response.ok)config=await response.json();
  throw e
 }finally{showRecent();endForget()}
});
$('resume').onclick=()=>{begin('open',config.last);reviewFolder()};
$('home').onclick=()=>{screen('intro');document.querySelector('[data-op="'+op+'"]').focus()};
$('edit').onclick=()=>screen('select','path');
$('path').oninput=()=>setPath($('path').value);
$('path').onkeydown=e=>{if(e.key==='Enter')reviewFolder()};
$('browse').onclick=()=>{
 const p=onLinux?folderPath():$('path').value.trim();
 const end=p.lastIndexOf(slash);
 if(onLinux)browse(config.drives.includes(p)?p:end>0?p.slice(0,end):'/');
 else browse(end<=2?p.slice(0,3):p.slice(0,end))
};
$('use').onclick=()=>{setPath(current);$('review').focus()};
$('new').onclick=()=>{
 setPath(joinPath(current,op==='restore'?'Recovered Vault':'My Vault'));
 const path=$('path');
 path.focus();path.setSelectionRange(path.value.lastIndexOf(slash)+1,path.value.length)
};
$('review').onclick=reviewFolder;
$('finish').onclick=()=>task(async()=>{
 try{
  const result=await call('confirm',{approved:true,token:review.token,automatic:config.standalone&&$('auto').checked});
  if(result.restore)location.hash='restore';
  location.reload()
 }catch(e){screen('select','path');throw e}
});
document.addEventListener('keydown',e=>{
 if(e.key!=='Escape'||busy||browserSession.ended||$('sessionStop')?.open)return;
 if(!$('privacy').hidden)$('cancelForget').click();
 else if(!$('summary').hidden)$('edit').click();
 else if(!$('tree').hidden){$('tree').hidden=true;$('browse').focus()}
 else if(!$('select').hidden)$('home').click()
});
task(async()=>{
 const resp=await browserSession.request('/api/setup');
 if(!resp.ok)throw Error('Close OffNet Vault and open it again.');
 config=await resp.json();
 if(!config.desktop)browserSession.mount({
   label:'Browser setup',quit:()=>call('quit'),status:()=>'ready',
   busy:()=>busy?'Wait for the current setup step to finish.':''
 });
 $('version').textContent='v'+config.version;
 if(onLinux)$('hint').textContent='To see these choices again, right-click the app’s icon and pick “Choose another library”, or start offnet-vault with --setup.';
 $('drives').replaceChildren(...buttons(config.drives,driveRoot,d=>{
   const base=driveRoot(d);
   setPath(op==='open'?base:joinPath(base,op==='restore'?'Recovered Vault':'My Vault'));
   if(op==='open')browse(base)
 }));
 for(const b of document.querySelectorAll('[data-op]'))b.onclick=()=>begin(b.dataset.op);
 showRecent()
});
