'use strict';
// The 325-file inventory stays immutable. Only complete local additions
// participate in library browsing. No external requests or downloads here.
const shelfData={entries:[],cards:[],newer:[],saved:new Set(),layout:{},issues:{},loaded:false,error:false,request:0};
const shelfFilters=[['all','All items','home'],['ai','AI','ai'],['github','GitHub','software'],['wiki','Wiki & books','read'],['software','Software','folder'],['added','Outside catalog','plus']];
const hubTabs=[['ai','My models','ai'],['models','Find a model','down'],['compareAI','Compare models','list'],['localAI','Local AI','software'],['media','Creative studio','weights'],['study','Ask my library','search'],['weights','Original weights','folder']];
const manageTabs=[['health','Archive health','verify'],['readiness','Offline readiness','ok'],['history','Activity','clock']];
const settingsTabs=[['storage','Storage','drive'],['machines','Computers','software'],['network','Network settings','cloud'],['releases','App updates','down'],['updates','Newer versions','up']];
const copyTabs=[['backup','Backups','drive'],['restore','Restore files','list'],['recovery','Recovery','recover']];

// The complete catalog stays available for recovery. Use file-level records for
// totals, and card counts for titles (a model and its projector share a card).
function personalSummary(summary=state.summary){
 const counts=summary.library||{
   bytes:summary.saved,verified:summary.verified,unchecked:summary.present-summary.verified,
   partial:summary.partial,conflicts:summary.conflict
 };
 const p={titles:items.filter(x=>ready(x.id)).length+shelfData.cards.length,
    loaded:shelfData.loaded,error:shelfData.error};
 const fields=['verified','unchecked','partial','conflicts','offline','missing','bytes'];
 for(const key of fields)p[key]=counts[key]||0;
 for(const row of shelfData.entries){
    if(row.library){
       for(const key of fields)p[key]+=row.library[key]||0;
    }else{
       const {item,check}=row,n=item.files.length;
       if(['verified','on disk'].includes(check.status)){
          p.bytes+=item.bytes;
          p[check.status==='verified'?'verified':'unchecked']+=n
       }else if(check.status==='disconnected')p.offline+=n;
       else if(check.status==='partial')p.partial++;
       else if(check.status==='conflict')p.conflicts++;
    }
 }
 return p
}
function savedBanner(hero){
 const p=personalSummary(),key=JSON.stringify(p);
 if(hero.dataset.rendered===key)return;
 hero.dataset.rendered=key;
 const count=(n,name)=>n+' '+name+(n===1?'':'s');
 const concerns=p.missing+p.conflicts+p.offline;
 const status=p.error?'Totals may be incomplete':!p.loaded?'Reading added files…':
    concerns?count(concerns,'file')+' to review':p.partial?count(p.partial,'partial file'):
    p.unchecked?count(p.unchecked,'file')+' to check':'';
 const facts=[count(p.titles,'saved title'),size(p.bytes)+' stored',...(p.loaded?[count(p.verified,'file')+' verified']:[])];
 // The page heading already says My library to screen readers.
 hero.innerHTML='<p class="sceneTitle" aria-hidden="true">My library</p><p class="sceneFacts">'+facts.map(t=>'<span>'+t+'</span>').join('<i aria-hidden="true">/</i>')+'</p>'+
   '<div class="actions">'+btn('page','Download & Store','down','','store')+
   (status?btn('page',status,concerns||p.error?'alert':'verify','attention','health'):'')+'</div>'
}
function workspaceTabs(k){
 return [hubTabs,manageTabs,settingsTabs,copyTabs].find(group=>group.some(([id])=>id===k))
}
function vaultNavigation(){
 const active=workspaceTabs(page)?.[0][0]||page;
 const rows=(data)=>data.map(([id,label,ico,n])=>
  '<button class="nav '+(active===id?'active':'')+'" data-act="page" data-id="'+id+'"'+(active===id?' aria-current="page"':'')+'>'+icon(ico,23)+esc(label)+(n?'<small'+(id==='storage'?' class="navNew" title="Newer versions found"':'')+'>'+n+'</small>':'')+'</button>').join('');
 const pending=shelfQueueRows().filter(r=>r.tab==='queue').length;
 return rows([['home','My library','weights'],['store','Download & Store','store'],['fav','Favorites','fav'],
   ['down','Downloads','down',state.job.active||legacy()?'<i class="live"></i>':pending],['dashboard','Dashboard','home']])+'<hr>'+
   rows([['ai','AI Hub','nodes'],['read','Knowledge & books','read'],['github','GitHub','code'],['software','Software','cube']])+'<hr>'+
   rows([['backup','Backup & recovery','undo'],['health','Security & health','verify'],['storage','Settings','gear',newerSaved().length]])
}
function workspaceBar(){
 const host=$('#workspace');
 if(!host)return;
 const filters=page==='home'&&library.group<0;
 const tabs=filters?shelfFilters:workspaceTabs(page);
 const label=filters?'Filter library':tabs===hubTabs?'AI Hub':tabs===settingsTabs?'Settings':'Sections';
 let content='';
 if(tabs)content='<div role="group" aria-label="'+label+'" class="hubBar">'+tabs.map(([id,name])=>{
    const fresh=id==='updates'?newerSaved().length:0;
    // Network settings open in a window of their own, so that tab is never the current one.
    if(id==='network')return '<button type="button" data-act="network" aria-haspopup="dialog">'+name+'</button>';
    const on=filters?(library.facet||'all')===id:page===id;
    return '<button type="button" data-act="'+(filters?'facet':'page')+'" data-id="'+id+'" aria-pressed="'+on+'">'+name+(fresh?'<small class="navNew">'+fresh+'</small>':'')+'</button>'
 }).join('')+'</div>'+(page==='ai'?btn('store-picks','Suggestions','','pickLink'):'');
 if(shelfData.error&&['dashboard','home','ai','software','fav','health'].includes(page))
    content+='<div class="notice">Saved additions could not be refreshed. '+btn('refreshShelf','Try again','recover','soft')+'</div>';
 host.hidden=!content;
 if(host.dataset.view!==content){host.innerHTML=content;host.dataset.view=content}
}
function shelfFacet(x){
 const category=library.facet||'all';
 if(page!=='home'||category==='all')return true;
 if(category==='added')return !!x.added;
 if(category==='ai')return isModel(x);
 if(category==='wiki')return x.type==='read';
 if(category==='github')return x.added?x.role==='GitHub':x.type==='software'&&x.files.some(f=>/^https:\/\/github\.com\//i.test(f.url));
 return x.type===category
}
function shelfModel(x){
 const m=additionInfo(x);
 m.title=m.title.replace(/^hermes (\d+) (\d+) (\d+)b$/i,'Hermes $1.$2 $3B').replace(/^gemma\b/i,'Gemma').replace(/^granite\b/i,'Granite');
 const family=coverFamilies.findIndex(([name])=>m.title.toLowerCase().startsWith(name.toLowerCase()));
 return {...m,index:family,family:family<0?'Other model':coverFamilies[family][0]}
}
function shelfCards(entries){
 const present=entries.filter(r=>['verified','on disk'].includes(r.check.status));
 const rows=present.map(({item,check,updated})=>({id:item.id,x:item,c:check,updated,info:shelfModel(item)}));
 const paired=adapterMap(rows),attached=new Set([...paired.values()].map(a=>a.id));
 return rows.filter(row=>!attached.has(row.id)).map(({id,x,c,info:m,updated})=>{
    const type=x.role==='Models'?'ai':'software',vision=paired.get(id)?.x;
    const name=type==='ai'?(m.kind==='Vision adapter'?'Vision · ':m.kind==='Helper file'?'Helper · ':'')+m.title:m.repo.split('/').pop();
    const terms=[x.name,m.repo,name,m.kind,m.variant,type==='ai'?'gguf':'github',vision?.name,...x.files.map(f=>f.path)].join(' ').toLowerCase();
    return {...x,added:true,type,info:m,name,terms,check:c,vision,updated}
 })
}
async function refreshShelf(){
 const ticket=++shelfData.request;
 try{
   const snapshot=await data('/api/library');
   if(ticket!==shelfData.request)return;
   const cards=shelfCards(snapshot.rows);
   for(const item of shelfData.cards){
     const match=cards.find(c=>c.id===item.id);
     if(!match||item.check.level!==match.check.level||item.check.status!==match.check.status||item.vision?.id!==match.vision?.id)
       cardPool.delete(item.id)
   }
   Object.assign(shelfData,{loaded:true,error:false,cards,entries:snapshot.rows,layout:snapshot.layout,issues:snapshot.issues,newer:snapshot.newer||[]})
 }catch(err){
   if(ticket!==shelfData.request)return;
   shelfData.error=true
 }
 workspaceBar();nav();if(finderTerm())drawFinder();
 drawNewerShelf();
 if(page==='dashboard')$('#panel').innerHTML=dashboard();
 if(page==='storage'&&$('#savedTopics'))$('#savedTopics').outerHTML=savedTopics();
 if(page==='machines'&&$('#pcResults'))$('#pcResults').innerHTML=pcTable(computerList());
 if(page==='health'&&$('#securityOverview')){
    $('#securityOverview').innerHTML=securityOverview();
    refreshPersonalHealth()
 }
 if(page==='home')feature();
 if(!$('#browse').hidden){
    if($('#familyPicker')){
       const picker=$('#familyPicker');
       const template=document.createElement('template');
       template.innerHTML=familyPicker();
       if(template.content.firstElementChild){
          picker.replaceChildren(...template.content.firstElementChild.childNodes);
          picker.value=library.family
       }
    }
    results()
 }
}
function starAddition(id){
 return ic('additionStar','fav',shelfData.saved.has(id)?'Remove from favorites':'Save to favorites',id,'bookmark'+(shelfData.saved.has(id)?' saved':''))
}
function toggleAddition(id){
 if(!shelfData.cards.some(x=>x.id===id))return;
 if(shelfData.saved.has(id))shelfData.saved.delete(id);else shelfData.saved.add(id);
 save('additionStars',[...shelfData.saved]);
 const record=cardPool.get(id);
 if(record){record.node.querySelector('.bookmark').outerHTML=starAddition(id);record.saved=shelfData.saved.has(id)}
 nav();if(page==='fav')results()
}
function additionCard(x){
 const m=x.info,model=x.type==='ai',label=model?m.kind==='Vision adapter'||m.kind==='Helper file'?m.kind:m.owner+(x.vision?' · vision':''):'GitHub · '+m.owner;
 const badge=x.check.level==='warning'?'Review required':x.check.status==='verified'?'Hash matched':'On disk';
 const own=builtPicture(x),artwork=own?photo(own):model&&m.index>=0?'<span class="'+sceneClass(m.index)+'"></span>':deckArt({info:m});
 return '<article class="card externalCard"><button data-act="shelfReview" data-id="'+esc(x.id)+'" class="item" title="'+esc(x.name+' '+m.variant)+'"><div class="cover externalCover">'+artwork+
    '<span class="familyName">'+esc(model?m.index>=0?m.family:m.title.split(' ')[0]:'GitHub')+'</span></div><div class="info">'+
    '<div class="captionLine"><span class="eyebrow">'+esc(label)+'</span>'+(m.variant?'<span class="weightTag">'+esc(m.variant)+'</span>':'')+'</div>'+
    '<strong>'+esc(x.name)+'</strong><div class="meta"><span class="badge '+(x.check.level==='warning'?'conflict':'ready')+'"><i class="live"></i>'+badge+'</span><span>'+size(x.bytes)+'</span></div></div></button>'+starAddition(x.id)+'</article>'
}
async function shelfReview(id){
 const next=await data('/api/discover');
 const x=next.extras.find(v=>v.id===id);
 if(!x)throw Error('This listing changed. Reopen the library.');
 feed=next;
 await reviewAddition(x);
 if(libraryItem(id)?.id===id)rememberItem(id)
}
function securityOverview(){
 if(!shelfData.loaded)return '';
 const entries=shelfData.entries;
 if(!entries.length)return '<p class="section">No files from outside the catalog have been added. For saved catalog files, open File security on a title.</p>';
 const found=entries.map(r=>checkState(r.check)),counts={};
 for(const key of checkOrder)if(found.includes(key))counts[key]=found.filter(k=>k===key).length;
 return '<details class="section securityView"><summary>Checks outside the catalog · '+entries.length+' entries</summary>'+
  '<p>Red statuses stop a download. Amber statuses are advice. Drive offline is a storage problem, not a security finding. Integrity passed means the saved model files matched. Open an item, then choose File security to check each file.</p>'+
  '<p>File types checked · '+entries.flatMap(e=>e.check.security||[]).filter(r=>r?.checked).length+' files'+(onLinux?'':' &nbsp; / &nbsp; Defender results · '+entries.flatMap(e=>e.check.security||[]).filter(r=>r?.scanned).length+' files')+'</p>'+
  '<div class="securityBadges">'+Object.entries(counts).map(([k,n])=>'<span>'+checkSignal(k)+'<b>'+n+'</b></span>').join('')+'</div>'+
  entries.slice().sort((a,b)=>checkOrder.indexOf(checkState(a.check))-checkOrder.indexOf(checkState(b.check))).map(({item:x,check:c})=>
    '<button class="evidenceLine" data-act="shelfReview" data-id="'+esc(x.id)+'"><span>'+esc(x.name.split(' / ').pop())+'</span>'+checkSignal(checkState(c))+icon('right',15)+'</button>').join('')+'</details>'
}
function attachedVision(id){
 const attached=shelfData.cards.find(x=>x.id===id)?.vision;
 return attached?'<div class="visionLink">'+btn('shelfReview','View vision file · '+size(attached.bytes),'weights','soft',attached.id)+'</div>':''
}
// Capability labels describe saved artifacts, never authorize loading a model.
function aiPurposes(x){
 const list=new Set();
 if(!x.added){
    if(['q38','q9b','q4b','q8b','llama3b','tiny','qwen4','q38-8bit','qwen4-8bit'].includes(x.id))list.add('Chat');
    if(['oss20','oss120','glm47'].includes(x.id))list.add('Reasoning');
    if(['coder','devstral','next'].includes(x.id))list.add('Coding');
    if(['ocr','gem26','gem12','gem31','gem26-8bit','mistral119'].includes(x.id))list.add('Vision');
    if(['bge','embed'].includes(x.id))list.add('Embeddings');
    if(['turbo','base-en','whisper-v3','piper','kokoro'].includes(x.id))list.add('Audio');
    if(['sdxl','zimage','flux','wan'].includes(x.id))list.add('Image & video');
    if(x.id==='translate')list.add('Translation')
 }else{
    if(x.vision||x.info.kind==='Vision adapter')list.add('Vision');
    if(/coder|devstral|codegemma/i.test(x.name))list.add('Coding');
    else if(/embed|bge-m3/i.test(x.name))list.add('Embeddings');
    else if(/^(qwen|gemma|granite|hermes|lfm|llama|mistral)/i.test(x.name)&&x.info.kind==='Model')list.add('Chat')
 }
 if(x.files.some(f=>/(?:mmproj|projector)/i.test(f.path)))list.add('Vision');
 if(!list.size)list.add('Other');
 return [...list]
}
function aiUses(){
 if(page!=='ai')return '';
 const purposes=['Chat','Coding','Reasoning','Vision','Image & video','Audio','Embeddings','Translation','Other'];
 return '<select id="aiPurpose" aria-label="Filter by use"><option value="">All uses</option>'+purposes.map(t=>'<option'+(library.purpose===t?' selected':'')+'>'+esc(t)+'</option>').join('')+'</select>'
}
function memoryAdditions(){
 if(typeof shelfData==='undefined')return [];
 return shelfData.cards.filter(x=>x.type==='ai'&&x.check.level!=='warning'&&x.info.kind==='Model')
    .map(x=>({...x,name:x.name+(x.info.variant?' · '+x.info.variant:''),bytes:x.bytes+(x.vision?.bytes||0)}))
}
function memorySummary(id){
 const model=memoryAdditions().find(it=>it.id===id);
 if(!model)return '';
 const profiles=computerList();
 return '<details class="decisionHelp"><summary>Compare memory estimates</summary><p>'+size(model.bytes)+' of saved model data'+(model.vision?' including the vision file':'')+'. Actual use also depends on the runtime and context length.</p>'+
    profiles.map(pc=>trustRow(pc.name+' · '+(pc.gb-pc.reserve)+' GB budget',...memoryBand(model.bytes,pc))).join('')+
    btn('goto','Compare all models','drive','soft','machines')+'</details>'
}

function shelfQueueRows(){
 const entries=shelfData.entries;
 return deckRows({layout:shelfData.layout,issues:shelfData.issues,extras:entries.map(t=>t.item),
    checks:Object.fromEntries(entries.map(t=>[t.item.id,t.check])),stored:Object.fromEntries(entries.map(t=>[t.item.id,t.stored]))})
}
function syncDownloadShelf(next){
 if(!next?.checks)return;
 ++shelfData.request;
 shelfData.entries=next.extras.map(item=>({item,check:next.checks[item.id]||missingCheck,stored:next.stored?.[item.id]||0}));
 Object.assign(shelfData,{layout:next.layout,issues:next.issues||{},loaded:true,error:false,newer:(next.newer||[]).filter(x=>x.state==='newer')});
 nav();if(finderTerm())drawFinder()
}
// Read markers never grant download approval or clear the underlying issue.
// The bell and Downloads remain available even when interruptions are muted.
const defaultAlerts={finished:true,issues:true,banner:false,flash:false,sound:false,quiet:false,start:1320,end:480,until:0};
const alertPrefs=()=>({...defaultAlerts,...catalog.ui?.notificationSettings});
const regularAlerts=()=>!state.preview&&!state.temporary;
function alertMode(p,at=new Date()){
 const minute=at.getHours()*60+at.getMinutes();
 const snoozed=p.until*1000>at.getTime();
 const quiet=p.quiet&&(p.start<p.end?minute>=p.start&&minute<p.end:minute>=p.start||minute<p.end);
 return {snoozed,quiet,muted:snoozed||quiet||(!p.finished&&!p.issues)}
}
function allowJobAlert(job,at=new Date()){
 const p=alertPrefs();
 return regularAlerts()&&!alertMode(p,at).muted&&(job.error?p.issues:p.finished)
}
const timeValue=n=>String(Math.floor(n/60)).padStart(2,'0')+':'+String(n%60).padStart(2,'0');
function notificationSummary(p,at=new Date()){
 const mode=alertMode(p,at);
 if(!regularAlerts())return 'Preview · Bell only';
 if(mode.snoozed){
   const until=new Date(p.until*1000);
   return 'Snoozed until '+(until.toDateString()===at.toDateString()?'':'tomorrow ')+until.toLocaleTimeString([],{hour:'numeric',minute:'2-digit'})
 }
 if(mode.quiet)return 'Quiet hours until '+timeValue(p.end);
 if(mode.muted)return 'Bell only';
 if(!catalog.desktop)return 'Browser · In-app alerts';
 return (p.banner||p.flash||p.sound)?'In-app and '+(onLinux?'system':'Windows')+' alerts':'In-app alerts only'
}
function notificationStrip(){
 const p=alertPrefs(),{snoozed}=alertMode(p);
 return '<div class="alertStrip"><div class="alertTop"><strong id="alertState">'+esc(notificationSummary(p))+'</strong>'+
   (regularAlerts()?btn('alertOptions','Settings','tune','soft'):'')+'</div>'+
   (!regularAlerts()?'<small>Use the regular app to change alerts.</small>':
    snoozed?'<div class="alertQuick">'+btn('snooze','End snooze','bell','soft','0')+'<small>Quiet hours still apply.</small></div>':
    '<div class="alertQuick"><small>Snooze</small>'+[[15,'15 min'],[60,'1 hour'],[240,'4 hours']].map(([n,t])=>btn('snooze',t,'','soft',n)).join('')+'</div>')+'</div>'
}
function refreshAlertClock(){
 const p=alertPrefs(),mode=alertMode(p),label=notificationSummary(p);
 const bell=$('#notifications');if(bell){
   bell.title='Notifications · '+label;
   bell.classList.toggle('mutedBell',mode.muted&&regularAlerts())
 }
 const strip=$('#modal[open] .alertStrip');
 if(strip&&$('#alertState').textContent!==label)strip.outerHTML=notificationStrip()
}
function alertOptions(){
 if(!regularAlerts())return;
 const p=alertPrefs();
 const row=(key,label,hint='')=>'<label class="alertOption"><span>'+esc(label)+(hint?'<small>'+esc(hint)+'</small>':'')+'</span>'+
   '<input type="checkbox" role="switch" id="alert-'+key+'" '+(p[key]?'checked':'')+'></label>';
 const time=(key,label)=>'<label>'+label+'<input type="time" required step="60" id="alert-'+key+'" value="'+timeValue(p[key])+'"></label>';
 show('<div class="inside review alertEditor"><div class="label">Notifications</div><h2>Alert settings</h2>'+
   '<p>Choose which downloads and file checks can interrupt you. The bell keeps your updates even when alerts are off.</p>'+
   '<div class="alertGroup">'+row('finished','Finished successfully')+row('issues','Needs attention')+'</div>'+
   '<div class="alertGroup">'+row('quiet','Quiet hours','Every day, using this PC’s clock.')+
   '<div id="quietRange"><div class="alertHours">'+time('start','From')+time('end','Until')+'</div><small id="quietHint" role="status"></small></div></div>'+
   '<h3>'+(onLinux?'System':'Windows')+' alerts</h3><p>'+(catalog.desktop?'While Vault is open in the background.':'These choices apply when you use the desktop app.')+' Filenames stay inside Vault.</p>'+
   '<div class="alertGroup">'+row('banner',onLinux?'Show a notification':'Show Windows banner')+row('flash',onLinux?'Mark the taskbar icon':'Flash taskbar icon')+row('sound','Play system sound')+'</div>'+
   '<small id="alertHint" role="status"></small><p class="problem" role="alert" hidden></p>'+
   '<div class="actions spaced"><button id="saveAlerts" class="primary">Save settings</button>'+btn('inbox','Cancel')+'</div></div>');
 const editor=$('.alertEditor'),save=$('#saveAlerts'),problem=editor.querySelector('.problem');
 const field=k=>editor.querySelector('#alert-'+k);
 function values(){
   const next={...p};
   for(const key of ['finished','issues','quiet','banner','flash','sound'])next[key]=field(key).checked;
   for(const key of ['start','end'])next[key]=next.quiet?field(key).valueAsNumber/60000:p[key];
   return next
 }
 function render(){
   const v=values();
   const valid=!v.quiet||([v.start,v.end].every(x=>Number.isInteger(x)&&x>=0&&x<1440)&&v.start!==v.end);
   $('#quietRange').hidden=!v.quiet;
   $('#quietHint').textContent=!valid?'Choose two different times.':(v.end<v.start?'Overnight · ':'')+'Alerts stay in the bell during this time.';
   $('#quietHint').classList.toggle('timeInvalid',!valid);
   $('#alertHint').textContent=!v.finished&&!v.issues?'Both events are off. Only the bell will update.':
     alertMode(v).snoozed?'Your current snooze will stay in effect.':
     (v.banner||v.flash||v.sound)?onLinux?'Your system settings may limit notifications or sounds.':'Windows settings may limit banners or sounds.':(onLinux?'System':'Windows')+' alerts are off.';
   save.disabled=!valid
 }
 editor.querySelectorAll('input').forEach(input=>input.oninput=render);
 render();
 save.onclick=async()=>{
   if(save.disabled)return;
   const value=values();
   save.disabled=true;problem.hidden=true;
   editor.querySelectorAll('input,button').forEach(el=>el.disabled=true);
   try{
      catalog.ui.notificationSettings=await call('alerts',{op:'save',value});
      refreshAlertClock();
      if(editor.isConnected&&$('#modal').open){showInbox();toast('Alert settings saved')}
   }catch(err){
      editor.querySelectorAll('input,button').forEach(el=>el.disabled=false);
      problem.textContent=err.message;problem.hidden=false;render()
   }
 }
}
async function snoozeAlerts(minutes){
 const strip=$('.alertStrip');
 if(!strip||!regularAlerts()||strip.dataset.busy)return;
 strip.dataset.busy='yes';
 strip.querySelectorAll('button').forEach(b=>b.disabled=true);
 try{
    catalog.ui.notificationSettings=await call('alerts',{op:'snooze',minutes});
    if(strip.isConnected&&$('#modal').open)showInbox();
    refreshAlertClock()
 }finally{
    delete strip.dataset.busy;strip.querySelectorAll('button').forEach(b=>b.disabled=false)
 }
}
const inbox={read:new Set(),displayed:[]};
function inboxEntries(){
 const rows=shelfQueueRows(),out=[];
 const last=state.last;
 const group=rows.filter(r=>r.tab==='paused');
 for(const r of rows.filter(r=>r.tab==='attention')){
   const label=r.info.title+(r.info.variant?' · '+r.info.variant:'');
   out.push({key:'issue-'+r.id+'-'+(r.issue?.seq||r.c.reason),tone:'warn',ico:'alert',title:label,
     note:r.c.level==='warning'?'Review the file or source conflict before continuing.':issueSummary(r.issue),tab:'attention',id:r.id})
 }
 if(group.length){
   const saved=group.reduce((n,r)=>n+r.x.bytes-r.remaining,0);
   out.push({key:'pause-'+(shelfData.layout.revision||0),tone:'hold',ico:'pause',title:group.length===1?'1 paused download':group.length+' paused downloads',
     note:size(saved)+' saved. Review paused items whenever you are ready.',tab:'paused'})
 }
 if(state.job.local_copy&&!state.job.active&&state.job.message){
   const j=state.job,held=j.message.startsWith('Copy paused');
   out.push({key:'copy-'+j.copy_id,tone:j.error?'warn':held?'hold':'ok',ico:'drive',storage:true,
      title:j.error?'Local copy stopped':held?'Local copy paused':'Local copy verified',note:j.message})
 }
 if(last?.seq&&!state.job.active){
   const key='job-'+last.seq+'-'+last.state;
   const kind=last.kind==='verify'?'Verification':last.kind==='schedule'?'Scheduled download':'Download';
   const complete=last.state==='complete';
   const matching=Object.values(shelfData.issues).some(v=>v.seq===last.seq);
   if(complete||(!matching&&last.state==='error')||(last.state==='paused'&&!group.length&&!last.ids?.some(k=>shelfData.layout.later?.includes(k)))||['interrupted','running'].includes(last.state)){
     out.push({key,tone:complete?'ok':'hold',ico:complete?'ok':'list',seq:last.seq,
       title:kind+(complete?' finished':last.state==='paused'?' paused':last.state==='error'?' stopped':' interrupted'),
       note:'Job '+last.seq+(last.created?' · Started '+new Date(last.created*1000).toLocaleString():'')+' · View file report'})
   }
 }
 return out
}
function drawBell(){
 const b=$('#notifications');if(!b||!b.setAttribute)return;
 const entries=inboxEntries(),n=entries.filter(r=>!inbox.read.has(r.key)).length;
 b.setAttribute('aria-label',n?'Notifications, '+n+' unread':'Notifications');
 b.innerHTML=icon('bell',20)+(n?'<span>'+Math.min(99,n)+(n>99?'+':'')+'</span>':'');
 if($('#modal[open] .inboxList'))renderInbox(entries)
}
function renderInbox(entries){
 const list=$('#modal .inboxList'),head=$('#modal .inboxHead');
 const n=entries.filter(r=>!inbox.read.has(r.key)).length;
 const headKey=String(n);
 if(head.dataset.unread!==headKey){
    head.dataset.unread=headKey;
    head.innerHTML='<span role="status">'+n+' unread</span>'+(n?btn('readNotices','Mark all as read','ok','soft'):'')
 }
 const html=entries.map((r,i)=>'<button class="inboxRow '+r.tone+(inbox.read.has(r.key)?' seen':'')+'" data-act="noticeLink" data-id="'+i+'">'+
      '<span>'+icon(r.ico,18)+'</span><span><b>'+esc(r.title)+'</b><small>'+esc(r.note)+'</small></span>'+icon('right',16)+'</button>').join('')||
      '<p>No new download activity.</p>';
 const active=list.contains(document.activeElement)?inbox.displayed[Number(document.activeElement.dataset.id)]?.key:null;
 inbox.displayed=entries;
 if(list.lastRows===html)return;
 list.lastRows=html;list.innerHTML=html;
 if(active){
   const i=entries.findIndex(r=>r.key===active);
   (list.querySelector('[data-id="'+i+'"]')||$('#modal .exit')).focus({preventScroll:true})
 }
}
function showInbox(){
 show('<div class="inside review inbox"><div class="label">OffNet Vault</div><h2>Notifications</h2>'+
    '<div class="inboxHead"></div>'+notificationStrip()+'<div class="inboxList" aria-live="polite"></div>'+
    '<div class="actions spaced">'+btn('jobLog','Job history','clock','soft')+btn('close','Close')+'</div></div>');
 renderInbox(inboxEntries())
}
function readNotices(entry){
 for(const r of entry?[entry]:inbox.displayed)inbox.read.add(r.key);
 const keys=[...inbox.read].slice(-512);
 inbox.read=new Set(keys);
 if(!state.preview&&!state.temporary)persist('notificationRead',keys);
 drawBell()
}
async function openNotice(index){
 const r=inbox.displayed[index];if(!r)return;
 readNotices(r);
 if(r.storage){$('#modal').close();navigate('storage');return}
 if(r.seq)return monitorAction('openReport',String(r.seq));
 $('#modal').close();deck.tab=r.tab;navigate('down');
 if(r.id){
   await loadDownloads();
   const row=$$('.dlItem').find(b=>b.dataset.dlId===r.id);
   row?.scrollIntoView({block:'center'});row?.querySelector('button')?.focus({preventScroll:true})
 }
}
