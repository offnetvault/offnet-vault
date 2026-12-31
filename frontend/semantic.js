'use strict';
// Book index workers are driven by this tab. Each response is a committed
// four-title checkpoint, so no automatic launch or restart is necessary.
const meaning={on:false,id:'devdocs-6',info:null,loading:false,issue:'',selected:null,budget:12,timing:null,plan:null,running:false,pause:false,note:'',querying:false,ticket:0};
function modeToggle(){
 return '<div class="searchModes" role="group" aria-label="Search method">'+['Keywords','Semantic'].map((name,i)=>'<button data-act="changeSearch" data-id="'+i+'" aria-pressed="'+(meaning.on===!!i)+'"'+(meaning.running||meaning.querying||study.asking||study.busy?' disabled':'')+'>'+icon(i?'ai':'search',16)+name+'</button>').join('')+'</div>'
}
const vectorSession=()=>state.launcher?.phase==='ready'&&state.launcher.id==='embed'&&state.launcher.active?state.launcher.session:null;
const savedMeaning=()=>meaning.info?.saved.find(x=>x.id===meaning.id);
const validIndexes=()=>(meaning.info?.saved||[]).filter(x=>x.passages>0&&by[x.id]&&ready(x.id)&&(x.id!==meaning.id||x.signature===meaning.info.signature));
function activeIndexes(){return validIndexes().filter(x=>meaning.selected?.includes(x.id))}
function semanticModel(){
 const v=state.launcher;
 if(state.preview)return '<div class="meaningBanner">'+icon('verify')+'<div><b>Offline preview</b><small>'+(onLinux?'Open the regular app':'Use Open Vault.cmd')+' to review the stored search model and create a local index. Keyword search is available here.</small></div></div>';
 if(v?.active&&v.id==='embed'){
    const ready=!!vectorSession();
    const sub=ready?placementLabel(v):v.phase==='checking'?'Verifying '+size(v.checked)+' of '+size(v.size):v.phase==='stopping'?'Stopping…':'Checking and loading model…';
    return '<div class="meaningBanner">'+icon('ai')+'<div><b>'+esc(v.name)+'</b><small role="status">'+esc(sub)+'</small></div>'+
      (v.phase!=='stopping'&&!meaning.running&&!meaning.querying?btn('stopVaultModel',ready?'Stop model':'Cancel launch','close','soft',v.session):'')+'</div>'
 }
 if(v?.active)return '<div class="meaningBanner">'+icon('ai')+'<div><b>'+esc(v.name)+' is running</b><small>Stop the chat model in Local AI before switching to search.</small></div>'+btn('page','Local AI','right','soft','localAI')+'</div>';
 if(!by.embed||!ready('embed'))return '<p>The original Qwen3 embedding model is missing or incomplete.</p>'+btn('detail','View model','ai','soft','embed');
 return '<div class="meaningBanner">'+icon('ai')+'<div><b>Qwen3 Embedding · 0.6B</b><small>Search only · 639 MB on disk</small></div><select aria-label="Search runtime" id="meaningEngine"><option value="cpu">CPU</option><option value="vulkan"'+(runner.backend==='vulkan'?' selected':'')+'>Vulkan · GPU</option></select>'+btn('reviewEmbed','Review launch','verify','soft')+'</div>'+(v?.message?'<p class="warning">'+esc(v.message)+'</p>':'')
}
function indexEstimate(count,info=meaning.info){
 if(!info||!count)return '';
 const wide=info.coverage==='wide',passages=count*(wide?6:2);
 const bytes=passages*(info.vectorBytes||1024);
 const sample=meaning.timing;
 const measured=sample&&sample.signature===info.signature&&sample.session===vectorSession()&&sample.titles>0;
 const secs=measured?Math.max(1,Math.ceil(count*sample.elapsed/sample.titles/1000)):0;
 const timeText=!secs?'After first batch':secs<60?'~'+secs+' sec':secs<3600?'~'+Math.ceil(secs/60)+' min':'~'+(secs/3600).toFixed(1)+' hr';
 const cell=(value,label)=>'<div><small>'+label+'</small><b>'+esc(value)+'</b></div>';
 return '<div class="indexEstimate">'+cell('Up to '+passages.toLocaleString(),'Passages')+cell('Up to '+size(bytes),'Vector data')+cell(timeText,'Estimated time')+'</div>'+
  '<small>Additional space depends on titles, paths and database overhead. '+(measured?'Time is based on '+sample.titles+' titles on this model session.':'Try 12 titles for a local time estimate.')+'</small>'
}
function selectCoverage(value){
 const m=meaning,info=m.info;
 if(!info?.profiles||!['intro','wide'].includes(value)||m.running||m.loading||m.querying||savedMeaning())return;
 info.coverage=value;info.signature=info.profiles[value];m.plan=null;m.note='';refreshMeaning()
}
function indexBlock(books){
 const m=meaning,v=m.info,r=savedMeaning();
 const stale=r&&r.signature!==v.signature;
 const pos=r?.pos||0,end=Math.min(v?.total||0,v?.limit||0);
 const lock=m.running||m.querying||m.loading?' disabled':'';
 const blocked=!!lock||!v||!vectorSession()||stale||pos>=end||state.job?.active;
 let stats='';
 if(v)stats='<div class="row deviceHead"><b>'+pos.toLocaleString()+' / '+v.total.toLocaleString()+' titles scanned</b><small>'+(r?.passages||0).toLocaleString()+' passages · '+(r?.skipped||0)+' skipped</small></div>'+
    bar(pos,v.total)+(stale?'<p class="warning">The book or index format changed. Clear this book’s index before rebuilding.</p>':pos>=end?'<p>'+(pos<v.total?'Reached the '+end.toLocaleString()+' title limit.':'All titles scanned. Search covers the sampled passages only.')+'</p>':'');
 const count=Math.min(m.budget,Math.max(0,end-pos)),wide=v?.coverage==='wide';
 const remaining=m.running&&m.until?Math.max(0,m.until-pos):count;
 const coverage='<label>Article coverage<select id="meaningCoverage"'+(r||!v?.profiles?' disabled':lock)+'><option value="intro"'+(wide?'':' selected')+'>Opening · 2 passages</option><option value="wide"'+(wide?' selected':'')+'>Wider · 6 passages</option></select></label>';
 return '<section class="section semanticBuild" id="semanticBuild"><div class="row deviceHead"><h3>Book index</h3><small>Saved with Vault settings</small></div>'+
   '<p>'+(wide?'Sample the opening and up to four later passages through the end of the extracted text.':'Sample up to two passages from the start of each article.')+' Each article uses up to 1 MiB of source data. Keyword search still works across the book.</p>'+
   '<div class="serverInput"><label>Book<select id="meaningBook"'+lock+'>'+books.map(x=>'<option value="'+esc(x.id)+'"'+(m.id===x.id?' selected':'')+'>'+esc(x.name)+'</option>').join('')+'</select></label>'+
   coverage+'<label>Titles per run<select id="meaningCount"'+lock+'>'+[12,100,500].map(n=>'<option'+(n===m.budget?' selected':'')+'>'+n+'</option>').join('')+'</select></label></div>'+
   (m.loading?'<small role="status">Reading title count…</small>':stats)+
   (r&&!stale?'<small>Coverage is fixed for this index. Changing it requires clearing this book’s index.</small>':'')+
   (stale?'':indexEstimate(remaining,v))+
   (m.issue?'<p class="warning" role="alert">'+esc(m.issue)+'</p>':'')+
   (m.note?'<p role="status">'+esc(m.note)+'</p>':'')+
   '<div class="actions spaced">'+(m.running?btn('pauseIndex',m.pause?'Pausing…':'Pause','pause','soft'):
    (count&&!stale?'<button class="primary" data-act="indexReview"'+(blocked?' disabled':'')+'>'+icon('plus')+'Index next '+count+'</button>':'')+
    (!vectorSession()&&!stale&&count?'<small>Launch the search model first.</small>':'')+
    (r&&!lock?btn('clearReview','Clear index','','soft'):'')+
    (m.issue?btn('reloadIndex','Refresh','recover','soft'):'') )+'</div></section>'
}
function semanticScreen(books){
 const m=meaning;
 if(!books.some(x=>x.id===m.id)){m.id=books[0].id;m.info=null}
 const canSearch=!!vectorSession()&&activeIndexes().length&&!m.running&&!m.loading&&!m.querying&&!study.asking;
 const options=validIndexes().map(r=>'<label><input type="checkbox" name="semanticVolume" value="'+esc(r.id)+'"'+(m.selected?.includes(r.id)?' checked':'')+(m.querying||m.running?' disabled':'')+'>'+esc(by[r.id].name)+'<small>'+r.passages+' passages</small></label>').join('');
 return modeToggle()+'<section class="section lens studio studySearch">'+studioWave()+'<div class="label">'+icon('ai',17)+' Local semantic search</div><h2>Search by meaning</h2><p>Describe what you want to find. Queries go to the embedding model on this PC.</p>'+
   semanticModel()+(state.preview?'':'<form id="meaningQuery" class="lookup"><label>'+icon('search',21)+'<input id="question" type="search" aria-label="Search indexed passages" placeholder="How do I install a compiler?" autocomplete="off" maxlength="240" value="'+esc(study.draft)+'"'+(m.querying||study.asking?' disabled':'')+'></label><button type="submit" class="primary"'+(canSearch?'':' disabled')+'>'+(m.querying?'Searching…':'Find passages')+'</button></form>'+
   '<div class="meaningChoices">'+(study.question?btn('jumpIndex','Book index','down','soft'):'')+(options||'<small>Start with a small sample in Book index below.</small>')+'</div>')+'</section>'+
   (state.preview?'':(study.question&&!m.running?'<div id="passages">'+passagesHTML()+'</div>':'')+indexBlock(books))
}
function refreshMeaning(){
 if(page==='study'&&meaning.on)drawStudy(true)
}
function bindMeaning(){
 if(state.preview)return;
 const m=meaning;
 bindPair();
 if($('#meaningEngine'))$('#meaningEngine').onchange=e=>runner.backend=e.target.value;
 $('#meaningBook').onchange=e=>{m.id=e.target.value;m.note='';loadMeaning()};
 if($('#meaningCoverage'))$('#meaningCoverage').onchange=e=>selectCoverage(e.target.value);
 $('#meaningCount').onchange=e=>{m.budget=Number(e.target.value);refreshMeaning()};
 $('#question').oninput=e=>study.draft=e.target.value;
 $('#meaningQuery').onsubmit=e=>{e.preventDefault();findMeaning().catch(e=>toast(e.message))};
 for(const x of $$('input[name=semanticVolume]'))x.onchange=()=>{
    const selected=$$('input[name=semanticVolume]:checked').map(el=>el.value);
    if(selected.length>6){x.checked=false;toast('Search up to six books at once.');return}
    m.selected=selected;refreshMeaning();
 };
 if(!m.info&&!m.issue&&!m.loading)loadMeaning()
}
async function loadMeaning(){
 const m=meaning,k=++m.ticket;
 m.loading=true;m.issue='';m.info=null;refreshMeaning();
 try{
   const info=await call('semanticInfo',{id:m.id});
   if(k!==m.ticket)return;
   m.info=info;
   const ids=validIndexes().map(x=>x.id);
   m.selected=m.selected===null?ids.slice(0,6):m.selected.filter(x=>ids.includes(x))
 }catch(e){if(k===m.ticket)m.issue=e.message}
 finally{if(k===m.ticket){m.loading=false;refreshMeaning()}}
}
function changeSearch(on){
 if(study.asking||study.busy||meaning.querying||meaning.running||meaning.on===on)return;
 meaning.on=on;
 clearStudyAnswer();Object.assign(study,{hits:[],terms:[],found:[],chosen:[],previous:null,question:'',progress:'',errors:[],similarities:null});
 drawStudy(true)
}
async function findMeaning(){
 const m=meaning, question=study.draft.trim(),session=vectorSession();
 if(m.running||m.loading||m.querying||study.asking||state.preview)return;
 const books=activeIndexes().map(r=>r.id);
 if(!session||!books.length||question.length<2)throw Error('Launch the search model, choose indexed books and enter a question.');
 m.querying=true;refreshMeaning();
 try{
    const r=await call('semanticSearch',{question,session,books,consent:true});
    clearStudyAnswer();
    const count=r.books.reduce((sum,b)=>sum+b.passages,0);
    Object.assign(study,{question,draft:question,hits:[],terms:[],found:r.sources,similarities:r.scores,locations:r.locations||null,chosen:defaultPassages(r.sources),previous:null,errors:[],
       progress:'Ranked by similarity across '+count.toLocaleString()+' indexed passages · Each book with results gets at least one place. Higher scores suggest closer matches.'})
 }finally{m.querying=false;refreshMeaning()}
}
function reviewIndex(clear){
 const m=meaning,info=m.info,r=savedMeaning();
 if(m.running||m.querying||!info||state.preview)return;
 const pos=r?.pos||0;
 const end=Math.min(info.total,info.limit,pos+m.budget);
 if(clear&&!r)return;
 if(!clear&&(!vectorSession()||end<=pos||r&&r.signature!==info.signature))throw Error('Review the current model and book.');
 const coverage=info.coverage||'intro';
 m.plan={id:info.id,signature:clear?r.signature:info.signature,coverage,pos,end,session:vectorSession(),clear};
 const details=clear?'Remove the '+r.passages+' saved search passages for this book from Vault’s index. The original book and other indexes stay in place.':
 'Scan titles '+(pos+1)+' through '+end+' in title order. The local model receives the article titles and '+(coverage==='wide'?'up to six passages sampled across the extracted text':'up to two introductory passages')+' per article. Vault saves vectors, article titles, paths and checksums in its settings database. It never sends the text to an online service.'+
 ' Progress is saved every four titles. You can pause between batches. The current limit is '+info.limit.toLocaleString()+' titles per book.';
 show('<div class="inside review"><div class="label">'+(clear?'Clear this index':'Build local index')+'</div><h2>'+esc(by[info.id].name)+'</h2><p>'+details+'</p>'+(clear?'':indexEstimate(end-pos,info))+'<div class="actions spaced">'+btn('confirmIndex',clear?'Clear this index':'Start indexing',clear?'close':'ai','primary')+btn('close','Cancel')+'</div></div>')
}
async function runPlan(){
 const m=meaning,p=m.plan;
 if(!p||m.running||m.querying||state.preview)return;
 m.plan=null;$('#modal').close();
 if(p.id!==m.id||p.pos!==(savedMeaning()?.pos||0)||!p.clear&&(p.session!==vectorSession()||p.signature!==m.info?.signature||p.end!==Math.min(m.info.total,m.info.limit,p.pos+m.budget)))throw Error('Selection changed. Review the index again.');
 m.running=true;m.until=p.end;m.pause=false;m.issue='';m.note='Preparing…';refreshMeaning();
 const fields={id:p.id,signature:p.signature,consent:true};
 try{
    if(p.clear){
       await call('semanticClear',{...fields,pos:p.pos});
       m.note='Index cleared for this book.';m.timing=null;
       clearStudyAnswer();Object.assign(study,{question:'',found:[],chosen:[],previous:null,similarities:null});
    }else{
       let pos=p.pos;
       while(pos<p.end&&!m.pause){
          const start=Date.now();
          const row=await call('semanticBatch',{...fields,pos,session:p.session,coverage:p.coverage,end:p.end});
          if(row.signature!==p.signature||row.id!==p.id||!Number.isInteger(row.pos)||row.pos<=pos||row.pos>p.end)throw Error('Unexpected position. Refresh the book.');
          if(m.timing?.signature!==p.signature||m.timing?.session!==p.session)m.timing={signature:p.signature,session:p.session,elapsed:0,titles:0};
          m.timing.elapsed+=Math.max(1,Date.now()-start);
          m.timing.titles+=row.pos-pos;
          pos=row.pos;
          m.info.saved=m.info.saved.filter(r=>r.id!==p.id).concat(row);
          m.note='Indexing · '+(pos-p.pos)+' of '+(p.end-p.pos)+' titles scanned';
          if(!m.selected.includes(row.id)&&m.selected.length<6)m.selected.push(row.id);
          refreshMeaning()
       }
       m.note=(pos<p.end?'Paused':'Run complete')+' · Saved through title '+pos.toLocaleString()+'.'
    }
 }catch(e){m.note='Stopped · '+e.message}
 finally{m.running=false;m.until=null;m.pause=false;await loadMeaning()}
}
async function semanticAction(a,id,b){
 const m=meaning;
 if(a==='jumpIndex'){$('#semanticBuild')?.scrollIntoView({block:'start'});return}
 if(a==='changeSearch'){changeSearch(id==='1');return}
 if(a==='openMeaning'){navigate('study');changeSearch(true);return}
 if(state.preview)return;
 if(a==='pauseIndex'){m.pause=true;refreshMeaning();return}
 if(m.running||m.querying)return;
 if(a==='reviewEmbed'){
    b.disabled=true;
    try{
       const backend=runner.backend,review=await call('reviewModel',{id:'embed',backend});
       if(page==='study'&&m.on&&backend===runner.backend){runner.review=review;show(launchReview(review))}
    }finally{b.disabled=false}
 }else if(a==='indexReview'||a==='clearReview')reviewIndex(a==='clearReview');
 else if(a==='confirmIndex')await runPlan();
 else if(a==='reloadIndex'){m.note='';await loadMeaning()}
}
