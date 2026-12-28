'use strict';
function percentOf(n,d){
 const pc=d>0?Math.max(0,Math.min(100,n*100/d)):0;
 return pc>0&&pc<.1?'<0.1%':pc>99.9&&pc<100?'>99.9%':pc.toFixed(1)+'%'
}
function usedDisk(){
 const total=Number(state.total)||0,free=Math.max(0,Number(state.free)||0);
 const used=Math.max(0,total-free);
 return {used,free,total,pc:total?Math.min(100,100*used/total):0,label:total?percentOf(used,total):'Unknown'}
}
function dashboardPulse(){
 const el=$('#vaultPulse');
 if(!el)return;
 el.hidden=library.group>=0||library.facet!=='all'||page!=='home'||!!$('#query').value.trim()||state.job.active||state.summary.blocked;
 if(el.hidden)return;
 const {free,used,total,label}=usedDisk(),key=[free,total,state.root].join('-');
 if(el.dataset.key===key)return;
 el.innerHTML='<button data-act="page" data-id="dashboard" class="pulse">'+icon('drive',20)+'<span>Drive '+esc(state.root.slice(0,2))+'</span><b>'+esc(label)+' used</b>'+bar(used,total)+'<small>'+size(free)+' free of '+size(total)+'</small>'+icon('right',16)+'</button>';
 el.dataset.key=key
}
function dashboardGroups(){
 return ['ai','read','software','weights'].map(k=>{
   const catalog=items.filter(it=>it.type===k&&ready(it.id));
   const added=shelfData.cards.filter(x=>x.type===k);
   const count=catalog.length+added.length;
   const total=catalog.reduce((n,x)=>n+x.bytes,0)+shelfData.entries.filter(r=>['verified','on disk'].includes(r.check.status)&&(r.item.role==='Models'?'ai':'software')===k).reduce((n,r)=>n+r.item.bytes,0);
   return dashLink(k,k==='read'?'Knowledge & books':names[k],count+(count===1?' item':' items')+' · '+size(total)+(added.length?' · '+added.length+' added':''),k)
 }).join('')
}
function dashLink(key,title,info,glyph,action='page'){
 return '<button class="dashLink" data-act="'+action+'" data-id="'+esc(key)+'"><span class="dashGlyph">'+icon(glyph)+'</span><span class="grow"><b>'+esc(title)+'</b><small>'+esc(info)+'</small></span>'+icon('right',16)+'</button>'
}
function personalCount(n,name){
 return n+' '+name+(n===1?'':'s')
}
function personalNotes(p){
 const notes=[];
 if(p.error)notes.push('Added files could not be refreshed. Totals may be incomplete.');
 else if(!p.loaded)notes.push('Reading added files…');
 if(p.offline)notes.push(personalCount(p.offline,'file')+' on unavailable storage. Reconnect the drive to check.');
 if(p.conflicts)notes.push(personalCount(p.conflicts,'file conflict')+'. Review before using these files.');
 if(p.missing)notes.push(personalCount(p.missing,'previously verified file')+' missing. Check your drive before restoring.');
 return notes.map(t=>'<p class="personalNote">'+icon('alert',16)+'<span>'+esc(t)+'</span></p>').join('')
}
function personalDashboard(){
 const p=personalSummary(),files=p.verified+p.unchecked;
 const empty=p.loaded&&!p.error&&!files&&!p.partial&&!p.missing&&!p.offline&&!p.conflicts;
 return '<section class="dashSpace personalDash"><div class="label">'+icon('home',16)+' My library</div>'+
   '<h2>'+personalCount(p.titles,'saved title')+' <small>· '+size(p.bytes)+'</small></h2>'+
   (empty?'<p>Choose a title to save for offline use. The catalog is optional.</p>':
    '<div class="personalProgress"><span>'+personalCount(p.verified,'verified file')+'</span><small>'+personalCount(p.partial,'partial file')+'</small></div>'+
    (files?bar(p.verified,files):'')+(p.unchecked?'<small>'+personalCount(p.unchecked,'file')+' awaiting verification</small>':''))+
   personalNotes(p)+'<div class="actions spaced">'+
   (empty?btn('page','Download & Store','folder','primary','store'):btn('page','My library','home','soft','home'))+
   btn('page','Archive health','verify','soft','health')+'</div></section>'
}
function dashboard(){
 const {free,used,total,pc,label}=usedDisk();
 const rows=shelfQueueRows(),issues=rows.filter(r=>r.tab==='attention'),paused=rows.filter(r=>r.tab==='paused');
 const queued=rows.filter(r=>r.tab==='queue'),done=rows.filter(r=>r.tab==='done');
 const bytes=queued.reduce((sum,r)=>sum+r.remaining,0);
 const ring='<div class="vaultRing"><svg viewBox="0 0 160 160" aria-hidden="true"><circle class="ringTicks" cx="80" cy="80" r="76" pathLength="100" stroke-dasharray=".25 1.75"/><circle cx="80" cy="80" r="65"/><circle class="ringArc" cx="80" cy="80" r="65" pathLength="100" stroke-dasharray="'+pc+' 100"/></svg><div><strong>'+esc(label)+'</strong><small>drive used</small></div></div>';
 const space='<section class="dashHero">'+ring+'<div><div class="label">Drive '+esc(state.root.slice(0,2))+' · Vault location</div><h2>'+size(free)+' <small>free</small></h2><p>'+size(used)+' used of '+size(total)+'<br>Includes files outside Vault.</p>'+btn('page','Storage','drive','soft','storage')+'</div></section>';
 const incomplete=issues.length+(issues.length===1?' item':' items')+' to review in Downloads';
 const downloads='<section class="dashBox"><div class="row"><h2>Downloads</h2>'+btn('page','View all','right','soft','down')+'</div>'+
   dashLink('queue','Download queue',!shelfData.loaded?'Reading local records…':queued.length?queued.length+(queued.length===1?' item · ':' items · ')+size(bytes)+' left':'No downloads waiting','down','downloadTab')+
   dashLink('done','Completed',done.length+' on disk · '+done.filter(r=>r.c.status==='verified').length+' passed file checks','ok','downloadTab')+
   (paused.length?dashLink('paused','Paused',paused.length+' waiting to resume','pause','downloadTab'):'')+
   dashLink('later','Later',rows.filter(r=>r.tab==='later').length+' set aside · includes originals','clock','downloadTab')+
   dashLink('attention','Needs attention',issues.length?incomplete:'Nothing to review','alert','downloadTab')+'</section>';
 return '<div class="dashGrid overviewGrid">'+personalDashboard()+space+
   '<section class="dashBox" aria-label="Library coverage"><div class="row"><h2>Saved by category</h2><small>On disk</small></div>'+dashboardGroups()+'</section>'+downloads+'</div>'+
   '<div class="actions spaced">'+btn('page','Recovery','recover','soft','recovery')+btn('page','Backups','drive','soft','backup')+btn('inventoryFiles','Catalog files','list','soft')+btn('estimateTime','Estimate download time','clock','soft','all')+'</div>'+planned()
}

let recoveryState=null;
const repairLabels={none:'No copy',pending:'Full partial · needs a check',partial:'Incomplete copy',present:'Ready for verification',verified:'Verified copy',damaged:'Failed checksum',conflict:'Copy conflict',blocked:'Path unavailable'};
function recoveryCard(row){
 const o=row.original,i=row.index,k=row.repair,id='restore:'+i;
 const complete=['verified','present','damaged'].includes(k);
 let actions=btn('detail','Item details','list','soft',o.id);
 if(complete)actions+=btn('folder','Show copy','folder','soft',id);
 if(complete&&!state.preview)actions+=btn('checkRepair','Verify copy','verify','soft',i);
 const canBuild=['partial','conflict'].includes(o.state)&&['none','partial','pending'].includes(k);
 if(canBuild)actions+=btn('repair',k==='none'?'Review repair':'Resume repair','verify','soft',i);
 if(o.state==='missing'&&k==='verified'&&!row.blocked)actions+=btn('localReview',row.staged==null?'Review restore':'Resume restore','recover','primary',i);
 if(o.state==='partial'&&row.staged==null)actions+=btn('review','Review download','down','soft',o.id);
 const attention=row.blocked||['blocked','damaged','conflict'].includes(k);
 const advice=attention?'A file or path needs inspection. Existing files are preserved.':
   row.staged!=null?'Local restore in progress · '+size(row.staged)+' staged. Reopen the review to resume if the original is still missing.':
   o.state==='missing'&&k==='present'?'Verify this copy in the regular app to enable local restore.':
   o.state==='missing'&&k==='verified'?'A verified repair is available for the missing original.':
   o.state==='partial'?'Resume a healthy partial in Downloads. Build a separate repair if the original failed a check.':
   o.state==='conflict'?'The original is protected. Inspect the conflict before using a copy.':
   o.state==='missing'?'There is no complete copy to restore. Review the original download.':'The original and the separate copy are both kept.';
 return '<article class="section recoverCard"><div class="label">'+esc(by[o.id]?.name||o.id)+'</div><h3 class="filepath">'+esc(o.path.split('/').pop())+'</h3><div class="compareFiles">'+
    '<div><b>Original · '+esc(fileLabels[o.state]||o.state)+'</b>'+bar(o.saved,o.size)+'<small>'+size(o.saved)+' / '+size(o.size)+'</small><small class="filepath">'+esc(o.path)+'</small></div>'+
    '<div><b>'+esc(repairLabels[k])+'</b>'+bar(row.bytes,o.size)+'<small>'+size(row.bytes)+' / '+size(o.size)+'</small><small class="filepath">'+esc(row.path)+'</small></div></div>'+
    '<p class="'+(attention?'warning':'')+'">'+esc(advice)+'</p><div class="actions">'+actions+'</div></article>'
}
function recoveryView(v){
 const s=v.summary,have=v.rows.filter(r=>r.repair!=='none'),valid=have.filter(r=>r.repair==='verified');
 const recoverable=valid.filter(r=>r.original.state==='missing'&&!r.blocked);
 return '<div class="section overview"><div class="label">'+icon('recover')+' Recovery</div><h2>Originals and repair copies</h2><p>Compare incomplete or conflicting files with the copies in Repairs. A local restore keeps its source and requires an empty destination. Existing originals and downloads stay in place.</p>'+
 '<div class="tuningStats">'+[['Original partials',s.partial],['Original conflicts',s.conflict],['Verified copies',valid.length],['Can restore',recoverable.length]].map(([k,n])=>'<div><small>'+k+'</small><strong>'+n+'</strong></div>').join('')+'</div>'+
 '<div class="actions">'+btn('scanRecovery','Refresh','search','soft')+btn('inventoryFiles','All files','list','soft')+btn('exportRecovery','Export report','down','soft')+'</div>'+
 (state.preview?'<p>Preview shows files and separate preview records. Use the regular app to verify, build or restore a copy.</p>':'')+'</div>'+
 '<details class="section repairGuide"><summary>How do I recover a file?</summary><p><b>Missing file</b> · Look for a verified copy below. If none is available, review the missing files in Downloads.</p><p><b>Partial download</b> · Use Downloads to resume from the saved offset. If verification fails, review a separate repair.</p><p><b>Conflict</b> · Inspect both files before changing anything. A repair leaves the original in place. Recovery never replaces a file or a partial.</p><p><b>Interrupted restore</b> · Review the destination again to compare saved bytes and continue the local copy. A mismatch stops the restore and preserves both files.</p></details>'+
 (v.rows.length?v.rows.map(recoveryCard).join(''):'<section class="section recoveryEmpty">'+icon('verify',30)+'<h2>No partial files, conflicts or repair copies found</h2><p>'+
   (s.present>s.verified?personalCount(s.present-s.verified,'file')+' awaiting verification. ':'')+
   (s.library?.missing?personalCount(s.library.missing,'previously verified file')+' missing. ':'')+
   'Open Archive health to review your saved files.</p><div class="actions">'+btn('page','Archive health','verify','soft','health')+btn('page','Downloads','down','soft','down')+'</div></section>')
}
async function recoveryAction(a,id,b){
 const index=Number(id);
 if(a==='scanRecovery'){await panel();return}
 if(a==='exportRecovery'){downloadJSON('vault-recovery',recoveryState);return}
 if(a==='checkRepair'){
   const row=recoveryState.rows.find(x=>x.index===index);
   if(!row)throw Error('Refresh Recovery first.');
   show('<div class="inside review"><h2>Verify repair copy</h2><p class="filepath">'+esc(row.path)+'</p><p>Read '+size(row.original.size)+' locally and compare its checksum with the original catalog.</p><div class="actions">'+(blockReason(true)?'<p>'+esc(blockReason(true))+'</p>':btn('verifyRepairNow','Verify copy','verify','primary',id))+btn('close','Cancel')+'</div></div>');return
 }
 if(a==='verifyRepairNow'){
    b.disabled=true;await post('verify',['restore:'+index]);$('#modal').close();navigate('recovery');await refresh();return
 }
 if(a==='localReview'){
    const plan=await call('restoreReview',{index});
    const reason=blockReason(true)||(state.planner.plan?'Cancel the schedule first.':!plan.enough?'Keep 5 GB free after recovery.':'');
    show('<div class="inside review"><div class="label">Offline recovery</div><h2>Restore missing file</h2><p>From</p><b class="filepath">'+esc(plan.from)+'</b><p>To</p><b class="filepath">'+esc(plan.to)+'</b><p>'+size(plan.needed)+' to copy · '+size(plan.size)+' to verify. The repair copy stays in place. No network request is needed.</p><small class="filepath">'+esc(plan.method)+' · '+esc(plan.digest)+'</small>'+
    (reason?'<p class="warning">'+esc(reason)+'</p>':'<label class="sampleDrive"><input type="checkbox" id="approveLocal"> I reviewed the destination and want to restore this file.</label>')+
    '<div class="actions spaced">'+(reason?'':btn('restoreNow','Restore & verify','recover','primary',index))+btn('close','Cancel')+'</div></div>');
    const submit=$('[data-act="restoreNow"]');
    if(!reason&&submit){submit.dataset.token=plan.token;submit.disabled=true;$('#approveLocal').onchange=e=>{submit.disabled=!e.target.checked}}
    return
 }
 if(a==='restoreNow'){
    if(!$('#approveLocal')?.checked)throw Error('Review the destination first.');
    b.disabled=true;await call('restoreMissing',{index,confirm:true,token:b.dataset.token});$('#modal').close();await refresh();await panel()
 }
}
