'use strict';
// A draft is a local selection, never permission to download. Only an explicit
// bound review starts a batch. Original catalog actions stay separate.
const deck={tab:'queue',chosen:new Set(),drag:'',generation:0,edit:false,vision:true,folds:new Set(),review:0,open:new Set(),views:new Map(),reading:new Set()};
function deckLayout(){
 return feed?.layout||{later:[],hidden:[],order:[],revision:0}
}
function deskHeld(id){
 const l=deckLayout();
 return l.later.includes(id)||l.hidden.includes(id)
}
const deckTabs={queue:'Queue',paused:'Paused',attention:'Needs attention',later:'Later',done:'Completed',removed:'Removed'};
function deckNotice(c){
 return c.level==='warning'?checkCopy(c).summary:c.reason==='pending'&&c.status==='queued'?'Check after download':checkCopy(c).summary
}
function deckArt(row){
 const m=row.info;
 const f=m.title.match(/^(qwen|gemma|hermes|granite|lfm|llama|mistral|gpt|glm)/i)?.[1]?.toLowerCase()||'other';
 const a=m.kind==='Vision adapter'?'lens':m.glyph==='software'?'code':f;
 const symbols={qwen:'M4 13 9 4h7l-5 9h9l-5 7H9l3-5z',gemma:'M12 2Q13 11 22 12Q13 13 12 22Q11 13 2 12Q11 11 12 2Z',hermes:'M3 5h18l-7 5H6z M6 12h11l-5 4H9z M10 18h5l-3 3z',granite:'M3 18 10 5l4 8 2-4 6 10H3Z M9 19l5-6',lfm:'M3 12h3l3-8 4 16 3-11 2 3h3',lens:'M2 12Q12 -3 22 12Q12 27 2 12 M16 12A4 4 0 1 0 8 12A4 4 0 1 0 16 12',code:glyphs.software};
 return '<span class="dlArt dl-'+a+'" aria-hidden="true"><svg viewBox="0 0 24 24" width="26" height="26" fill="none" stroke="currentColor" stroke-linejoin="round" stroke-linecap="round" stroke-width="1.7"><path d="'+(symbols[a]||glyphs.ai)+'"/></svg></span>'
}
function deviceOffline(){
 return typeof navigator!=='undefined'&&navigator.onLine===false
}
function networkBlock(){
 if(state.mode==='offline')return 'Vault is in Offline mode. Choose Restricted in Network settings to approve downloads.';
 return deviceOffline()?'This PC reports no network connection. Reconnect, then review the download again.':''
}
function issueSummary(issue){
 if(!issue)return '';
 if(issue.reason==='timeout')return 'Connection timed out'+(issue.retries?' after '+issue.retries+' retries':'')+'. Any saved bytes were kept.';
 if(issue.reason==='integrity')return 'The checksum failed. Keep the file closed and review the report.';
 if(issue.reason==='limit')return 'The server is limiting requests. Try again later.';
 if(issue.reason==='space')return 'There is too little space left on this drive.';
 if(issue.reason==='server')return 'The server returned an error. Wait and review the download later.';
 if(issue.reason==='refused')return 'The server declined this request. Check the source and access requirements in the file report.';
 if(issue.reason==='missing'||issue.state==='unavailable'&&!['dns','connection'].includes(issue.reason))return 'The source is unavailable. You can leave this item for later.';
 if(issue.reason==='dns')return 'The source address could not be resolved. Check your connection and the source address before retrying.';
 if(issue.reason==='connection')return 'The connection failed. Check your network and the source before retrying. Saved bytes were kept.';
 if(deviceOffline())return 'The transfer stopped. This PC currently reports no network connection. Reconnect and review the file report before retrying.';
 return 'The transfer stopped. Check your connection and the file report before retrying.'
}
function deckRows(source=feed){
 const layout=source?.layout||{order:[],later:[],hidden:[]};
 const rank=new Map((layout.order||[]).map((k,i)=>[k,i]));
 const list=(source?.extras||[]).slice().sort((a,b)=>(rank.get(a.id)??Infinity)-(rank.get(b.id)??Infinity));
 const job=state.job,transfer=job.active&&!job.verify&&!job.local_copy&&!job.backup&&!job.recovery&&!job.restore_set;
 const active=new Set(transfer?job.ids:[]);
 const pausedJob=state.last?.kind==='fetch'&&['paused','interrupted'].includes(state.last.state)?state.last.ids:[];
 const saved=new Set(typeof picked==='undefined'?[]:picked);
 const draft=typeof storeView==='undefined'?new Set():storeView.chosen;
 // One row per catalog ID. An empty partial alone is neither intent nor saved progress.
 const originalOrder=new Map([...new Set([...active,...saved,...draft])].map((id,i)=>[id,i]));
 const originals=items.filter(({id})=>saved.has(id)||draft.has(id)||active.has(id)||ready(id)||source?.issues?.[id]||
   stat(id).busy||stat(id).state==='conflict'||(stat(id).state==='partial'&&stat(id).n>0)||
   pausedJob?.includes(id)||layout.later?.includes(id)||layout.paused?.includes(id))
   .sort((a,b)=>(originalOrder.get(a.id)??Infinity)-(originalOrder.get(b.id)??Infinity));
 return [...list,...originals].map(x=>{
   const id=x.id,original=!!by[id],held=layout.later?.includes(id),s=original?stat(id):null;
   const c=original?{status:ready(id)?s.verified?'verified':'on disk':s.state,level:s.state==='conflict'?'warning':'caution',reason:s.state==='conflict'?'conflict':'pending'}:source.checks?.[id]||missingCheck;
   const info=original?{title:x.name,owner:'Original archive',kind:'Catalog item',glyph:x.type==='weights'||x.type==='ai'?'ai':'software',variant:''}:additionInfo(x);
   const done=['verified','on disk'].includes(c.status);
   const issue=done?null:source?.issues?.[id];
   const inJob=!!(active.has(id)&&!job.deferred?.includes(id)&&(!issue||issue.seq!==job.seq)||s?.busy&&!job.active);
   const queued=saved.has(id),session=draft.has(id);
   const paused=!inJob&&(layout.paused?.includes(id)||original&&(pausedJob?.includes(id)||s.state==='partial'&&s.n>0&&!queued&&!session));
   const tab=layout.hidden?.includes(id)?'removed':held?'later':c.level==='warning'?'attention':done?'done':issue&&!inJob?'attention':paused?'paused':'queue';
   const stored=original?s.n:source.stored?.[id]||0;
   const remaining=Math.max(0,x.bytes-(inJob&&job.current===id?currentSaved(x,job,stored):stored));
   return {x,id,c,info,original,issue,done,inJob,tab,stored,remaining,queued,session}
 })
}
function downloadFolder(r){
 const root=r.original?state.root:feed?.roots?.[r.id];
 if(!root)return 'See destination in review';
 // Show the common folder, including the assigned volume for additions.
 const paths=r.x.files.map(f=>(f.path||'').replaceAll('/','\\').split('\\').slice(0,-1));
 const common=paths[0]||[];
 while(common.length&&paths.some(parts=>common.some((v,i)=>parts[i]!==v)))common.pop();
 return [root.replace(/\\$/,''),...common].join('\\')+(common.length?'':'\\')
}
function viewDownload(id){
 $('#modal').close();
 deck.target=id;
 deck.tab='queue';
 navigate('down')
}
// Offer one adapter only for an unambiguous match from the same exact revision.
function adapterMap(rows){
 const adapters=new Map();
 const key=row=>row.x.files[0].url.split('/resolve/')[1]?.split('/')[0];
 const norm=row=>row.info.title.toLowerCase().replace(/[^a-z0-9]/g,'');
 for(const r of rows){
    if(r.original||r.info.kind!=='Model'||!key(r))continue;
    const candidates=rows.filter(a=>a.info.kind==='Vision adapter'&&a.x.link===r.x.link&&key(r)===key(a)&&norm(a)===norm(r));
    if(candidates.length===1)adapters.set(r.id,candidates[0]);
 }
 return adapters
}
function deckGroup(rows){
 const grouped=adapterMap(rows), linked=new Map(), eligible=rows.filter(r=>r.tab==='queue');
 for(const r of eligible){
    const a=grouped.get(r.id);
    if(a?.tab==='queue'&&!linked.has(a.id))linked.set(a.id,r.id)
 }
 return {grouped,linked}
}
function withAdapters(rows,ids,include){
 const {grouped}=deckGroup(rows),out=new Set();
 for(const id of ids){
    out.add(id);
    const a=grouped.get(id);
    if(include&&a?.tab==='queue')out.add(a.id)
 }
 return [...out]
}
function deckReason(){
 if(state.preview)return 'Preview is read-only. Open Offline Vault to download.';
 if(state.job.active)return 'One job is running. Pause it or wait to start another.';
 if(state.summary.blocked)return 'Another downloader is using the drive.';
 if(state.diagnosing)return 'Wait for the local speed test to finish.';
 if(state.planner.plan)return 'A schedule is active. Review it before starting another transfer.';
 return networkBlock()
}
function deckButton(label,action,id,style='',ico='',disabled=''){
 return '<button type="button" class="soft '+style+'" data-act="dl-'+action+'" data-id="'+esc(id)+'"'+(disabled?' disabled title="'+esc(disabled)+'"':'')+'>'+(ico?icon(ico,16):'')+esc(label)+'</button>'
}
function dlPick(r){
 return '<input type="checkbox" data-act="dl-pick" data-id="'+esc(r.id)+'" aria-label="Select '+esc(r.info.title+' '+r.info.variant+' '+r.info.kind)+'" '+(deck.chosen.has(r.id)?'checked':'')+'>'
}
function toneForRow(c){return checkTone(c)==='ready'?'Saved listing matches':checkCopy(c).summary}
// Security box for one row. Additions use the checks already in this view. A
// catalog title reads one local snapshot, and only after its box is opened.
function deckView(id){
 const saved=deck.views.get(id),s=stat(id);
 return saved?.key===s.state+'/'+!!s.verified?saved.view:undefined
}
async function readDeckView(id){
 if(deck.reading.has(id))return;
 deck.reading.add(id);
 const s=stat(id),key=s.state+'/'+!!s.verified;let view;
 try{view=await call('fileEvidence',{ids:[id]})}catch{view={failed:true}}
 finally{deck.reading.delete(id)}
 deck.views.set(id,{key,view});
 renderDeck()
}
function rowGlance(r){
 return r.original?securityGlance(r.x,stat(r.id),deckView(r.id),'row'):
   securityGlance(r.x,checkStat(r.c,Math.max(0,r.x.bytes-r.remaining)),checkView(r.x,r.c),'row')
}
function deckRow(r,groups,pair=false){
 const {id,x,info:m,c,issue,original,done,inJob,tab}=r;
 const queued=tab==='queue',canOrder=queued&&!original&&!state.job.active&&!pair;
 const held=tab==='later'||tab==='removed',warning=c.level==='warning';
 const why=deckReason(),current=inJob&&state.job.current===id;
 const saved=Math.max(0,x.bytes-r.remaining);
 const origin=original&&!done?[r.queued?'Saved queue':'',r.session?'Store · this window':''].filter(Boolean).join(' + '):'';
 const label=original?(held?'Saved for later':warning?'File conflict':done?c.status==='verified'?'Verified on disk':'On disk':
    inJob?current||stat(id).busy?'In progress':'In batch':issue?'Transfer stopped':!saved?'Not started':tab==='paused'?'Paused':'Ready to resume'):tab==='paused'?'Paused · '+size(Math.max(0,x.bytes-r.remaining))+' saved':held?tab==='removed'?'Removed':'Saved for later':warning?deckNotice(c):done?c.status==='verified'?c.level==='passed'?'Verified on disk':'Review source notes':'Verify locally':
    inJob?current?'In progress':'In batch':issue?.reason==='timeout'?'Connection timed out':issue?.state==='unavailable'?'Source unavailable':issue?'Transfer stopped':c.status==='partial'?'Ready to resume':toneForRow(c);
 const title=esc(m.title),variant=m.variant?'<em>'+esc(m.variant)+'</em>':'';
 const controls=held?deckButton('Restore','restore',id,'','recover',inJob?'Wait for the current batch to finish':''):
    original&&done?btn('folder','Open folder','folder','soft',id):
    done||warning?deckButton('Review','details',id,'','verify'):
    inJob?(!state.job.verify&&!original?deckButton('Pause item','pause',id,'','pause'):deckButton('In progress','details',id)):
    original?btn('review',issue?'Review retry':saved?'Resume':'Review','list','soft dlDownload',id):
    deckButton(issue?'Retry':saved?'Resume':'Download',tab==='paused'?'resume':'download',id,'dlDownload','down',why);
 const signal=inJob&&!done?'In batch':issue&&!done&&!warning?'Transfer issue':null;
 const status=original?'<span class="dlIssue">'+esc(origin||'Catalog item')+'</span>'+(warning?checkSignal(checkState(c)):''):'<button class="dlCheck" data-act="dl-details" data-id="'+esc(id)+'" title="See the checks for '+title+'">'+(signal?'<span class="dlSignal">'+signal+'</span>':checkSignal(checkState(c)))+icon('right',14)+'</button>';
 const more=deckButton('','options',id,'dlMore','dots').replace('type="button"','type="button" aria-label="More options for '+title+' '+esc(m.variant)+'"');
 const sub=pair?'Vision adapter':original?x.files.length===1?'1 file':'':m.kind;
 const grab=canOrder?'<span class="dlGrip" aria-hidden="true">⠿</span>':'';
 const item='<article class="dlItem'+(pair?' dlCompanion':'')+(current?' dlActive':'')+'" data-dl-id="'+esc(id)+'"'+(canOrder?' draggable="true"':'')+'>'+
   '<div class="dlPick">'+grab+(queued&&!original&&!inJob?dlPick(r):'')+'</div>'+deckArt(r)+
   '<div class="dlIdentity"><div><strong>'+title+'</strong>'+variant+'</div><small>' +esc(m.owner)+(sub?' · '+sub:'')+(x.files.length>1?' · '+x.files.length+' parts':'')+'</small>'+
   '<small class="dlPath">'+esc(downloadFolder(r))+'</small>'+
   (!original&&!pair&&popularityLine(c,x.role==='GitHub')?'<small class="dlPopularity">'+esc(popularityLine(c,x.role==='GitHub'))+' · repository</small>':'')+'</div>'+
   '<div class="dlBytes"><b>'+size(done?x.bytes:r.remaining)+(done?'':' left')+'</b><small>'+(done?'On disk':size(saved)+' saved')+'</small></div>'+
   '<div class="dlStatus">'+status+'<small>'+esc(label)+'</small></div>'+
   '<div class="dlControls">'+controls+(tab==='paused'&&canCancel(r)?deckButton('Cancel','cancel',id,'dlLater','close'):!held&&!done&&!warning&&!inJob?deckButton('Later','later',id,'dlLater','clock'):'')+more+'</div>'+(tab==='attention'&&issue?'<div class="dlReason">'+icon('alert',16)+'<span>'+esc(issueSummary(issue))+'</span>'+btn('openReport','File report','list','soft',issue.seq)+'</div>':'');
 const open=deck.open.has(id),box='dlBox-'+esc(id);
 const glance='<div class="dlGlance"><button type="button" class="dlWhy" data-act="dl-checks" data-id="'+esc(id)+'" aria-label="Why? View checks for '+title+' '+esc(m.variant)+'" aria-expanded="'+open+'"'+(open?' aria-controls="'+box+'"':'')+'>'+icon('verify',14)+'Why? View checks'+icon('right',13)+'</button>'+(open?'<div id="'+box+'">'+rowGlance(r)+'</div>':'')+'</div></article>';
 const companion=groups.grouped.get(id);
 return item+glance+(queued&&companion&&groups.linked.get(companion.id)===id?deckRow(companion,groups,true):'')
}
function deckTotals(rows){
 const {linked}=deckGroup(rows);
 const ordered=rows.filter(r=>!linked.has(r.id)).flatMap(r=>[r,...rows.filter(a=>linked.get(a.id)===r.id)]);
 const chosen=ordered.filter(r=>!r.original&&deck.chosen.has(r.id)&&r.tab==='queue'&&!r.inJob);
 const bytes=chosen.reduce((n,r)=>n+r.remaining,0);
 const rate=observedRate()?.rate;
 const eta=rate&&bytes?' · ~'+hoursText(bytes/Math.min(rate,state.cap||Infinity)):'';
 return {chosen,bytes,eta}
}
function renderDeck(){
 const el=$('#extraQueue');
 if(!el||!feed?.extras||page!=='down')return;
 const rows=deckRows(),groups=deckGroup(rows);
 const term=$('#query').value.trim().toLowerCase();
 if(deck.tab==='removed'&&!rows.some(r=>r.tab===deck.tab))deck.tab='queue';
 const visible=deckVisible(rows);
 const matchedIds=new Set(visible.map(r=>r.id));
 for(const [a,owner] of groups.linked){
    if(!matchedIds.has(owner)||!matchedIds.has(a))groups.linked.delete(a)
 }
 const list=visible.filter(r=>!groups.linked.has(r.id));
 const selectable=visible.filter(r=>!r.original&&!r.inJob);
 const catalogRows=visible.filter(r=>r.original&&!r.inJob);
 const all=selectable.length&&selectable.every(r=>deck.chosen.has(r.id));
 const counts={};for(const k in deckTabs)counts[k]=rows.filter(r=>r.tab===k).length;
 for(const id of deck.chosen)if(!rows.some(r=>r.id===id&&!r.original&&r.tab==='queue'&&!r.inJob))deck.chosen.delete(id);
 const {chosen,bytes,eta}=deckTotals(rows);
 const why=deckReason(),readyTab=deck.tab==='queue';
 const tabs=Object.keys(deckTabs).filter(k=>k!=='removed'||counts[k]).map(k=>
  '<button data-act="dl-tab" data-id="'+k+'" aria-pressed="'+(deck.tab===k)+'" class="dlTab '+k+'">'+deckTabs[k]+'<b>'+counts[k]+'</b></button>').join('');
 const notice=counts.attention?'<button class="dlHint" data-act="dl-tab" data-id="attention">'+icon('alert',16)+esc(counts.attention===1?rows.find(r=>r.tab==='attention').info.title+' needs attention':counts.attention+' items need attention')+(why?' ':' · Other downloads can continue ')+icon('right',14)+'</button>':'';
 // The review checks each destination separately, including shared volumes.
 const top='<div class="dlHead"><div class="dlTitle"><h2>Download queue</h2><small>Archive · '+esc(state.root)+' · '+size(state.free)+' free</small></div>'+
  '<div class="dlQuick">'+(rows.some(r=>!r.original&&r.tab!=='removed')?btn('dl-compare','Compare sources','verify','soft'):'')+btn('jobLog','History','clock','soft')+btn('network','Network','cloud','soft')+btn('tuning','Speed','drive','soft')+'</div></div>';
 const catalogTools=readyTab&&catalogRows.length?'<div class="dlExplain"><span>'+catalogRows.length+' catalog '+(catalogRows.length===1?'item':'items')+' · '+size(catalogRows.reduce((n,r)=>n+r.remaining,0))+' left. '+(selectable.length?'Review separately from additions.':'No download starts without approval.')+'</span>'+
   btn('review',term?'Review shown catalog items':'Review catalog items','list','soft',catalogRows.map(r=>r.id).join(','))+'</div>':'';
 const selector=readyTab&&selectable.length?'<div class="dlTools"><div class="dlOptions">'+
   '<label><input type="checkbox" data-act="dl-all" '+(all?'checked':'')+(selectable.length?'':'disabled')+'> Select all additions'+(term?' shown':'')+'</label>'+
   '<label title="Include only queued adapters from the same repository, model and revision"><input type="checkbox" data-act="dl-vision" '+(deck.vision?'checked':'')+'> Include vision files</label></div>'+
   '<div class="dlAction">'+(chosen.length?'<button class="dlClear" data-act="dl-clear">Clear</button>':'')+
   '<small aria-live="polite">'+(chosen.length?chosen.length+' selected · '+size(bytes)+eta:'Select one or more items')+'</small>'+
   deckButton('Download selected','selected','','primary','down',why||(!chosen.length?'Select at least one item':''))+'</div></div>':'';
 const note=why;
 const paused=(deckLayout().paused||[]).filter(id=>rows.some(r=>!r.original&&r.id===id&&r.tab==='paused'&&matchedIds.has(id)));
 const saved=visible.filter(r=>paused.includes(r.id)).reduce((n,r)=>n+Math.max(0,r.x.bytes-r.remaining),0);
 const pauseBar=deck.tab==='paused'&&paused.length?'<div class="dlPauseBar">'+icon('pause',19)+'<span><b>'+size(saved)+' saved</b><small>'+(why?esc(why):'Resume reviews the paused additions shown here. Existing files stay in place.')+'</small></span>'+
    deckButton(term?'Resume shown additions':'Resume additions','resume',paused.join(','),'primary','down',why)+'</div>':'';
 const pausedLink=readyTab&&counts.paused?'<button class="dlHint dlHeld" data-act="dl-tab" data-id="paused">'+icon('pause',16)+counts.paused+(counts.paused===1?' item paused':' items paused')+' · Review to resume '+icon('right',14)+'</button>':'';
 const resume=state.last?.kind==='fetch'&&['paused','interrupted','error','running'].includes(state.last.state)&&!state.job.active?
    state.last.ids.filter(id=>rows.some(r=>r.id===id&&r.tab==='queue'&&!r.original)):[];
 const help=note?'<div class="dlExplain">'+esc(note)+(state.mode==='offline'&&!state.preview?btn('network','Network settings','cloud','soft'):'')+'</div>':
    readyTab&&selectable.length?'<div class="dlExplain">'+icon('verify',16)+'<span>Download opens a review first. '+(state.mode==='restricted'?'Approve just the selected files. Discovery stays off.':'Nothing starts until you approve.')+'</span>'+(resume.length?deckButton('Resume batch ('+resume.length+')','resume',resume.join(','),'','down'):'')+'</div>':'';
 const empty=term?'No matches here. Clear your search or choose another tab.':readyTab&&counts.paused?'No other items waiting.':readyTab?'No downloads waiting.':'Nothing here yet.';
 const html=top+'<div class="dlTabs" role="group" aria-label="Download status">'+tabs+'</div>'+catalogTools+selector+help+pauseBar+pausedLink+
    (notice&&deck.tab!=='attention'?notice:'')+
    (deck.tab==='attention'&&counts.attention?'<div class="dlExplain">Use Later to keep a failed item out of your way. Retry always opens a review.</div>':'')+
    '<div class="dlList">'+(list.length?list.map(r=>deckRow(r,groups)).join(''):'<div class="dlEmpty">'+empty+(!term&&readyTab&&!counts.paused?btn('page','Find models','ai','soft','models'):'')+'</div>')+'</div>';
 for(const r of visible)if(r.original&&deck.open.has(r.id)&&!deckView(r.id))readDeckView(r.id);
 if(el.dlSource===html)return;
 const focus=el.contains(document.activeElement)?[document.activeElement.dataset.act,document.activeElement.dataset.id]:null;
 el.dlSource=html;el.innerHTML=html;
 if(focus)Array.from(el.querySelectorAll('[data-act]')).find(b=>b.dataset.act===focus[0]&&b.dataset.id===focus[1])?.focus({preventScroll:true})
}

function deckVisible(rows){
 const q=$('#query').value.trim().toLowerCase();
 return rows.filter(r=>r.tab===deck.tab&&(!q||[r.x.name,r.info.kind,r.info.title,r.info.variant,r.info.owner].join(' ').toLowerCase().includes(q)))
}
function deckPlan(rows,ids){
 const found=ids.map(id=>rows.find(r=>r.id===id));
 if(!ids.length||new Set(ids).size!==ids.length||found.some(r=>!r||r.original||r.done||r.inJob||checkTone(r.c)==='warning'||deskHeld(r.id)))throw Error('Selection changed. Review the queue again.');
 return found
}
// listing: a choice from Find a model, or a newer version, not in the queue yet.
function batchScreen(v,rows,option,listing=null){
 const files=v.files,amount=files.reduce((sum,f)=>sum+f.asset.size-f.saved,0);
 const blocked=files.some(f=>f.conflict||f.evidence?.stage==='blocked')||rows.some(r=>!v.checks?.[r.id]||checkTone(v.checks[r.id])==='warning');
 const why=blocked?approvalStop(v):
   (v.storage?!v.storage.enough:amount+5e9>state.free)?'Keep at least 5 GB free on each drive. Choose another folder or select fewer items.':deckReason();
 const hosts=[...new Set(files.map(f=>f.asset.url.split('/')[2]))];
 const fresh=listing?.newer,total=fresh?fresh.title:listing?(rows[0].info.title+' '+rows[0].info.variant).trim():rows.length===1?rows[0].info.title:rows.length+' items';
 const programs=rows.some(r=>r.x.role==='GitHub');
 const signals=rows.map(r=>sourceSignals(r.info,v.checks?.[r.id]||missingCheck));
 const receipt=approvalGlance(v,'batch');
 const types=rows.map((r,i)=>{
   const c=v.checks?.[r.id],info=r.info;
   const saved=files.filter(f=>f.item===r.id).reduce((n,f)=>n+f.saved,0);
   const location=v.storage&&Object.keys(v.storage.needed).length>1?files.find(f=>f.item===r.id)?.destination:'';
   const intro=signals[i].listing+'.';
   const proof=c?'<details class="dlEvidence"><summary aria-label="Security checks for '+esc(info.title+' '+info.variant)+'">'+checkSignal(checkState(c))+icon('right',16)+'</summary>'+
    '<section><div class="label">Security checks</div><b>'+esc(info.repo)+'</b><p>'+esc(intro)+' Checksum verification runs when the file is complete. Antivirus checks are optional after download.</p>'+evidenceRows(info,c)+'</section></details>':'';
   return '<div class="dlReviewItem">'+deckArt(r)+'<div><b>'+esc(info.title)+' '+esc(info.variant)+'</b><small>'+esc(info.owner)+' · '+info.kind+' · '+size(r.x.bytes)+'</small>'+
    (location?'<small class="locFile">'+esc(location)+'</small>':'')+
    (saved?'<small class="positive">'+size(saved)+' saved · '+size(Math.max(0,r.x.bytes-saved))+' left</small>':'')+
    (c?'<small>'+esc(signals[i].listing+' · '+signals[i].seen)+'</small>':'')+'</div>'+proof+'</div>'
 }).join('');
 const warning=state.last?.scan?'<p class="warning">Starting this job replaces your paused scan. Choose Not now to keep that scan.</p>':'';
 const note=v.mode==='restricted'?'Only these files and their approved file hosts can transfer. Restricted mode stays on.':v.onlySelected?'Vault will return to Restricted when this batch stops.':'Online mode will stay on.';
 const places=v.storage?batchLocations(v.storage,rows.length-(v.unsaved?.length||0)):trustRow('Save to',v.root+'\\Additions\\'+(hosts.length===1?rows[0].x.role+'\\':''));
 const parts=r=>r.info.kind==='Vision adapter'?'1 image support file':r.info.kind==='Helper file'?'1 helper file':r.x.files.length>1?'Complete set of '+r.x.files.length+' files':'1 file';
 return '<div class="inside review trustView dlReview">'+(fresh?'<div class="label">Newer version</div>':listing?modelSteps(3)+btn('mf-back','Choose another version','left','soft'):'<div class="label">Confirm download</div>')+'<h2>'+esc(total)+'</h2>'+
   '<div class="dlReceipt"><strong>'+size(amount)+'</strong><span>'+files.length+(files.length===1?' file':' files')+(v.storage?' · '+Object.keys(v.storage.needed).length+(Object.keys(v.storage.needed).length===1?' folder':' folders'):' · '+size(state.free)+' free')+'</span>'+forecastLine(amount)+'</div>'+
   (rows.some(r=>r.info.kind==='Helper file')?'<p class="warning">'+(rows.length===1?'This is':'This includes')+' a helper file, not the full model. '+helperNote+'</p>':'')+
   (fresh?fresh.facts.map(([k,t])=>trustRow(k,t)).join(''):'')+
   (listing?trustRow('Source',newerLink(topicKey(listing.kind,listing.repo)))+trustRow('Files',fresh?files.map(f=>f.asset.path.split('/').pop()).join(' + '):rows.map(parts).join(' + '))+places+
     (v.storage?.places.filter(p=>p.connected).length>1?'<p>'+btn('mf-folder','Change folder','folder','soft')+' <small>This also saves your choice in Downloads.</small></p>':''):'')+
   (fresh?.more?'<p>Another project has a newer part of this title too. Get it after this one.</p>':'')+
   receipt+'<div class="dlReviewList">'+types+'</div>'+
   '<small class="dlHelp">Expand any status to see the source, file checks and antivirus status.</small>'+
   (option?'<div class="dlChoice">'+deckButton(option.on?'Exclude vision file':'Include vision file','adapter',option.id,'','weights')+'</div>':'')+
   (listing?'':trustRow('From',hosts.join(', '))+places)+
   '<p>'+note+' Checksums verify file integrity. Vault never runs downloads. Defender scans require separate approval. Retrying a transfer can use extra data.</p>'+
   (programs?'<p class="warning">Includes software. A checksum cannot tell you whether code is safe. Check the uploader before proceeding.</p>':'')+
   (v.mode==='online'?deckButton(v.onlySelected?'Keep Online afterward':'Return to Restricted afterward','policy',v.onlySelected?'stay':'return'):'')+
   '<details class="dlTechnical"><summary>Sources, locations and checksums</summary><div class="trustList">'+files.map((f,i)=>fileProof(f,i,false,false)).join('')+'</div></details>'+
   warning+(why?'<p class="warning">'+esc(why)+'</p>':'')+
   '<div class="actions spaced">'+(!why?btn('approveTransfer','Approve download','down','primary'):'')+(listing?btn('mf-later','Save for later','clock','soft'):'')+btn('close','Not now')+'</div>'+(listing?'<small>Nothing downloads until you approve. Save for later only keeps this choice in Downloads.</small>':'')+'</div>'
}
let batchRequest=null;
async function reviewBatch(ids,option=null,once=true){
 const reason=deckReason();
 if(reason)throw Error(reason);
 const ticket=++deck.review;
 pendingDownload=null;
 const rows=deckPlan(deckRows(),ids);
 const fields={ids,onlySelected:state.mode==='restricted'||once};
 const v=await call('reviewDownload',fields);
 if(ticket!==deck.review)return;
 if(v.ids.join(',')!==ids.join(',')||v.mode!==state.mode||v.onlySelected!==fields.onlySelected)throw Error('Settings changed. Reopen the download.');
 const content=batchScreen(v,rows,option);
 if(content.includes('data-act="approveTransfer"'))pendingDownload={fields,token:v.token};
 batchRequest={ids,option,once:fields.onlySelected,storage:v.storage};
 show(content)
}
async function loadDownloads(){
 const number=++deck.generation;
 try{
    const incoming=await data('/api/discover');
    if(number!==deck.generation||page!=='down')return;
    feed=incoming;
    const target=deck.target;
    deck.target='';
    if(target)deck.tab=deckRows().find(r=>r.id===target)?.tab||'queue';
    renderDeck();
    if(target){
      const row=$$('.dlItem').find(el=>el.dataset.dlId===target);
      row?.scrollIntoView({block:'center'});
      row?.querySelector('.dlControls button')?.focus({preventScroll:true})
    }
    syncDownloadShelf(incoming);
    if(!state.job.active&&state.job.error)drawActivity();
    const info=$('#dlOriginalState');
    if(info){
      const held=items.filter(x=>!ready(x.id)&&deskHeld(x.id));
      info.textContent=held.length?' · '+held.length+' set aside':''
    }
 }catch(err){
    if(number===deck.generation&&$('#extraQueue'))$('#extraQueue').innerHTML='<p class="warning">'+esc(err.message)+'</p>'+deckButton('Reload queue','reload','','','recover')
 }
}
async function editDeck(op,id,before=''){
 if(deck.edit)return;
 deck.edit=true;
 try{
   const layout=await call('queueEdit',{op,id,before,revision:deckLayout().revision,seq:state.job.seq});
   feed.layout=layout;
   if(typeof syncDownloadShelf==='function')syncDownloadShelf(feed);
   if(op==='pause'){toast('Pausing this item. Other approved downloads can continue.');await refresh()}
   if(op!=='move')deck.chosen.delete(id);
   if($('#modal').open)$('#modal').close();
   if(op==='restore'){
      deck.tab='queue';
      const restored=deckRows().find(row=>row.id===id);
      if(restored)deck.tab=restored.tab;
      toast(restored?'Restored to '+deckTabs[deck.tab]+'.':'Restored to Original archive.')
   }
   if(op==='later'||op==='hide')toast(op==='later'?'Saved in Later. Existing files are kept.':'Removed from the queue. Restore it from Removed.');
   renderDeck();
   if(page==='down'&&by[id])downloads()
 }catch(error){await loadDownloads();throw error}
 finally{deck.edit=false}
}
// An unfinished download can be given up. A file conflict needs a review first.
function canCancel(r){
 return !r.done&&!r.inJob&&r.c.status!=='conflict'&&(r.stored>0||r.tab==='paused'||r.original&&!!r.issue)
}
// Cancelling deletes what was saved, so the question names the exact amount.
let cancelRequest=null;
async function askCancel(r){
 cancelRequest=null;
 const {files}=await call('fileEvidence',{ids:[r.id]});
 const saved=files.filter(f=>f.saved>0),done=files.filter(f=>f.complete);
 const sum=list=>list.reduce((n,f)=>n+f.saved,0),bytes=sum(saved);
 cancelRequest={id:r.id,original:r.original,bytes,finished:done.length};
 if(!bytes&&!done.length)return cancelDownload();
 show('<div class="inside review"><div class="label">Downloads</div><h2>Cancel this download?</h2>'+
  '<p><b>'+esc((r.info.title+' '+r.info.variant).trim())+'</b></p>'+
  '<p>This deletes the '+size(bytes)+' saved so far and takes it off your list. If you want it later, it starts from the beginning.</p>'+
  (saved.length>1?'<div class="summary">'+saved.map(f=>'<div class="line">'+esc(f.asset.path.split('/').pop())+'<small>'+size(f.saved)+(f.complete?' · finished':'')+'</small></div>').join('')+'</div>':'')+
  (done.length?'<label class="readerOption"><input type="checkbox" id="cancelFinished"><span>Also delete '+(done.length===1?'the finished file':'the '+done.length+' finished files')+', '+size(sum(done))+'.</span></label>':'')+
  '<p id="cancelProblem" class="warning canCopy" role="alert" hidden></p>'+
  '<div class="actions spaced">'+deckButton('Yes, delete it','cancel-now',r.id,'primary','close')+btn('close','No, keep it')+'</div></div>');
 const tick=$('#cancelFinished'),yes=$('#modal [data-act="dl-cancel-now"]');
 if(tick){yes.disabled=true;tick.onchange=()=>{yes.disabled=!tick.checked}}
}
async function cancelDownload(button){
 const request=cancelRequest;
 if(!request)throw Error('Open this download again.');
 const {id,original,bytes,finished}=request;
 let result;
 if(button)button.disabled=true;
 try{result=await call('cancelDownload',{id,bytes,finished,approved:true})}
 catch(error){
   const problem=$('#cancelProblem');
   if(!button||!problem)throw error;
   problem.textContent=error.message;problem.hidden=false;button.disabled=false;
   return
 }
 cancelRequest=null;
 // Nothing here may offer to continue it again.
 if(picked.delete(id))save('pick',[...picked]);
 if(storeView.chosen.delete(id))storeView.revision++;
 const last=load('lastQueue',[]);
 if(last.includes(id))save('lastQueue',last.filter(k=>k!==id));
 deck.chosen.delete(id);
 feed.layout=result.layout;
 if($('#modal').open)$('#modal').close();
 await refresh();
 await loadDownloads();
 if(page==='down'){
   if(!deckRows().some(r=>r.tab===deck.tab))deck.tab='queue';
   nav();downloads()
 }
 toast((finished||bytes?'Download cancelled. '+size(bytes)+' deleted.':'Download cancelled. Nothing was saved yet.')+(original?'':' Restore it from Removed if you change your mind.'))
}
function deckOptions(r){
 const {id,info:m,tab,inJob,original,issue,c}=r,cancel=canCancel(r);
 const up=!original&&tab==='queue'&&!state.job.active&&!deckGroup(deckRows()).linked.has(id);
 const held=tab==='later'||tab==='removed';
 const action=(text,op,ico='')=>deckButton(text,op,id,'',ico);
 show('<div class="inside review sourceReview"><div class="label">'+esc(m.kind)+'</div><h2>'+esc(m.title+' '+m.variant)+'</h2>'+
  '<p>'+esc(m.owner)+' · '+size(r.x.bytes)+'</p>'+
  (issue?'<p>'+esc(issueSummary(issue))+'</p>':'')+
  '<div class="dlMenu">'+action('Review details','details','list')+
  (issue?btn('openReport','File report','list','soft',issue.seq):'')+
  (original?btn('inspectLocal','Check original source','verify','soft',id):'')+
  (original&&!inJob&&!r.done&&r.queued?action('Remove saved selection','unpick','close'):'')+
  (original&&!inJob&&!r.done&&r.session?action('Remove from Store selection','undraft','close'):'')+
  (up?action('Move to top','first','up')+action('Move down','lower','down'):'')+
  (held&&!inJob?action('Restore to queue','restore','recover'):'')+
  (!held&&!r.done&&!inJob?action('Download later','later','clock'):'')+
  (cancel?action('Cancel download','cancel','close'):!original&&!held&&!inJob&&!r.done?action('Remove from queue','hide','close'):'')+
  (r.done?btn('folder','Open folder','folder','soft',id):'')+
  btn('close','Close')+'</div><p>'+(inJob&&state.job.active?'To cancel this download, pause it first.':
   cancel&&r.stored?'Cancel download asks first, then deletes the '+size(r.stored)+' saved so far. The other choices keep it.':
   'Moving or removing a queue entry keeps its saved files. Originals stay on the archive checklist.')+'</p></div>')
}
function deckReorder(rows,id,action,target){
 const {linked}=deckGroup(rows);
 const order=rows.filter(r=>r.tab==='queue'&&!r.original&&!linked.has(r.id));
 const n=order.findIndex(r=>r.id===id);
 if(n<0||state.job.active)return;
 if(action==='first'&&n===0||action==='lower'&&n===order.length-1)return toast('Already at that position.');
 const before=action==='first'?order[0].id:action==='lower'?order[n+2]?.id||'':target;
 if(before===id)return;
 return editDeck('move',id,before)
}
async function downloadAction(key,id,button){
 if(batchRequest?.pick&&['policy','adapter'].includes(key))return choiceOption(key,id);
 if(key==='reload')return loadDownloads();
 const rows=deckRows(),r=rows.find(v=>v.id===id);
 const selectable=()=>deckVisible(rows).filter(v=>!v.original&&v.tab==='queue'&&!v.inJob).map(v=>v.id);
 switch(key){
 case 'reload':return;
 case 'compare':return compareSources(rows,deck.chosen);
 case 'tab':deck.tab=id;$('#query').value='';if(typeof findReset==='function')findReset();break;
 case 'vision':{
    deck.vision=button.checked;
    if(deck.vision)deck.chosen=new Set(withAdapters(rows,[...deck.chosen],true));
    else for(const row of rows)if(row.info.kind==='Vision adapter')deck.chosen.delete(row.id);
    break
 }
 case 'pick':case 'all':{
    const keys=key==='all'?selectable():[id];
    const linked=withAdapters(rows,keys,deck.vision);
    const shared=adapterMap(rows);
    for(const k of linked){
       if(button.checked)deck.chosen.add(k);
       else if(keys.includes(k)||![...shared].some(([mid,adapter])=>adapter.id===k&&!keys.includes(mid)&&deck.chosen.has(mid)))deck.chosen.delete(k)
    }
    break
 }
 case 'clear':deck.chosen.clear();break;
 case 'unpick':case 'undraft':
    if(!r?.original||r.inJob||r.done)return;
    if(key==='unpick'){picked.delete(id);save('pick',[...picked])}
    else{storeView.chosen.delete(id);storeView.revision++}
    $('#modal').close();nav();downloads();return;
 case 'details':return r.original?detail(id):reviewAddition(r.x);
 case 'options':return deckOptions(r);
 case 'cancel':return askCancel(r);
 case 'cancel-now':return cancelDownload(button);
 case 'checks':
    // Viewing only. A catalog title is read again each time its box opens.
    if(!r)return;
    if(!deck.open.delete(id)){deck.open.add(id);deck.views.delete(id)}
    break;
 case 'download':{
    if(r.original)return confirmQueue([id]);
    const more=withAdapters(rows,[id],true);
    return reviewBatch(deck.vision?more:[id],more.length>1?{id,on:deck.vision}:null)
 }
 case 'adapter':{
    const on=!batchRequest.option.on;
    return reviewBatch(withAdapters(rows,[id],on),{id,on},batchRequest.once)
 }
 case 'policy':return reviewBatch(batchRequest.ids,batchRequest.option,id==='return');
 case 'resume':return reviewBatch(id.split(','));
 case 'selected':return reviewBatch(deckTotals(rows).chosen.map(r=>r.id));
 case 'first':case 'lower':return deckReorder(rows,id,key);
 case 'pause':case 'later':case 'restore':case 'hide':return editDeck(key,id);
 }
 renderDeck()
}
function deckEvents(){
 const host=$('#downloads');
 host.addEventListener('dragstart',e=>{
   const row=e.target.closest('[data-dl-id][draggable="true"]');
   if(!row||!e.dataTransfer)return;
   deck.drag=row.dataset.dlId;e.dataTransfer.effectAllowed='move';
   e.dataTransfer.setData('text/plain',deck.drag)
 });
 host.addEventListener('dragover',e=>{
   if(!deck.drag)return;
   e.preventDefault();
   const row=e.target.closest('[data-dl-id]');
   for(const el of $$('.dlOver'))el.classList.remove('dlOver');
   if(row&&row.dataset.dlId!==deck.drag)row.classList.add('dlOver')
 });
 const end=()=>{deck.drag='';for(const el of $$('.dlOver'))el.classList.remove('dlOver')};
 host.addEventListener('dragend',end);
 host.addEventListener('drop',async e=>{
    if(!deck.drag)return;
    e.preventDefault();
    const id=deck.drag,row=e.target.closest('[data-dl-id]');end();
    if(!row||row.dataset.dlId===id)return;
    const rect=row.getBoundingClientRect(),all=deckRows(),{linked}=deckGroup(all);
    const rows=all.filter(r=>!r.original&&r.tab==='queue'&&!linked.has(r.id));
    const n=rows.findIndex(r=>r.id===(linked.get(row.dataset.dlId)||row.dataset.dlId));
    if(n<0)return;
    const target=e.clientY>rect.top+rect.height/2?rows[n+1]?.id||'':rows[n].id;
    try{await deckReorder(rows,id,'drop',target)}catch(error){toast(error.message)}
 })
}
function downloadShell(selected){
 const open=$('#catalogFold')?.open??false,s=state.summary;
 const first=state.last?.scan&&!state.job.active?lastJobNotice(state.last):'';
 return '<div class="dlBoard" id="extraQueue"><div class="dlEmpty">Reading saved queue…</div></div>'+planned()+first+
 '<details class="dlFold" id="catalogFold" '+(open?'open':'')+'><summary>Original archive'+(selected?' · '+selected+' selected':'')+'<small>'+s.present+' of 325 files on disk · '+size(Math.max(0,state.size-s.saved))+' left<span id="dlOriginalState"></span></small></summary>'+originalPlan()
}
function downloadTools(){
 return '<details class="dlFold" id="transferFold" '+($('#transferFold')?.open?'open':'')+'><summary>Transfer settings &amp; reports<small>Speed, history and preferences</small></summary>'+transferSettings()+queueTools()+'<div id="lastReport"></div></details>'
}
function currentSaved(x,j,stored){
 const n=x.files.findIndex(f=>f.path===j.file);
 if(n<0||!Number.isFinite(j.checked))return stored;
 return Math.max(stored,x.files.slice(0,n).reduce((sum,f)=>sum+f.size,0)+j.checked)
}
function activeBytesLeft(j){
 if(!j.active||j.verify||!j.current?.startsWith('extra-')||!feed?.extras)return 0;
 const idx=j.ids.indexOf(j.current);
 if(idx<0)return 0;
 let total=0;
 for(const id of j.ids.slice(idx)){
    if(deskHeld(id)||j.deferred?.includes(id))continue;
    const x=feed.extras.find(it=>it.id===id);
    if(!x)return 0;
    let saved=feed.stored?.[id]||0;
    if(id===j.current)saved=currentSaved(x,j,saved);
    total+=Math.max(0,x.bytes-saved)
 }
 return total
}
