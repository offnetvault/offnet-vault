'use strict';
// Job reports are historical. Always use the current inventory for a new review.
const monitor={last:null,open:null,filter:'all',term:'',request:0,test:null,running:false};
const fileLabels={
 verified:'Verified',existing:'Already on disk',present:'Size matched',missing:'Missing',
 partial:'Partial',conflict:'Conflict',working:'In progress',queued:'Waiting',paused:'Paused',
 unavailable:'Source unavailable',stopped:'Stopped',interrupted:'Interrupted',absent:'Absent',damaged:'Check failed',
 cancelled:'Cancelled'
};
const fileGroups=[
 ['verified','Verified',['verified']],
 ['existing','On disk',['existing','present']],
 ['working','Active',['working']],
 ['waiting','Pending',['queued','partial','paused','missing','interrupted','absent']],
 ['issue','Needs attention',['unavailable','stopped','damaged','conflict']],
 ['cancelled','Cancelled',['cancelled']]
];
const groupFor=state=>fileGroups.find(g=>g[2].includes(state))?.[0]||'issue';
function tallyFiles(report){
 const totals={verified:0,existing:0,working:0,waiting:0,issue:0,cancelled:0,retries:0};
 for(const f of report.files){totals[groupFor(f.state)]++;totals.retries+=f.retries||0}
 return totals
}
function progressRail(report){
 const counts=tallyFiles(report);
 const spans=fileGroups.filter(([k])=>counts[k]).map(([k])=>'<span class="tone-'+k+'" style="flex:'+counts[k]+'"></span>').join('');
 const legend=fileGroups.filter(([k])=>counts[k]).map(([k,title])=>'<span><i class="tone-'+k+'"></i>'+title+' · '+counts[k]+'</span>').join('');
 return '<div class="queueRail" aria-hidden="true">'+spans+'</div><div class="queueLegend">'+legend+(counts.retries?'<span>'+counts.retries+' retries</span>':'')+'</div>'
}
function reportTitle(r){
 if(r.inventory)return 'Collection inventory';
 return (r.kind==='verify'?'Verification':r.kind==='schedule'?'Scheduled download':'Download')+' · '+r.files.length+(r.files.length===1?' file':' files')
}
function reportStrip(r){
 if(!r?.files?.length)return '';
 const active=state.job.active&&state.job.seq===r.seq;
 const next=r.files.find(f=>f.state==='queued');
 const issue=r.files.find(f=>groupFor(f.state)==='issue');
 const line=active&&next?'Next · '+next.path.split('/').pop():issue?'Review · '+issue.path.split('/').pop():'';
 return '<section class="section queueStrip"><div class="row"><div><div class="label">'+(active?'Live queue':'Last job · '+esc(r.state))+'</div><h2>'+esc(reportTitle(r))+'</h2></div>'+btn('openReport','File report','list','soft',r.seq)+'</div>'+progressRail(r)+(line?'<small class="filepath">'+esc(line)+'</small>':'')+(remainingButton(r)?'<div class="actions spaced">'+remainingButton(r)+'</div>':'')+'</section>'
}
async function refreshReport(){
 const el=$('#lastReport'),seq=state.last?.seq;
 if(!el||!seq||page!=='down')return;
 if(monitor.last?.seq===seq){
    if(!el.firstElementChild)el.innerHTML=reportStrip(monitor.last);
    if(monitor.last.state===state.last.state&&state.last.state!=='running')return
 }
 const req=++monitor.request;
 try{
    const report=await data('/api/queue/'+seq);
    if(req!==monitor.request||state.last?.seq!==seq||page!=='down')return;
    monitor.last=report;
    if($('#lastReport'))$('#lastReport').innerHTML=reportStrip(report);
    if($('#modal').open&&$('#reportBody')&&monitor.open?.seq===seq){
       monitor.open=report;renderReport()
    }
 }catch{el.innerHTML='<p class="warning">Could not load the file report. Open Job history to try again.</p>'}
}
function reportMatches(r){
 const q=monitor.term.trim().toLowerCase();
 return r.files.filter(f=>(monitor.filter==='all'||groupFor(f.state)===monitor.filter)&&
    [f.path,by[f.id]?.name,fileLabels[f.state],f.note].some(v=>v&&v.toLowerCase().includes(q)))
}
// Exclude an entire affected package. The service accepts package IDs, so
// including any part of one would also retry its unavailable file.
function splitStoppedJob(r){
 const none={ids:[],held:[]};
 if(!r||r.inventory||!['fetch','schedule'].includes(r.kind)||!['error','paused','interrupted'].includes(r.state)||!r.files.length)return none;
 const all=[...new Set(r.files.filter(f=>f.state!=='cancelled').map(f=>f.id))];
 if(all.some(id=>!Object.hasOwn(by,id)||!stat(id)))return none;
 const held=new Set(r.files.filter(f=>f.state==='unavailable').map(f=>f.id));
 const unfinished=selection(all);
 return {ids:unfinished.filter(id=>!held.has(id)&&stat(id).state!=='conflict'),
   held:unfinished.filter(id=>held.has(id)||stat(id).state==='conflict')}
}
function remainingButton(r){
 if(state.job.active||state.preview)return '';
 const {ids,held}=splitStoppedJob(r);
 return ids.length&&held.length?btn('reviewOthers','Review other items','down','soft',String(r.seq)):''
}
async function reviewOthers(seq){
 const r=await data('/api/queue/'+Number(seq));
 if(state.job.active||state.preview||r.seq!==Number(seq))throw Error('Reopen the stopped job to review this selection.');
 const {ids,held}=splitStoppedJob(r);
 if(!ids.length||!held.length)throw Error('Availability changed. Review your current inventory.');
 show('<div class="inside review trustView"><div class="label">Job '+Number(seq)+' · Local review</div><h2>Continue other items</h2>'+
 '<div class="trustHead"><strong>'+size(remain(ids))+' remaining</strong><small>'+ids.length+' unfinished items · '+held.length+' set aside</small></div>'+
 '<p>These entire items will be left out because a source was unavailable or a file conflicts with the current inventory. They stay on the original checklist.</p>'+
 '<div class="summary">'+held.map(id=>'<div class="line"><b>'+esc(by[id].name)+'</b>'+btn('inspectLocal','File security','verify','soft',id)+'</div>').join('')+'</div>'+
 '<p>The next screen lists everything included. Existing files stay in place. Full partials are checked locally. No transfer starts until you approve it.</p>'+
 '<div class="actions">'+btn('close','Not now')+btn('continueOthers','Review selection','right','primary')+'</div></div>');
 const next=$('[data-act="continueOthers"]');
 next.onclick=()=>confirmQueue(ids)
}
function retryItems(report){
 if(report.kind==='verify'||report.inventory)return [];
 return selection(report.files.filter(f=>f.state==='unavailable'&&by[f.id]&&stat(f.id).state!=='conflict').map(f=>f.id))
}
function reportActions(r){
 const ids=retryItems(r);
 return '<div class="actions spaced">'+remainingButton(r)+(!state.job.active&&ids.length?btn('retryReport','Review retry · '+ids.length,'down','soft'):'')+btn('saveReport','Export report','list','soft')+btn('close','Close')+'</div>'+
    (ids.length&&!state.job.active?'<small>Retry includes all unfinished files in the affected catalog items. You will see the selection before starting.</small>':'')
}
function reportRows(r){
 const rows=reportMatches(r);
 return '<small>'+rows.length+' of '+r.files.length+' files</small>'+rows.map(f=>{
    const label=fileLabels[f.state]||f.state;
    const bytes=f.saved!=null&&f.saved!==f.size?size(f.saved)+' / '+size(f.size):size(f.size);
    return '<div class="fileOutcome"><div class="row"><b>'+esc(by[f.id]?.name||f.id)+'</b><span><i class="tone-'+groupFor(f.state)+'"></i>'+esc(label)+'</span></div><small class="filepath">'+esc(f.path)+'</small><small>'+bytes+(f.retries?' · '+f.retries+' retries':'')+'</small>'+(f.note?'<small class="filepath">'+esc(f.note)+'</small>':'')+(by[f.id]&&groupFor(f.state)==='issue'?btn('inspectLocal','File security','verify','soft',f.id):'')+'</div>'
 }).join('')+(rows.length?'':'<p>No files match the current filters.</p>')
}
function renderReport(){
 const report=monitor.open;
 $('#reportRail').innerHTML=progressRail(report);
 $('#reportBody').innerHTML=reportRows(report);
 $('#reportActions').innerHTML=reportActions(report)
}
function showReport(report){
 if(!report.files.length)return show('<div class="inside review"><h2>File report</h2><p>No per-file report was recorded for this job. Older jobs still have their saved selection in Job history.</p>'+btn('close','Close')+'</div>');
 monitor.open=report;monitor.filter='all';monitor.term='';
 const filters=[['all','All files'],...fileGroups].map(([key,label])=>'<option value="'+key+'">'+label+'</option>').join('');
 show('<div class="inside review queueDialog"><div class="label">'+(report.inventory?'Current snapshot':'Job '+report.seq+' · '+esc(new Date(report.created*1000).toLocaleString()))+'</div><h2>'+esc(reportTitle(report))+'</h2><div id="reportRail"></div>'+
 '<p>'+(report.inventory?'Size matches still need a full checksum. Missing and partial files appear under Pending.':'This report records the job as it ran. Already on disk means the file was kept without a new checksum. Check Archive health for current file status.')+'</p>'+
 '<div class="queueFilters"><input id="fileQuery" type="search" placeholder="Filter by filename or item" aria-label="Filter files"><select id="reportScope" aria-label="Filter by outcome">'+filters+'</select></div>'+
 '<div id="reportBody"></div><div id="reportActions"></div></div>');
 renderReport();
 $('#fileQuery').oninput=e=>{monitor.term=e.target.value;$('#reportBody').scrollTop=0;$('#reportBody').innerHTML=reportRows(monitor.open)};
 $('#reportScope').onchange=e=>{monitor.filter=e.target.value;$('#reportBody').scrollTop=0;$('#reportBody').innerHTML=reportRows(monitor.open)}
}
function speedAdvice(j,cap){
 if(!j.active||j.backup)return '';
 if(j.local_copy)return 'Checking a local copy. Open Storage to pause. The previous copy stays in place.';
 if(j.recovery)return 'Copying locally and checking against the pinned catalog. The repair copy stays in place.';
 if(j.verify)return 'Checking saved files locally. No internet connection is needed.';
 if(j.phase==='Retrying'&&j.retry_at)return 'Saved progress is kept. After five retries a connection timeout moves this file to Needs attention.';
 if(j.phase==='Retrying'||j.phase==='Switching mirrors')return 'Waiting for a source. Saved bytes stay on disk during retries.';
 if(j.phase==='Testing mirrors')return 'Checking whether a mirror can supply a valid block.';
 if(j.phase==='Verifying')return 'Network work for this file has ended. The final checksum is still running.';
 if(j.phase!=='Downloading')return '';
 if(j.resumed>0&&j.hashed<j.resumed)return 'Reading the saved portion while the download continues.';
 if(cap&&j.speed>=cap*.9)return 'Writing near your configured speed limit.';
 if(j.hash_rate&&j.speed>j.hash_rate*1.3&&j.checked>j.hashed+32*1024*1024)return 'Saved data is growing faster than the checksum can run. Expect some verification time at the end.';
 return ''
}
function driveResult(result){
 const r=result.read;
 if(!r)return result.requested?'<p>No complete file large enough for this test. Try the quick sample or keep using CPU only.</p>':'';
 if(!r.direct||!Number.isFinite(r.rate)||r.rate<=0)return '<p>Drive speed unavailable. A cached sample cannot measure this drive.</p>';
 const rate=n=>(n/1e6).toFixed(1), multi=r.passes.length===3;
 const minutes=Math.round(state.size/r.rate/60);
 const time=minutes<1?'Under a minute':(minutes>=60?Math.floor(minutes/60)+' h ':'')+minutes%60+' min';
 const link=result.connection;
 const header=link?.link||link?.bus||'Local drive';
 const note=link?.limited?'The drive supports a faster USB connection. When idle, close programs using the drive and safely eject it before trying a USB 3 cable and port.':result.full>r.rate*2?'The drive read was slower than SHA-256 in memory. More checksum workers alone are unlikely to help.':'File layout, background work and hardware can change the result.';
 return '<section class="driveResult"><div class="label">'+esc(header)+' · '+(multi?'Median of 3 reads':'Quick read')+'</div>'+
 '<div class="driveStats"><div><strong>'+rate(r.rate)+' MB/s</strong><small>Sequential read</small></div>'+
 (multi?'<div><strong>'+time+'</strong><small>One read of '+size(state.size)+'</small></div>':'')+'</div>'+
 (multi?'<small>Passes · '+r.passes.map(rate).join(' / ')+' MB/s</small>':'')+
 '<small>'+esc(r.file)+' · '+r.bytes/1048576+' MiB per pass · '+systemName+' file cache bypassed</small>'+
 '<p>'+note+'</p>'+(multi?'<small>The estimate assumes all 325 files are present and the read speed stays constant. Actual verification can take longer.</small>':'')+'</section>'
}
function testResults(result){
 if(!result)return '';
 const p=result.profile, speed=n=>size(n)+'/s';
 const rows=[['Full SHA-256',result.full],['Kiwix blocks · 1 worker',result.one],['Kiwix blocks · '+p.checks+' configured',result.parallel]];
 const top=Math.max(...rows.map(x=>x[1])),ratio=result.parallel/result.one;
 const bars=rows.map(([label,n])=>'<div class="localSpeed"><div class="row"><span>'+label+'</span><b>'+speed(n)+'</b></div>'+bar(n,top)+'</div>').join('');
 const summary=p.checks===1?'One block worker is configured.':ratio>1.05?'The configured workers checked independent blocks '+ratio.toFixed(2)+'× as fast as one worker in this sample.':'This sample showed little or no benefit from the current block worker count.';
 return '<div class="testResult">'+driveResult(result)+'<div class="label">CPU · In memory</div>'+bars+'<p>'+summary+'</p><small>Local results only. Internet speed is measured separately during downloads.</small></div>'
}
function speedDialog(){
 const busy=state.job.active||state.planner.plan||state.summary.blocked||state.diagnosing||monitor.running;
 show('<div class="inside review queueDialog"><div class="label">Local diagnostics</div><h2>Speed test</h2><p>Check CPU speed using 32 MiB of generated data in memory. Each CPU result is the median of three runs.</p>'+
 '<label class="driveScope">Test scope<select id="sampleDrive"'+(busy?' disabled':'')+'><option value="off">CPU only</option><option value="quick">CPU + drive · 32 MiB</option><option value="compare">Compare drive · 3 × 256 MiB</option></select></label>'+
 '<small>Drive tests read one saved file. Compare drive reads up to 768 MiB and checks the USB link. No downloads, settings changes or verification marks.</small>'+
 '<div id="testContent" role="status">'+(busy?'<p>Wait for an idle archive with no scheduled job.</p>':testResults(monitor.test))+'</div><div class="actions spaced">'+(busy?'':btn('runSpeed','Run local test','verify','primary'))+btn('close','Close')+'</div></div>')
}
async function monitorAction(a,id,b){
 switch(a){
 case 'inventoryFiles':{
    const snapshot=await data('/api/audit');
    showReport({inventory:true,files:snapshot.files});break
 }
 case 'openReport':showReport(await data('/api/queue/'+Number(id)));break;
 case 'saveReport':downloadJSON(monitor.open.inventory?'vault-inventory':'vault-job-'+monitor.open.seq,monitor.open);break;
 case 'retryReport':confirmQueue(retryItems(monitor.open));break;
 case 'speedDialog':speedDialog();break;
 case 'runSpeed':{
    if(monitor.running)return;
    const check=$('#sampleDrive'),box=$('#testContent'),compare=check.value==='compare';
    monitor.running=true;b.disabled=true;check.disabled=true;b.textContent='Measuring…';
    monitor.test=null;
    box.textContent=compare?'Reading three samples and checking the drive connection…':'Running local checks…';
    try{
       const measured=await call('diagnose',{readDrive:check.value!=='off',compareDrive:compare});
       if(compare&&measured.read)measured.connection=await post('driveInfo').catch(()=>null);
       monitor.test=measured;
       box.innerHTML=testResults(measured);
       if(box!==$('#testContent'))toast('Local test complete. Open Speed test to see the results.')
    }catch(e){box.textContent=e.message;throw e}
    finally{
       monitor.running=false;check.disabled=false;b.disabled=false;b.textContent='Run local test';
       if(box!==$('#testContent')&&$('#sampleDrive'))speedDialog()
    }
    break
 }
 }
}
