'use strict';
// Restore previews read only user-selected, local backup lists. Keep the report
// in this panel so a late response cannot repopulate a different page or drive.
const restoreReasons={
 candidate:['Missing here','The backup sizes match. A restore checks the contents before adding any missing files.'],
 present:['Already here','Saved verification records match the current library files.'],
 recheck:['Check library','One or more existing files match by size only. Check them in Security & health first.'],
 partial:['Partial file','A download or local copy is in progress or interrupted. Keep those bytes and review the existing job.'],
 incomplete:['Incomplete backup','Some backup files are missing, incomplete or unreadable. Try another backup.'],
 changed:['Different release','The file details differ from the release approved on this PC. Keep both copies separate.'],
 disconnected:['Reconnect drive','The assigned library location is unavailable. Reconnect it or review a different folder for this release.'],
 sameDrive:['Same drive','The backup and the assigned library location share a volume. Choose a different backup drive.'],
 blocked:['Check security','The saved release has a security warning. Review the original decision before using this file.'],
 held:['Set aside','This item is paused or set aside. Your download choices are preserved.'],
 unknown:['New to this PC','This profile has no saved approval for this addition. Review its source and checksums separately.'],
 conflict:['Conflict','Existing bytes or file checks disagree. Inspect the files before taking action.']
};
const restoreFileStates={present:'Size matches',checked:'Previous check matches',unknown:'No location selected',blocked:'Unavailable',partial:'Partial file',missing:'Missing',conflict:'Conflict'};
const restoreWhen=t=>t?new Date(t*1000).toLocaleString():'Date unknown';
const restoreBucket=g=>['candidate','present'].includes(g.state)?g.state:'attention';
// An independent reference is supplied by the owner. Only the selected record
// goes to the local service. The backup's internal set is never a reference.
function restoreReference(v,id){
 const fail=()=>{throw Error('Choose the original PC’s separately saved file list for this Vault. A backup’s internal list cannot be used.')};
 if(!v||v.catalog!==catalog.fingerprint||typeof v.reader!=='boolean'||!Array.isArray(v.files)||!Array.isArray(v.additions)||
    Object.keys(v).some(k=>!['catalog','files','reader','additions'].includes(k)))fail();
 const entries=v.additions.filter(x=>x?.id===id);
 if(!entries.length)throw Error('That list does not include this release. On the original PC, select it in Backups and use Save file list.');
 if(entries.length!==1||!Array.isArray(entries[0].files)||entries[0].files.length<1||entries[0].files.length>256||
    Object.keys(entries[0]).some(k=>!['id','name','files'].includes(k)))fail();
 return {catalog:v.catalog,id,files:entries[0].files}
}
async function chooseRestoreLocation(g,request,button){
 const fresh=g.state==='unknown';
 if(!request||!['unknown','disconnected'].includes(g.state)||state.preview||state.temporary||state.job.active)return;
 button.disabled=true;
 let storage;
 try{storage=await call('locations')}catch(e){toast(e.message);return}finally{button.disabled=false}
 if(!button.isConnected||page!=='restore'||storage.readOnly)return;
 const targets=storage.places.filter(x=>x.connected&&String(x.volume)!==String(request.serial));
 show('<div class="inside review restoreLink"><div class="label">'+(fresh?'New to this PC':'Assigned folder offline')+'</div><h2>'+esc(g.name)+'</h2>'+
   '<p class="filepath">'+esc(g.repository)+' · '+g.files.length+(g.files.length===1?' file':' files')+'</p>'+
   (fresh?'<h3>Match a separate file list</h3><p>On your original PC, open Backups, select this item and click <b>Save file list</b>. Use a copy you kept apart from the backup. If you only have the backup, leave this item out.</p>'+
   '<input id="referenceFile" aria-label="Trusted file list from original PC" type="file" accept=".json,application/json">'+
   '<label class="readerOption"><input type="checkbox" id="referenceSource"><span>I saved this list separately from my own trusted Vault.</span></label>':
   '<p>Reconnect the old folder in Storage, or choose another location below. Vault will switch to it only after all files pass. Any files in the old folder stay there.</p>')+
   '<label><b>Restore to</b><select id="restoreTarget"><option value="">Choose a library folder</option>'+
   targets.map(x=>'<option value="'+esc(x.key)+'">'+esc(x.path)+(x.free!=null?' · '+size(x.free)+' free':'')+'</option>').join('')+
   '</select></label><small>To add another folder, open Storage first. The backup drive is excluded.</small>'+
   '<details><summary>Resume options</summary><label class="readerOption"><input type="checkbox" id="relinkFresh"><span>Start a fresh copy and keep old temporary files.</span></label></details>'+
   '<p id="linkMessage" role="status"></p><div class="actions"><button class="primary" id="checkRestoreLink" disabled>Review source &amp; folder</button>'+btn('close','Cancel')+'</div></div>');
 const input=$('#referenceFile'),consent=$('#referenceSource'),target=$('#restoreTarget'),next=$('#checkRestoreLink'),note=$('#linkMessage'),restart=$('#relinkFresh');
 let reference=null,busy=false,ticket=0;
 const live=()=>next.isConnected&&$('#modal').open&&button.isConnected&&page==='restore';
 const update=()=>next.disabled=busy||!target.value||(fresh&&(!consent.checked||!reference));
 target.onchange=update;
 if(fresh){
   consent.onchange=update;
   input.onchange=async()=>{
     const seq=++ticket,file=input.files[0];reference=null;consent.checked=false;note.textContent='';update();
     if(!file)return;
     try{
       if(file.size>8388608)throw Error('Choose a file list up to 8 MiB.');
       const text=await file.text();
       if(!live()||seq!==ticket)return;
       reference=restoreReference(JSON.parse(text),g.additionId);
       note.textContent='Found this entry. Review will compare every file and source.'
     }catch(e){if(live()&&seq===ticket)note.textContent=e instanceof SyntaxError?'Choose a valid Vault file list.':e.message}
     update()
   }
 }
 next.onclick=async()=>{
    if(next.disabled||!live())return;
    const selection={...request,groups:[g.index],fresh:restart.checked,link:{destination:target.value,reference}};
    const fields=[input,consent,target,restart].filter(Boolean);
    busy=true;fields.forEach(x=>x.disabled=true);update();note.textContent='Checking the source and folder…';
    try{
      const plan=await call('planRestore',{selection});
      if(!live())return;
      if(!plan.link||plan.link.new!==fresh)throw Error('The release changed. Compare the backup again.');
      confirmRestore(selection,plan)
    }catch(e){if(live()){note.textContent=e.message;busy=false;fields.forEach(x=>x.disabled=false);update()}}
 }
}
function restoreSourcePanel(link){
 if(!link)return '';
 const c=link.check||{};
 const facts=c.source==='matched'?'Saved listing matches':'Publisher unconfirmed on this PC';
 const advisories=c.reports==null?'No local advisory check':c.reports+' advisory records for the project';
 return '<div class="restoreEvidence"><b>'+esc(link.new?'Separate file list matched':'Previously saved release matched')+'</b>'+
   '<p class="filepath">'+esc(link.repository)+'</p><small>'+esc(facts)+' · '+esc(advisories)+'</small>'+
   (link.previous?'<p>Previous folder · '+esc(link.previous)+'</p>':'')+
   '<p>Use <b>'+esc(link.destination)+'</b> for this item. Other locations stay unchanged.</p>'+
   '<details><summary>File sources &amp; SHA-256</summary>'+link.files.map(f=>'<div class="restoreFile"><small>'+esc(f.url)+'</small><code>'+esc(f.digest)+'</code></div>').join('')+'</details>'+
   '<small>Offline comparison only. A file list can be altered. No publisher signature or antivirus scan is performed here.</small></div>'
}
function restoreDetails(g){
 const [title,advice]=restoreReasons[g.state]||restoreReasons.blocked;
 const from=g.repository?'<p><b>Listed source</b> · '+esc(g.repository)+'</p>':'';
 const location=g.target?'<p><b>Library folder</b> · '+esc(g.target)+'</p>':'';
 const caution=g.incomplete&&g.state!=='incomplete'?'<p class="warning">The backup is also incomplete. Check every part below.</p>':'';
 const change=g.canRelink?'<button type="button" class="primary restoreRelink" value="'+g.index+'">'+icon('drive',16)+(g.state==='unknown'?'Review on this PC':'Choose another folder')+'</button>':'';
 const files=g.files.map(f=>'<div class="restoreFile"><strong>'+esc(f.path)+'</strong><small>'+size(f.bytes)+'</small>'+
    '<div><span>Backup</span><b>'+esc(restoreFileStates[f.from])+'</b></div>'+
    '<div><span>Library</span><b>'+esc(restoreFileStates[f.to])+'</b></div>'+
    (f.checked?'<small>Last backup check on this PC · '+esc(restoreWhen(f.checked))+'</small>':'')+
    '<small>Expected '+esc(f.method.toUpperCase())+'</small><code>'+esc(f.digest)+'</code></div>').join('');
 return '<details class="restoreEntry '+restoreBucket(g)+'"><summary><span class="restoreMark">'+icon(g.kind==='Models'?'ai':g.kind==='GitHub'?'software':'folder',17)+'</span><span class="grow"><b>'+esc(g.title||g.name)+'</b><small>'+(g.title&&g.title!==g.name?esc(g.name)+' · ':'')+esc(g.kind)+' · '+g.files.length+(g.files.length===1?' file':' files together')+(g.needed?' · '+size(g.needed)+' missing':'')+'</small></span><span class="restorePill">'+esc(title)+'</span>'+icon('right',15)+'</summary>'+
    '<div class="restoreMore"><p>'+esc(advice)+'</p>'+caution+from+location+change+files+'</div></details>'
}
function restoreControls(el,rows,request,refreshRows){
 const ready=rows.filter(g=>g.state==='candidate');
 const box=el.querySelector('.restoreChoices');
 const chosen=new Set();
 if(!ready.length){
   box.innerHTML=rows.some(x=>x.canRelink)?'<b>Review items individually.</b> Expand a new or disconnected item below to choose a folder.':'<b>No missing files are ready to restore.</b> Expand an entry for details.';return chosen
 }
 if(state.preview||state.temporary||!request){
   box.innerHTML='Read-only preview · Open the regular app to restore missing files.';return chosen
 }
 if(state.job.active||state.summary.blocked||state.planner.plan){
   box.innerHTML='Wait for an idle Vault with no active schedule, then compare again.';return chosen
 }
 box.innerHTML='<div class="restorePick"><label><input type="checkbox" id="restoreAll"> Select all eligible entries ('+ready.length+')</label><span id="restoreSum" aria-live="polite"></span><button class="primary" id="restoreReview" disabled>'+icon('recover',17)+'Review restore</button></div>'+
 '<details><summary>Resume options</summary><label><input type="checkbox" id="restoreFresh"> Start a fresh copy</label><p>By default Vault compares saved bytes and resumes. Choose a fresh copy if those bytes are damaged. Old temporary files stay on disk and the new copy needs more space.</p></details><p role="alert" hidden></p>';
 const all=box.querySelector('#restoreAll'),review=box.querySelector('#restoreReview'),fresh=box.querySelector('#restoreFresh');
 const note=box.querySelector('[role="alert"]');
 let rev=0;
 ready.forEach(g=>g.selectable=true);
 function update(){
   rev++;
   all.checked=chosen.size===ready.length;
   all.indeterminate=!!chosen.size&&!all.checked;
   note.hidden=true;review.disabled=!chosen.size;
   const total=ready.reduce((n,g)=>n+(chosen.has(g.index)?g.needed:0),0);
   box.querySelector('#restoreSum').textContent=chosen.size+' selected · '+size(total)
 }
 all.onchange=()=>{
   chosen.clear();
   if(all.checked)ready.forEach(g=>chosen.add(g.index));
   update();refreshRows()
 };
 el.querySelector('#restoreRows').onchange=e=>{
    const x=e.target;if(!x.matches('.restoreSelect'))return;
    if(x.checked)chosen.add(Number(x.value));else chosen.delete(Number(x.value));
    update()
 };
 fresh.onchange=update;
 review.onclick=async()=>{
   const selection={...request,groups:[...chosen].sort((a,b)=>a-b),fresh:fresh.checked};
   const ticket=++rev;
   review.disabled=true;
   try{
      const plan=await call('planRestore',{selection});
      if(!box.isConnected||ticket!==rev)return;
      confirmRestore(selection,plan)
   }catch(e){if(box.isConnected&&ticket===rev){note.hidden=false;note.textContent=e.message}}
   finally{if(box.isConnected&&ticket===rev)review.disabled=!chosen.size}
 };
 update();
 return chosen
}
function confirmRestore(selection,plan){
 const block=state.preview||state.temporary||state.job.active||state.summary.blocked||state.planner.plan||!plan.enough;
 const title=plan.link?(plan.count?'Restore and add this item?':'Verify and use existing files?'):'Restore '+plan.count+' missing file'+(plan.count===1?'':'s')+'?';
 const consentLabel=plan.link?'Verify every file and use the selected folder for this release.':'Restore these missing files to the folders shown above.';
 const list=plan.files.map(f=>'<div class="copyEntry"><div class="grow"><b>'+esc(f.path.split('/').pop())+'</b><small>'+esc(f.to)+'</small><small>'+size(f.size)+(f.existing?' · Verify existing part':f.prefix?' · Resume from '+size(f.prefix):' · New file')+'</small></div></div>').join('');
 const warning=!plan.enough?'Free up space first. Each destination drive needs a 5 GB reserve.':'Wait for an idle Vault and review again in the regular app.';
 show('<div class="inside review restoreConfirm"><div class="label">Local restore · No downloads</div><h2>'+title+'</h2>'+
   '<p class="filepath">From <b>'+esc(plan.source)+'</b></p>'+
   restoreSourcePanel(plan.link)+'<div class="copyEstimate"><span>New data<b>'+size(plan.needed)+'</b></span><span>Saved bytes<b>'+size(plan.saved)+'</b></span><span>To check<b>'+size(plan.bytes)+'</b></span></div>'+
   '<div class="summary">'+list+'</div><p>Vault checks the backup and each restored file against saved checksums. It keeps existing files and never runs restored software. A checksum cannot guarantee safety.</p>'+
   '<p>'+(selection.fresh?'A fresh copy leaves old temporary files on disk. ':'')+'If a check fails, the job stops. Completed entries stay in your library.</p>'+
   (block?'<p class="warning">'+warning+'</p>':'<label class="readerOption"><input type="checkbox" id="restoreConsent"><span>'+consentLabel+'</span></label>')+
   '<p id="restoreError" role="alert" hidden></p><div class="actions spaced">'+(block?'':'<button disabled id="restoreNowFromSet" class="primary">'+icon('recover',17)+(plan.count?'Restore &amp; verify':'Verify &amp; use')+'</button>')+btn('close',block?'Close':'Cancel')+'</div></div>');
 if(block)return;
 const consent=$('#restoreConsent'),start=$('#restoreNowFromSet'),error=$('#restoreError');
 consent.onchange=()=>start.disabled=!consent.checked;
 start.onclick=async()=>{
   if(!consent.checked||start.disabled||page!=='restore'||state.preview||state.temporary)return;
   start.disabled=true;consent.disabled=true;
   try{
     await call('applyRestore',{selection,token:plan.token,approved:true});
     if(start.isConnected)$('#modal').close();
     toast('Local restore started. You can pause it here.');
     await refresh()
   }catch(e){error.hidden=false;error.textContent=e.message+' Close and review again.'}
 }
}
function restoreReport(el,v,request){
 const count=k=>v.groups.filter(g=>restoreBucket(g)===k).length;
 const summary=[['all','All entries',v.groups.length],['candidate','Missing here',count('candidate')],['attention','Needs review',count('attention')],['present','Already here',count('present')]];
 const spaces=v.space.map(d=>'<div class="restoreSpace"><span class="grow"><b class="canCopy">'+esc(d.folders.join(' · '))+'</b><small>'+size(d.needed)+' for missing files · '+size(d.reserve)+' reserve</small></span><b class="'+(d.enough?'positive':'warning')+'">'+(d.free==null?'Check free space':size(d.free)+' free'+(d.enough?'':' · Low space'))+'</b></div>').join('');
 el.innerHTML='<div class="restoreResult section"><div class="label">Comparison · '+esc(v.id.slice(0,10))+'</div>'+
   '<div class="restoreHead"><h2 tabindex="-1">Library comparison</h2>'+btn('restore-again','Compare again','recover','soft')+'</div>'+
   '<p class="canCopy">'+esc(v.path)+' · '+v.files+(v.files===1?' file':' files')+' · '+size(v.bytes)+' listed</p>'+
   '<div class="restoreMetrics" role="group" aria-label="Filter comparison">'+summary.map(([key,label,n])=>'<button data-view="'+key+'" aria-pressed="'+(key==='all')+'"><span>'+label+'</span><b>'+n+'</b></button>').join('')+'</div>'+
   '<p>'+(v.needed?'<b>'+size(v.needed)+'</b> in missing files with matching backup sizes. ':'')+'Each split model counts as one entry. This comparison checks sizes and saved records. It does not reread file contents or confirm the publisher.</p>'+
   spaces+'<div class="restoreChoices"></div><label class="search">'+icon('search',16)+'<input id="restoreQuery" type="search" aria-label="Filter backup files" placeholder="Find a file or project"></label>'+
   '<small class="restoreTip">Expand an entry to compare the backup and your library.</small><div id="restoreRows"></div></div>';
 let filter='all';
 const input=el.querySelector('#restoreQuery'),list=el.querySelector('#restoreRows');
 const titles=new Map(items.flatMap(it=>it.files.map(f=>[f.path,it.name])));
 const rows=v.groups.map((g,index)=>({...g,index,title:g.kind==='Original'?titles.get(g.files[0].path):null})).sort((a,b)=>Number(restoreBucket(a)==='present')-Number(restoreBucket(b)==='present'));
 if(request&&!state.preview&&!state.temporary&&!state.job.active&&!state.summary.blocked&&!state.planner.plan){
   for(const g of rows)g.canRelink=!!g.additionId&&!g.incomplete&&['unknown','disconnected'].includes(g.state);
   list.onclick=e=>{
     const button=e.target.closest('.restoreRelink');
     if(button)chooseRestoreLocation(rows.find(g=>g.index===Number(button.value)),request,button)
   }
 }
 const chosen=restoreControls(el,rows,request,refreshRows);
 function refreshRows(){
   const q=input.value.trim().toLowerCase();
   const match=rows.filter(g=>(filter==='all'||restoreBucket(g)===filter)&&
      (!q||[g.name,g.title,g.repository,g.kind,g.target,...g.files.map(f=>f.path)].join(' ').toLowerCase().includes(q)));
   list.innerHTML=match.length?'':'<p>No entries match this view.</p>';
   function more(offset){
     const next=offset+50;
     list.insertAdjacentHTML('beforeend',match.slice(offset,next).map(g=>'<div class="restoreLine">'+(g.selectable?'<input type="checkbox" class="restoreSelect" aria-label="Select '+esc(g.title||g.name)+'" value="'+g.index+'" '+(chosen.has(g.index)?'checked':'')+'>':'')+restoreDetails(g)+'</div>').join(''));
     if(next<match.length){
       const button=document.createElement('button');
       button.className='restoreMoreRows';
       button.textContent='Show '+Math.min(50,match.length-next)+' more · '+(match.length-next)+' remaining';
       button.onclick=()=>{
         button.remove();more(next);
         list.children[next]?.querySelector('summary')?.focus({preventScroll:true})
       };
       list.append(button)
     }
   }
   more(0)
 }
 el.querySelectorAll('[data-view]').forEach(b=>b.onclick=()=>{
   filter=b.dataset.view;
   el.querySelectorAll('[data-view]').forEach(x=>x.setAttribute('aria-pressed',String(x===b)));refreshRows()
 });
 input.oninput=refreshRows;refreshRows()
}
async function mountRestore(seq){
 const data=await call('restoreDrives');
 if(seq!==activePanel||page!=='restore')return;
 const host=$('#panel');
 host.innerHTML='<section class="section backupIntro restoreIntro"><div class="label">'+icon('verify',15)+' Compare first</div><h2>Compare a backup with your library</h2>'+
   '<p>Connect a drive that holds an OffNetVault-Backup folder. Older backups are in OfflineVault-Backup. Comparing is read-only. Select missing files and review the exact destinations before restoring. Existing files stay in place.</p>'+
   '<div class="restoreControls"><label><b>Backup drive</b><select id="restoreDrive"><option value="">Choose a drive</option>'+data.drives.map(d=>'<option value="'+esc(d)+'">Drive '+esc(driveName(d))+'</option>').join('')+'</select></label>'+
   '<button class="primary" id="findSets" disabled>'+icon('search',16)+'Find backups</button>'+btn('page','Refresh drives','drive','soft','restore')+'</div>'+
   (!data.drives.length?'<p class="warning">No other local drives found. Connect a backup drive, then refresh.</p>':'')+
   '<div id="restoreSets"></div></section><div id="restoreOutput"></div>'+
   '<section class="section restoreHelp"><div><b>Looking for a repair copy?</b><p>Recovery checks individual files in the Repairs folder. For your first full backup, choose Backups.</p></div><div class="actions">'+btn('page','Recovery','recover','soft','recovery')+btn('page','Backups','drive','soft','backup')+'</div></section>';
 const drive=$('#restoreDrive'),find=$('#findSets'),sets=$('#restoreSets'),out=$('#restoreOutput');
 let ticket=0;
 const current=t=>t===ticket&&drive.isConnected&&page==='restore'&&seq===activePanel;
 const notice=(msg,warning=false)=>'<p role="status" class="'+(warning?'warning':'')+'">'+esc(msg)+'</p>';
 drive.onchange=()=>{ticket++;find.disabled=!drive.value;sets.innerHTML='';out.innerHTML=''};
 find.onclick=async()=>{
    if(!drive.value)return;
    const request=++ticket;
    find.disabled=true;out.innerHTML='';sets.innerHTML=notice('Reading local backup lists…');
    try{
     const v=await call('restoreSets',{drive:drive.value});
     if(!current(request))return;
     const alerts=(v.skipped?notice(v.skipped+' unreadable or unrecognized lists were skipped. Check another copy if a backup is missing.',true):'')+
       (v.limited?notice('The folder exceeded the preview limit. Only some lists could be shown.',true):'');
     if(!v.sets.length){
       sets.innerHTML=alerts+notice('No usable backup lists found in '+v.path+'. Choose another drive or create a backup first.');return
     }
     sets.innerHTML='<div class="restoreControls"><label><b>Backup list · '+esc(v.label||driveName(drive.value))+'</b><select id="restoreSet">'+v.sets.map((s,i)=>'<option value="'+i+'">'+esc(restoreWhen(s.time))+' · '+s.files+(s.files===1?' file':' files')+' · '+size(s.bytes)+' · '+esc(s.id.slice(0,8))+'</option>').join('')+'</select></label><button id="compareSet" class="primary">'+icon('list',16)+'Compare files</button></div><p id="restoreMeta"></p>'+alerts;
     const pick=$('#restoreSet'),compare=$('#compareSet');
     pick.onchange=()=>{
       ticket++;out.innerHTML='';compare.disabled=false;
       const row=v.sets[Number(pick.value)];
       $('#restoreMeta').textContent=row.originals+(row.originals===1?' original file':' original files')+' · '+row.additions+(row.additions===1?' addition':' additions')+' · '+size(row.bytes)+' listed. Dates reflect the list’s last change.'
     };
     pick.onchange();
     compare.onclick=async()=>{
       const t=++ticket;
       const id=v.sets[Number(pick.value)].id;
       compare.disabled=true;out.innerHTML=notice('Comparing backup files and library locations…');
       try{
         const result=await call('restorePreview',{drive:drive.value,id,serial:v.serial});
         if(!current(t))return;
         restoreReport(out,result,{drive:drive.value,serial:v.serial,id});
         out.querySelector('[data-act="restore-again"]').onclick=()=>compare.click();
         out.querySelector('h2').focus({preventScroll:true});
         out.scrollIntoView({block:'nearest'})
       }catch(e){if(current(t))out.innerHTML=notice(e.message,true)}
       finally{if(current(t))compare.disabled=false}
     }
    }catch(e){if(current(request))sets.innerHTML=notice(e.message,true)}
    finally{if(drive.isConnected)find.disabled=!drive.value}
 }
}
