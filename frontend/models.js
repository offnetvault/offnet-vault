'use strict';
// Find a model, choose one version, then review and approve it in one place.
// A choice stays in this window. The service saves it only with the approval.
const finding={term:'',results:null,busy:false,error:'',repo:'',ticket:0,choice:null};
const modelSteps=now=>'<ol class="mfSteps">'+['Find a model','Choose a version','Review and approve'].map((name,i)=>
 '<li'+(i+1===now?' aria-current="step"':'')+' class="'+(i+1<now?'done':'')+'"><i aria-hidden="true">'+(i+1<now?'✓':i+1)+'</i>'+name+'</li>').join('')+'</ol>';
const listingNotice='Hugging Face (huggingface.co) sees the name you look for and your IP address. Vault reads only the public list, up to 6 MB. No model files download.';
const modelRepo=text=>/^(?:https:\/\/huggingface\.co\/)?([\w+-][\w.+-]*\/[\w+-][\w.+-]*?)(?:\/?(?:[?#].*|(?:tree|blob|resolve)\/.*)?)$/.exec(text.trim())?.[1]||'';
function modelOffline(){
 return state.preview||state.temporary?'<p class="notice">This is a preview. Open the regular app to look for new models.</p>':
  '<div class="notice">Vault is in '+esc(labelMode(state.mode))+' mode. Looking for new models needs Online mode. '+btn('network','Network settings','cloud','soft')+'</div>'
}
function modelFinder(){
 const online=canDiscover()&&!state.temporary,list=finding.results;
 const rows=(list||[]).map((x,i)=>{
   const [owner,...name]=x.name.split('/');
   const facts=['by '+owner,x.text,Number.isSafeInteger(x.count)?x.count.toLocaleString()+' downloads':'',x.license?'License '+x.license:''].filter(Boolean).join(' · ');
   return '<article class="mfRow"><div class="grow"><b>'+esc(name.join('/'))+'</b><small>'+esc(facts)+'</small>'+
    (x.gated?'<small class="warning">Needs a Hugging Face account, so Vault can’t download it.</small>':'')+'</div>'+
    (x.gated?'':btn('mf-result','Choose a version','right','soft',String(i),'Choose a version of '+x.name))+'</article>'
 }).join('');
 return '<section class="section mfFind"><h2>Find a model to download</h2>'+modelSteps(1)+
  (online?'<form id="mfSearch" class="srcFilter"><input id="mfTerm" type="search" aria-label="Model name" maxlength="120" autocomplete="off" spellcheck="false" placeholder="Model name, for example Qwen 8B" value="'+esc(finding.term)+'">'+
   '<button type="submit" class="primary"'+(finding.busy?' disabled':'')+'>'+icon('search',16)+(finding.busy?'Searching…':'Search Hugging Face')+'</button></form><p class="mfNote">'+listingNotice+'</p>':modelOffline())+
  '<div role="status">'+(finding.error?'<p class="warning">'+esc(finding.error)+'</p>':list?'<p>'+(list.length?list.length+(list.length===1?' result':' results')+', most downloaded first. Popular doesn’t mean safe, so check who published it.':'No models with files Vault can save. Try a shorter name.')+'</p>':'')+'</div></section>'+
  (rows?'<div class="mfList">'+rows+'</div>':'')+
  (list?'':'<p class="mfNote">Not sure what to look for? '+btn('store-picks','See suggestions','ai','soft')+'</p>')
}
function drawModelFinder(){
 if(page!=='models'||desk.modelTab!=='find')return;
 const focus=document.activeElement?.id==='mfTerm';
 mountDiscovery($('#panel'),'models');
 if(focus)$('#mfTerm')?.focus({preventScroll:true})
}
function bindModelFinder(){
 const form=$('#mfSearch');if(!form)return;
 $('#mfTerm').oninput=e=>{finding.term=e.target.value};
 form.onsubmit=async e=>{
   e.preventDefault();
   const term=$('#mfTerm').value.trim(),repo=modelRepo(term);
   finding.term=term;
   if(!term||finding.busy||!canDiscover())return;
   if(repo){finding.error='';await modelFiles(repo,true).catch(error=>toast(error.message));return}
   finding.busy=true;finding.error='';finding.results=null;drawModelFinder();
   try{
     // The service ties this one request to the exact words shown here.
     const permit=await call('reviewLookup',{term,source:'gguf'});
     finding.results=(await call('lookup',{term,source:'gguf',token:permit.token,approved:true})).items
   }catch(error){finding.error=error.message}
   finally{finding.busy=false;drawModelFinder()}
 }
}

const helperNote='It can speed up the full model in apps that support it. It can’t chat on its own.';
// Plain descriptions of common names. A guide to size and quality, never a test.
function versionGuide(name){
 const bits=Number(/^I?Q(\d)/.exec(name)?.[1]);
 if(/^(BF16|F16|F32)$/.test(name))return 'Original quality. Very large, and rarely needed.';
 if(name==='MXFP4')return 'Compact version for models released in this format.';
 if(!bits)return 'Vault doesn’t recognize this version. Check the publisher’s page.';
 return bits<3?'Smallest. Answers are noticeably worse.':bits===3?'Small. Answers are somewhat worse.':
  bits===4?'Balanced size and quality. A good first choice.':bits<8?'Better quality. Needs more memory.':'Close to original quality. Needs a lot of memory.'
}
const versionBits=name=>Number(/^I?Q(\d)/.exec(name)?.[1]||0);
function modelListing(repo){
 return (feed.reviews||[]).find(r=>r.kind==='models'&&r.repo.toLowerCase()===repo.toLowerCase())
}
// The same rule as releaseFiles: only the latest, unblocked inspection counts.
function listingCurrent(v){
 const seen=v&&sources().get(topicKey(v.kind,v.repo))?.observation;
 return !!(v?.token&&!v.held&&!v.disabled&&v.continuity?.version===1&&['first','new','match'].includes(v.continuity.stage)&&
  seen?.available&&seen.inspection===v.token&&seen.versions?.[0]?.tag===v.tag)
}
// A file far smaller than others with the same precision is probably not the
// whole model, whatever its name says. It is still listed, but never suggested.
function suggestedVersion(list,pc){
 const whole=x=>list.every(y=>versionBits(y.version)!==versionBits(x.version)||x.bytes>=y.bytes/4);
 const fits=list.filter(x=>memoryBand(x.bytes,pc)[1]==='positive'&&whole(x));
 const common=fits.filter(x=>x.version==='Q4_K_M');
 if(common.length)return common.length===1?common[0].id:'';
 const four=fits.filter(x=>versionBits(x.version)===4);
 return four.length===1?four[0].id:''
}
function versionRow(x,pc,suggested,several){
 const saved=deckRows().find(r=>r.id===x.id&&!r.original);
 const changed=saved&&saved.x.files.map(f=>f.digest).join()!==x.files.map(f=>f.digest).join();
 const [,tone]=memoryBand(x.bytes,pc),fit={positive:'Should fit',warning:'Tight fit',over:'Too big'}[tone];
 const parts=x.files.length>1?'Complete set of '+x.files.length+' files':'1 file';
 const copy=findDuplicate(x);
 const label=x.version==='Unknown'?x.file:x.version;
 return '<article class="mfRow'+(x.id===suggested?' mfSuggested':'')+'"><div class="grow"><b>'+esc(label)+'</b>'+(x.id===suggested?' <span class="mfTag">Suggested</span>':'')+
  (several&&x.version!=='Unknown'?'<small>'+esc(x.file)+'</small>':'')+'<p>'+esc(x.vision?'Lets a matching model look at images. It does nothing on its own.':x.helper?helperNote:versionGuide(x.version))+'</p>'+
  '<small><strong>'+size(x.bytes)+'</strong> · '+parts+(x.vision||x.helper?'':' · <span class="fitText '+tone+'">'+fit+'</span>')+'</small>'+
  (changed?'<small class="warning">Different from the copy you already have. Your copy was kept.</small>':copy?'<small class="positive">'+esc(copy)+'</small>':'')+'</div>'+
  (changed||saved&&saved.tab!=='queue'?'<span class="mfHave">'+(saved.done?'On disk':'In Downloads')+btn('viewDownload','View','right','soft',x.id,'View '+label+' in Downloads')+'</span>':
   btn('mf-choose','Choose','right',x.id===suggested?'primary':'soft',x.id,'Choose '+label+', '+size(x.bytes)))+'</article>'
}
function versionScreen(v){
 const pcs=computerList();desk.pc=Math.min(desk.pc,pcs.length-1);
 const pc=pcs[desk.pc],current=listingCurrent(v);
 const rows=(v.options||[]).map(x=>{const file=x.name.split(' / ').slice(1).join(' / ');return {...x,file,version:quant(file.split('/').pop()),vision:additionInfo(x).kind==='Vision adapter',helper:additionInfo(x).kind==='Helper file'}});
 const models=rows.filter(x=>!x.vision&&!x.helper),vision=rows.filter(x=>x.vision),helpers=rows.filter(x=>x.helper);
 const several=new Set(models.map(x=>additionInfo(x).title.toLowerCase())).size>1;
 const suggested=suggestedVersion(models,pc),common=/^(Q3_K_M|Q4_K_M|Q5_K_M|Q6_K|Q8_0)$/;
 const main=models.length<7?models:models.filter(x=>x.id===suggested||common.test(x.version));
 const top=main.length?main:models.slice(0,6),rest=models.filter(x=>!top.includes(x));
 const draw=list=>'<div class="mfList">'+list.map(x=>versionRow(x,pc,suggested,several)).join('')+'</div>';
 const blocked=v.held||v.disabled||v.continuity?.stage==='blocked';
 const body=blocked?'<p class="warning">Vault stopped here because this source changed in a way that doesn’t match its earlier record. Your saved files were kept. Open Source details to see why.</p>':
  !current?'<p>This file list is out of date. Read it again before you choose.</p>':
  !rows.length?'<p class="notice">'+(v.restricted?'This publisher asks for a Hugging Face account, so Vault can’t download the files.':'This listing has no file Vault can save. Look for the same model with “GGUF” in its name.')+'</p>':
  '<p>These are the same model in different sizes. Smaller versions need less memory, and larger ones keep more quality. A model split into several files counts as one choice, and Vault always takes every part.</p>'+
  (models.length?'<label class="mfMemory">Memory estimate for<select id="mfPC">'+pcs.map((p,i)=>'<option value="'+i+'"'+(i===desk.pc?' selected':'')+'>'+esc(p.name)+' · '+(p.gb-p.reserve)+' GB for models</option>').join('')+'</select></label>':'')+
  (models.length&&!models.some(x=>memoryBand(x.bytes,pc)[1]==='positive')?'<p class="warning">No version here fits comfortably in the memory set for '+esc(pc.name)+'. You can still save one, but to run it on this computer, look for a smaller model.</p>':'')+
  draw([...top].sort((a,b)=>Number(b.id===suggested)-Number(a.id===suggested)))+
  (rest.length?'<details class="mfMore"><summary>More versions · '+rest.length+'</summary>'+draw(rest)+'</details>':'')+
  (vision.length?'<details class="mfMore"'+(models.length?'':' open')+'><summary>Optional image support · '+vision.length+'</summary>'+draw(vision)+'</details>':'')+
  (helpers.length?'<details class="mfMore"'+(models.length?'':' open')+'><summary>Helper files, not the full model · '+helpers.length+'</summary>'+draw(helpers)+'</details>':'')+
  '<p class="mfNote">“Fits” is an estimate from the file size. Long chats need extra memory.</p>';
 return '<div class="inside review sourceReview mfDialog">'+modelSteps(2)+'<h2>'+esc(v.repo.split('/')[1])+'</h2><p>Published by <b>'+esc(v.repo.split('/')[0])+'</b> · License '+esc(v.info?.license||'unknown')+'</p>'+body+
  ((v.excluded||[]).length?'<details class="mfMore"><summary>Files Vault can’t offer · '+v.excluded.length+'</summary>'+v.excluded.map(e=>'<p class="canCopy">'+esc(e.file)+'<br><small>'+esc(e.reason)+'</small></p>').join('')+'</details>':'')+
  '<small>File list read '+esc(stampText(v.at))+'</small><div class="actions spaced">'+
  (canDiscover()?btn('mf-load','Read the list again','recover',current||blocked?'soft':'primary',v.repo):btn('network','Network settings','cloud','soft'))+btn('openSource','Source details','verify','soft',topicKey('models',v.repo))+btn('close','Close')+'</div></div>'
}
function showVersions(v){
 finding.choice=null;finding.repo=v.repo;pendingDownload=null;
 show(versionScreen(v));
 const pick=$('#mfPC');
 if(pick)pick.onchange=()=>{desk.pc=Number(pick.value);showVersions(v);$('#mfPC').focus({preventScroll:true})}
}
// told: the page behind this click already says what Hugging Face will see.
async function modelFiles(repo,told=false){
 if(modelRepo(repo)!==repo)throw Error('Check the model name.');
 const saved=modelListing(repo);
 if(saved&&(listingCurrent(saved)||!canDiscover()))return showVersions(saved);
 if(canDiscover()&&told)return loadVersions(repo);
 show('<div class="inside review sourceReview mfDialog">'+modelSteps(2)+'<h2>'+esc(repo.split('/')[1])+'</h2><p>Published by <b>'+esc(repo.split('/')[0])+'</b></p>'+
  (canDiscover()?'<p>'+listingNotice+'</p>':modelOffline())+
  '<div class="actions spaced">'+(canDiscover()?btn('mf-load','Show versions','search','primary',repo):'')+btn('openSource','Source details','verify','soft',topicKey('models',repo))+btn('close','Cancel')+'</div></div>')
}
async function loadVersions(repo){
 if(!canDiscover()||modelRepo(repo)!==repo)throw Error('Use Online mode to read this list.');
 const ticket=++finding.ticket;
 finding.repo=repo;
 show('<div class="inside review sourceReview mfDialog" id="mfLoading">'+modelSteps(2)+'<h2>'+esc(repo.split('/')[1])+'</h2><p role="status">Reading the list of versions…</p><div class="actions">'+btn('close','Cancel')+'</div></div>');
 let failed='';
 try{await call('release',{source:'models',repo,approved:true})}catch(error){failed=error.message}
 feed=await data('/api/discover');
 if(ticket!==finding.ticket||!$('#modal').open||!$('#mfLoading'))return;
 const v=modelListing(repo);
 if(!failed&&v)return showVersions(v);
 show('<div class="inside review sourceReview mfDialog">'+modelSteps(2)+'<h2>'+esc(repo.split('/')[1])+'</h2><p class="warning">'+esc(failed||'The list could not be read.')+'</p><p>Nothing was downloaded.</p><div class="actions">'+btn('mf-load','Try again','recover','primary',repo)+btn('close','Close')+'</div></div>')
}
async function reviewChoice(id,vision=false,once=true){
 const v=modelListing(finding.repo),x=v?.options?.find(o=>o.id===id);
 if(!x||!listingCurrent(v))throw Error('This list changed. Read it again before you choose.');
 if((feed.extras||[]).some(e=>e.id===id))return reviewBatch([id]);
 const rows=v.options.map(o=>({id:o.id,x:o,info:additionInfo(o),c:missingCheck}));
 const link=adapterMap(rows).get(id),extra=link&&!(feed.extras||[]).some(e=>e.id===link.id)?link:null;
 const picked=[rows.find(r=>r.id===id),...(vision&&extra?[extra]:[])],ids=picked.map(r=>r.id);
 const ticket=++deck.review;
 pendingDownload=null;
 const fields={ids,onlySelected:once,pick:v.token},view=await call('reviewDownload',fields);
 if(ticket!==deck.review)return;
 if(view.ids.join(',')!==ids.join(',')||view.mode!==state.mode||view.onlySelected!==once)throw Error('Settings changed. Choose the version again.');
 const option=extra?{id,on:vision}:null,content=batchScreen(view,picked,option,v);
 if(content.includes('data-act="approveTransfer"'))pendingDownload={fields,token:view.token};
 batchRequest={pick:true};finding.choice={id,vision,once,ids,review:v.token};
 show(content)
}
// Only on request: keep the choice in Downloads without starting it.
async function saveChoice(){
 const choice=finding.choice;
 if(!choice||!canDiscover())throw Error('Choose the version again.');
 finding.choice=null;pendingDownload=null;
 for(const key of choice.ids)await call('addRelease',{key,review:choice.review});
 feed=await data('/api/discover');
 return choice
}
async function modelAction(action,id,b){
 switch(action){
 case 'open':{
   // Coming from Download & Store, carry the typed name over. Nothing is sent yet.
   const term=page==='store'?finderTerm():'';
   if(term&&term!==finding.term)Object.assign(finding,{term,results:null,error:''});
   $('#modal').close();desk.modelTab='find';navigate('models');$('#mfTerm')?.focus({preventScroll:true});break
 }
 case 'result':{const x=finding.results?.[Number(id)];if(!x)throw Error('Search again.');await modelFiles(x.name,true);break}
 case 'files':await modelFiles(id);break;
 case 'load':await loadVersions(id);break;
 case 'choose':b.disabled=true;try{await reviewChoice(id)}finally{b.disabled=false}break;
 case 'back':{const v=modelListing(finding.repo);if(!v)throw Error('Search again.');showVersions(v);break}
 case 'later':{
   b.disabled=true;const choice=await saveChoice();
   // A newer version came from Download & Store. Stay there, more may be waiting.
   if(choice.newer){$('#modal').close();refreshShelf()}else viewDownload(choice.id);
   toast('Saved in Downloads. Nothing was downloaded.');break
 }
 case 'folder':{b.disabled=true;const choice=await saveChoice();await reviewBatch(choice.ids,null,choice.once);storageChoice('');break}
 }
}
function choiceOption(key,id){
 const c=finding.choice;
 if(c.newer)return reviewNewer(c.newer.id,c.newer.source,id==='return');
 return key==='policy'?reviewChoice(c.id,c.vision,id==='return'):reviewChoice(c.id,!c.vision,c.once)
}
