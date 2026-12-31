'use strict';
// Folder changes and download approvals are deliberately separate operations.
let storageInfo=null,storageReview=null,storageRequest=0;
const storageRole=r=>r==='Models'?'AI models':'GitHub releases';
const storageDefault=(s,role)=>s.defaults[role]||'archive';
const storagePlace=(s,key)=>s.places.find(p=>p.key===key);
const freeLabel=p=>!p.connected?'Reconnect drive':p.free==null?'Space unavailable':size(p.free)+' free';
function storagePicker(s,key){
 return s.places.map(p=>'<option value="'+esc(p.key)+'" '+(p.key===key?'selected ':'')+(p.connected?'':'disabled')+'>'+esc(p.path)+' · '+freeLabel(p)+'</option>').join('')
}
function storagePanel(s){
 const reason=s.readOnly?'Open the regular application to change locations.':
   state.job.active||state.diagnosing||state.planner.plan?'Wait for transfers, tests and schedules to finish before changing locations.':'';
 const edit=!reason;
 const headings=['Models','GitHub'].map(role=>{
   const key=storageDefault(s,role),p=storagePlace(s,key);
   return '<div class="locDefault"><div>'+icon(role==='Models'?'ai':'software',18)+'<b>'+storageRole(role)+'</b></div>'+
    '<strong>'+esc(p.path)+'</strong><div><small class="'+(p.connected?'':'locOffline')+'">'+freeLabel(p)+'</small>'+
    (edit&&s.places.length>1?btn('loc-default','Change','folder','soft',role,'Change the default for '+storageRole(role)):'')+'</div></div>'
 }).join('');
 const entries=s.places.map(p=>{
   const main=p.key==='archive',used=['Models','GitHub'].some(role=>storageDefault(s,role)===p.key);
   return '<div class="locEntry"><span class="locDrive '+(p.connected?'':'locOffline')+'">'+icon(p.connected?'drive':'alert',21)+'</span><div class="grow"><b class="canCopy">'+esc(p.path)+'</b><small>'+
     (main?'Original archive':p.assigned+' assigned '+(p.assigned===1?'item':'items'))+' · <span class="'+(p.connected?'':'locOffline')+'">'+freeLabel(p)+'</span></small></div>'+
     (edit&&!main?'<div class="locButtons">'+(!p.connected?btn('loc-link','Reconnect','folder','soft',p.key):'')+(!used&&!p.assigned?btn('loc-forget','Forget','','',p.key):'')+'</div>':'')+'</div>'
 }).join('');
 return '<div class="locHeading"><div><div class="label">Storage locations</div><h2>Save new downloads to</h2></div><div class="locButtons">'+
   btn('loc-refresh','Refresh','recover','soft')+(edit?btn('loc-add','Add folder','plus','primary'):'')+'</div></div>'+
   '<p>Choose a default folder for each type of file. Files already queued or saved stay where they are.</p>'+
   (reason?'<p class="warning">'+esc(reason)+'</p>':'')+'<div class="locDefaults">'+headings+'</div>'+
   (catalog.desktop&&!state.preview?'<p>To create, open or restore another Vault, close the app and '+(onLinux?'start it with “Choose another library” from the right-click menu of its icon, or with --setup.':'hold Shift while opening it again.')+'</p>':'')+
   '<h3>Drives &amp; folders</h3>'+entries+
   '<small class="locHint">Vault keeps 5 GB free on each drive. Folders on the same drive share its free space. Backup &amp; recovery includes verified additions from connected folders.</small>'+copyOptions(s,edit)
}
async function loadLocations(){
 const host=$('#locations'),ticket=++storageRequest;
 if(!host)return;
 try{
   const s=await call('locations');
   if(ticket!==storageRequest||host!==$('#locations'))return;
   storageInfo=s;host.innerHTML=storagePanel(s)
 }catch(e){
   if(host===$('#locations'))host.innerHTML='<p class="warning">'+esc(e.message)+'</p>'+btn('loc-refresh','Try again','recover')
 }
}
function storageDialog(title,body,action,label,id='',back='close'){
 show('<div class="inside review locDialog"><div class="label">Storage locations</div><h2>'+esc(title)+'</h2>'+body+
   '<div role="alert" class="locError"></div><div class="actions spaced">'+btn('loc-'+action,label,'right','primary',id)+btn(back,'Cancel')+'</div></div>')
}
// A drive on Linux can come back in another folder, so leave its old one out.
function folderOnDrive(path,drives){
 if(!onLinux)return path.slice(3);
 const drive=driveOf(path,drives);
 return drive?path.slice(drive.length+1):path.replace(/^\/(?:run\/media\/[^/]+|media\/[^/]+|mnt)\/[^/]+\//,'')
}
function typedFolder(text,drive){
 const folder=localPath(text.trim()).replace(onLinux?/\/+$/:/\\+$/,'');
 const full=onLinux?folder.startsWith('/'):/^[a-z]:\\/i.test(folder);
 if(!folder||!full&&(folder.startsWith(slash)||/^[a-z]:$/i.test(folder)))throw Error('Enter a folder name on a local drive.');
 return full?folder:onLinux?joinPath(drive,folder):drive+':\\'+folder
}
function storageForm(key){
 const s=storageInfo,p=key&&storagePlace(s,key);
 // The system drive or the home folder is only the last choice.
 const main=driveOf(state.root,s.drives),other=s.drives.find(v=>v!==main&&v!==(onLinux?s.drives[0]:'C'))||main;
 const drive=p?driveOf(p.path,s.drives)||other:other;
 const options=s.drives.map(c=>'<option '+(drive===c?'selected':'')+' value="'+esc(c)+'">'+esc(onLinux?c:c+':\\')+'</option>').join('');
 const folder=p?folderOnDrive(p.path,s.drives):'Vault Downloads';
 storageDialog(p?'Reconnect a folder':'Add a download folder',
   '<p>'+(p?'Locate the same folder on the original drive. Vault will check its identity before reconnecting.':
   'Choose a local drive and a new or empty folder outside your archive. For nested folders, the parent must already exist.')+'</p>'+
   '<div class="locFields"><label>Drive<select id="locDrive">'+options+'</select></label><label>Folder on drive<input id="locPath" autocomplete="off" maxlength="197" value="'+esc(folder)+'"></label></div>'+
   '<p class="canCopy">'+(p?'Previous location · '+esc(p.path):'Example · Archive'+slash+'Vault Downloads. You can also paste a full '+(onLinux?'':'drive ')+'path. No files will be moved.')+'</p>','preview','Review folder',key)
}
function storageChoice(role){
 const assign=!role,s=assign?batchRequest.storage:storageInfo;
 const current=Object.keys(s.needed||{})[0];
 const pinned=assign?batchRequest.ids.length-s.movable.length:0;
 storageDialog(assign?'Change download folder':'Choose a default',
   '<p>'+(assign?'Change the destination for '+s.movable.length+' unstarted '+(s.movable.length===1?'item.':'items.')+(pinned?' '+pinned+' already started and will stay in place.':''):
     'Only newly queued '+storageRole(role).toLowerCase()+' will use this folder.')+'</p>'+
   '<label>Save to<select id="locChoice">'+storagePicker(s,assign?current:storageDefault(s,role))+'</select></label>'+
   '<p>To use another drive, add a folder in Storage first.</p>','choose','Review change',role,assign?'loc-back':'close')
}
async function storagePreview(fields){
 const v=await call('reviewLocation',fields);
 if(!$('#modal').open&&fields.op!=='forget')return;
 const [title,copy,button]={
   register:['Add this folder?',(v.folder?'Use this empty folder':'Create this folder')+' and save a small ID file inside it. Choose a default afterward.','Add folder'],
   reconnect:['Reconnect this folder?','The saved location ID matches. Vault will use this path for its assigned items.','Reconnect'],
   default:['Change default folder?',storageRole(v.role)+' added to the queue from now on will use this folder. Existing items keep their current location.','Set default'],
   forget:['Forget this folder?',(v.recorded?'This removes access to '+v.recorded+' saved or unfinished copies in this folder. You will lose Switch back and Resume for them. ':'Remove this location from the profile. ')+'The folder, files and ID stay on disk.','Forget folder'],
   assign:['Change destination?',(v.ids?.length||0)+' unstarted '+(v.ids?.length===1?'item':'items')+' · '+size(v.bytes||0)+'. This saves your choice and returns to the download review.','Save destination']
 }[v.op];
 storageReview={...fields,approved:true,token:v.token};
 const items=v.files?'<div class="locItems">'+v.files.map(([name])=>'<small>'+esc(name)+'</small>').join('')+'</div>':'';
 storageDialog(title,'<strong class="locPath">'+icon('folder',18)+esc(v.path)+'</strong><p>'+esc(copy)+'</p>'+items+
   '<small>No files will be moved or downloaded.</small>','save',button,'',v.op==='assign'?'loc-back':'close')
}
function batchLocations(s,count){
 const entries=Object.entries(s.needed);
 const rows=entries.map(([key,bytes])=>{
   const p=storagePlace(s,key);
   const folders=(s.roles?.[key]||[]).map(role=>joinPath(p.path,'Additions',role));
   const paths=folders.length?folders:[p.path];
   return '<div class="locDest">'+icon('drive',18)+'<div><b>'+paths.map(esc).join('<br>')+'</b><small>'+size(bytes)+' needed · '+freeLabel(p)+'</small></div></div>'
 }).join('');
 const locked=count>s.movable.length;
 return '<section class="locSummary"><div class="locHeading"><b>Save to</b>'+
   (!s.readOnly&&s.movable.length&&s.places.filter(p=>p.connected).length>1?btn('loc-assign','Change folder','folder','soft'):
    !s.readOnly&&s.movable.length?btn('page','Open Storage','drive','soft','storage'):'')+'</div>'+rows+
   (locked?'<small>Started items stay in their original folders.</small>':'')+
   (!s.readOnly&&s.movable.length&&s.places.filter(p=>p.connected).length===1?'<small>For another destination, add a folder in Storage first.</small>':'')+
   (entries.length>1?'<small>Folders on the same drive share free space.</small>':'')+'</section>'
}
async function locationAction(action,id,b){
 if(b.disabled)return;
 const back=()=>reviewBatch(batchRequest.ids,batchRequest.option,batchRequest.once);
 b.disabled=true;
 try{
   switch(action){
    case 'browse':copyBrowser();return;
    case 'item':copyChoice(storageInfo,id);return;
    case 'continue':copyChoice(storageInfo,...id.split(','));return;
    case 'from-item':{
       const dialog=$('#modal .inside');
       const s=await call('locations');
       if(dialog===$('#modal[open] .inside'))copyChoice(s,id);
       return
    }
    case 'check-copy':await reviewLocalCopy(id);return;
    case 'refresh':await loadLocations();await refreshShelf();return;
    case 'add':case 'link':storageForm(id);return;
    case 'default':case 'assign':storageChoice(id);return;
    case 'back':await back();return;
    case 'forget':await storagePreview({op:'forget',key:id});return;
    case 'preview':{
       const path=typedFolder($('#locPath').value,$('#locDrive').value);
       await storagePreview({op:id?'reconnect':'register',path,key:id});return
    }
    case 'choose':{
       const key=$('#locChoice').value;
       await storagePreview(id?{op:'default',role:id,key}:{op:'assign',ids:batchRequest.storage.movable,key});return
    }
    case 'save':{
       const fields=storageReview;
       if(!fields)throw Error('Review this folder again.');
       storageReview=null;
       const s=await call('saveLocation',fields);
       if(fields.op==='copy'){
          if(!s.started)throw Error('Review your storage choices again.');
          $('#modal').close();navigate('storage');await refresh();await loadLocations();await refreshShelf();return
       }
       storageInfo=s;
       $('#modal').close();
       if($('#locations'))$('#locations').innerHTML=storagePanel(s);
       await refreshShelf();
       if(fields.op==='assign'){pendingDownload=null;await back()}
       toast(fields.op==='register'?'Folder added. Use Change to select a default.':'Storage updated.');
       return
    }
   }
 }catch(e){
   const message=$('#modal[open] .locError');
   if(message)message.textContent=e.message;else toast(e.message)
 }finally{b.disabled=false}
}
// A local copy has its own approval. No download or network mode changes here.
function copyLabel(item){
 const name=item.name.split(' / ').pop();
 return name.replace(/\.gguf$/i,'')
}
function copyOptions(s,edit){
 const items=s.copyItems||[],ready=items.filter(t=>t.eligible);
 const destinations=s.places.filter(p=>p.connected).length>1;
 const summaries=items.flatMap(t=>t.copies.map(c=>{
   const p=storagePlace(s,c.key);
   if(!p)return '';
   const active=state.job.active&&state.job.local_copy&&state.job.ids?.includes(t.id);
   return '<div class="locEntry"><span class="locDrive '+(c.retained?'':'locOffline')+'">'+icon(c.retained?'folder':'pause',18)+'</span>'+
     '<div class="grow"><b>'+esc(copyLabel(t))+'</b><small class="canCopy">'+(c.retained?'Previous copy':active?'Copy in progress':'Unfinished copy')+' · '+esc(p.path)+'</small></div>'+
     (edit&&p.connected&&t.eligible?btn('loc-continue',c.retained?'Switch back':'Review & resume',c.retained?'recover':'right','soft',t.id+','+p.key):
      !p.connected?'<small class="locOffline">Reconnect drive</small>':!t.eligible?'<small>Check source</small>':'')+'</div>'
 })).join('');
 return '<section class="copyBlock"><div class="locHeading"><div><div class="label">Saved additions</div><h3>Copy &amp; switch</h3></div>'+
    (edit&&ready.length&&destinations?btn('loc-browse','Choose item','folder','soft'):'')+'</div>'+
    '<p>Copy a verified model or GitHub release. Vault checks every file before switching folders and keeps your original copy.</p>'+
    (edit&&!destinations?'<small>Add or reconnect another folder to get started.</small>':
     edit&&!ready.length?'<small>Verify an addition first. Paused and blocked items stay in place.</small>':
     edit?'<small>'+ready.length+' eligible '+(ready.length===1?'item':'items')+' · No internet needed</small>':'')+
    (summaries?'<div class="copyHistory">'+summaries+'</div>':'')+'</section>'
}
function copyBrowser(){
 const items=storageInfo.copyItems.filter(t=>t.eligible);
 show('<div class="inside review locDialog"><div class="label">Copy &amp; switch</div><h2>Choose a saved item</h2>'+
   '<input type="search" id="copyQuery" placeholder="Search verified models and releases" aria-label="Search saved additions">'+
   '<div id="copyResults"></div><div class="locError" role="alert"></div>'+btn('close','Cancel')+'</div>');
 const q=$('#copyQuery');
 const draw=()=>{
    const matches=items.filter(t=>(copyLabel(t)+' '+t.name+' '+t.role).toLowerCase().includes(q.value.trim().toLowerCase()));
    $('#copyResults').innerHTML=matches.map(t=>'<button data-act="loc-item" data-id="'+esc(t.id)+'">'+icon(t.role==='Models'?'ai':'software',19)+
      '<span><b>'+esc(copyLabel(t))+'</b><small>'+esc(storagePlace(storageInfo,t.from).path)+' · '+size(t.bytes)+' · '+t.files+(t.files===1?' file':' files')+'</small></span>'+icon('right',16)+'</button>').join('')||'<p>No matching items</p>'
 };
 q.oninput=draw;draw();q.focus()
}
function copyChoice(s,id,key){
 const t=s.copyItems?.find(x=>x.id===id&&x.eligible);
 if(!t)throw Error('Refresh Storage and verify the item before copying.');
 const targets=s.places.filter(p=>p.key!==t.from&&p.connected);
 if(!targets.length){
   show('<div class="inside review locDialog"><div class="label">Copy &amp; switch</div><h2>Add a second folder</h2>'+
    '<p>In Storage, choose Add folder or reconnect an existing folder. Your current files will stay in place.</p>'+
    '<div class="actions">'+btn('page','Open Storage','drive','primary','storage')+btn('close','Close')+'</div></div>');return
 }
 storageDialog('Choose a destination','<b class="copyName">'+esc(copyLabel(t))+'</b>'+
   '<p class="canCopy">'+size(t.bytes)+' · '+t.files+(t.files===1?' file':' files')+' · From '+esc(storagePlace(s,t.from).path)+'</p>'+
   '<label>Use a copy in<select id="copyTarget">'+storagePicker({places:targets},key||targets[0].key)+'</select></label>'+
   '<div id="copyMode"></div><p>Other versions, vision adapters and queued downloads stay in their current folders.</p>','check-copy','Review copy',t.id);
 const pick=$('#copyTarget');
 const mode=()=>{
   const saved=t.copies.find(c=>c.key===pick.value);
   $('#copyMode').innerHTML=!saved?'<small>Vault leaves the current copy on disk.</small>':saved.retained?
      '<small>Vault will recheck the previous copy before using it.</small>':
      '<small>Vault will compare saved bytes before resuming.</small><label class="copyFresh"><input type="checkbox" id="copyFresh">Start unfinished files again and leave old partials on disk</label>';
   $('.locError').textContent=''
 };
 pick.onchange=mode;mode()
}
async function reviewLocalCopy(id){
 const fields={op:'copy',id,key:$('#copyTarget').value,fresh:!!$('#copyFresh')?.checked};
 const modal=$('.locDialog');
 const v=await call('reviewLocation',fields);
 if(!$('#modal').open||modal!==$('.locDialog')||fields.key!==$('#copyTarget').value||fields.fresh!==!!$('#copyFresh')?.checked)return;
 const recheck=!v.needed&&v.files.every(f=>f.target.action==='check');
 const saved=v.bytes-v.needed;
 const body='<b class="copyName">'+esc(copyLabel(v))+'</b>'+
   '<div class="copyRoute">'+[['Current folder',v.source],['Use after verification',v.path]].map(([label,path])=>
   '<div>'+icon('drive',19)+'<span><small>'+label+'</small><strong class="canCopy">'+esc(path)+'</strong></span></div>').join('')+'</div>'+
   '<div class="copySize"><span><small>Space needed</small><b>'+size(v.needed)+'</b></span><span><small>To verify</small><b>'+size(v.bytes)+'</b></span></div>'+
   (saved&&!recheck?'<small>'+size(saved)+' already saved at the destination</small>':'')+
   '<p>The library switches only after every SHA-256 check passes. Your current files stay on disk. No internet connection is needed.</p>'+
   (v.sameVolume?'<p class="locOffline">Both folders share one drive. This copy cannot protect against drive failure.</p>':'')+
   (v.fresh?'<p class="locOffline">Vault will keep previous partial files and start unfinished files from zero.</p>':'')+
   '<details class="copyParts"><summary>'+v.files.length+(v.files.length===1?' file':' files')+' · Paths and checksums</summary>'+
   v.files.map(f=>'<div><b>'+esc(f.file)+'</b><small>'+size(f.bytes)+' · '+({check:'Verify existing copy',resume:'Compare and resume',copy:'New copy'})[f.target.action]+'</small>'+
     '<small class="canCopy">'+esc(joinPath(v.path,'Additions',v.role,v.id,f.file))+'</small><code>'+esc(f.sha256)+'</code></div>').join('')+'</details>';
 storageReview=v.enough?{...fields,token:v.token,approved:true}:null;
 if(!v.enough){
   show('<div class="inside review locDialog"><h2>More space needed</h2>'+body+'<p class="warning">Leave at least 5 GB free on the destination drive.</p>'+btn('close','Close')+'</div>');return
 }
 storageDialog(recheck?'Use the saved copy?':'Review local copy',body,'save',recheck?'Verify & switch':saved?'Resume & switch':'Copy & switch')
}
