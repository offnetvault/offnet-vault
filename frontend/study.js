'use strict';
// Search and answer state stays in this tab. Only the user's saved hardware profiles persist.
const study={deep:false,hits:[],terms:[],question:'',draft:'',books:null,found:[],chosen:[],previous:null,comparison:null,errors:[],answer:'',cites:[],evidence:[],references:[],respondent:'',busy:false,asking:false,progress:'',token:0};
function availableBooks(){
 return items.filter(x=>x.type==='read'&&ready(x.id)&&x.files.length===1&&x.files[0].path.endsWith('.zim'))
}
function initialBooks(books){
 const ids=new Set(books.map(x=>x.id));
 return [...new Set(['wiki','devdocs-6','repair-0',...ids])].filter(k=>ids.has(k)).slice(0,3)
}
function libraryScreen(){
 const books=availableBooks();
 if(!state.reader||!books.length)return '<div class="section"><h2>Ask your library</h2><p>'+(state.reader?'You need at least one complete ZIM book to search.':'This build needs the native reader files alongside the app.')+'</p>'+btn('page','Reading room','read','','read')+'</div>';
 if(meaning.on)return semanticScreen(books);
 if(study.books===null)study.books=initialBooks(books);
 study.books=study.books.filter(k=>books.some(x=>x.id===k));
 const disabled=study.busy||study.asking?' disabled':'';
 return modeToggle()+'<section class="lens section studio studySearch">'+studioWave()+'<div class="label">'+icon('read',17)+' On this drive</div><h2>Search your books</h2><p>Find passages first. You choose what to send to a local model.</p>'+
 '<form id="bookSearch" class="lookup"><label>'+icon('search',21)+'<input type="search" autocomplete="off" id="question" aria-label="Search saved books" placeholder="Try solar system or Python tuples" maxlength="240" value="'+esc(study.draft)+'"'+disabled+'></label><button class="primary" type="submit"'+disabled+'>Find sources</button></form>'+
 '<label class="deepSearch"><input type="checkbox" id="deepSearch"'+(study.deep?' checked':'')+disabled+'> Search article text even when titles match <small>More results · Slower on HDD</small></label>'+
 '<div class="studyModel">'+btn('page',localChat.selection?chatModelLabel(selectedChat()):'Local AI','ai','soft','localAI','Choose a local model')+'</div><details class="volumes"><summary><span id="volumeCount">'+study.books.length+' of '+books.length+' books selected</span></summary><div class="actions">'+btn('chooseBooks','All available','','soft','all')+btn('chooseBooks','Clear','','soft','none')+'</div><div class="volGrid">'+books.map(x=>'<label><input type="checkbox" name="volume" value="'+esc(x.id)+'"'+(study.books.includes(x.id)?' checked':'')+disabled+'>'+esc(x.name)+'</label>').join('')+'</div></details></section>'+
 '<div id="passages">'+passagesHTML()+'</div>'
}
function mountLibrary(el){
 el.innerHTML=libraryScreen();
 if(meaning.on){if($('#meaningQuery'))bindMeaning();return}
 if(!$('#bookSearch'))return;
 bindPair();
 $('#deepSearch').onchange=e=>study.deep=e.target.checked;
 $('#question').oninput=e=>study.draft=e.target.value;
 $('#bookSearch').onsubmit=e=>{e.preventDefault();searchVolumes().catch(e=>toast(e.message))};
 for(const box of $$('input[name=volume]'))box.onchange=()=>{
    study.books=$$('input[name=volume]:checked').map(x=>x.value);
    $('#volumeCount').textContent=study.books.length+' of '+availableBooks().length+' books selected'
 }
}
function drawStudy(remount=false){
 if(page!=='study')return;
 if(remount)mountLibrary($('#panel'));
 else if($('#passages')){$('#passages').innerHTML=passagesHTML();bindPair()}
}
function linkedAnswer(s,cites){
 return esc(s).replace(/\[(\d+)\]/g,(token,n)=>{
    const i=cites[Number(n)-1];
    return i===undefined?token:btn('viewSource',token,'','footnote',i,'Open cited article '+n)
 })
}
function highlightMatch(text){
 const words=new Set((study.terms||[]).map(x=>x.toLowerCase()));
 return String(text).split(/([\p{L}\p{N}]+)/u).map(token=>{
    const low=token.toLowerCase();
    const match=words.has(low)||(low.length>3&&low.endsWith('s')&&words.has(low.slice(0,-1)))||(low.length>=3&&words.has(low+'s'));
    return match?'<mark>'+esc(token)+'</mark>':esc(token)
 }).join('')
}
function addMatches(data){
 study.terms=data.terms||study.terms;
 data.sources.forEach((source,i)=>study.hits.push({source,score:data.scores?.[i]||0}));
 study.hits.sort((a,b)=>b.score-a.score);
 study.found=study.hits.map(h=>h.source)
}
function clearStudyAnswer(){
 Object.assign(study,{answer:'',cites:[],evidence:[],references:[],respondent:'',comparison:null});
 localReview=null
}
function showPair(){
 if(study.busy||study.asking||study.found.length<2)return;
 const first=study.chosen[0]??0;
 const order=[...new Set([...study.chosen,...study.found.keys()])];
 const second=study.chosen.length===2?study.chosen[1]:order.find(i=>study.found[i].id!==study.found[first].id)??order.find(i=>i!==first);
 study.previous=study.chosen.slice();study.chosen=[first,second];
 clearStudyAnswer();study.progress='';drawStudy()
}
function changeSide(side,index){
 if(!study.previous||study.asking||![0,1].includes(side)||!study.found[index]||study.chosen.includes(index))return;
 study.chosen[side]=index;clearStudyAnswer();study.progress='';drawStudy();
 $('#pair'+side)?.focus?.()
}
function bindPair(){
 if(!study.previous)return;
 for(const i of [0,1]){
    const select=$('#pair'+i);
    if(select)select.onchange=e=>changeSide(i,Number(e.target.value))
 }
}
function pairPanel(m){
 const captions={agree:'Similar answers',different:'Different contexts',conflict:'Possible conflict',unclear:'Not enough evidence'};
 const canAsk=!state.preview&&localChat.selection?.server==='managed'&&state.launcher?.phase==='ready'&&state.launcher.session===localChat.selection.model;
 const action=canAsk?btn('reviewAsk','Review with AI','ai','primary'):btn('page','Local AI','ai','soft','localAI');
 const quoteStatus=m.comparison?'<div class="pairSummary"><b>'+icon('ai',18)+' '+esc(captions[m.comparison.relationship]||captions.unclear)+'</b><small>'+esc(m.respondent)+' · Model assessment. Check the highlighted words and context.</small></div>':'';
 const cards=m.chosen.map((index,side)=>{
    const item=m.found[index];
    const options=m.found.map((x,i)=>'<option value="'+i+'"'+(i===index?' selected':'')+(i===m.chosen[1-side]?' disabled':'')+'>'+esc(by[x.id].name)+' · '+esc(x.title)+'</option>').join('');
    const quote=m.evidence.find(e=>e.number===side+1)?.quote;
    const pos=quote?item.excerpt.indexOf(quote):-1;
    const text=pos<0?highlightMatch(item.excerpt):esc(item.excerpt.slice(0,pos))+'<mark>'+esc(quote)+'</mark>'+esc(item.excerpt.slice(pos+quote.length));
    const answer=m.comparison?'<div class="pairAnswer"><small>Model reading</small>'+esc(m.comparison.summaries[side])+'</div>':'';
    return '<article class="section pairSide"><label for="pair'+side+'"><span>['+(side+1)+']</span> '+esc(by[item.id].name)+'</label><select id="pair'+side+'"'+(m.asking?' disabled':'')+'>'+options+'</select><h3>'+esc(item.title)+'</h3>'+sourceLocation(m,index)+answer+'<blockquote>'+text+'</blockquote>'+btn('viewSource','Read article','right','soft',index)+'</article>'
 }).join('');
 return '<div class="sourceHead"><div><h3>'+esc(m.question)+'</h3><small>Choose two passages to read side by side.</small></div><div class="actions">'+(m.asking?'':btn('leavePair','All passages','list','soft')+btn('saveNotes','Save sources','down','soft')+action)+'</div></div>'+
   quoteStatus+'<div class="pairGrid">'+cards+'</div>'+
   (canAsk||m.comparison?'':'<small>'+(state.preview?'Preview supports side-by-side reading.':'To compare with AI, select Ask your library on a running Vault model.')+'</small>')
}
function answerPanel(m){
 if(!m.answer)return '';
 const quotes=(m.evidence||[]).map(x=>{
    const index=m.cites[x.number-1],item=m.found[index];
    if(!item||!x.quote||!item.excerpt.includes(x.quote))return '';
    return '<div class="quoteRow"><div class="quoteHead"><b>['+x.number+'] '+esc(item.title)+'</b><small>'+esc(by[item.id].name)+'</small></div>'+
       sourceLocation(m,index)+'<blockquote>'+highlightMatch(x.quote)+'</blockquote>'+btn('viewSource','Read article','right','soft',index)+'</div>'
 }).join('');
 const label=quotes?'Quoted from your library':'Numbered sources';
 return '<article class="section synthesis"><div class="label">'+icon('ai',17)+' '+esc(m.respondent||'Local model')+'</div>'+
    '<p class="shortAnswer">'+linkedAnswer(m.answer,m.cites)+'</p>'+
    '<div class="quoteLabel">'+icon('read',17)+label+'</div>'+quotes+
    '<small>'+(quotes?'The model chose these lines. Open each article to check the answer in context.':'Only citation numbers were checked. Open each source to check the claims.')+'</small></article>'
}
function sourceLocation(m,index){
 const x=m.similarities&&m.locations?.[index];
 if(!x||![x.passage,x.start,x.end].every(Number.isSafeInteger)||x.start<1||x.start>x.end)return '';
 return '<small class="passageLocation" title="Position in the extracted article text">Passage '+x.passage.toLocaleString()+' · Characters '+x.start.toLocaleString()+'–'+x.end.toLocaleString()+'</small>'
}
function sourceNotes(){
 return {question:study.question,answer:study.answer,model:study.respondent||'',citations:study.cites.map(n=>n+1),
    ...(study.previous?{comparedSources:study.chosen.map(n=>n+1),comparison:study.comparison}:{}),
    references:study.references.map(number=>({number,source:study.cites[number-1]+1,quotes:study.evidence.filter(x=>x.number===number).map(x=>x.quote)})),
    sources:study.found.map((x,i)=>({...x,number:i+1,book:by[x.id].name,similarity:study.similarities?.[i],...(study.similarities&&study.locations?.[i]?{location:study.locations[i]}:{})}))}
}
function passagesHTML(){
 const m=study;
 if(!m.question)return '<div class="studyIntro">'+icon('verify',22)+'<div><b>Search works without an AI model</b><p>Open articles to check the original text. Your search stays in this tab. A local model is optional.</p></div></div>';
 const answer=answerPanel(m);
 const status='<div class="row studyStatus"><span role="status" aria-live="polite">'+esc(m.progress)+'</span>'+(m.busy?btn('haltSearch','Stop','','soft'):'')+'</div>';
 const issues=m.errors.length?'<details class="volumeErrors"><summary>'+m.errors.length+' search or model messages</summary>'+m.errors.map(e=>'<p>'+esc(e)+'</p>').join('')+'</details>':'';
 if(!m.found.length)return status+issues+(m.busy?'':'<div class="section"><h3>No passages for “'+esc(m.question)+'”</h3><p>Choose more books or try fewer words.</p></div>');
 if(m.previous&&!m.busy)return status+issues+pairPanel(m);
 const needsChat=meaning.on&&(!localChat.selection||state.launcher?.id==='embed');
 const controls=m.busy?'':'<div class="sourceHead"><div><h3>'+m.found.length+' passages for “'+esc(m.question)+'”</h3><small>'+m.chosen.length+' of 6 selected for an answer</small></div><div class="actions">'+(m.found.length>1&&!m.asking?btn('showPair','Compare two','list','soft'):'')+btn('saveNotes','Save sources','down','soft')+(state.preview?'<small>Source search only in preview</small>':needsChat?btn('page','Choose chat model','ai','soft','localAI'):btn('reviewAsk',m.asking?'Waiting for local model…':'Ask local model','ai','primary'))+'</div></div>';
 const cards=m.found.map((x,i)=>{
   const n=m.chosen.indexOf(i)+1;
   return '<article class="sourceCard'+(n?' chosen':'')+'"><div class="row"><label><input type="checkbox" aria-label="Select '+esc(x.title)+' for answer" data-act="toggleSource" data-id="'+i+'"'+(n?' checked':'')+(m.asking||m.busy||(!n&&m.chosen.length>=6)?' disabled':'')+'><span>'+esc(by[x.id].name)+'</span></label>'+(n?'<b class="refNum">['+n+']</b>':'')+'</div><h3>'+highlightMatch(x.title)+'</h3>'+(Number.isFinite(m.similarities?.[i])?'<div class="simScore">Similarity · '+m.similarities[i].toFixed(3)+'</div>':'')+sourceLocation(m,i)+'<p>'+highlightMatch(x.excerpt)+'</p>'+btn('viewSource','Read article','right','soft',i)+'</article>'
 }).join('');
 return status+issues+answer+controls+'<div class="sourceGrid">'+cards+'</div>'
}
async function searchVolumes(){
 if(study.busy||study.asking)return;
 const question=$('#question').value.trim(),ids=study.books.slice();
 if(question.length<2||!ids.length)throw Error('Enter a search and select at least one book.');
 const token=++study.token;let fullBooks=0;
 Object.assign(study,{question,draft:question,hits:[],terms:[],similarities:null,found:[],chosen:[],previous:null,comparison:null,errors:[],answer:'',cites:[],evidence:[],references:[],respondent:'',busy:true,progress:'Searching your drive…'});
 drawStudy(true);
 try{
   for(const [i,id] of ids.entries()){
     if(token!==study.token)return;
     study.progress='Searching '+(i+1)+' of '+ids.length+' · '+by[id].name;drawStudy();
     try{
        const data=await call('research',{id,question,deep:study.deep});
        if(token!==study.token)return;
        if(data.searchedFull)fullBooks++;
        addMatches(data)
     }catch(e){if(token===study.token)study.errors.push(by[id].name+' · '+e.message)}
   }
   study.progress='Searched '+(ids.length-study.errors.length)+' of '+ids.length+' books · '+fullBooks+' full-text indexes · Ranked by relevance'
 }finally{
   if(token===study.token){study.busy=false;study.chosen=defaultPassages(study.found);drawStudy(true)}
 }
}
function defaultPassages(list){
 const first=new Map();
 list.forEach((x,i)=>{if(!first.has(x.id))first.set(x.id,i)});
 return [...new Set([...first.values(),...list.keys()])].slice(0,6)
}
let localReview=null;
function confirmModel(){
 if(state.preview||study.asking||study.busy)return;
 if(!study.chosen.length)throw Error('Select at least one passage.');
 if(study.draft&&study.draft.trim()!==study.question)throw Error('Use Find sources for your edited question first.');
 const target=selectedChat();
 if(meaning.on&&(!localChat.selection||state.launcher?.id==='embed'))throw Error('Choose a chat model after stopping the search model.');
 if(study.previous&&(study.chosen.length!==2||target.server!=='managed'||state.launcher?.phase!=='ready'||state.launcher.session!==target.model))throw Error('Choose a running Vault model to compare articles.');
 localReview={compare:!!study.previous,respondent:chatModelLabel(target),question:study.question,cites:study.chosen.slice(),sources:study.chosen.map(n=>({...study.found[n]})),target:localChat.selection?{server:target.server,model:target.model}:{}};
 show('<div class="inside review"><h2>'+(study.previous?'Compare two passages':'Use a model on this PC')+'</h2><p>This sends “'+esc(study.question)+'” and the following excerpts to <b>'+esc(serverLabel(target))+'</b>.</p><div class="chosenModel"><div><small>'+(localChat.selection?'Selected model · The server list will be checked again':'Default single-model endpoint · No list check')+'</small><b>'+esc(chatModelLabel(target))+'</b></div>'+btn('goto','Change','ai','soft','localAI')+'</div><div class="summary">'+study.chosen.map((i,k)=>'<details class="sendSource"><summary>['+(k+1)+'] '+esc(by[study.found[i].id].name)+' · '+esc(study.found[i].title)+'</summary><p>'+esc(study.found[i].excerpt)+'</p></details>').join('')+'</div><p>Vault rechecks the passages before sending. A server may log or forward your text. Only continue if you trust it.</p><div class="actions">'+btn('askOnce','Send once to local model','ai','primary')+btn('close','Cancel')+'</div></div>')
}
async function studyAction(a,id){
 const i=Number(id);
 switch(a){
 case 'showPair':showPair();break;
 case 'leavePair':
    if(study.previous&&!study.asking){study.chosen=study.previous;study.previous=null;clearStudyAnswer();study.progress='';drawStudy()}
    break;
 case 'chooseBooks':
    if(!study.busy&&!study.asking){
       study.books=id==='all'?availableBooks().map(x=>x.id):[];
       drawStudy(true);$('.volumes').open=true
    }break;
 case 'haltSearch':
    ++study.token;study.busy=false;study.progress='Search stopped. The book in progress may finish reading.';study.chosen=defaultPassages(study.found);drawStudy(true);break;
 case 'toggleSource':
    if(study.busy||study.asking||study.previous)break;
    if(study.chosen.includes(i))study.chosen=study.chosen.filter(n=>n!==i);
    else if(study.chosen.length<6)study.chosen.push(i);
    if(study.answer)study.progress='Selection changed. Review the passages for a new answer.';
    clearStudyAnswer();drawStudy();break;
 case 'viewSource':{
    const x=study.found[i];if(x)read(x.id,x.path);break
 }
 case 'reviewAsk':confirmModel();break;
 case 'askOnce':{
    if(state.preview||study.busy||study.asking||!study.chosen.length||!localReview)return;
    const approved=localReview;localReview=null;
    $('#modal').close();
    if(approved.compare!==!!study.previous||approved.question!==study.question||approved.cites.join()!==study.chosen.join()||approved.sources.some((x,k)=>{
        const cur=study.found[study.chosen[k]];
        return !cur||cur.id!==x.id||cur.path!==x.path||cur.excerpt!==x.excerpt||cur.title!==x.title
    }))throw Error('Selection changed. Review the sources again.');
    clearStudyAnswer();study.asking=true;study.cites=approved.cites;study.progress='Checking passages and waiting for a local response…';drawStudy(true);
    try{
       const v=await call('askLocal',{localConsent:true,question:approved.question,sources:approved.sources,...(approved.compare?{compare:true}:{}),...approved.target});
       study.answer=v.answer;study.respondent=approved.respondent;study.evidence=v.evidence||[];study.references=v.references||[];
       study.comparison=v.comparison||null;study.progress=study.comparison?'':'Answer from local model'
    }catch(e){study.cites=[];study.progress=e.message;study.errors.push(e.message)}
    finally{study.asking=false;drawStudy(true)}break
 }
 case 'saveNotes':
    downloadJSON('offline-library-notes',sourceNotes());break;
 }
}

// Hardware forecasts are based on the on-disk package size, with one configurable memory pool.
function validComputer(x){
 return x&&typeof x.name==='string'&&x.name.trim()&&x.name.length<=48&&['shared','gpu'].includes(x.pool)&&Number.isInteger(x.gb)&&x.gb>=1&&x.gb<=4096&&Number.isInteger(x.reserve)&&x.reserve>=0&&x.reserve<x.gb
}
function computerList(){
 const records=catalog?.ui?.computerProfiles??load('computerProfiles',null);
 if(Array.isArray(records)&&records.length>0&&records.length<=6&&records.every(validComputer))return records;
 const legacy=Number(load('profile',24));
 const gb=Number.isInteger(legacy)&&legacy>0&&legacy<=4096?legacy:24;
 return [{name:gb===24?'Desktop':'Current estimate',gb,pool:gb===24?'gpu':'shared',reserve:Math.floor(gb/4)},
 {name:'Mini PC 64',gb:64,pool:'shared',reserve:16},{name:'Mini PC 128',gb:128,pool:'shared',reserve:24}]
}
function memoryBand(bytes,x){
 return bytes<=(x.gb-x.reserve)*1e9?['Within budget','positive']:bytes<=x.gb*1e9?['Uses reserve','warning']:['Over capacity','over']
}
let modelFilter='all',computerIndex=0;
function pcTable(list){
 const saved=typeof memoryAdditions==='function'?memoryAdditions():[];
 const models=[...items,...saved].filter(x=>x.type==='ai'||x.type==='weights').filter(x=>modelFilter==='all'||(modelFilter==='ready'?x.added||ready(x.id):memoryBand(x.bytes,list[computerIndex])[1]==='positive')).sort((a,b)=>a.bytes-b.bytes);
 const rows=models.map(x=>'<tr><th scope="row"><button class="modelLink" data-act="'+(x.added?'shelfReview':'detail')+'" data-id="'+esc(x.id)+'">'+esc(x.name)+'</button><small>'+size(x.bytes)+' · '+(x.added||ready(x.id)?'On disk':'Not complete')+'</small></th>'+list.map(pc=>{
     const [label,color]=memoryBand(x.bytes,pc);
     const percent=Math.min(100,x.bytes/pc.gb/1e7);
     return '<td class="'+color+'"><span>'+label+'</span><span class="memTrack"><i style="width:'+percent+'%"></i><em style="left:'+((pc.gb-pc.reserve)/pc.gb*100)+'%"></em></span></td>'
 }).join('')+'</tr>').join('');
 return '<div class="matrix" tabindex="0" aria-label="Model memory comparison"><table><thead><tr><th scope="col">Model · '+models.length+'</th>'+list.map(x=>'<th scope="col">'+esc(x.name)+'<small>'+(x.gb-x.reserve)+' GB budget</small></th>').join('')+'</tr></thead><tbody>'+rows+'</tbody></table></div>'+(rows?'':'<p>No models match this filter.</p>')
}
function machines(){
 const list=computerList();computerIndex=Math.min(list.length-1,computerIndex);
 return '<div class="section"><div class="label">Memory planner</div><div class="row"><h2>Compare computers</h2>'+(list.length<6?btn('editComputer','Add computer','plus','soft','new'):'')+'</div><p>Starting profiles are estimates. Edit each machine to match your hardware. Enter one pool of memory and set aside space for the operating system, runtime and context.</p><div class="pcCards">'+list.map((x,i)=>'<div class="pcCard"><div class="row"><b>'+esc(x.name)+'</b>'+btn('editComputer','Edit','','soft',i)+'</div><strong>'+(x.gb-x.reserve)+' GB</strong><small>model budget</small>'+bar(x.gb-x.reserve,x.gb)+'<small>'+x.gb+' GB '+(x.pool==='gpu'?'VRAM':'shared')+' · '+x.reserve+' GB reserved</small></div>').join('')+'</div></div>'+
 '<div class="section"><h2>Model comparison</h2><p>Bars show download size relative to total memory. The marker shows your budget. Driver support, offloading, quantization, extra files and context length can change actual usage. This is an estimate only.</p><div class="actions pcFilter"><select id="pcFilter" aria-label="Filter models">'+[['all','All models'],['ready','On disk'],['fit','Within budget']].map(([v,t])=>'<option value="'+v+'"'+(v===modelFilter?' selected':'')+'>'+t+'</option>').join('')+'</select><select aria-label="Choose a computer" id="pcFocus"'+(modelFilter==='fit'?'':' hidden')+'>'+list.map((x,i)=>'<option value="'+i+'"'+(i===computerIndex?' selected':'')+'>'+esc(x.name)+'</option>').join('')+'</select></div><div id="pcResults">'+pcTable(list)+'</div></div>'
}
function mountComputers(el){
 el.innerHTML='<div id="pcSnapshot">'+hardwareBlock()+'</div>'+machines();readHardware();
 $('#pcFilter').onchange=$('#pcFocus').onchange=()=>{
    modelFilter=$('#pcFilter').value;computerIndex=Number($('#pcFocus').value);
    $('#pcFocus').hidden=modelFilter!=='fit';$('#pcResults').innerHTML=pcTable(computerList())
 }
}
async function computerAction(a,id,b){
 const list=computerList(),isNew=id==='new',i=isNew?list.length:Number(id),x=isNew?{name:'',gb:64,pool:'shared',reserve:16}:list[i];
 if(!x||i>=6)return;
 if(a==='editComputer'){
   show('<div class="inside review planForm"><h2>'+(isNew?'Add computer':'Edit computer')+'</h2><p>Saving stores only this name and budget in your local profile list.</p><label>Name<input id="pcName" maxlength="48" value="'+esc(x.name)+'" placeholder="Office mini PC"></label><label class="spaced">Memory type<select id="pcType"><option value="shared">Shared memory</option><option value="gpu"'+(x.pool==='gpu'?' selected':'')+'>Dedicated GPU memory</option></select></label><div class="pair spaced"><label>Total GB<input id="pcGB" type="number" value="'+x.gb+'" min="1" max="4096"></label><label>Reserve GB<input id="pcReserve" type="number" min="0" value="'+x.reserve+'"></label></div><p>Use whole numbers. Keep the reserve below the total.</p><div class="actions">'+btn('saveComputer','Save profile','ok','primary',id)+btn('close','Cancel')+(!isNew&&list.length>1?btn('removeComputer','Remove','','soft',id):'')+'</div></div>');return
 }
 if(a==='removeComputer'){
    show('<div class="inside review"><h2>Remove '+esc(x.name)+'?</h2><p>This removes only the memory estimate. Your library files stay in place.</p><div class="actions">'+btn('confirmRemove','Remove profile','','primary',id)+btn('close','Cancel')+'</div></div>');return
 }
 if(a==='confirmRemove'&&list.length>1)list.splice(i,1);
 else if(a==='saveComputer'){
    const next={name:$('#pcName').value.trim(),pool:$('#pcType').value,gb:$('#pcGB').valueAsNumber,reserve:$('#pcReserve').valueAsNumber};
    if(!validComputer(next))throw Error('Enter a name, total memory from 1 to 4096 GB and a smaller reserve.');
    if(list.some((pc,j)=>i!==j&&pc.name.toLowerCase()===next.name.toLowerCase()))throw Error('Choose a different name for this computer.');
    list[i]=next
 }else return;
 b.disabled=true;await persistence;await call('save',{key:'computerProfiles',value:list});
 catalog.ui.computerProfiles=list;cacheSetting('computerProfiles',list);
 $('#modal').close();mountComputers($('#panel'));toast('Computer profiles saved.')
}
