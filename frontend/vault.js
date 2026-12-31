'use strict';
const sections={
 store:{name:'Download & Store',icon:'down'},
 dashboard:{name:'Dashboard',icon:'dashboard'},recovery:{name:'Recovery',icon:'recover'},
 backup:{name:'Backups',icon:'drive'},restore:{name:'Restore files',icon:'list'},
 compareAI:{name:'Compare models',icon:'list'},localAI:{name:'Local AI',icon:'ai'},
 study:{name:'Ask your library',icon:'search'},
 media:{name:'Creative studio',icon:'ai'},models:{name:'Find a model',icon:'ai'},github:{name:'GitHub',icon:'software'},updates:{name:'Newer versions',icon:'up'},releases:{name:'App updates',icon:'down'},
 health:{name:'Archive health',icon:'verify'},readiness:{name:'Offline readiness',icon:'ok'},storage:{name:'Storage',icon:'drive'},machines:{name:'Computers',icon:'software'},history:{name:'Activity',icon:'list'}
};
// Speed readings as [time, bytes per second], and the moment the graph is showing.
let rates=[],rateKey='',rateClock=0,ratePeak=0,rateDrawn=0,rateFrame=0;
let archiveReport, feed, activePanel=0, persistence=Promise.resolve();
const modes=['offline','restricted','online'];
const labelMode=m=>m==='offline'?'Offline':m==='restricted'?'Restricted':'Online';
// The window polls only the result of this check. No setting values or
// credentials cross the WebView boundary. Include queued and direct saves.
let pendingSettings=0;
const failedSettings=new Set();
const call=async(action,params={})=>{
 const setting=action==='save'?params.key:
    ['alerts','mergePrefs','mergePortable'].includes(action)?action:null;
 if(setting)pendingSettings++;
 try{
    const result=await data('/api/action',{method:'POST',headers:{'X-Vault':catalog.key,'Content-Type':'application/json'},body:JSON.stringify({action,...params})});
    if(setting)failedSettings.delete(setting);
    return result
 }catch(error){
    if(setting)failedSettings.add(setting);
    throw error
 }finally{
    if(setting)pendingSettings--
 }
};
function queueSetting(write,onFailure){
 // Count immediately, even if a previous write is still waiting for a reply.
 pendingSettings++;
 persistence=persistence.then(write).catch(onFailure).finally(()=>{pendingSettings--})
}
function persist(key,value){
 queueSetting(()=>call('save',{key,value}),e=>toast('Could not save to the drive. '+e.message))
}
function vaultCloseStatus(){
 // Flush a pending reading position without detaching its scroll listener.
 // The user may return to reading if a job is busy or they cancel closing.
 if(typeof captureScroll!=='undefined')captureScroll?.flush?.();
 return pendingSettings?'waiting':failedSettings.size?'failed':'ready'
}
function policy(){
 const b=$('#policy');b.innerHTML=icon(state.mode==='offline'?'verify':'cloud',16)+labelMode(state.mode);b.className=state.mode;b.title=state.preview?'Offline preview · Downloads and local inference disabled':'Network and bandwidth settings';
}
function blockReason(verify=false){
 return state.diagnosing?'Wait for the current local check to finish.':state.preview?'Read-only preview. Use the standard launcher to start jobs.':state.job.active?'Wait for the current job to finish or pause it.':state.summary.blocked?'Another downloader holds the archive lock. Let it finish before starting here.':!verify&&state.planner.plan?'Cancel the existing schedule in Downloads to start a new transfer.':!verify?networkBlock():''
}
function drawActivity(){
 const j=state.job,old=legacy(),active=j.active||!!old,p=state.summary;
 let html='';
 if(active){
  const x=j.active?by[j.current]:old, s=x?stat(x.id):null, checking=j.active&&j.phase==='Verifying';
  const n=j.active?j.checked:s.n,d=j.active?j.limit:x.bytes,speed=j.active?j.speed:s.speed,rate=speed?size(speed)+'/s':'';
  const detail=j.active?[j.phase==='Retrying'&&j.retry_at?'Retry '+j.retry_number+' of 5 · '+(Date.now()<j.retry_at?'in '+Math.ceil((j.retry_at-Date.now())/1000)+'s':'connecting…'):j.phase,j.count?j.index+' of '+j.count+(j.verify&&!j.local_copy&&!j.restore_set?' finished':''):'',j.server].filter(Boolean).join(' · '):'Original downloader · saved bytes';
  const name=j.active&&j.restore_set?'Restoring files':j.active&&j.local_copy?'Copy & switch':j.active&&j.recovery?'Local recovery':j.active&&j.backup?'Local backup':j.active&&j.verify?(j.smart?'Checking changes':'Archive verification'):x?.name||(j.file?j.file.split('/').pop():'Preparing selection');
  html='<div class="activity"><div class="ticon">'+icon(checking?'verify':'down',22)+'</div><div class="grow"><div class="row"><b>'+esc(name)+'</b><span class="progress">'+(n*100/Math.max(1,d)).toFixed(1)+'%</span><small class="speed">'+esc(rate+(speed&&n<d?' · '+eta((d-n)/speed)+' left':''))+'</small></div>'+bar(n,d)+'<div class="row muted"><small>'+esc(detail)+'</small><small>'+size(n)+' / '+size(d)+'</small></div></div>'+(j.active&&j.local_copy?(page==='storage'?btn('pause','Pause','pause','soft'):btn('page','View','right','soft','storage')):j.active&&j.restore_set?(page==='restore'?btn('pause','Pause','pause','soft'):btn('page','View','right','soft','restore')):j.active&&j.recovery?(page==='recovery'?btn('pause','Pause','pause','soft'):btn('page','View','right','soft','recovery')):j.backup?(page==='backup'?btn('pause','Pause','pause','soft'):btn('page','View','right','soft','backup')):page==='store'&&j.active&&!j.verify?btn('pause',j.ids?.length>1?'Pause all':'Pause','pause','soft'):page!=='down'?btn('page','View','right','soft','down'):j.active?btn('pause',!j.verify&&j.ids?.length>1?'Pause all':'Pause','pause','soft'):'')+'</div>';
 }
 if(active){
    // Keep readings on every page, so the graph is complete when you come back.
    const key=j.verify?'verify':j.active?j.file+j.phase:old.id;
    const now=Date.now(),since=now-(rates.at(-1)?.[0]||0);
    if(rateKey!==key||since<0||since>15000){rateKey=key;rates=[];rateClock=0}
    if(!rates.length||since>1100)rates.push([now,j.active?j.speed:stat(old.id).speed||0]);
    while(rates.length>2&&rates[1][0]<now-68000)rates.shift()
 }
 if(page==='down'&&active){
    const peak=Math.max(...rates.map(([,speed])=>speed),1);
    const remaining=j.active?j.ids.filter(k=>by[k]&&!ready(k)):[],extra=activeBytesLeft(j);
    html+='<div class="section chart"><div class="row"><b>'+(j.local_copy?'Copy':j.recovery?'Recovery':j.backup?'Backup':j.verify||j.phase==='Verifying'?'Verification':'Transfer')+' speed</b><small>Peak '+size(peak>1?peak:0)+'/s</small></div><svg viewBox="0 0 600 50" width="100%" height="50" preserveAspectRatio="none" role="img" aria-label="Recent speed"><path id="speedLine" fill="none" stroke="#f3b26d" stroke-width="2" stroke-linejoin="round" vector-effect="non-scaling-stroke"/></svg>'+(extra?'<small>Estimated batch remaining · '+size(extra)+'</small>'+forecastLine(extra):remaining.length>1&&!j.verify?'<small>'+remaining.length+' items left · '+size(remain(remaining))+'</small>'+forecastLine(remain(remaining),state.planner.scheduled?state.planner.plan:null):'')+'</div>'
 }
 if(page==='down'&&j.active){
   const hint=speedAdvice(j,state.cap);
   html+=workerActivity(j)+(hint?'<div class="liveHint">'+esc(hint)+'</div>':'')
 }
 if(page==='down'&&p.blocked&&!j.active)html+='<div class="notice">Another downloader is using this drive. You can browse while it works. This app will wait for the lock to clear before accepting a transfer.</div>';
 if(page==='recovery'&&!j.active&&j.message&&j.seq&&state.last?.kind==='fetch'&&j.message.includes('verified')&&!j.message.startsWith('Backup')&&state.last?.state==='complete'&&state.last.ids[0]?.startsWith('restore:'))html+='<div class="notice">Verified copy saved. The original is unchanged. '+btn('folder','Show repair','folder','soft',state.last.ids[0])+'</div>';
 if(!j.active&&j.message){
    const location=j.restore_set?'restore':j.local_copy?'storage':j.recovery?'recovery':j.backup?'backup':j.verify?'health':'down';
    const linked=feed?.issues&&Object.values(feed.issues).some(x=>x.seq===j.seq);
    if((j.restore_set&&page==='restore'||j.local_copy&&page==='storage')&&j.error){
      html+='<div class="section warning" role="alert">'+esc(j.message)+'</div>'
    }else if(page===location&&j.error&&!linked){
      html+='<details class="section stopReason"><summary>'+esc(stopExplanation(j.message))+'</summary><p class="filepath">'+esc(j.message)+'</p>'+
        (j.seq&&location==='down'?btn('openReport','File report','list','soft',j.seq):'')+'</details>'
    }else if(page===location&&!j.error&&location!=='down'&&location!=='recovery')html+='<div class="notice">'+esc(j.message)+'</div>';
 }
 const transferBox=$('#transfer');
 if(transferBox.vaultMarkup!==html){transferBox.innerHTML=html;transferBox.vaultMarkup=html}
 drawSpeedLine();
 updateOriginalTotals(p,state.size)
}
// A rounded line through every reading. The right edge is the moment in `clock`
// and the width is one minute. The slopes keep it between neighboring readings,
// so it never shows a speed that wasn't measured.
function speedPath(list,clock,peak){
 const p=list.map(([time,speed])=>[600+(time-clock)/100,46-43*Math.min(1,speed/peak)]);
 const rise=p.slice(1).map(([x,y],i)=>(y-p[i][1])/(x-p[i][0]));
 const slope=p.map((_,i)=>{
    const a=rise[i-1]??rise[i],b=rise[i]??a;
    return a*b>0?2*a*b/(a+b):0
 });
 return p.map(([x,y],i)=>{
    if(!i)return 'M'+x.toFixed(2)+' '+y.toFixed(2);
    const [u,v]=p[i-1],h=(x-u)/3;
    return 'C'+[u+h,v+slope[i-1]*h,x-h,y-slope[i]*h,x,y].map(n=>n.toFixed(2)).join(' ')
 }).join('')
}
// The graph stays a moment behind the newest reading and moves at a steady pace.
// It slows down when a reading is late and eases to a new scale, so nothing jumps.
function drawSpeedLine(frame){
 cancelAnimationFrame(rateFrame);
 const line=$('#speedLine');
 if(!line||rates.length<2)return;
 const now=Date.now(),passed=Math.min(250,Math.max(0,now-rateDrawn));
 const still=matchMedia('(prefers-reduced-motion:reduce)').matches;
 if(frame&&passed<10){rateFrame=requestAnimationFrame(drawSpeedLine);return}
 rateDrawn=now;
 const newest=rates.at(-1)[0],ahead=newest-rateClock,fresh=still||ahead<0||ahead>6000;
 if(fresh)rateClock=still?newest:Math.max(rates[0][0],newest-1700);
 else rateClock+=passed*Math.min(ahead>3000?1.2:1,ahead/400);
 const top=Math.max(...rates.filter(([time],i)=>(rates[i+1]?.[0]??time)>rateClock-60000).map(([,speed])=>speed),1);
 ratePeak=fresh?top:ratePeak+(top-ratePeak)*(1-Math.exp(-passed/400));
 line.setAttribute('d',speedPath(rates,rateClock,ratePeak));
 if(!still)rateFrame=requestAnimationFrame(drawSpeedLine)
}
function stopExplanation(message){
 if(/timed out|deadline has elapsed/i.test(message))return 'Connection timed out. Review saved progress in Downloads.';
 if(/disk space|GB free/i.test(message))return 'More disk space is needed. Check Storage before retrying.';
 if(/checksum/i.test(message))return 'A file check failed. Review the report before continuing.';
 return 'The job stopped. Expand for technical details.'
}
function lastJobNotice(last){
 if(!last||['complete','cancelled'].includes(last.state)||state.job.active)return '';
 if(last.kind==='verify'&&last.state==='paused'){
    const n=last.scan?.files||0;
    return '<div class="pausedScan"><div><b>Archive scan paused</b><small>'+
      (n||last.resumeBytes?n+' complete · up to '+size((last.scan?.bytes||0)+(last.resumeBytes||0))+' of disk reads saved':'No saved checks yet. Resume to start from the beginning.')+
      '</small></div>'+btn('resumeJob','Review paused scan','verify','soft')+'</div>'
 }
 return '<p>'+esc(last.kind==='verify'?'Verification':last.kind==='schedule'?'Scheduled download':'Download')+' '+(last.state==='paused'?'paused':last.state==='error'?'needs attention':'interrupted')+'</p>'+btn('resumeJob','Review last job','list')
}
let pausedReview=null;
function reviewPausedScan(last){
 const reason=blockReason(true);
 pausedReview={seq:last.seq,ids:[...last.ids]};
 const n=last.scan?.files||0;
 show('<div class="inside review"><div class="eyebrow">Archive health · Local only</div><h2>Resume this scan?</h2>'+
   '<div class="copyEstimate"><span>Selected items<b>'+last.ids.length+'</b></span><span>Completed checks<b>'+n+'</b></span><span>Up to<b>'+size((last.scan?.bytes||0)+(last.resumeBytes||0))+'</b> saved reads</span></div>'+
   '<p>Completed files count only if their identity, size, modification time and catalog checksum record still match. Large SHA-256 files can also resume from a matching checkpoint. Other unfinished files restart from the beginning.</p>'+
   (last.smart?'<p>This scan checks changes. Previous successful checks can be reused across scans.</p>':'')+
   '<div class="summary">'+last.ids.map(id=>'<div class="line">'+esc(by[id]?.name||id)+'</div>').join('')+'</div>'+
   '<p>Resume keeps the original order. For an independent check of every byte, start a fresh scan.</p>'+
   (reason?'<p class="canCopy">'+esc(reason)+'</p>':'<div class="actions">'+btn('resumeScan','Resume scan','verify','primary',last.seq)+
   (last.ids.every(k=>by[k])?btn('verifySet','Review fresh scan','search','soft',last.ids.join(',')):'')+'</div>')+
   '<div class="actions spaced">'+btn('close','Cancel')+'</div></div>')
}
function originalCaption(s,total){
 return size(s.saved)+' of '+size(total)+' saved · '+s.present+' present · '+s.partial+' partial · '+s.missing+' not on disk · '+s.verified+' verified'
}
function updateOriginalTotals(s,total){
 const remaining=$('#originalBytes'),caption=$('#originalCaption'),line=$('#originalBar i');
 if(!remaining||!caption||!line)return;
 const left=size(Math.max(0,total-s.saved))+' left',description=originalCaption(s,total);
 if(remaining.textContent!==left)remaining.textContent=left;
 if(caption.textContent!==description)caption.textContent=description;
 if(line.dataset.saved!==String(s.saved)){
    line.style.width=Math.min(100,s.saved*100/Math.max(1,total))+'%';
    line.dataset.saved=s.saved
 }
}
function originalPlan(){
 const s=state.summary,last=state.last;
 return '<div class="section overview"><div class="label">Optional collection · 325 files</div><div class="row"><h2>Original archive</h2><strong id="originalBytes">'+size(state.size-s.saved)+' left</strong></div><div id="originalBar">'+bar(s.saved,state.size)+'</div><p id="originalCaption">'+originalCaption(s,state.size)+'</p><p>These totals include titles you never chose. You can save just the titles you want.</p><div class="actions">'+btn('original','Review remaining','down','primary')+(page==='health'?'':btn('page','Archive health','verify','','health'))+btn('inventoryFiles','All files','list')+btn('estimateTime','Estimate time','clock','',state.planner.plan?'plan':state.job.active?'active':'all')+btn('network','Limits','cloud')+'</div>'+(page==='down'&&!last?.ids?.some(id=>id.startsWith('extra-'))&&!last?.scan?lastJobNotice(last):'')+'</div>'
}
function guide(){
 show('<div class="inside review"><h2>OffNet Vault</h2><div class="guideTools">'+btn('replayTour','Replay tour','help','primary')+btn('goto','App updates','down','','releases')+btn('privacyGuide','Privacy & local data','verify')+btn('componentReport','Components & licenses','verify')+btn('vaultFeedback','Feedback & issues','feedback')+btn('supportVault','Support the project','heart')+'</div><p>Rust build '+esc(catalog.version)+' · '+(state.preview?'Offline preview':'Regular service')+' · Port '+location.port+'. Keep the application open while using the library. Stop it before unplugging the drive.</p><h3>My library and AI Hub</h3><p>My library opens on saved titles. Use Outside catalog for completed additions from other sources. Browse optional titles in Download &amp; Store. Use AI Hub to browse models, chat locally, find creative tools and view original weights. Compare memory estimates model size against each profile. Opening a listing never runs a model.</p><h3>Drive and file checks</h3><p>The Dashboard ring measures all used drive space. Click the status beside an added item for the source comparison, community snapshot, checksum and scan status. File check pending means the saved listing is ready and verification happens after download. Red statuses stop a download. Amber statuses are advice. Drive offline is a storage problem.</p><h3>Original archive</h3><p>Archive health opens with your personal file counts. Expand Full catalog to see all 325 optional files or export a report. The original collection remains available in Downloads. On disk reflects size. Verified means the checksum passed at the last recorded modification time.</p><h3>Offline by default</h3><p>Offline stops this app’s outbound transfers. It does not control other programs or the original downloader. Restricted permits catalog downloads and one approved batch of saved additions at a time. Online also allows manual discovery.</p><h3>Reading room</h3><p>Open a saved archive to search titles or full text. Use the bookmark to save an article. Scripts and external content are disabled. Interactive pages may require Kiwix.</p><h3>Backups</h3><p>Review saved files for another local drive. Optional '+systemName+' reader files let you browse copied books on another PC. Only the regular service can write a backup. No internet connection is required.</p><h3>Model and GitHub updates</h3><p>Compare local model files or review known publishers. In Project updates, follow repositories and choose which names to check. Online requests are manual. New additions stay separate from the catalog.</p><h3>Ask your library</h3><p>Search saved books and open cited articles. Search needs no model. In the regular service you can choose to send passages to your own chat server on this PC. The preview supports search only.</p><h3>Schedules and favorites</h3><p>Review a queue in Downloads, then choose Schedule. Keep this program open for automatic starts. Offline mode suspends the plan. Use Export and Import for your draft, favorites and saved articles.</p><h3>Recovery</h3><p>Each job is stored on this computer before it starts. Relaunching recovers interrupted Rust jobs when allowed. Pause to keep the job stopped. A missing drive or an existing transfer blocks recovery.</p>'+btn('quit','Stop library server')+'</div>')
}
function network(){
 const texts=['Block external requests and pause Rust downloads. Reading and local checks remain available.','Allow the original catalog and individually approved batches of saved additions. Discovery stays off.','Also allow manual GitHub and Hugging Face discovery.'];
 show('<div class="inside review"><h2>Network settings</h2><p>This applies to the Rust app only. Other applications and the previous downloader are independent.</p>'+
 modes.map((m,i)=>'<button class="policyline '+(state.mode===m?'current':'')+'" data-act="switch" data-id="'+m+'">'+icon(i?'cloud':'verify')+'<span><b>'+labelMode(m)+'</b><small>'+texts[i]+'</small></span>'+(state.mode===m?icon('ok'):'')+'</button>').join('')+
 '<h3>Performance</h3>'+btn('tuning','Tune performance','drive','soft')+'<h3>Download limit</h3><p>Shared by all Rust transfers. Use 0 for unlimited.</p><div class="row"><input type="number" id="limit" min="0" max="1000" step="0.1" value="'+state.cap/1e6+'" aria-label="Limit in MB per second"> MB/s '+btn('apply','Save limit','ok','primary')+'</div><p>Changing network mode stops current requests. Paused transfers keep their saved bytes.</p><h3>Today’s usage</h3><p>'+size(state.planner.used)+' of response data recorded by this app since local midnight. Scheduled jobs share this counter. Other apps and network overhead are excluded.</p><h3>Daily response limit</h3><p>Optional. Stops accepting download and discovery data at this limit. Incoming chunks and network overhead can still consume additional data. After a crash up to 4 MiB can count early. Resets at local midnight. Use 0 for unlimited.</p><div class="row"><input type="number" id="dailyLimit" aria-label="Daily response limit in GB" min="0" max="10000" step="0.1" value="'+(state.planner.ceiling||0)/1e9+'"> GB '+btn('dailyLimit','Save daily limit','ok','soft')+'</div></div>')
}
const pill=(n,name,color='')=>'<div class="metric"><small>'+name+'</small><strong class="'+color+'">'+n+'</strong></div>';
function personalHealth(v){
 const p=personalSummary(v.summary);
 const warn=v.files.filter(f=>v.security?.[f.path]?.hold).length;
 const states=shelfData.entries.map(r=>checkState(r.check)),blocked=states.filter(k=>k==='blocked').length,unchecked=states.filter(k=>k==='unchecked').length;
 const empty=p.loaded&&!p.error&&!p.titles&&!p.verified&&!p.unchecked&&!p.partial&&!p.conflicts&&!p.offline&&!p.missing;
 return '<div class="savedHeadline"><div><div class="label">'+icon('verify',16)+' My saved files</div>'+
   '<h2>'+personalCount(p.titles,'saved title')+' <small>· '+size(p.bytes)+' in complete files</small></h2></div>'+
   (empty?btn('page','Download & Store','folder','primary','store'):btn('page','My library','home','soft','home'))+'</div>'+
   '<div class="metrics">'+pill(p.verified,'Verified',p.verified?'positive':'')+pill(p.unchecked,'Size matched')+
   pill(p.partial,'Partial')+pill(p.missing,'Missing',p.missing?'warning':'')+pill(p.conflicts,'Conflicts',p.conflicts?'warning':'')+'</div>'+
   (empty?'<p>Your library is empty. Browse the catalog whenever you want to save something.</p>':
    '<p>Counts include files from all sources. A title can contain several files. Only previously verified files count as missing.</p>')+
   personalNotes(p)+
   (warn?'<p class="personalNote">'+icon('alert',16)+personalCount(warn,'catalog file')+' with a security warning. Keep closed. Choose Security warnings in the inventory.</p>':'')+
   (blocked?'<p class="personalNote">'+icon('alert',16)+personalCount(blocked,'addition')+' blocked. Open the checks below for details.</p>':'')+
   (unchecked?'<p class="personalNote">'+icon('verify',16)+personalCount(unchecked,'addition')+' not checked yet. Open the checks below to read local records.</p>':'')+
   (p.partial||p.conflicts||p.offline||p.missing?'<div class="actions spaced">'+
     (p.partial?btn('page','Downloads','down','soft','down'):'')+
     (p.offline?btn('page','Storage','drive','soft','storage'):'')+
     (p.conflicts||p.missing?btn('page','Recovery','recover','soft','recovery'):'')+'</div>':'')
}
function refreshPersonalHealth(){
 const section=$('#savedHealth');
 if(section&&archiveReport)section.innerHTML=personalHealth(archiveReport)
}
const inventoryFilters=[
 ['saved','My files'],['expected','Missing after verification'],['partial','Partial'],['present','Size matched'],['verified','Verified'],
 ['conflict','Conflicts'],['Security warnings','Security warnings'],['Recheck security','Recheck security'],
 ['All','Full catalog'],['missing','Catalog files not on disk']
];
function health(v){
 const s=v.summary;
 return '<section class="section savedHealth" id="savedHealth">'+personalHealth(v)+'</section>'+
   '<div id="securityOverview">'+securityOverview()+'</div>'+
   '<section class="section"><h2>Check files from the catalog</h2><p>Quick scan compares names and sizes. Check changes reuses matching results. Full verification reads all present catalog files. A matching checksum confirms the recorded bytes. Use Security in the inventory to review file type and scan options.</p>'+
   '<div class="actions">'+btn('audit','Quick scan','search')+btn('smartDrive','Check changes','verify','primary')+btn('verifyDrive','Full verification','verify')+btn('page','Recovery','recover','soft','recovery')+'</div></section>'+
   driveCard()+checkHistory(v.checks)+
   '<details class="section" id="catalogScope"><summary class="catalogSummary"><strong>'+icon('right',16)+'Full catalog</strong><small>325 optional files · View totals and export</small></summary>'+
   originalPlan()+'<div class="metrics">'+pill(s.verified,'Verified','positive')+pill(s.present-s.verified,'Size matched')+pill(s.partial,'Partial')+
   pill(s.missing,'Not on disk')+pill(s.conflict,'Conflicts',s.conflict?'warning':'')+'</div><div class="actions spaced">'+btn('export','Export report','down')+'</div></details>'+
   '<div class="row inspector personalInspector"><h2>Catalog file inventory</h2><select aria-label="Filter inventory" id="filefilter">'+
   inventoryFilters.map(([k,label])=>'<option value="'+k+'">'+label+'</option>').join('')+'</select></div><div id="inventory"></div>'
}
function bindInventory(){
 const filter=$('#filefilter'),scope=$('#catalogScope');
 const isFull=()=>filter.value==='All'||filter.value==='missing';
 filter.onchange=()=>{
   scope.open=isFull();
   inventory()
 };
 scope.ontoggle=()=>{
   if(scope.open===isFull())return;
   filter.value=scope.open?'All':'saved';
   inventory()
 };
 inventory()
}
function inventory(){
 const filter=$('#filefilter')?.value;if(!filter)return;
 // Filter after assigning indices. Security inspection and repair both use the original position.
 const rows=archiveReport.files.map((f,i)=>({f,i,check:archiveReport.security?.[f.path]})).filter(({f,check})=>{
   if(filter==='saved')return f.state!=='missing'||f.previouslyVerified||check?.hold;
   if(filter==='expected')return f.state==='missing'&&f.previouslyVerified;
   if(filter==='Security warnings')return check?.hold;
   if(filter==='Recheck security')return check?.stale;
   return filter==='All'||f.state===filter
 });
 $('#inventory').innerHTML=rows.map(({f,i,check})=>{
   const label=f.state==='missing'&&!f.previouslyVerified?'Not on disk':f.state;
   return '<div class="row fileLine"><button class="fileRow grow" data-act="detail" data-id="'+esc(f.id)+'"><span class="grow">'+esc(f.path)+checkedAt(archiveReport.checks?.dates?.[f.path])+
     (check?.hold?'<small class="warning">Security warning · Keep closed</small>':check?.stale?'<small>Recheck security</small>':'')+'</span><small>'+size(f.saved)+' / '+size(f.size)+'</small><span class="flag '+f.state+'">'+label+'</span></button>'+
     (['present','verified'].includes(f.state)?btn('inspectOriginal','Security','verify','soft inspectButton',i,'File security for '+f.path):'')+
     (['conflict','partial'].includes(f.state)?btn('repair','Repair copy','verify','soft',i):'')+'</div>'
 }).join('')||(filter==='saved'?'<p>No personal files from the catalog to show.</p>':'<p>Nothing in this category.</p>')
}
// The speech, image and recovery programs in the catalog need Windows.
const kitSets=[
   ...(onLinux?[['Chat on Linux','ubuntu','q38'],['Small PC chat','ubuntu','q4b'],['Coding assistant','ubuntu','coder']]:
   [['Chat on Windows','llama-win','q38'],['Small PC chat','llama-win','q4b'],['Coding assistant','llama-win','coder'],['Offline speech recognition','whisper-win','base-en'],['Image generation','sd-win','sdxl']]),['Encyclopedia','wiki'],['Repairs and diagnostics','repair-0','computers-0'],['Classic books','books'],['Technical references','devdocs-0','devdocs-6','devdocs-5'],onLinux?['Recovery disk','rescue']:['Recovery tools','zip','rufus','restic','rescue']
 ];
const kitCheck={pending:false,result:null,error:''};
function readerCheckView(){
 const r=kitCheck.result, sample=r?.sample, complete=r?.files.filter(f=>f.status==='match').length||0;
 const status=kitCheck.pending?'<p role="status">Checking the app and offline reader…</p>':kitCheck.error?'<p class="warning" role="alert">'+esc(kitCheck.error)+'</p>':'';
 let details='';
 if(r){
   const rows=r.files.map(f=>'<div class="kitRow"><span>'+esc(f.name)+'</span><b class="'+(f.status==='match'?'positive':'warning')+'">'+esc(f.status)+'</b></div>').join('');
   const sampleText=sample.status==='opened'?esc(sample.name)+' · '+esc(sample.title):sample.status==='no reference book'?'No Python or Rust manual here':esc(sample.status);
   details='<div class="runtimeStats"><div><small>Program files matched</small><strong>'+complete+' of '+r.files.length+'</strong></div><div><small>Catalog</small><strong>Matched</strong></div><div><small>Reference test</small><strong>'+ (sample.status==='opened'?'Opened':sample.status==='no reference book'?'Skipped':'Check needed')+'</strong></div></div>'+
      '<div class="kitRow">'+sampleText+(sample.status==='opened'?btn('readerSample','Read article','right','soft'):'')+'</div>'+
      '<details class="kitDetails"><summary>View program checks</summary>'+rows+'<p>'+(onLinux?'The program includes its reader and uses the local checksum list. This check cannot establish who published the file.':'The executable uses the local checksum list. Vault checks six libraries against built-in hashes. These checks cannot establish who published the files.')+'</p></details>';
 }
 return '<div class="row deviceHead"><div class="label">'+icon('drive',17)+' Portable reader</div><small>'+ (state.temporary?'Temporary settings on this PC':systemName+' · This copy')+'</small></div><h2>Check this reader</h2>'+
   '<p>Check the app'+(onLinux?'':', six libraries')+' and the original catalog. If available, verify a small Python or Rust manual and open a sample article. The rest of your archive is untouched.</p>'+status+details+
   '<div class="actions spaced">'+(kitCheck.pending?'':btn('readerCheck',r?'Check again':'Run check','verify','primary'))+(r?btn('readerReport','Save report','down','soft'):'')+'</div>'
}
async function readerAction(a){
 const r=kitCheck.result;
 if(a==='readerSample'&&r?.sample.status==='opened')return read(r.sample.id,r.sample.path);
 if(a==='readerReport'&&r)return downloadJSON('offline-reader-check',r);
 if(a!=='readerCheck'||kitCheck.pending)return;
 const update=()=>{if(page==='readiness'&&$('#kitCheck'))$('#kitCheck').innerHTML=readerCheckView()};
 kitCheck.pending=true;kitCheck.error='';kitCheck.result=null;update();
 try{kitCheck.result=await call('readerCheck')}
 catch(e){kitCheck.error=e.message}
 finally{kitCheck.pending=false;update()}
}
function readiness(){
 const grouped=new Map();
 for(const x of items)for(const f of x.files)if(ready(x.id)){
    const k=f.method+'-'+f.digest;
    if(!grouped.has(k))grouped.set(k,[]);grouped.get(k).push(f)
 }
 const dup=[...grouped.values()].filter(g=>g.length>1);
 return '<section id="kitCheck" class="section lens">'+readerCheckView()+'</section><div class="section"><div class="label">Optional sets</div><h2>Offline kits</h2><p>Choose only the kits you want. Each count shows how many catalog titles in that kit are on disk. You can use your saved titles without collecting every kit. Test drivers, model compatibility and startup before disconnecting.</p><div class="actions">'+btn('page','Archive health','list','','health')+btn('page','Memory planner','software','','machines')+'</div></div><div class="packs">'+kitSets.map(([name,...ks],kitIndex)=>{
   const remaining=ks.filter(k=>!ready(k)),complete=ks.length-remaining.length;
   const conflicts=remaining.some(k=>stat(k).state==='conflict'),partial=remaining.some(k=>stat(k).state==='partial');
   const checked=!remaining.length&&ks.every(k=>stat(k).verified);
   const status=conflicts?'File conflict · Check Archive health':partial?'Incomplete download':remaining.length?'':checked?'Checksums passed':'Files present by size';
   return '<div class="pack"><h3>'+name+'</h3><p class="'+(conflicts?'warning':checked?'positive':'')+'">'+complete+' of '+ks.length+' on disk'+(status?' · '+status:'')+'</p><div class="actions">'+ks.map(k=>btn('detail',by[k].name,ready(k)?'ok':'cloud','soft',k)).join('')+'</div><div class="actions spaced">'+(remaining.length?btn('review','Review downloads','down','soft',remaining.join(',')):btn('verifySet','Verify kit','verify','soft',ks.join(','))+btn('backupSet','Copy kit','drive','soft',kitIndex))+'</div></div>'
 }).join('')+'</div><div class="section"><h2>Potential duplicates</h2><p>Expected hashes of files in complete items. Identical files may be required in different folders. No copies are removed.</p>'+ (dup.map(g=>'<details><summary>'+g.length+' paths · '+size(g[0].size)+' each</summary>'+g.map(f=>'<p class="filepath">'+esc(f.path)+'</p>').join('')+'</details>').join('')||'<small>No matching catalog hashes.</small>')+'</div>'
}
// Everything saved, with the words from Download & Store. The same items as in My library.
function savedTopics(){
 const saved=[...items.filter(x=>ready(x.id)),...shelfData.cards],rows=savedTopicRows(saved),p=personalSummary();
 const total=rows.reduce((n,r)=>n+r.bytes,0),count=n=>n+(n===1?' item':' items');
 const notes=[p.error?'The items you added could not be read, so they may be missing here.':p.loaded?'':'Reading the items you added…',
   p.offline?'Files on a drive that isn’t connected are not counted.':'',p.partial||p.conflicts?'Unfinished or changed files are not counted.':''].filter(Boolean);
 const empty=!rows.length&&p.loaded&&!p.error&&!p.offline;
 return '<section class="section" id="savedTopics"><h2>Saved by topic</h2>'+
   (rows.length?'<p>'+count(saved.length)+' · '+size(total)+' in your library. Each bar shows its share.</p>':empty?'<p>Nothing saved yet. Finished downloads appear here, sorted by topic.</p>':'')+
   rows.map(r=>'<div class="groupRow"><div class="row"><b>'+esc(r.name)+'</b><small>'+count(r.count)+' · '+size(r.bytes)+'</small></div>'+bar(r.bytes,total)+'</div>').join('')+
   notes.map(t=>'<p><small>'+t+'</small></p>').join('')+(empty?btn('page','Open Download & Store','folder','soft','store'):'')+'</section>'
}
function storage(){
 return '<div id="locations" class="section" aria-live="polite">Checking storage locations…</div><div class="section driveTarget"><span class="dashGlyph">'+icon('drive',23)+'</span><div class="grow"><div class="label">Original archive</div><strong class="canCopy">'+esc(state.root)+'</strong><small>Titles from the catalog stay here. New folders apply to additions from other sources.</small></div>'+btn('page','Back up to another drive','drive','soft','backup')+'</div><div class="metrics">'+pill(size(state.total),'Drive capacity')+pill(size(state.free),'Free now')+pill(size(Math.max(0,state.total-state.free)),'Used on this drive')+'</div>'+driveCard()+'<div class="section"><div class="label">Manual checklist</div><h2>Optional extras</h2><p>Plan space for 30 optional entries including installers, maps and creative tools. Check what you already have first.</p>'+btn('extraList','Review extras','list','soft')+'</div>'+savedTopics()
}
function detailExtra(x){
 $('#modal .inside h3').insertAdjacentHTML('beforebegin','<p>'+btn('inspectLocal','File security','verify','soft',x.id)+'</p>');
 if(isModel(x))$('#modal .inside h3').insertAdjacentHTML('beforebegin','<div class="actions spaced">'+btn('compareOne','Compare models','list','soft',x.id)+btn('goto','Estimate memory fit','software','soft','machines')+'</div>');
}
async function panel(){
 const el=$('#panel'), k=page, seq=++activePanel;
 el.innerHTML='<p>Reading local records…</p>';
 try{
    if(k==='releases'){mountReleases(el);return}
    if(k==='store'){await mountStore(seq);return}
    if(k==='dashboard'){el.innerHTML=dashboard();return}
    if(k==='recovery'){
       const v=await data('/api/recovery');if(seq!==activePanel||page!==k)return;
       recoveryState=v;el.innerHTML=recoveryView(v);return
    }
    if(k==='backup'){await mountBackups(seq);return}
    if(k==='restore'){await mountRestore(seq);return}
    if(k==='health'||k==='history'){
       archiveReport=await data('/api/audit');if(seq!==activePanel||page!==k)return;
       el.innerHTML=k==='health'?health(archiveReport):'<div class="section"><h2>Activity history</h2><p>Rust application events on this drive.</p>'+ (archiveReport.events.map(e=>'<div class="line"><small>'+new Date(e.ts*1000).toLocaleString()+'</small><span>'+esc(e.msg)+'</span></div>').join('')||'<p>No events yet.</p>')+'</div>';
       if(k==='health'){bindInventory();refreshDrive()}
    }else if(k==='readiness')el.innerHTML=readiness();
    else if(k==='storage'){el.innerHTML=storage();loadLocations();refreshDrive()}
    else if(k==='machines')mountComputers(el);
    else if(k==='localAI')mountLocal(el);
    else if(k==='study')mountLibrary(el);
    else{
       feed=await data('/api/discover');if(seq===activePanel&&page===k)mountDiscovery(el,k)
    }
 }catch(e){el.innerHTML='<p class="canCopy">'+esc(e.message)+'</p>'}
}
async function queueExtras(){
 return loadDownloads()
}
async function commandUI(a,id,b){
 if(a==='network')return network();
 if(a==='verifySet')return confirmQueue(id.split(','),true);
 if(a==='sortQueue'){
    const list=selection([...picked]),i=list.indexOf(id);
    if(i>0){[list[i-1],list[i]]=[list[i],list[i-1]];picked=new Set(list);save('pick',list);downloads()}return
 }
 if(a==='repair'){
    archiveReport=await data('/api/audit');const f=archiveReport.files[Number(id)];
    if(!f)throw Error('Reopen the inventory to select a file.');
    const zim=f.path.endsWith('.zim');
    show('<div class="inside review"><h2>Build a repair copy</h2><p class="filepath">'+esc(f.path)+'</p><p>The original stays untouched. A separate copy in Repairs requires up to '+size(f.size)+' extra. '+(zim?'Valid blocks are copied from this drive. Damaged blocks are downloaded and checked.':'The full file is downloaded from its original source.')+' The final checksum must pass. Use normal resume for healthy partials.</p>'+(blockReason()?'<p>'+esc(blockReason())+'</p>':btn('extraStart','Review sources','verify','primary','restore:'+String(id)))+' '+btn('close','Cancel')+'</div>');return
 }
 if(a==='dailyLimit'){
    const bytes=Math.round($('#dailyLimit').valueAsNumber*1e9);
    if(!Number.isSafeInteger(bytes)||bytes<0||bytes>1e13||(bytes&&bytes<1e8))throw Error('Choose 0, or 0.1 to 10,000 GB.');
    await call('dailyLimit',{bytes});$('#modal').close();await refresh();toast(bytes?'Daily response limit saved.':'Daily response limit disabled.');return
 }
 if(a==='switch'||a==='apply'){
    const mode=a==='switch'?id:state.mode;
    const cap=a==='switch'?state.cap:Math.round(Number($('#limit').value)*1e6);
    if(!Number.isFinite(cap)||cap<0||cap>1e9||cap>0&&cap<100000)throw Error('Choose 0, or 0.1 to 1000 MB/s.');
    await call('settings',{mode,cap});$('#modal').close();await refresh();toast(labelMode(mode)+' · '+(cap?size(cap)+'/s':'No speed limit'));return
 }
 if(a==='original'){
    feed=await data('/api/discover');
    const open=items.filter(x=>!ready(x.id)).map(x=>x.id);
    const remaining=selection(open).filter(k=>!feed.issues?.[k]);
    if(open.length&&!remaining.length){
       deck.tab=open.some(k=>!deskHeld(k))?'attention':'later';
       $('#modal').close();navigate('down');return
    }
    return confirmQueue(remaining.sort((x,y)=>Number(stat(y).state==='partial')-Number(stat(x).state==='partial')))
 }
 if(a==='resumeScan'){
    const r=pausedReview;
    if(!r||r.seq!==Number(id))throw Error('Review the paused scan again.');
    b.disabled=true;
    await call('resumeScan',r);
    pausedReview=null;$('#modal').close();navigate('down');await refresh();return
 }
 if(a==='resumeJob'){
    if(state.last.kind==='verify'&&state.last.state==='paused')return reviewPausedScan(state.last);
    if(state.last.ids[0]?.startsWith('restore:'))return navigate('recovery');
    if(state.last.ids[0]?.startsWith('extra-')){
       feed=await data('/api/discover');
       const rows=deckRows(),ids=state.last.ids.filter(k=>rows.some(r=>r.id===k&&r.tab==='queue'));
       if(!ids.length){$('#modal').close();deck.tab='attention';navigate('down');return}
       return reviewBatch(ids)
    }
    return confirmQueue(state.last.ids,state.last.kind==='verify',!!state.last.smart)
 }
 if(a==='driveInfo')return refreshDrive(true);
 if(a==='verifyDrive'||a==='smartDrive')return confirmQueue(items.filter(x=>x.files.some(f=>archiveReport.files.some(r=>r.path===f.path&&['verified','present','conflict'].includes(r.state)))).map(x=>x.id),true,a==='smartDrive');
 if(a==='audit'){await refresh();await panel();toast('File sizes checked.');return}
 if(a==='export'){
    const link=document.createElement('a');link.href=URL.createObjectURL(new Blob([JSON.stringify(archiveReport,null,2)],{type:'application/json'}));
    link.download='OffNet-Vault-inventory.json';link.click();setTimeout(()=>URL.revokeObjectURL(link.href),2000);return
 }
 if(a==='extraRun')return reviewAddition(feed.extras.find(x=>x.id===id));
 if(a==='extraStart'){await reviewDownload([id]);return}
}

function checkedAt(check){
 return check?'<br><small>Last checksum '+(check.ok?'passed':'failed')+' · '+esc(new Date(check.at*1000).toLocaleString())+'</small>':''
}
function checkHistory(checks){
 const rows=checks?.recent||[];
 if(!rows.length)return '';
 return '<details class="section"><summary>Recent checksums · '+rows.length+'</summary><p>Only newly calculated checksums are recorded here. Reusing a check keeps its original date.</p>'+rows.map(r=>'<div class="line"><span class="filepath">'+esc(r.path)+'</span><small class="'+(r.ok?'positive':'warning')+'">'+(r.ok?'Passed':'Failed')+' · '+esc(new Date(r.at*1000).toLocaleString())+'</small></div>').join('')+'</details>'
}
let driveSnapshot=null,drivePending=false,driveAt=0;
function driveCard(){
 const d=driveSnapshot;
 return '<section class="section" id="driveCheck"><div class="row"><h2>Drive connection</h2>'+(!drivePending?btn('driveInfo','Refresh','drive'):'')+'</div>'+
 (drivePending?'<p>Reading '+(onLinux?'':'Windows ')+'drive information…</p>':d?.bus?'<p>'+[d.bus,d.link,d.health?'Windows health · '+d.health:'',d.model].filter(Boolean).map(esc).join(' · ')+'</p>'+
 (d.limited?'<p class="warning">This drive supports SuperSpeed but is connected at a slower USB speed. After all work stops, safely eject it and try a USB 3 port and SuperSpeed cable.</p>':'')+
 '<small>Reported by '+systemName+'. This does not test file contents or predict drive failure.</small>':'<p class="canCopy">'+esc(d?.message||(onLinux?'Check the connection speed without reading archive contents.':'Check connection speed and Windows drive health without reading archive contents.'))+'</p>')+'</section>'
}
async function refreshDrive(force=false){
 if(drivePending||(!force&&(state.preview||Date.now()-driveAt<300000)))return;
 drivePending=true;
 const paint=()=>{const box=$('#driveCheck');if(box)box.outerHTML=driveCard()};
 paint();
 try{driveSnapshot=await post('driveInfo')}catch(e){driveSnapshot={message:e.message}}
 finally{driveAt=Date.now();drivePending=false;paint()}
}
