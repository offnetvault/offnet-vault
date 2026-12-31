'use strict';
// A session selection is separate from the saved download queue. Only the
// existing source review can issue a transfer approval, even for one file.
const storeView={tab:'picks',limit:12,chosen:new Set(),open:new Set(),info:null,indices:new Map(),pc:null,revision:0};
// Help me choose opens from a button and counts as part of Suggested.
const storeTabs=[['picks','Suggested'],['ai','AI models'],['read','Books & guides'],['software','Software'],['sets','Ready-made sets']];
const storeSearches={picks:'Search all titles…',guide:'Search within this task…',ai:'Search AI models…',read:'Search books & guides…',software:'Search software…',sets:'Search sets…'};
const storeStarts=[
 ['store','Download & Store','Choose files to keep offline.','down'],
 ['ai','Explore AI','Browse models and compare memory estimates.','ai'],
 ['backup','Protect my library','Review backup and recovery options.','recover'],
 ['everything','Explore everything','See the full catalog and your saved additions.','weights'],
 ['home','My library','Return to the standard library view.','home']
];
function startChoices(){
 const current=catalog.ui.startPage||'home';
 show('<div class="inside review storeChoices"><div class="label">Start here</div><h2>What would you like to do?</h2>'+
  '<p>You can always switch using the sidebar.</p>'+
  '<button data-act="store-guide">'+icon('ai',23)+'<span><b>Help me choose</b><small>Find one title by task and size. Try it without changing your start page.</small></span>'+icon('right',16)+'</button>'+storeStarts.map(([key,title,text,glyph])=>
    '<button data-act="store-route" data-id="'+key+'">'+icon(glyph,23)+'<span><b>'+esc(title)+'</b><small>'+esc(text)+'</small></span>'+
    (current===key?'<small>Start page</small>':icon('right',16))+'</button>').join('')+
  (state.preview||state.temporary?'':'<label><input id="storeRemember" type="checkbox"> Make my next choice the start page for this profile</label>')+'</div>')
}
const storeLeft=x=>Math.max(0,x.bytes-stat(x.id).n);
const storeFiles=x=>Math.max(0,x.files.length-(stat(x.id).done||0));
const storeCount=(n,word)=>n+' '+word+(n===1?'':'s');
function storeProblem(id){
 const s=stat(id),info=storeView.info;
 if(!info)return 'Reconnect your Vault drive and refresh.';
 if(s.state==='conflict')return 'A file needs attention. Check it before downloading again.';
 if(state.job.active&&state.job.ids?.includes(id))return 'This item is already in the active job. Open Downloads to see its progress.';
 if(s.busy)return 'Another process is using this file.';
 if(ready(id))return '';
 const l=info.layout;
 if(l.later.includes(id)||l.hidden.includes(id)||l.paused.includes(id))return 'Set aside in Downloads. Restore it there first.';
 return issueSummary(info.issues[id])||(id==='kobold'?'The original source returned 404 at the last project check. Choose another item or review the original listing in My library.':'')
}
function storeSpace(ids){
 const reserve=storeView.info.reserve;
 const needed=ids.reduce((n,id)=>n+storeLeft(by[id]),0);
 const count=ids.reduce((n,id)=>n+storeFiles(by[id]),0);
 const saved=ids.reduce((n,id)=>n+stat(id).n,0);
 const free=state.free;
 const enough=Number.isFinite(free)&&free>=needed+reserve;
 const label=!Number.isFinite(free)?'Free space unknown. Reconnect the drive.':
    enough?size(free-needed)+' free after saving':size(needed+reserve-free)+' more space needed';
 return {needed,count,saved,free,reserve,enough,label}
}
function storeBackup(id){
 const history=storeView.info?.history,indices=storeView.indices.get(id);
 if(!history)return 'Backup history unavailable';
 const last=history.find(row=>indices.every(i=>row.indices?.includes(i)));
 if(last)return 'Backup recorded on '+driveName(last.drive)+(last.finished?' · '+new Date(last.finished*1000).toLocaleDateString():'');
 return history.some(row=>indices.some(i=>row.indices?.includes(i)))?'Some files in backup history':'No recent backup recorded'
}
function storeStatus(x){
 const s=stat(x.id);
 if(ready(x.id))return s.verified?'Verified':'Downloaded · unchecked';
 if(state.job.active&&state.job.current===x.id)return 'In progress';
 if(storeProblem(x.id))return 'Needs attention';
 if(s.state==='partial')return s.n?size(s.n)+' saved':'Not started · 0 B saved';
 return 'Available'
}
function storeGroups(){
 return [...kitSets.map(([name,...ids])=>({name,ids})),
  ...library.groups.filter(g=>g.ids.length&&g.ids.every(k=>by[k])).map(g=>({name:g.name,ids:[...new Set(g.ids)]}))]
}
function storeEligible(ids){
 return ids.filter(k=>!ready(k)&&!storeProblem(k)&&!storeView.chosen.has(k))
}
function storeGroupRow(g,i){
 const remaining=storeEligible(g.ids),picked=g.ids.filter(k=>storeView.chosen.has(k)).length;
 const saved=g.ids.filter(ready).length;
 return '<div class="storeGroup"><div class="storeGroupHead">'+icon('folder',22)+'<div class="grow"><b>'+esc(g.name)+'</b><small>'+
  storeCount(g.ids.length,'item')+' · '+saved+' on disk'+(picked?' · '+picked+' selected':'')+'</small></div>'+
  (remaining.length?btn('store-set','Add '+remaining.length,'plus','soft',i,'Add available items from '+g.name):'')+'</div>'+
  g.ids.map(k=>storeRow(by[k])).join('')+'</div>'
}
function storeControl(x){
 const k=x.id,s=stat(k),done=ready(k),chosen=storeView.chosen.has(k),problem=storeProblem(k);
 const title=done?'Open folder':chosen?'Remove':problem?'Review':s.state==='partial'&&s.n?'Resume':'Add';
 const action=done?'folder':chosen?'store-remove':problem?'store-info':'store-add';
 return btn(action,title,done?'folder':chosen?'ok':problem?'alert':'plus','soft',k,title+' · '+x.name)
}
function storeRow(x){
 const k=x.id,s=stat(k),done=ready(k),chosen=storeView.chosen.has(k),problem=storeProblem(k);
 return '<article class="storeRow'+(chosen?' chosen':'')+'">'+
   '<button class="storeItem" data-act="store-info" data-id="'+esc(k)+'"><span class="cover">'+coverArt(x)+'</span>'+
   '<span class="storeWords"><b>'+esc(x.name)+'</b><small>'+esc(x.role)+'</small><small class="storeMeta">'+
   '<strong class="'+(problem?'warn':done?'good':'')+'">'+esc(storeStatus(x))+'</strong> · '+size(done?x.bytes:storeLeft(x))+(s.state==='partial'?' left':'')+
   ' · '+storeCount(x.files.length,'file')+'</small></span></button>'+
   storeControl(x)+'</article>'
}
// One plain answer for this PC. Open a title to see each kind of memory.
function storeFit(x){
 const bytes=storeView.pc&&isModel(x)?storeWeightBytes(x):0;
 if(!bytes)return '';
 const pools=detectedProfiles(storeView.pc).map(pc=>({gpu:pc.pool==='gpu',tone:memoryBand(bytes,pc)[1]}));
 const best=['positive','warning','over'].find(tone=>pools.some(p=>p.tone===tone));
 if(!best)return '';
 const slower=best==='positive'&&pools.some(p=>p.gpu)&&!pools.some(p=>p.gpu&&p.tone==='positive');
 return ' · <span class="fitText '+best+'">'+(slower?'Should fit, but slower':{positive:'Should fit',warning:'Tight fit',over:'Too big for this PC'}[best])+'</span>'
}
function storeFacts(x){
 const s=stat(x.id),done=ready(x.id),label=storeStatus(x);
 return '<small class="storeMeta"><strong>'+size(done?x.bytes:storeLeft(x))+(s.state==='partial'&&s.n?' left':'')+'</strong>'+storeFit(x)+
   (label==='Available'?'':' · <span class="'+(storeProblem(x.id)?'warn':done?'good':'')+'">'+esc(label)+'</span>')+'</small>'
}
function storePaint(previous){
 for(const c of $$('#storeResults canvas')){
    const cached=previous.get(c.dataset.art);
    if(cached){
       c.replaceWith(cached);previous.delete(c.dataset.art)
    }else if(c.getBoundingClientRect().top<innerHeight+80){
       c.dataset.coverWidth=c.clientWidth;paint(c);c.dataset.painted='1'
    }else observer.observe(c)
 }
}
function drawStoreItems(){
 const host=$('#storeResults');
 if(!host||!storeView.info||page!=='store')return;
 const term=finderTerm(),tab=storeView.tab;
 const previous=new Map();
 for(const c of host.querySelectorAll('canvas')){
   observer.unobserve(c);if(c.dataset.painted)previous.set(c.dataset.art,c)
 }
 drawStoreBar();
 if(tab==='guide')drawGuide(term);
 else if(tab==='picks')drawPicks(term);
 else if(tab==='sets')drawSets(term);
 else drawAisle(tab,term);
 storePaint(previous);
 // Each version shows whether it fits, so this list reads the memory itself.
 // The reading stays in this window, as it does in Local AI and Computers.
 if(tab==='ai'&&!storeView.pc&&!pickView.problem)readMemory()
}
function drawSets(term){
 const sets=storeGroups().map((g,i)=>({g,i})).filter(({g})=>!term||findMatch(g.name,term)||g.ids.some(id=>findMatch(searchText.get(id)||by[id].name,term)));
 $('#storeMatches').textContent=storeCount(sets.length,'set');
 $('#storeHelp').textContent='Only missing catalog items are added. Shared files count once.';
 $('#storeResults').innerHTML=sets.slice(0,storeView.limit).map(({g,i})=>storeGroupRow(g,i)).join('')||
  '<div class="storeEmpty">'+icon('folder',26)+'<b>No sets match “'+esc(term)+'”</b>'+btn('store-reset-search','Clear search','close','soft')+'</div>';
 if(sets.length>storeView.limit)$('#storeResults').insertAdjacentHTML('beforeend',btn('store-more','Show more sets','down','soft'))
}
// What to do when the list doesn’t have it. Both open a search the user reviews first.
function storeMore(tab){
 return tab==='ai'?btn('mf-open','Find another model','cloud','soft'):tab==='software'?btn('find-online','Find more on GitHub','cloud','soft'):''
}
// Rebuild the box only for another tab, so typing keeps its place.
function drawStoreBar(){
 const bar=$('#storeBar'),tab=storeView.tab;
 if(bar.dataset.tab!==tab){
   bar.dataset.tab=tab;
   bar.innerHTML='<label class="storeSearch">'+icon('search',17)+'<input id="storeSearch" type="search" maxlength="120" autocomplete="off" spellcheck="false" aria-label="'+storeSearches[tab].slice(0,-1)+'" placeholder="'+storeSearches[tab]+'"></label>'+
     (tab==='picks'?btn('store-tab','Help me choose','tune','soft','guide'):tab==='guide'?btn('store-tab','Back to suggestions','left','soft','picks'):storeMore(tab));
   $('#storeSearch').oninput=e=>{$('#query').value=e.target.value;findInput()};
   $('#storeSearch').onkeydown=e=>{
     if(e.key==='Enter'&&!e.isComposing){e.preventDefault();$('#storeResults summary,#storeResults button')?.focus()}
   }
 }
 const box=$('#storeSearch');
 if(box.value!==$('#query').value)box.value=$('#query').value
}
function markStoreTab(){
 const active=storeView.tab==='guide'?'picks':storeView.tab;
 for(const b of $$('.storeTabs button'))b.setAttribute('aria-pressed',String(b.dataset.id===active))
}
function storeSelection(){
 return [...storeView.chosen].filter(id=>!ready(id))
}
function storePlan(){
 const ids=storeSelection(),p=storeSpace(ids),blocked=ids.some(storeProblem);
 const files=ids.map(k=>'<div class="storeLine"><span>'+esc(by[k].name)+'</span><small>'+size(storeLeft(by[k]))+'</small>'+
   btn('store-remove','','close','icon',k,'Remove '+by[k].name)+'</div>').join('');
 const empty=!ids.length;
 const reason=state.job.active&&!empty?'Another job is running. Wait or pause it in Downloads before reviewing.':blocked?'Remove items that need attention. Check Downloads for details.':
  !empty&&!p.enough?'Choose fewer items or free up space.':!empty&&state.preview?'Preview only. Use the regular app to download.':
  !empty&&state.mode==='offline'?'You can review files offline. Choose Restricted in Network settings to allow catalog downloads.':!empty&&deviceOffline()?networkBlock():'';
 return '<div class="storePlanTop"><h3>Your selection</h3>'+(empty?'':btn('store-clear','Clear','','soft'))+'</div>'+
  (files?'<div class="storeLines">'+files+'</div>':'<p>Add one item or choose a ready-made set. You can remove anything before approval.</p>')+
  '<div class="storeDestination">'+icon('drive',22)+'<span><small>Saving to</small><b class="canCopy">'+esc(state.root)+'</b></span></div>'+
  '<div class="storeMeasure"><span>Free space</span><b>'+(Number.isFinite(p.free)?size(p.free):'Unknown')+'</b></div>'+
  '<div class="storeMeasure"><span>Kept free</span><b>'+size(p.reserve)+'</b></div>'+
  (p.saved?'<div class="storeMeasure"><span>Already saved</span><b>'+size(p.saved)+'</b></div>':'')+
  '<div class="storeMeasure storeTotal"><span>'+storeCount(p.count,'file')+' left</span><b>'+size(p.needed)+'</b></div>'+
  (empty?'':'<div class="storeFit '+(p.enough?'good':'warn')+'">'+icon(p.enough?'ok':'alert',16)+esc(p.label)+'</div>')+
  (reason?'<p class="storeReason">'+esc(reason)+'</p>':'')+
  '<button class="primary" data-act="store-review" '+(empty||blocked||state.job.active?'disabled':'')+'>'+icon('list')+'Review files</button>'+
  (!empty?btn('viewDownload','View in Downloads','right','soft',ids.at(-1))+'<small>This selection lasts in this window.</small>':'')+
  (!empty&&state.mode==='offline'&&!state.preview?btn('network','Network settings','cloud','soft'):'')+
  '<small>Files stay on this drive. Nothing is installed or launched.</small>'
}
function updateStoreSpace(){
 const host=$('#storePlan');if(!host||!storeView.info)return;
 const results=$('#storeResults');
 if(page==='store'&&storeView.tab==='guide'&&results&&results.guideSpace!==guideSpaceKey()){
   const focus=results.contains(document.activeElement)?document.activeElement:null;
   drawStoreItems();
   if(focus&&!focus.isConnected)$$('#storeResults button').find(b=>b.dataset.act===focus.dataset.act&&b.dataset.id===focus.dataset.id)?.focus({preventScroll:true})
 }
 const content=storePlan();
 if(host.storeContent!==content){host.innerHTML=content;host.storeContent=content}
 const counter=$('#storeCounter');
 counter.textContent=storeCount(storeSelection().length,'item')+' selected · View selection';
 counter.hidden=!storeSelection().length
}
function storeLast(){
 const last=state.last;
 if(state.job.active||last?.kind!=='fetch'||!last.ids?.length||last.ids.some(id=>!by[id]))return '';
 const missing=last.ids.filter(id=>!ready(id));
 if(!missing.length){
    return '<div class="storeRecent">'+icon('ok')+'<span>Saved '+esc(by[last.ids[0]].name)+(last.ids.length>1?' and '+(last.ids.length-1)+' more':'')+'</span>'+
       btn('folder','Open folder','folder','soft',last.ids[0])+btn('page','My library','home','soft','home')+'</div>'
 }
 if(!['paused','error','interrupted'].includes(last.state))return '';
 const retry=missing.filter(k=>!storeProblem(k));
 return '<div class="storeRecent">'+icon('clock')+'<span>'+esc(last.state==='paused'?'Paused. Your saved bytes are still here.':issueSummary(storeView.info.issues[missing[0]])||'The previous download stopped.')+'</span>'+
   (retry.length?btn('store-resume','Review unfinished items','down','soft'):'')+btn('viewDownload','View in Downloads','list','soft',missing[0])+'</div>'
}
function storeStarted(ids){
 for(const id of ids)storeView.chosen.delete(id);
 storeView.revision++;
 if(page!=='store')navigate('store');
 updateStoreSpace()
}
async function mountStore(seq){
 const host=$('#panel');
 try{
  const info=await call('storeInfo');
  if(seq!==activePanel||page!=='store')return;
  storeView.info=info;
  let index=0;
  storeView.indices=new Map(items.map(x=>[x.id,x.files.map(()=>index++)]));
  for(const id of storeView.chosen)if(ready(id))storeView.chosen.delete(id);
  const typing=document.activeElement?.id==='storeSearch'?document.activeElement.selectionStart:-1;
  host.innerHTML='<div class="storePage"><div class="storeHead"><div><h2>What would you like to save?</h2>'+
   '<p>Save files for later, even if this PC can’t run them. Select a title for details.</p></div>'+btn('store-start','Start here','tune','soft')+'</div><div id="storeNewer"></div>'+
   storeLast()+'<div class="storeTabs" role="group" aria-label="Browse catalog">'+
   storeTabs.map(([key,label])=>'<button class="soft" data-act="store-tab" data-id="'+key+'">'+(key==='picks'?icon('ai',15):'')+esc(label)+'</button>').join('')+
   '</div><div class="storeGrid"><div class="storeCatalog"><div id="storeBar"></div><div class="storeHint"><span id="storeMatches"></span><span id="storeHelp"></span></div><div id="storeResults"></div></div>'+
   '<div id="storePlan" tabindex="-1"></div></div><button type="button" data-act="store-jump" class="primary" hidden id="storeCounter"></button></div>';
  $('#storeResults').addEventListener('toggle',rememberAisle,true);
  markStoreTab();drawNewerShelf();drawStoreItems();updateStoreSpace();
  if(typing>=0){$('#storeSearch')?.focus({preventScroll:true});$('#storeSearch')?.setSelectionRange(typing,typing)}
 }catch(e){
   if(page==='store'&&seq===activePanel)storeOffline(e)
 }
}
function storeOffline(e){
 storeView.info=null;storeView.revision++;pendingDownload=null;
 const host=$('#panel');
 if($('#modal').open)$('#modal').close();
 if(!$('#storeResults')&&$('[data-act="store-retry"]'))return;
 host.innerHTML='<div class="section"><h2>Can’t read your Vault</h2><p>Check that the app is running and reconnect the drive. Your selection is still here.</p><p class="canCopy">'+esc(e.message)+'</p>'+btn('store-retry','Try again','recover','primary')+'</div>'
}
function storeWeightBytes(x){
 // Mixed image pipelines also require separate components outside GGUF.
 if(x.files.some(f=>/\.safetensors$/i.test(f.path)))return 0;
 return x.files.filter(f=>/\.gguf$/i.test(f.path)&&!/mmproj|projector/i.test(f.path)).reduce((n,f)=>n+f.size,0)
}
function storeHardware(x){
 const bytes=storeWeightBytes(x);
 if(!bytes)return '<p>Check the publisher’s software and hardware requirements before using these files. You can still store them here.</p>';
 const profiles=detectedProfiles(storeView.pc);
 return '<p>Running this model requires a compatible GGUF app. Storing it requires only drive space.</p>'+
  (!storeView.pc?btn('store-computer','Estimate on this PC','drive','soft',x.id)+'<small>Reads memory information locally.</small>':
   (profiles.map(pc=>{const [label,tone]=memoryBand(bytes,pc);return trustRow(pc.name,label+' · '+size((pc.gb-pc.reserve)*1e9)+' budget',tone)}).join('')||
   '<p>Memory information is unavailable. This won’t prevent saving.</p>')+
   '<p>Estimate for '+size(bytes)+' of model weights. A compatible app may use system RAM and the CPU if graphics memory is limited. Context length and extra files can increase usage.</p>')
}
function storeDetails(id){
 const x=by[id],p=storeSpace([id]),problem=storeProblem(id),done=ready(id),inList=storeView.chosen.has(id);
 const fit=problem|| (done?'All files are on disk.':p.label);
 show('<div class="inside review storeDetails"><div class="label">Catalog item</div><h2>'+esc(x.name)+'</h2>'+newerNote(id)+
  (pickIndex.has(id)?pickDetails(x):'<p>'+esc(aisleIndex.get(id)?.line||x.role)+'</p>'+(x.note?'<p><small>'+esc(x.note)+'</small></p>':''))+securityGlance(x,stat(id),undefined,'store')+
  '<div class="storeBlock"><h3>Can I store it?</h3><b class="'+(!problem&&(done||p.enough)?'good':'warn')+'">'+esc(fit)+'</b>'+
  trustRow('Destination',state.root)+trustRow('On disk',storeStatus(x)+' · '+size(p.saved)+' of '+size(x.bytes))+
  (done?trustRow('File integrity',stat(id).verified?'Last checksum matched':'Not verified')+trustRow('Backup',storeBackup(id))+
   '<p>A saved backup record is historical. Check the copy and confirm it is on a separate physical drive. A checksum alone cannot establish safety.</p>':
   trustRow('Left to save',storeCount(p.count,'file')+' · '+size(p.needed))+trustRow('Kept free',size(p.reserve))+
   (stat(id).state==='partial'?'<p>Vault reuses saved bytes when the partial still matches. Completed files are skipped.</p>':''))+'</div>'+
  (isModel(x)?'<div class="storeBlock" id="storeHardware"><h3>Can I run it?</h3>'+storeHardware(x)+'</div>':'')+
  '<div class="actions">'+(done?btn('folder','Open folder','folder','primary',id)+btn('verify','Verify files','verify','soft',id)+btn('page','Backups','recover','soft','backup'):
   problem?btn('viewDownload','View in Downloads','list','primary',id):btn(inList?'store-remove':'store-add',inList?'Remove from selection':'Add to selection',inList?'close':'plus','primary',id))+
   btn('inspectLocal','Sources & checks','verify','soft',id)+'</div></div>');
 loadSecurityGlance(id,'store')
}
function storeWarning(files){
 const approve=$('#modal [data-act="approveTransfer"]'),names=files.map(f=>f.asset.path.split('/').pop());
 const odd=files.some(f=>f.nameRisk),flagged=files.some(f=>f.security?.hold);
 approve.parentElement.insertAdjacentHTML('beforebegin','<div class="storeWarned"><p class="warning">'+
  (odd?'Unusual file name. It could hide what kind of file this is. Some official installers use such names. ':'')+
  (flagged?'A local check flagged a saved file. Keep it closed until you have reviewed it. ':'')+
  'Only continue if you trust the source.</p>'+names.slice(0,6).map(n=>'<div><b>'+esc(n)+'</b></div>').join('')+
  (names.length>6?'<small>And '+(names.length-6)+' more. Expand the files above to see each one.</small>':'')+
  '<label class="readerOption"><input type="checkbox" id="storeWarned"><span>I read this warning and still want to download '+(names.length===1?'this file':'these files')+'.</span></label></div>');
 approve.disabled=true;
 $('#storeWarned').onchange=e=>{approve.disabled=!e.target.checked}
}
async function storeReview(button){
 pendingDownload=null;
 const ids=storeSelection(),revision=storeView.revision;
 if(!ids.length)return;
 button.disabled=true;
 try{
    await refresh();
    const info=await call('storeInfo');
    if(page!=='store'||revision!==storeView.revision||$('#modal').open)return;
    storeView.info=info;
    if(ids.some(k=>ready(k)||storeProblem(k))){
      drawStoreItems();updateStoreSpace();
      return toast('Your files changed. Check the selection again.')
    }
    const fields={ids,storeOnly:true};
    const v=await call('reviewDownload',fields);
    if(page!=='store'||revision!==storeView.revision||$('#modal').open)return;
    const space=storeSpace(ids),needed=v.files.reduce((n,f)=>n+f.asset.size-f.saved,0);
    const problem=v.files.some(f=>f.conflict||f.evidence?.stage==='blocked');
    // Advice, with its own tick box. The service asks for the same confirmation.
    const warned=v.files.filter(f=>f.nameRisk||f.security?.hold);
    const reason=problem?'Download & Store does not approve this selection. The security box shows the reason.':
      needed!==space.needed?'Saved files changed. Close and review again.':
      !Number.isFinite(space.free)?space.label:
      !space.enough?space.label+'. Keep '+size(space.reserve)+' free. Remove an item to reduce the download.':blockReason();
    if(!reason)pendingDownload={fields,token:v.token,warned:warned.length>0};
    const names=ids.map(id=>by[id].name);
    const summary=names.length<=3?trustRow('Your selection',names.join(' · ')):
       '<details class="storeTitles"><summary>'+storeCount(names.length,'selected title')+'</summary>'+
       names.map(name=>'<div>'+esc(name)+'</div>').join('')+'</details>';
    show(trustView(v,false,!!reason));
    const head=$('#modal .trustHead');
    if(reason)$('#modal h2').textContent='Review files';
    head.insertAdjacentHTML('afterend','<div class="storeReview">'+summary+trustRow('Free now',Number.isFinite(space.free)?size(space.free):'Unknown')+
       trustRow('Kept free',size(space.reserve))+trustRow('Already saved',size(space.saved))+
       (reason?'<p class="warning">'+esc(reason)+'</p>':'')+
       (state.last?.scan?'<p class="warning">Starting a download replaces the paused scan. To keep scan progress, cancel and resume it first.</p>':'')+
       (reason&&state.mode==='offline'&&!state.preview&&!problem&&space.enough?btn('network','Network settings','cloud','soft'):'')+
       '<p>Expand a file to see its exact source, folder and checksum.</p></div>');
    if(!reason&&warned.length)storeWarning(warned)
 }catch(e){
    pendingDownload=null;
    throw Error('Could not review this selection. Check the Vault drive and try again. '+e.message)
 }finally{button.disabled=false}
}
function refreshStoreSelection(focus){
 storeView.revision++;
 if($('#modal').open)$('#modal').close();
 drawStoreItems();updateStoreSpace();nav();
 if(focus){
   const row=$$('#storeResults [data-id]').find(b=>b.dataset.id===focus&&!b.classList.contains('storeItem'));
   const jump=storeView.tab==='guide'&&$('#guideAnswer [data-act="store-jump"]');
   (jump||row)?.focus({preventScroll:true})
 }
}
async function storeAction(key,id,button){
 const choice=storeView.chosen;
 if(key==='start')return startChoices();
 if(key==='guide'){
    if($('#modal').open)$('#modal').close();
    storeView.tab='guide';navigate('store');return
 }
 if(key==='find'){
    if(!by[id])return;
    if($('#modal').open)$('#modal').close();
    storeView.tab=aisleIndex.get(id)?.tab||'picks';storeView.limit=12;navigate('store');
    $('#query').value=by[id].name;
    return
 }
 if(key==='picks'){
    const term=id==='search'?finderTerm():'';
    storeView.tab='picks';storeView.limit=12;pickView.group='start';
    navigate('store');
    $('#query').value=term;
    return
 }
 if(key==='route'){
    if(!storeStarts.some(r=>r[0]===id))return;
    if($('#storeRemember')?.checked){
       await call('save',{key:'startPage',value:id});
       catalog.ui.startPage=id
    }
    $('#modal').close();
    if(id==='everything')navigate('home',true,{filter:'all'});else navigate(id);
    return
 }
 if(key==='retry'){try{await refresh();if(page==='store')await panel()}catch(e){storeOffline(e);toast('Reconnect your Vault drive and try again.')}return}
 if(page!=='store'||!storeView.info)return;
 switch(key){
   case 'tab':case 'look':
      if(id!=='guide'&&!storeTabs.some(([tab])=>tab===id))break;
      storeView.tab=id;storeView.limit=12;
      // Look keeps the typed words and opens another list that has a match.
      if(key==='tab'){$('#query').value='';findReset()}
      if(id==='picks')pickView.group='start';
      markStoreTab();drawStoreItems();
      if(!button.isConnected)$('#storeSearch').focus({preventScroll:true});
      break;
   case 'reset-search':$('#query').value='';findInput();$('#storeSearch').focus();break;
   case 'next':
      guideView.current=id;drawStoreItems();
      $('#guideAnswer [data-act="store-next"]')?.focus({preventScroll:true});break;
   case 'collection':choosePickGroup(id);break;
   case 'estimate':await estimatePicks();break;
   case 'jump':$('#storePlan').focus();$('#storePlan').scrollIntoView({block:'center'});break;
   case 'more':storeView.limit+=12;drawStoreItems();break;
   case 'info':storeDetails(id);break;
   case 'computer':{
      button.disabled=true;
      try{storeView.pc=await call('computer');pickView.problem=''}
      finally{button.disabled=false}
      if(page==='store'&&['picks','ai'].includes(storeView.tab))drawStoreItems();
      if(button.isConnected&&$('#modal').open)$('#storeHardware').innerHTML='<h3>Can I run it?</h3>'+storeHardware(by[id]);
      break
   }
   case 'set':{
      const g=storeGroups()[Number(id)];
      if(!g)break;
      const available=storeEligible(g.ids);
      available.forEach(k=>choice.add(k));
      refreshStoreSelection();
      toast(storeCount(available.length,'item')+' added. Review your selection before downloading.');
      break
   }
   case 'resume':
      if(state.last?.kind!=='fetch')break;
      for(const k of storeEligible(state.last.ids.filter(k=>by[k])))choice.add(k);
      refreshStoreSelection();$('#storePlan').focus();break;
   case 'add':
      if(storeView.tab==='guide'){
         if(guideResult(finderTerm()).id!==id){
           drawStoreItems();updateStoreSpace();toast('Your drive changed. Check the suggestion again.');break
         }
         guideView.current=id
      }
      if(!ready(id)&&!storeProblem(id))choice.add(id);
      refreshStoreSelection(id);
      if(choice.has(id))toast('Selected for this window. View in Downloads.');
      break;
   case 'remove':choice.delete(id);refreshStoreSelection(id);break;
   case 'clear':choice.clear();refreshStoreSelection();break;
   case 'review':await storeReview(button);break
 }
}
