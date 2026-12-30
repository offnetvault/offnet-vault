'use strict';
// Newer versions of saved titles. The service compares the exact files, so an
// edited web page never looks like a new version. A check sends project names
// only. Getting a newer file needs the same review and approval as any other.
const newerDay=t=>{const d=new Date(t||'');return isNaN(d)?'':d.toLocaleDateString(undefined,{year:'numeric',month:'long',day:'numeric'})};
const newerSite=key=>key.startsWith('github:')?'GitHub':'Hugging Face';
const newerLink=key=>key.replace(':','/').replace(/^github/,'github.com').replace(/^models/,'huggingface.co');
const newerCount=(n,word)=>n+' '+word+(n===1?'':'s');
const newerMarks={
 newer:['up','Newer version'],queue:['down','In Downloads'],hold:['alert','Source conflict'],failed:['alert','Couldn’t check'],
 unchecked:['clock','Not checked yet'],gone:['alert','No longer offered'],unsure:['help','Couldn’t compare'],same:['thumb','Up to date']
};
const newerMark=key=>'<span class="nvMark '+key+'">'+icon(newerMarks[key][0],17)+newerMarks[key][1]+'</span>';
// The menu and Download & Store only need the titles that have something newer.
function syncNewer(rows){
 const before=newerSaved().length;
 shelfData.newer=(rows||[]).filter(x=>x.state==='newer');
 if(newerSaved().length!==before){nav();workspaceBar()}
}
const newerSaved=()=>(shelfData.newer||[]).filter(newerMine);
const newerLine=id=>(shelfData.newer||[]).find(x=>x.id===id&&x.files.length);
// A copy is on the drive, waiting in Downloads, or only on Vault's list.
function newerPlace(id){
 if(by[id])return ready(id)?'disk':'list';
 const c=feed?.checks?.[id]||shelfData.entries.find(r=>r.item.id===id)?.check;
 return ['verified','on disk','disconnected'].includes(c?.status)?'disk':'queue'
}
const newerMine=x=>!!x.item||x.added.length>0||newerPlace(x.id)==='disk'||x.sources.some(key=>savedSource(key));
function newerName(x){
 if(by[x.id])return by[x.id].name;
 const m=additionInfo(x.item);
 return m.provider==='github'?m.repo.split('/')[1]+' · '+m.title:(m.title+' '+m.variant).trim()
}
const sourceConflicts=x=>x?.review?.held||x?.review?.continuity?.stage==='blocked'||x?.review?.disabled===true||x?.sourceHold;
function newerKey(x,map){
 if(x.sources.some(key=>sourceConflicts(map?.get(key))))return 'hold';
 if(x.state==='newer')return 'newer';
 if(x.newest&&newerPlace(x.newest.id)==='queue')return 'queue';
 return x.failed!==null?'failed':x.state
}
function newerReason(x){
 const site=newerSite(x.sources[0]);
 return {limit:site+' is limiting requests right now. Try again in an hour.',
  missing:site==='GitHub'?'No normal release was found. The project may have moved, or it only offers test versions.':'The page is gone or private.',
  server:site+' had a problem. Try again later.',daily:'Your daily download limit is reached.',
  connection:'No answer from '+site+'. Check your connection, then try again.'}[x.failed]||site+' sent an answer Vault can’t use. Try again later.'
}
// Test versions never count as newer. They are only named.
const newerTrial=x=>x.trial?'A test version, '+x.trial+', is out. Vault doesn’t offer test versions.':'';
// What is new, in one line. A model page has no version numbers.
function newerWhat(x){
 const f=x.files[0],day=newerDay(f.published),many=x.files.length>1;
 if(f.tag)return 'New: '+f.tag+(day?' from '+day:'');
 return 'The publisher replaced '+(many?x.files.length+' files':'this file')+(day?'. Page last changed '+day:'')
}
function newerHave(copy){
 if(!copy?.tag)return '';
 return {disk:'You have ',queue:'In Downloads: ',list:'On Vault’s list: '}[newerPlace(copy.id)]+copy.tag
}
function newerWhy(x){
 return x.sources[0].startsWith('models')?'Vault can only add GGUF files from Hugging Face. Open Details for the project page.':
  'The project lists no checksum for it, so Vault can’t add it. Open Details for the project page.'
}
function newerText(x,key){
 const bytes=x.files.reduce((n,f)=>n+(f.size||0),0),have=newerHave(x.newest||x.have),many=x.files.filter(f=>f.add).length;
 const lines=key==='newer'?[[newerHave(x.have),newerWhat(x),bytes?size(bytes):''].filter(Boolean).join(' · '),many===x.files.length?'':(many?'Vault can add '+many+' of these '+x.files.length+' files. ':'')+newerWhy(x)]:
  key==='queue'?['The newest version is in Downloads.']:
  key==='gone'?['The publisher removed '+(x.gone.length>1?x.gone.length+' of these files':'this file')+'. Keep your copy.']:
  key==='unsure'?[x.trial?'Version '+x.later+' is out, but only test versions such as '+x.trial+' have a file like yours. Vault doesn’t offer those.':'The website doesn’t show enough details to compare this one.']:
  key==='same'?[have||(newerPlace(x.id)==='disk'?'Your files match the website.':'Vault’s list matches the website.'),x.later?'Version '+x.later+' is out, but it has no file like this one.':'',newerTrial(x)]:
  key==='failed'?[newerReason(x),x.state==='same'?'It was up to date at the check before.':'']:[have];
 if(key==='newer'&&x.failed!==null)lines.push('The last check didn’t work. '+newerReason(x));
 return lines.filter(Boolean)
}
const newerButton=x=>btn('newer-get','Get new version','down','primary',x.id,'Get the new version of '+newerName(x));
function newerFollow(key){
 const on=savedSource(key);
 return ic('followSource','fav',on?'Unfollow':'Follow',key,on?'bookmark saved':'bookmark')
}
function newerRow(x,key){
 const from=x.sources.length>1?newerCount(x.sources.length,'project')+' on '+newerSite(x.sources[0]):newerLink(x.sources[0]);
 return '<div class="srcRow nvRow '+key+'"><div class="grow"><b>'+esc(newerName(x))+'</b>'+newerText(x,key).map(t=>'<small class="nvText">'+esc(t)+'</small>').join('')+
  '<small>'+esc(from+(x.at?' · Checked '+newerDay(x.at*1000):''))+'</small></div>'+newerMark(key)+'<div class="actions">'+
  (key==='newer'&&x.files.some(f=>f.add)?newerButton(x):key==='queue'?btn('viewDownload','View in Downloads','right','soft',x.newest.id):'')+
  btn('openSource','Details','right','soft',x.sources[0])+(x.sources.length>1?'':newerFollow(x.sources[0]))+'</div></div>'
}
// One word for a whole project, for lists that show projects instead of titles.
function updateState(x){
 if(sourceConflicts(x))return ['Source conflict','warning'];
 const check=x.observation;
 if(!check)return ['Not checked yet',''];
 if(!check.available)return ['Couldn’t check','warning'];
 const rows=(feed.newer||[]).filter(r=>r.sources.includes(x.key));
 if(rows.some(r=>r.files.some(f=>f.source===x.key)))return ['Newer version','positive'];
 if(rows.length)return [rows.every(r=>['same','newer'].includes(r.state))?'Up to date':rows.some(r=>r.state==='unchecked')?'Not checked yet':'Compare in Details',''];
 // Followed without a saved file: say when the last check found a change.
 if(check.versions.length>1&&check.versions[0].at===check.checked)return x.kind==='github'?['New release','positive']:['Page changed',''];
 return ['No change','']
}
function newerProject(x){
 const [label,tone]=updateState(x),last=x.kind==='github'&&x.observation?.versions?.[0]?.tag,checked=x.observation?.checked;
 return '<div class="srcRow nvRow"><div class="grow"><b>'+esc(x.repo)+'</b><small class="nvText">'+esc(last?'Newest: '+last:x.local.length||x.extra?'Vault can’t compare files from this project.':'You follow this project.')+'</small>'+
  '<small>'+esc(newerLink(x.key)+(checked?' · Checked '+newerDay(checked*1000):''))+'</small></div><span class="'+tone+'">'+label+'</span><div class="actions">'+
  btn('openSource','Details','right','soft',x.key)+newerFollow(x.key)+'</div></div>'
}
// Titles first, then followed projects without a file Vault could compare.
function newerList(scope=desk.filter,term=desk.query){
 const map=sources(),order=Object.keys(newerMarks),all=feed.newer||[],covered=new Set(all.flatMap(x=>x.sources)),q=term.trim().toLowerCase();
 const inScope=(mine,followed,kinds,key)=>scope==='all'||scope==='mine'&&mine||scope==='watch'&&followed||scope==='newer'&&key==='newer'||scope==='failed'&&['failed','hold'].includes(key)||kinds.includes(scope);
 const kinds=keys=>keys.map(k=>k.split(':')[0]);
 const titles=all.filter(x=>!x.sources.every(key=>savedSource(key,'ignore'))).map(x=>({x,key:newerKey(x,map),name:newerName(x)}))
  .filter(({x,key,name})=>inScope(newerMine(x),x.sources.some(k=>savedSource(k)),kinds(x.sources),key)&&(!q||[name,...x.sources].join(' ').toLowerCase().includes(q)))
  .sort((a,b)=>order.indexOf(a.key)-order.indexOf(b.key)||a.name.localeCompare(b.name));
 const projects=localSources().filter(x=>!covered.has(x.key)&&inScope(savedSource(x.key)||x.extra,savedSource(x.key),[x.kind],{'New release':'newer','Couldn’t check':'failed'}[updateState(x)[0]])&&(!q||x.key.toLowerCase().includes(q)));
 return {titles,projects}
}
function monitorRows(){
 const {titles,projects}=newerList(),n=titles.length+projects.length;
 desk.visible=[...new Set([...titles.flatMap(({x})=>x.sources),...projects.map(x=>x.key)])].filter(key=>!savedSource(key,'ignore'));
 const empty=desk.query?'Nothing matches this search.':{mine:'Nothing here yet. Titles you save or follow appear in this list.',newer:'No newer versions right now.',watch:'You don’t follow any project yet.',failed:'Every check worked.'}[desk.filter]||'Nothing matches here.';
 return '<div class="srcCounter"><small>'+newerCount(n,'title')+(desk.filter==='mine'?' you saved or follow':'')+'</small></div>'+
  (titles.map(({x,key})=>newerRow(x,key)).join('')+projects.map(newerProject).join('')||'<p>'+empty+'</p>')+
  (['mine','all'].includes(desk.filter)?'<div class="actions spaced">'+(desk.filter==='mine'?btn('showSources','Show all titles','list','soft','all'):btn('showSources','Show only mine','list','soft','mine'))+'</div>':'')
}
// The answer comes first, large, for the titles the owner saved or follows.
function newerResult(){
 if(desk.busy)return '<div class="nvTop unchecked"><span class="nvIcon">'+icon('search',30)+'</span><div class="grow"><h2>Checking…</h2><p>Vault asks each project for its newest version. This takes a moment.</p></div></div>';
 const {titles}=newerList('mine',''),n={};
 for(const {key} of titles)n[key]=(n[key]||0)+1;
 const checked=titles.filter(({x})=>x.at).map(({x})=>x.at),count=k=>n[k]||0;
 const waiting=count('unchecked')+count('failed'),odd=count('hold')+count('unsure'),need=(n,what)=>newerCount(n,'title')+(n===1?' needs ':' need ')+what;
 const names=key=>titles.filter(t=>t.key===key).map(t=>t.name).slice(0,3).join(', ')+(count(key)>3?' and '+(count(key)-3)+' more':'');
 const [look,title,text]=!titles.length?['unchecked','Nothing to check yet','Save or follow a title first. It appears here.']:
  count('newer')?['newer',newerCount(count('newer'),'newer version'),names('newer')]:
  !checked.length?count('failed')?['failed','Couldn’t check','See the reason next to each title.']:['unchecked','Nothing checked yet','Vault doesn’t know yet if there is anything newer.']:
  count('queue')?['queue',newerCount(count('queue'),'newer version')+' in Downloads',names('queue')]:
  waiting?['unchecked','No newer version found',need(waiting,'a check')+'.']:odd?['unsure','No newer version found',need(odd,'a closer look')+'.']:['same','Everything is up to date','There is no newer version of your '+newerCount(titles.length,'title')+'.'];
 // The rest in small counts, unless the headline says it all.
 const others=['same','queue','gone','unsure','unchecked','failed','hold'].filter(count);
 const chips=others.map(k=>'<span class="nvMark '+k+'">'+icon(newerMarks[k][0],16)+
  count(k)+' '+{same:'up to date',queue:'in Downloads',gone:'no longer offered',unsure:'couldn’t compare',unchecked:'not checked yet',failed:'couldn’t check',hold:'with a source conflict'}[k]+'</span>').join('');
 return '<div class="nvTop '+look+'"><span class="nvIcon">'+icon(newerMarks[look][0],30)+'</span><div class="grow"><h2>'+title+'</h2><p>'+esc(text)+'</p>'+
  (checked.length?'<small>Last checked '+esc(stampText(Math.max(...checked)))+'</small>':'')+'</div></div>'+(checked.length&&others.some(k=>k!==look)?'<div class="nvChips">'+chips+'</div>':'')
}
const newerOnline=()=>canDiscover()&&!state.temporary;
function newerOffline(why){
 return state.preview||state.temporary?'<p class="notice">This is a preview. Open the regular app to look for newer versions.</p>':
  '<div class="notice">Vault is in '+esc(labelMode(state.mode))+' mode. '+why+' needs Online mode. '+btn('network','Network settings','cloud','soft')+'</div>'
}
function checkStatus(){
 return desk.progress||desk.busy?'<div class="nvProgress"><div class="row"><b role="status">'+esc(desk.progress)+'</b>'+(desk.busy?btn('stopChecks','Stop','close','soft'):'')+'</div>'+(desk.busy&&desk.total?bar(desk.done,desk.total):'')+'</div>':''
}
function updateMonitor(){
 const again=(feed.newer||[]).some(x=>x.at),hidden=load('ignore',[]).length;
 const list=[['mine','Saved or followed'],['all','All titles'],['newer','Newer versions'],['watch','Following'],['models','Hugging Face'],['github','GitHub'],['failed','Couldn’t check']];
 return '<section class="section sourceIntro">'+newerResult()+'<div id="checkStatus">'+checkStatus()+'</div>'+
  (desk.busy?'':newerOnline()?'<div class="actions">'+btn('reviewChecks',again?'Check again':'Check for newer versions','search','primary')+'</div>':newerOffline('Checking'))+
  '<p>Vault compares your files with what GitHub and Hugging Face offer now. It looks only when you ask. Nothing downloads, and your saved files stay as they are.</p></section>'+
  '<div class="section"><div class="srcFilter"><label class="search">'+icon('search')+'<input aria-label="Filter titles" type="search" id="repoFilter" placeholder="Filter by title or project" value="'+esc(desk.query)+'"></label><select aria-label="Show" id="repoScope">'+
  list.map(([v,label])=>'<option value="'+v+'"'+(v===desk.filter?' selected':'')+'>'+label+'</option>').join('')+'</select>'+(hidden?btn('resetHidden','Show hidden ('+hidden+')','','soft'):'')+'</div><div id="monitorRows">'+monitorRows()+'</div>'+
  '<p class="mfNote">Vault can’t check books and the Python installer here. They come from other websites.</p><div class="actions"><small>Looking for a newer model family, such as Qwen 4 after Qwen 3.8?</small>'+generationShortcut()+'</div></div>'
}
function checkPrompt(keys){
 if(desk.busy||!newerOnline())return;
 if(!keys.length)return toast(desk.filter==='mine'&&!desk.query?'Nothing to check yet. Save or follow a title first.':'There is nothing to check in this list.');
 desk.toCheck=keys.slice();
 const names=keys.map(key=>'<div class="line"><b class="grow">'+esc(key.slice(key.indexOf(':')+1))+'</b><small>'+newerSite(key)+'</small></div>').join('');
 show('<div class="inside review"><h2>Check '+newerCount(keys.length,'project')+'?</h2><p>Vault asks for the newest version of each project below. GitHub and Hugging Face see these names and your IP address, nothing else about you or this PC. No files download.</p>'+
  '<div class="actions">'+btn('runChecks','Check now','search','primary')+btn('close','Cancel')+'</div><div class="summary spaced">'+names+'</div>'+
  '<p>These websites answer only so many requests an hour. If one stops, Vault stops asking it too, and you can check the rest later.</p>'+metadataNotice(trustRow('Address','api.github.com, huggingface.co'))+'</div>')
}
async function runChecks(){
 if(!desk.toCheck?.length||desk.busy||!canDiscover())return;
 const batch=desk.toCheck.slice(),publishers=batch[0].startsWith('publisher:');
 Object.assign(desk,{toCheck:null,busy:true,stop:false,done:0,total:batch.length});
 $('#modal').close();
 const refused={},paused=new Set();
 let failed=0,skipped=0;
 const report=message=>{desk.progress=message;if($('#checkStatus'))$('#checkStatus').innerHTML=checkStatus()};
 if(page==='updates')mountDiscovery($('#panel'),page);
 try{
   for(const key of batch){
     if(desk.stop||!canDiscover())break;
     const [source,repo]=key.split(':');
     // Two refusals in a row: the website wants a pause. Asking on would not help.
     if(refused[source]>1){paused.add(newerSite(key));skipped++;continue}
     report('Checking '+(desk.done+skipped+1)+' of '+batch.length+' · '+repo);
     if(source==='publisher'){
        try{await call('refresh',{source:'models',term:repo,approved:true})}
        catch(e){failed++;if(!canDiscover())break;toast(repo+' · '+e.message)}
     }else{
        const result=await call('checkSource',{source,repo,approved:true});
        if(!result.available)failed++;
        refused[source]=result.why==='limit'?(refused[source]||0)+1:0
     }
     desk.done++
   }
 }finally{
   Object.assign(desk,{busy:false,progress:''});
   const ended=desk.done===batch.length?'':desk.done+' of '+batch.length+' checked.';
   if(publishers)report((ended?'Stopped':'Finished')+' · '+desk.done+' checked · '+failed+' unavailable');
   else{
     feed=await data('/api/discover');syncNewer(feed.newer);
     const asked=new Set(batch),map=sources();
     const found=feed.newer.filter(x=>x.files.some(f=>asked.has(f.source))&&newerKey(x,map)==='newer').length;
     // The page shows the result itself. Only an early end needs a line there.
     report([ended,skipped?[...paused].join(' and ')+(paused.size>1?' are':' is')+' limiting requests. Check the rest in an hour.':''].filter(Boolean).join(' '));
     toast([ended||'Check finished.',found?newerCount(found,'newer version')+' found.':desk.done>failed?'No newer version found.':'',failed?newerCount(failed,'project')+' couldn’t be checked.':''].filter(Boolean).join(' '))
   }
   if(['updates','models'].includes(page))await panel()
 }
}

// The result for one project, at the top of its details.
function newerBoxes(key,map){
 const rows=(feed.newer||[]).filter(x=>x.sources.includes(key)).map(x=>({x,k:newerKey(x,map)}));
 const shown=rows.filter(({x})=>newerMine(x)),list=shown.length?shown:rows;
 return list.map(({x,k})=>{
   const others=x.sources.filter(s=>s!==key);
   return '<div class="nvBox '+k+'">'+newerMark(k)+'<div class="grow"><b>'+esc(newerName(x))+'</b>'+newerText(x,k).map(t=>'<small>'+esc(t)+'</small>').join('')+'</div>'+(k==='newer'&&x.files.some(f=>f.add)?newerButton(x):'')+'</div>'+
    (others.length?'<p class="mfNote">Other parts of this title come from '+others.map(s=>btn('openSource',s.slice(s.indexOf(':')+1),'','soft',s)).join(' ')+'</p>':'')
 }).join('')
}
// A short line in the details of a title, saved or not, wherever it is opened.
function newerNote(id){
 const x=newerLine(id);
 return x?'<div class="nvBox newer">'+newerMark('newer')+'<div class="grow">'+newerText(x,'newer').map(t=>'<small>'+esc(t)+'</small>').join('')+'</div>'+(x.files.some(f=>f.add)?newerButton(x):'')+'</div>':''
}
// The same titles at the top of Download & Store, ready to get.
function newerShelf(){
 const rows=newerSaved().filter(x=>x.files.some(f=>f.add));
 if(!rows.length)return '';
 return '<section class="nvShelf"><h3>'+icon('up',20)+newerCount(rows.length,'newer version')+'</h3>'+rows.slice(0,3).map(x=>
  '<div class="nvBox newer"><div class="grow"><b>'+esc(newerName(x))+'</b>'+newerText(x,'newer').map(t=>'<small>'+esc(t)+'</small>').join('')+'</div>'+newerButton(x)+'</div>').join('')+
  '<div class="row"><small>For titles you saved or follow. You review the source, size and folder first. The copy you have stays where it is.</small>'+btn('page',rows.length>3?'Show all '+rows.length:'Newer versions','right','soft','updates')+'</div></section>'
}
function drawNewerShelf(){
 const host=$('#storeNewer');
 if(!host)return;
 const html=newerShelf();
 if(host.nvSource!==html){host.innerHTML=html;host.nvSource=html}
}

const newerFrame=(x,body,actions)=>'<div class="inside review nvDialog"><div class="label">Newer version</div><h2>'+esc(newerName(x))+'</h2>'+
 '<p>'+esc([newerHave(x.have),newerWhat(x)].filter(Boolean).join(' · '))+'</p>'+body+'<div class="actions spaced">'+actions+'</div></div>';
// The button leads to Download & Store. There, Vault reads the release page and
// shows one review. Nothing is saved or downloaded before the approval.
async function getNewer(id){
 const x=newerLine(id),close=btn('close','Close');
 if(!x)throw Error('This list changed. Open Newer versions again.');
 if(page!=='store')navigate('store');
 const next=x.files.find(f=>f.add);
 if(!next)return show(newerFrame(x,'<p>'+esc(newerWhy(x))+'</p>',btn('openSource','Details','right','soft',x.sources[0])+close));
 if(!newerOnline())return show(newerFrame(x,newerOffline('Getting a new version'),close));
 const source=next.source,[kind,repo]=source.split(':'),ticket=++finding.ticket;
 pendingDownload=null;
 show(newerFrame(x,'<p role="status" id="nvLoading">Reading the page of '+esc(repo)+' on '+newerSite(source)+'… No files download.</p>',btn('close','Cancel')));
 let failed='';
 try{await call('release',{source:kind,repo,approved:true})}catch(error){failed=error.message}
 feed=await data('/api/discover');syncNewer(feed.newer);
 if(ticket!==finding.ticket||!$('#modal').open||!$('#nvLoading'))return;
 if(failed){
   const row=(feed.newer||[]).find(r=>r.id===id),known=row&&row.failed!==null;
   return show(newerFrame(x,'<p class="warning">'+esc(known?newerReason(row):failed)+'</p>'+(known?'<p class="canCopy"><small>'+esc(failed)+'</small></p>':'')+'<p>Nothing was downloaded.</p>',btn('newer-get','Try again','recover','primary',id)+close))
 }
 await reviewNewer(id,source)
}
async function reviewNewer(id,source,once=true){
 const x=newerLine(id),v=(feed.reviews||[]).find(r=>topicKey(r.kind,r.repo).toLowerCase()===source.toLowerCase());
 if(!x)throw Error('This list changed. Open Newer versions again.');
 const wanted=x.files.filter(f=>f.source===source&&f.add);
 const picks=(v?.options||[]).filter(o=>wanted.some(f=>o.files.some(p=>p.url===f.url)));
 if(!picks.length||!listingCurrent(v)){
   const why=v&&(sourceConflicts({review:v})?'This project changed in a way that doesn’t match its earlier record. Your saved files were kept. Open Details to see why.':
     (v.excluded||[]).find(e=>wanted.some(f=>f.name===e.file))?.reason);
   return show(newerFrame(x,'<p class="warning">'+esc(why||'The project page no longer offers this file. Your saved files were kept.')+'</p><p>Nothing was downloaded.</p>',btn('openSource','Details','right','soft',source)+btn('close','Close')))
 }
 const ids=picks.map(o=>o.id),ticket=++deck.review;
 pendingDownload=null;
 // Taken off the list earlier: put it back, so it can be reviewed again.
 for(const key of ids)if(deskHeld(key))feed.layout=await call('queueEdit',{op:'restore',id:key,before:'',revision:deckLayout().revision,seq:state.job.seq});
 const fields={ids,onlySelected:once,pick:v.token},view=await call('reviewDownload',fields);
 if(ticket!==deck.review)return;
 if(view.ids.join(',')!==ids.join(',')||view.mode!==state.mode||view.onlySelected!==once)throw Error('Settings changed. Choose Get new version again.');
 const more=new Set(x.files.filter(f=>f.add).map(f=>f.source)).size>1;
 const facts=[['New version',wanted[0].tag?wanted[0].tag+(newerDay(wanted[0].published)?', '+newerDay(wanted[0].published):''):'Replaced by the publisher'],
  ...(x.have?[[{disk:'You have',queue:'In Downloads',list:'On Vault’s list'}[newerPlace(x.have.id)],(x.have.tag||'An earlier file')+(newerPlace(x.have.id)==='disk'?'. It stays where it is.':'')]]:[])];
 const rows=picks.map(o=>({id:o.id,x:o,info:additionInfo(o),c:missingCheck}));
 const content=batchScreen(view,rows,null,{...v,newer:{title:newerName(x),facts,more}});
 if(content.includes('data-act="approveTransfer"'))pendingDownload={fields,token:view.token};
 batchRequest={pick:true};finding.repo=v.repo;finding.choice={id:ids[0],once,ids,review:v.token,newer:{id,source}};
 show(content)
}
async function newerAction(action,id,b){
 if(action!=='get')return;
 b.disabled=true;
 try{await getNewer(id)}finally{b.disabled=false}
}
