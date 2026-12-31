'use strict';
// Edition 1 is editorial. Order and membership come only from these catalog
// IDs, never from a profile, saved searches, hardware or download history.
const pickEdition='26 Dec 2026 · Edition 1';
const pickGroups=[
 ['chat','Everyday AI','Start with one assistant for the tasks you do most.',[
   ['q9b','Ask everyday questions and discuss screenshots with a compact chat model.'],
   ['gem12','Try another model family for reading diagrams and document pages.'],
   ['oss20','Choose text reasoning for math or a second opinion on a coding problem.']
 ]],
 ['create','Creative work','Choose image generation, editing or English audio transcription.',[
   ['sdxl','Make pictures from a description. Everything is in one model file.'],
   ['flux','Edit your own pictures. The parts it needs are saved together.'],
   ['base-en','Turn English audio into text with a small speech model.']
 ]],
 ['small','Lightweight AI','Choose one of these when space is tight.',[
   ['q4b','A smaller chat model to try on a laptop or a PC without a graphics card.'],
   ['tiny','Keep a very small fallback for simple prompts. Double-check its answers.']
 ]],
 ['learn','Knowledge','Read these in Knowledge & books once they are saved.',[
   ['repair-0','Keep illustrated guides for fixing phones, appliances and laptops.'],
   ['travel','Browse destinations and travel notes offline. Save maps separately.'],
   ['wiki','Keep a broad encyclopedia with images if you have the disk space.']
 ]],
 ['code','Coding','Pick a coding model or save the manual and tools separately.',[
   ['coder','Review code and work through bugs with a dedicated text assistant.'],
   ['next','Keep a larger coding model for a workstation with more memory.'],
   ['devdocs-6','The Python manual, for looking up code. Nothing to install.'],
   ...(onLinux?[]:[['git','Keep a portable Windows tool for working with repository history.']])
 ]],
 ['large','High capacity','These need more space. Choose one version of the same model.',[
   ['q38','Save a larger general assistant with support for screenshots.'],
   ['q38-8bit','Keep the same model in higher quality if you have the space and memory.'],
   ['gem26','Try an alternative for inspecting charts and page images.'],
   ['oss120','Archive a large text reasoning model for a high-memory computer.']
 ]],
 onLinux?['tools','Tools','Save the tools you need. Nothing is installed or run here.',[
   ['ubuntu','Run the GGUF models you save, with or without a graphics card.'],
   ['rescue','Start a PC from USB to back up or restore whole drives.']
 ]]:['tools','Windows tools','Save the utilities you need. Nothing is installed or run here.',[
   ['zip','Unpack ZIP and 7z archives on a Windows x64 PC.'],
   ['llama-win','Run the GGUF models you save, with or without a graphics card.'],
   ['sd-win','Run picture models on a Windows PC with a graphics card.'],
   ['whisper-win','Turn recordings into text. Save a Whisper model too.'],
   ['restic','Keep a backup tool for files outside the Vault. Store its password separately.']
 ]]
];
const pickRows=pickGroups.flatMap(([key,label,,choices])=>
 choices.map(([id,reason],i)=>({key,label,id,reason,first:i===0})));
const pickIndex=new Map(pickRows.map(r=>[r.id,r]));
const pickView={group:'start',reading:false,problem:''};
// Labels transcribed from the front matter of the exact pinned README blobs.
// A changed or missing record must not inherit a label from an older revision.
const pickLicenses=new Map([
 ['37bc3dcc6f6ad7a8d915501b7efb5f6e3dfa7abb','apache-2.0'],
 ['b876513d670a4d8a0b63b2f3016dea1a5659b245','apache-2.0'],
 ['265d2de0d83ddb04cb105d27413ba83e87bc41dd','apache-2.0'],
 ['4a9834f29bb0224f005465beccd29a61c87b5960','apache-2.0'],
 ['295fee6ab20a13315cfba14ffba95482f1c6e9fc','apache-2.0'],
 ['7beb1f278127fd8ff363ddeb88f18a227b031ef3','apache-2.0'],
 ['a2a3a7c996504b109d8d81bf3e000b3f7cf241b6','apache-2.0'],
 ['bb0749e3c17cdf1d040a7e95fbf45610a212ec0a','mit'],
 ['3b275b7a6957ac97aa4f5146652ab850ed212e5f','apache-2.0'],
 ['3de812966870aa7122954891ce74faabc77335a9','openrail++'],
 ['858fc6c847abae6509b6e2ec0d28b642ab9b227b','apache-2.0'],
 ['67414d48b292e331fff635b7e64d2efd31681959','apache-2.0'],
 ['3d4abc01afb763dfa4a07acb64107a80f90e0527','apache-2.0'],
 ['1f8840b2d190c4b9bc59aeeca6634f2794266c07','apache-2.0'],
 ['2e7bfb6666be14d602b92f87edeac17054d9e0fb','apache-2.0']
]);
function pickLicense(x){
 const cards=x.files.filter(f=>f.path.endsWith('/README.md'));
 const labels=cards.map(f=>f.method==='git-blob-sha1'&&pickLicenses.get(f.digest));
 if(!labels.length||!labels.every(Boolean))return 'Not recorded. Check the source terms.';
 return [...new Set(labels)].join(', ')+' · '+(cards.length===1?'pinned README':cards.length+' pinned READMEs')
}
function pickFormat(x){
 const label=modelLabel(x);
 if(x.id==='flux')return 'GGUF + Safetensors';
 if(label)return [label.format,label.quantization].filter(Boolean).join(' · ');
 return x.files[0].path.split('.').pop().toUpperCase()
}
function pickParts(x){
 if(x.type==='read')return 'This ZIM includes the content. Read it in the Vault or with a compatible reader.';
 if(x.id==='llama-win')return 'Includes CPU and Vulkan ZIPs. Use one build with separate model weights.';
 if(x.id==='ubuntu')return 'Includes CPU and Vulkan builds for Linux x64. Use one build with separate model weights.';
 if(x.id==='rescue')return 'A disk image for a USB drive. You also need a program that writes it to the drive.';
 if(x.type==='software')return 'Windows x64. Keep the supplied files together. Check the publisher and requirements before running software.';
 if(x.id==='sdxl')return 'Checkpoint, license and guide included. To generate images you also need a compatible app such as stable-diffusion.cpp.';
 if(x.id==='flux')return 'Keep the FLUX model, Qwen text encoder and VAE together. Use a compatible image app such as stable-diffusion.cpp to run them.';
 if(x.id==='base-en')return 'English speech weights and guide included. Use a separate app such as whisper.cpp with an audio file.';
 return 'Use a compatible GGUF app such as llama.cpp to run the model.'+(x.files.some(f=>/mmproj/i.test(f.path))?' The included projector is needed for image input.':'')+' You can store the files without the app.'
}
function pickDetails(x){
 const row=pickIndex.get(x.id);
 if(!row)return '';
 const sources=[...new Set(x.files.map(f=>{
    const url=new URL(f.url),parts=url.pathname.split('/');
    return url.hostname==='download.kiwix.org'?url.hostname:url.hostname+' / '+parts.slice(1,3).join('/')
 }))];
 return '<div class="storeBlock pickDetails"><div class="label">Suggested · '+esc(pickEdition)+'</div>'+
   '<h3>'+esc(row.label)+'</h3><p>'+esc(row.reason)+'</p>'+
   trustRow('Full size',size(x.bytes)+' · '+pickFormat(x))+trustRow('Source',sources.join(' · '))+
   trustRow('License label',pickLicense(x))+'<p>'+esc(pickParts(x))+'</p>'+
   '<details><summary>'+storeCount(x.files.length,'file')+' included</summary>'+
   x.files.map(f=>'<small>'+esc(f.path.split('/').pop())+' · '+size(f.size)+'</small>').join('')+
   '</details><small>Check each source’s terms before sharing files. Other titles and separate tools are never added automatically.</small></div>'
}
function matchingPicks(term,group){
 return pickRows.filter(r=>{
    const x=by[r.id];
    if(!x||group==='start'&&!term&&!r.first||group!=='start'&&group!=='all'&&r.key!==group)return false;
    if(!term)return true;
    const tags=isModel(x)?'AI models '+(storeWeightBytes(x)?'LLM text':''):x.type==='read'?'books manuals':'software utilities';
    const subject={chat:'general chat assistant',small:'small laptop beginner',large:'large workstation',code:'programming developer'}[r.key];
    return findMatch([x.name,x.role,modelSearch(x),r.reason,r.label,tags,subject,x.link,'suggested recommended best top picks'].join(' '),term)
 })
}
function pickShortcut(term){
 const count=matchingPicks(term,'all').length;
 return count?btn('store-picks','Suggestions · '+count,'ai','soft pickLink','search'):''
}
function pickRow(r){
 const x=by[r.id],group=pickGroups.find(g=>g[0]===r.key);
 const showGroup=pickView.group!==r.key||finderTerm();
 return '<article class="storeRow pickRow'+(storeView.chosen.has(r.id)?' chosen':'')+'">'+
   '<button class="storeItem" data-act="store-info" data-id="'+esc(r.id)+'"><span class="cover">'+coverArt(x)+'</span>'+
   '<span class="storeWords"><span class="pickLabel">'+esc(r.label)+'</span><b>'+esc(x.name)+'</b>'+
   '<small>'+esc(r.reason)+'</small>'+storeFacts(x)+'</span></button><div class="pickButtons">'+storeControl(x)+
   (showGroup?btn('store-collection',storeCount(group[3].length,'option'),'right','soft pickOptions',r.key,'See all '+r.label+' options'):'')+'</div></article>'
}
function drawPicks(term){
 // A search covers the whole catalog, so no title seems to be missing here.
 const active=term?'all':pickView.group;
 const group=pickGroups.find(g=>g[0]===active);
 const matches=matchingPicks(term,active),listed=new Set(matches.map(r=>r.id));
 const named=x=>findMatch(x.name,term)?0:1;
 const others=term?items.filter(x=>!listed.has(x.id)&&findMatch((searchText.get(x.id)||x.name)+' '+(aisleIndex.get(x.id)?.line||''),term)).
   sort((a,b)=>named(a)-named(b)):[];
 const choices=[['start','A few to start with'],['all','All suggestions'],...pickGroups];
 const hasPC=!!storeView.pc,pools=detectedProfiles(storeView.pc);
 const pcText=pickView.reading?'Reading local memory…':pickView.problem||(hasPC?
    (pools.length?'Compares each model with this PC’s memory. Other open apps need some of it too.':'Memory details unavailable. You can still save files.'):'Optional memory estimates stay on this PC.');
 const estimates=matches.some(r=>storeWeightBytes(by[r.id]))||hasPC||pickView.reading;
 $('#storeMatches').textContent=term?storeCount(matches.length+others.length,'title'):storeCount(matches.length,'suggestion');
 $('#storeHelp').textContent=term?'':'Offline list · '+pickEdition;
 $('#storeResults').innerHTML=(term?'':'<div class="pickHead"><div class="pickTop"><label>'+icon('ai',20)+
   '<select id="pickGroup" aria-label="Suggestions to show">'+choices.map(([id,label])=>
      '<option value="'+id+'"'+(id===active?' selected':'')+'>'+esc(label)+'</option>').join('')+'</select></label>'+
   (estimates?btn('store-estimate',hasPC?'Clear estimates':'Estimate on this PC','drive','soft'):'')+'</div>'+
   '<p>'+esc(group?group[2]:active==='start'?'One suggestion per topic. Open a title for sources and required files.':'Select any titles independently. Open one for details.')+'</p>'+
   (estimates?'<small role="status">'+esc(pcText)+'</small>':'')+'</div>')+
   (matches.map(pickRow).join('')+
    (others.length?(matches.length?'<h3 class="aislePart">Other titles</h3>':'')+'<div class="storeGroup">'+others.slice(0,storeView.limit).map(x=>aisleRow(x.id)).join('')+'</div>':'')+
    (others.length>storeView.limit?btn('store-more','Show more titles','down','soft'):'')||
    '<div class="storeEmpty">'+icon('search',26)+'<b>No titles match “'+esc(term)+'”</b><div class="actions">'+storeMore('ai')+storeMore('software')+btn('store-reset-search','Clear search','close','soft')+'</div></div>');
 if($('#pickGroup'))$('#pickGroup').onchange=e=>choosePickGroup(e.target.value);
 const button=$('[data-act="store-estimate"]');
 if(button)button.disabled=pickView.reading
}
function choosePickGroup(group){
 if(!['start','all'].includes(group)&&!pickGroups.some(g=>g[0]===group))return;
 pickView.group=group;
 $('#query').value='';findReset();drawStoreItems();
 $('#pickGroup').focus({preventScroll:true});
 $('.pickHead').scrollIntoView({block:'nearest'})
}
async function readMemory(){
 if(pickView.reading)return;
 pickView.problem='';pickView.reading=true;drawStoreItems();
 try{storeView.pc=await call('computer')}
 catch{pickView.problem='Memory details unavailable. Try again or just save the files.'}
 finally{pickView.reading=false}
 if(page==='store'&&['picks','ai'].includes(storeView.tab))drawStoreItems()
}
async function estimatePicks(){
 if(pickView.reading)return;
 if(storeView.pc){storeView.pc=null;pickView.problem='';drawStoreItems()}
 else await readMemory();
 if(page==='store'&&!$('#modal').open&&document.activeElement===document.body)$('[data-act="store-estimate"]')?.focus({preventScroll:true})
}

// Give one answer at a time from the reviewed list. The order is editorial.
// Full size limits describe the whole title. Free space uses remaining bytes.
const guideGoals=[
 ['chat','Chat with an AI assistant',['q9b','q4b','tiny','gem12','oss20']],
 ['code','Get help writing code',['coder','next']],
 ['image','Generate images',['sdxl']],
 ['edit','Edit images',['flux']],
 ['audio','Transcribe English audio',['base-en']],
 ['repair','Keep repair guides',['repair-0']],
 ['travel','Save a travel guide',['travel']],
 ['wiki','Read an encyclopedia',['wiki']],
 ['python','Keep the Python manual',['devdocs-6']]
];
const guideView={goal:'chat',gb:0,current:''};
function guideResult(term){
 const goal=guideGoals.find(([key])=>key===guideView.goal);
 const search=term?new Set(matchingPicks(term,'all').map(r=>r.id)):null;
 const ids=goal[2].filter(id=>by[id]&&pickIndex.has(id)&&(!search||search.has(id)));
 if(!ids.length)return {message:term?'No matches for this task. Clear your search or try another task.':'No suggestions for this task.'};
 const sized=ids.filter(id=>!guideView.gb||by[id].bytes<=guideView.gb*1e9);
 if(!sized.length){
   const least=Math.min(...ids.map(id=>by[id].bytes));
   return {message:'The smallest option is '+size(least)+'. Raise the size limit or choose another task.'}
 }
 const missing=sized.filter(id=>!ready(id));
 if(!missing.length)return {message:'You already have these files on this drive.',saved:sized};
 const available=missing.filter(id=>!storeProblem(id));
 if(!available.length)return {message:'These items need attention or are already in progress. Check Downloads for details.',blocked:true};
 const draft=storeSelection();
 const fits=available.filter(id=>storeSpace([...new Set([...draft,id])]).enough);
 if(!fits.length){
   if(!Number.isFinite(state.free))return {message:'Free space is unknown. Reconnect your Vault drive and try again.'};
   const least=Math.min(...available.map(id=>storeView.chosen.has(id)?0:storeLeft(by[id])));
   const plan=storeSpace(draft);
   return {message:'You need '+size(plan.needed+least+plan.reserve-plan.free)+' more space for the smallest remaining option'+
       (draft.length?' with your selection':'')+'. This keeps '+size(plan.reserve)+' free. '+(draft.length?'Remove an item or free up space.':'Free up space or choose another task.')}
 }
 const id=fits.includes(guideView.current)?guideView.current:fits[0];
 return {id,fits}
}
function guideSuggestion(result,term){
 const {id,message,saved,blocked,fits}=result;
 if(!id)return '<div class="storeEmpty guideEmpty">'+icon(saved?'ok':'folder',24)+'<b>'+esc(message)+'</b>'+
   (saved?saved.map(k=>btn('store-info',by[k].name,'folder','soft',k)).join(''):
    blocked?btn('page','Downloads','down','soft','down'):
    (term?btn('store-reset-search','Clear search','close','soft'):'')+btn('store-picks','Browse suggestions','list','soft'))+'</div>';
 const x=by[id],row=pickIndex.get(id),selected=storeView.chosen.has(id),draft=storeSelection();
 const remaining=storeLeft(x),partial=stat(id).n>0;
 const extra=selected?draft.length-1:draft.length;
 const next=fits[(fits.indexOf(id)+1)%fits.length];
 return '<article class="guideCard'+(selected?' chosen':'')+'"><div class="guideLabel">'+
   '<span class="pickLabel">'+(selected?'In your selection':'Suggested')+'</span>'+
   (fits.length>1?btn('store-next','Another suggestion','right','soft',next):'')+'</div>'+
   '<button class="storeItem" data-act="store-info" data-id="'+esc(id)+'"><span class="cover">'+coverArt(x)+'</span>'+
   '<span class="storeWords"><b>'+esc(x.name)+'</b><small>'+esc(row.reason)+'</small>'+
   '<span class="guideFacts">'+size(x.bytes)+' total · '+storeCount(x.files.length,'file')+' · Details '+icon('right',14)+'</span></span></button>'+
   '<div class="guideSpace">'+icon('drive',18)+'<span>'+(partial?size(stat(id).n)+' saved · ':'')+size(remaining)+' left to save'+
   (extra?' · Fits with '+storeCount(extra,'other item'):' · Fits on this drive')+'</span></div>'+
   '<div class="guideActions">'+(selected?
      btn('store-jump','See selection','list','primary')+btn('store-remove','Remove','close','soft',id):
      btn('store-add','Add to selection','plus','primary',id))+'</div>'+
   '<p>'+(selected?'Choose Review files to check the source and folder for '+(extra?'all '+draft.length+' items.':'this item.'):
      'You can change your list before downloading. Nothing starts when you add a title.')+'</p></article>'
}
function drawGuide(term){
 $('#storeHelp').textContent='From the suggestions · Works offline';
 const result=guideResult(term);
 $('#storeMatches').textContent=result.fits?storeCount(result.fits.length,'option')+' fit'+(result.fits.length===1?'s':''):'Help me choose';
 const host=$('#storeResults');
 // Keep the controls and live region mounted through searches and drive updates.
 if(!$('#guideAnswer')){
   const options=(rows,value)=>rows.map(([key,label])=>'<option value="'+key+'"'+(key===value?' selected':'')+'>'+esc(label)+'</option>').join('');
   host.innerHTML='<div class="guideFilters"><label>What would you like to do?<select id="guideTask">'+
     options(guideGoals,guideView.goal)+'</select></label><label>Maximum size per title<select id="guideBudget">'+
     options([[0,'Any size'],...[2,5,10,25].map(n=>[n,'Up to '+n+' GB'])],guideView.gb)+'</select></label></div>'+
     '<div id="guideAnswer" aria-live="polite" aria-atomic="true"></div>';
   const choose=()=>{
     guideView.goal=$('#guideTask').value;guideView.gb=Number($('#guideBudget').value);
     guideView.current='';
     drawStoreItems()
   };
   $('#guideTask').onchange=choose;$('#guideBudget').onchange=choose;
 }
 $('#guideAnswer').innerHTML=guideSuggestion(result,term);
 host.guideSpace=guideSpaceKey()
}
function guideSpaceKey(){
 const ids=guideGoals.find(([key])=>key===guideView.goal)[2];
 return JSON.stringify([state.free,storeSpace(storeSelection()).needed,ids.map(k=>stat(k)?.n)])
}
