'use strict';
// A local draft never becomes a job without an explicit Start or Schedule action.
const clockText=n=>String(Math.floor(n/60)).padStart(2,'0')+':'+String(n%60).padStart(2,'0');
const parseClock=t=>{const [h,m]=t.split(':').map(Number);return h*60+m};
function downloadJSON(name,value){
 const href=URL.createObjectURL(new Blob([JSON.stringify(value,null,2)],{type:'application/json'}));
 const a=document.createElement('a');a.href=href;a.download=name+'.json';a.click();setTimeout(()=>URL.revokeObjectURL(href),3000)
}
function planned(){
 const p=state.planner.plan;
 if(!p)return '';
 const stateLabel=p.paused?'Schedule paused':state.planner.scheduled?'Scheduled download running':'Scheduled';
 return '<div class="section watchWindow"><div class="label">'+stateLabel+'</div><h3>'+clockText(p.from)+' – '+clockText(p.until)+' daily</h3><div class="planLive">'+livePlanDetails(p)+'</div><div class="actions">'+btn('estimateTime','Estimate time','clock','soft','plan')+btn('scheduleInfo','Show selection','list')+btn('dropPlan','Cancel schedule','close','soft')+'</div></div>';
}
function livePlanDetails(p){
 const left=remain(p.ids);
 const note=p.paused?'Review Activity for details. Cancel the schedule to set up a new one.':p.daily&&state.planner.used>=p.daily?'Daily target reached. Waiting for the next eligible window after midnight.':'';
 return '<p>'+p.ids.length+' items · '+size(left)+' left · '+(p.daily?size(p.daily)+' daily target':'No daily target')+'</p>'+(note?'<p>'+note+'</p>':'')+forecastLine(left,p)
}
function showSchedule(){
 const ids=review.slice();
 const files=ids.reduce((n,k)=>n+by[k].files.length-stat(k).done,0);
 show('<div class="inside review planForm"><h2>Schedule downloads</h2><p>'+files+' files · '+size(remain(ids))+' remaining. Keep the app running during the window.</p><div class="pair"><label>Start time<input type="time" id="fromClock" value="23:00"></label><label>End time<input type="time" id="toClock" value="07:00"></label></div><p>Local time on this PC. If the window is open now, the job can start immediately.</p><label>Daily data target in GB<input id="dayTarget" type="number" min="0" step="0.1" max="10000" value="0"></label>'+planningControls(observedRate())+'<div id="timeResult" aria-live="polite"></div><small>The speed is for estimates only. It does not set a bandwidth limit.</small><p>A daily target of zero means unlimited. Today’s recorded traffic is '+size(state.planner.used)+'. This is a soft target for the scheduled job. It includes retries, probes and discovery traffic. Requests in flight may exceed it. The counter resets at local midnight.</p><p>A time or data cutoff defers remaining work to the next window. Isolated source errors are recorded while other files continue. Unresolved errors suspend the schedule when the job ends. Manual pause or Offline suspends the schedule until you cancel and replan it.</p><div class="actions">'+btn('armPlan','Review schedule','ok','primary')+btn('close','Cancel')+'</div></div>');
 bindEstimate(()=>remain(ids),()=>true)()
}
function queueTools(){
 return '<div class="queueTools actions">'+btn('jobLog','Job history','list','soft')+btn('exportPrefs','Export settings','down','soft')+btn('importPrefs','Import','folder','soft')+'</div>'
}
function queueLine(k,i){
 return '<div class="line draft"><span class="rank">'+(i+1)+'</span><div class="grow"><b>'+esc(by[k].name)+'</b><small>'+size(by[k].bytes-stat(k).n)+' left</small></div>'+(i?btn('firstInQueue','First','','soft',k)+btn('sortQueue','Up','','soft',k):'')+ic('pick','close','Remove from queue',k)+'</div>'
}
function selectHistory(h){
 const a=h.ids.filter(k=>by[k]),itemsLeft=selection(a),verify=h.kind==='verify';
 show('<div class="inside review"><h2>'+esc(h.kind==='schedule'?'Scheduled selection':'Saved selection')+'</h2><p>'+esc(h.state)+' · '+h.ids.length+' items</p><div class="summary">'+h.ids.map(k=>'<div class="line"><b>'+esc(by[k]?.name||k)+'</b><small>'+(by[k]?esc(stat(k).state):'Separate job')+'</small></div>').join('')+'</div><div class="actions spaced">'+(h.seq?btn('openReport','File report','list','soft',h.seq):'')+(itemsLeft.length?btn('mergeJob','Add remaining to draft','plus','primary',itemsLeft.join(',')):'')+(verify&&a.length?btn('verifySet','Review verification','verify','',a.join(',')):'')+btn('close','Close')+'</div></div>')
}
let pastJobs=[], incoming;
async function historyList(){
 pastJobs=await data('/api/jobs');
 show('<div class="inside review"><h2>Job history</h2><p>Open any of the last 50 jobs to review the exact selection.</p>'+ (pastJobs.map((h,i)=>'<button data-act="pastJob" data-id="'+i+'" class="fileRow"><span class="grow"><b>'+esc(h.kind)+' · '+h.ids.length+' items</b><br><small>'+new Date(h.created*1000).toLocaleString()+'</small></span><span class="flag">'+esc(h.state)+'</span>'+icon('right')+'</button>').join('')||'<p>No jobs in the Rust database yet.</p>')+'</div>')
}
function prefExport(){
 const value={format:'offline-vault/3',catalog:catalog.fingerprint,saved:[...favorites],articles:load('articles',[]),pick:selection([...picked]),lastQueue:load('lastQueue',[]),view,light:document.body.classList.contains('light')};
 downloadJSON('vault-settings-'+new Date().toISOString().slice(0,10),value)
}
const pageKey=x=>x.id+'/'+x.path;
function uniquePages(list){
 const map=new Map();
 for(const x of list){
    if(!x||typeof x.id!=='string'||by[x.id]?.type!=='read'||typeof x.path!=='string'||!x.path||x.path.length>16384||
       /[\\\x00-\x1f\x7f-\x9f]/.test(x.path)||x.path.startsWith('/')||x.path.split('/').some(p=>p==='.'||p==='..')||
       typeof x.title!=='string'||[...x.title].length>4096)throw Error('Invalid saved article. No changes made.');
    if(!map.has(pageKey(x)))map.set(pageKey(x),{id:x.id,path:x.path,title:x.title})
 }
 return [...map.values()]
}
function parsePrefs(v){
 if(!v||!['offline-vault/1','offline-vault/2','offline-vault/3'].includes(v.format)||v.catalog!==undefined&&v.catalog!==catalog.fingerprint)throw Error('Choose an OffNet Vault export for this catalog.');
 const valid=a=>{
    if(!Array.isArray(a)||!a.every(k=>typeof k==='string'&&Object.hasOwn(by,k)))throw Error('Unknown library item. No changes made.');
    return [...new Set(a)]
 };
 if(!Array.isArray(v.articles))throw Error('Expected a saved articles list.');
 const value={saved:valid(v.saved),pick:valid(v.pick),articles:uniquePages(v.articles),lastQueue:[]};
 if(v.format==='offline-vault/3'){
    if('lastQueue' in v)value.lastQueue=valid(v.lastQueue);
    if('view' in v){
       if(!['grid','list','compact'].includes(v.view))throw Error('Invalid layout.');
       value.view=v.view
    }
    if('light' in v){
       if(typeof v.light!=='boolean')throw Error('Invalid theme.');
       value.light=v.light
    }
 }
 return value
}
function importPlan(value,choices){
 const prior=load('articles',[]),seen=new Set(prior.map(pageKey));
 const saved=value.saved.filter(id=>!favorites.has(id));
 const articles=value.articles.filter(x=>!seen.has(pageKey(x)));
 const chosen=new Set(selection([...picked]));
 const additions={saved,articles};
 for(const k of ['pick','lastQueue']){
    additions[k]=selection(value[k]).filter(id=>!chosen.has(id));
    if(choices.has(k))for(const id of additions[k])chosen.add(id)
 }
 const combined={saved:[...favorites,...(choices.has('saved')?saved:[])],articles:uniquePages([...prior,...(choices.has('articles')?articles:[])]),pick:[...chosen]};
 let count=0;
 for(const [k,list] of Object.entries(additions))if(choices.has(k))count+=list.length;
 for(const k of ['light','view'])if(k in value&&choices.has(k)){combined[k]=value[k];count++}
 return {combined,additions,count}
}
const prefLabels={saved:'Favorites',articles:'Saved articles',pick:'Draft queue',lastQueue:'Last recorded queue',light:'Theme',view:'Layout'};
function importOptions(v){
 const options=Object.keys(prefLabels).map(k=>{
   if(!(k in v))return '';
   const list=Array.isArray(v[k]);
   if(list&&!v[k].length)return '';
   const text=list?'':k==='light'?(v.light?'Light':'Dark'):v.view==='compact'?'Compact':v.view==='list'?'List':'Grid';
   return '<label class="prefLine"><input type="checkbox" name="importPart" value="'+k+'"'+(['saved','articles'].includes(k)?' checked':'')+'><span><b>'+prefLabels[k]+'</b><small id="import-'+k+'">'+text+'</small></span></label>'+
      (list?'<details class="prefItems"><summary>Review '+v[k].length+(v[k].length===1?' item':' items')+'</summary><div class="summary">'+v[k].map(x=>{
         const id=k==='articles'?x.id:x;
         return '<div>'+esc(k==='articles'?(x.title||x.path)+' · '+by[id].name:by[id].name)+'<small>'+(ready(id)?'On disk':'Pending')+'</small></div>'
      }).join('')+'</div></details>':'')
 }).join('');
 if(!options)return '<p>This file has no settings to import.</p>';
 return '<h3>Choose what to bring over</h3>'+options+
   '<p>Existing bookmarks stay in place. Both queue choices add pending items to the draft only. Completed items and duplicates are skipped. A recorded queue may be incomplete.</p>'+
   '<div class="actions prefApply">'+btn('mergePrefs','Apply selected','plus','primary')+btn('close','Cancel')+'<small role="status" id="importCount"></small></div>'
}
const prefChoices=()=>new Set($$('input[name="importPart"]:checked').map(x=>x.value));
function updateImport(){
 if(!incoming||!$('#importCount'))return;
 const {count,additions}=importPlan(incoming,prefChoices());
 for(const [k,added] of Object.entries(additions)){
    const hint=$('#import-'+k);if(!hint)continue;
    const skipped=incoming[k].length-added.length;
    hint.textContent=added.length+' to add'+(skipped?' · '+skipped+(k==='pick'||k==='lastQueue'?' on disk or in draft':' already saved'):'')
 }
 $('#importCount').textContent=count?count+' selected':'No changes selected';
 $('#importResult [data-act="mergePrefs"]').disabled=!count
}
let fileTicket=0;
function importDialog(){
 incoming=null;fileTicket++;
 show('<div class="inside review prefReview"><div class="label">'+(state.preview?'Preview settings':'Library settings')+'</div><h2>Import settings</h2>'+
 '<p>Choose a Vault JSON file. Review your choices before saving. Network access, schedules and running jobs stay unchanged.</p>'+
 (state.preview?'<p class="warning">'+(state.temporary?'Changes last only for this temporary reader session.':'This preview has separate settings. '+(onLinux?'Open the regular app':'Use Open Vault.cmd')+' to import into your regular library.')+'</p>':'')+
 '<input aria-label="Settings export" id="prefsFile" type="file" accept="application/json,.json"><div id="importResult"></div>'+(onLinux?'':'<details class="spaced"><summary>From the original Python library</summary><p>Wait until the old library is idle and stop it from its guide. Open Export old favorites.cmd in the Project folder. In the same browser profile as before, save the JSON copy and choose it here.</p></details>')+'</div>');
 $('#prefsFile').onchange=async e=>{
    const out=$('#importResult'),f=e.target.files[0],token=++fileTicket;
    incoming=null;out.innerHTML='';
    if(!f)return;
    try{
       if(f.size>2*1024*1024)throw Error('Choose an export up to 2 MiB.');
       const v=parsePrefs(JSON.parse(await f.text()));
       if(token!==fileTicket||out!==$('#importResult'))return;
       out.innerHTML=importOptions(v);incoming=v;
       out.onchange=updateImport;updateImport()
    }catch(err){if(token===fileTicket){incoming=null;out.innerHTML='<p class="canCopy">'+esc(err.message)+'</p>'}}
 }
}
async function mergeSelected(b){
 if(!incoming||!$('#importResult'))return;
 const {count,combined}=importPlan(incoming,prefChoices());
 if(!count)return;
 const ticket=fileTicket;
 b.disabled=true;
 for(const field of $$('.prefReview input'))field.disabled=true;
 try{
    await persistence;
    const merged=await call('mergePrefs',{value:combined});
    for(const [k,v] of Object.entries(merged))cacheSetting(k,v);
    favorites=new Set(merged.saved);picked=new Set(selection(merged.pick));
    if('view' in merged)view=merged.view;
    if('light' in merged)document.body.classList.toggle('light',merged.light);
    if(ticket===fileTicket&&$('#importResult')){
       incoming=null;$('#modal').close();navigate('fav')
    }
    toast('Selected settings saved. No job started.')
 }finally{
    if(ticket===fileTicket)for(const field of $$('.prefReview input'))field.disabled=false
 }
}
async function plannerAction(a,id,b){
 switch(a){
 case 'firstInQueue':picked=new Set([id,...selection([...picked])]);save('pick',[...picked]);downloads();break;
 case 'schedule':showSchedule();break;
 case 'armPlan':{
   const from=parseClock($('#fromClock').value),until=parseClock($('#toClock').value),daily=Math.round(Number($('#dayTarget').value)*1e9);
   if(!$('#dayTarget').checkValidity()||!Number.isFinite(from)||!Number.isFinite(until)||from===until||!Number.isFinite(daily)||daily<0)throw Error('Choose two distinct times and a valid target.');
   b.disabled=true;await reviewDownload([...review],{ids:[...review],from,until,daily});break;
 }
 case 'scheduleInfo':selectHistory({kind:'schedule',ids:state.planner.plan.ids,state:state.planner.plan.paused?'Paused':'Daily'});break;
 case 'dropPlan':await call('cancelSchedule');await refresh();toast('Schedule cancelled. Files preserved.');break;
 case 'jobLog':await historyList();break;
 case 'pastJob':selectHistory(pastJobs[Number(id)]);break;
 case 'mergeJob':picked=new Set([...selection([...picked]),...selection(id.split(','))]);save('pick',[...picked]);$('#modal').close();navigate('down');break;
 case 'exportPrefs':prefExport();break;
 case 'importPrefs':importDialog();break;
 case 'mergePrefs':await mergeSelected(b);break
 }
}
