'use strict';
// The catalog remains useful with no cached online data. A revision is a reference, not a quality ranking.
const desk={withVision:false,modelTab:'find',gitTab:'library',filter:'mine',query:'',chosen:['q38','gem26','oss20'],pc:0,source:'',busy:false,stop:false,progress:'',visible:[],terms:{},activeReview:null};
const canDiscover=()=>state.mode==='online'&&!state.preview;
const nameOfSource=kind=>kind==='github'?'GitHub':'Hugging Face';
const stampText=t=>t?new Date(t*1000).toLocaleString():'Never checked';
const refText=(kind,value)=>kind==='models'?String(value||'').slice(0,10):String(value||'');
const topicKey=(kind,repo)=>kind+':'+repo;
function sourceRef(url){
 const m=/^https:\/\/(github\.com|huggingface\.co)\/([A-Za-z0-9+_.-]+\/[A-Za-z0-9+_.-]+)\/(resolve|releases\/download)\/([^/]+)\/.+/.exec(url||'');
 if(!m||(m[1]==='github.com')!==(m[3]==='releases/download'))return null;
 const kind=m[1]==='github.com'?'github':'models';
 try{return {kind,repo:m[2],tag:decodeURIComponent(m[4]),key:topicKey(kind,m[2])}}catch{return null}
}
function savedSource(key,which='watch'){
 const values=load(which,[]);
 return Array.isArray(values)&&(values.includes(key)||values.includes(key.split(':')[1]))
}
function changeSource(key,which){
 const values=new Set(load(which,[]));
 const [,repo]=key.split(':');
 if(!key)values.clear();
 else if(savedSource(key,which)){values.delete(key);values.delete(repo)}
 else values.add(key);
 save(which,[...values])
}
function sources(){
 const all=new Map();
 function entry(kind,repo){
    if(!['github','models'].includes(kind)||!/^[-+.\w]+\/[-+.\w]+$/.test(repo))return;
    const key=topicKey(kind,repo);
    if(!all.has(key))all.set(key,{kind,repo,key,refs:[],local:[],info:{}});
    return all.get(key)
 }
 for(const it of items){
    for(const f of it.files){
       const ref=sourceRef(f.url);if(!ref)continue;
       const x=entry(ref.kind,ref.repo);if(!x)continue;
       if(!x.refs.includes(ref.tag))x.refs.push(ref.tag);
       if(!x.local.includes(it.id))x.local.push(it.id)
    }
 }
 for(const cached of [...(feed.searches||[])].reverse())for(const row of cached.items||[]){
    const x=entry(cached.kind,row.repo);if(x)x.info=row
 }
 for(const k of ['github','models'])for(const row of feed[k]?.items||[]){
    const x=entry(k,row.repo);if(x)x.info=row
 }
 for(const row of feed.reviews||[]){
    const x=entry(row.kind,row.repo);if(x){x.review=row;x.info={...x.info,...row.info}}
 }
 for(const row of feed.tagReviews||[]){
    if(row.kind==='github'){const x=entry(row.kind,row.repo);if(x)x.tagged=true}
 }
 for(const row of feed.observations||[]){
    const x=entry(row.kind,row.repo);if(x)x.observation=row
 }
 for(const it of feed.extras||[]){
    const ref=sourceRef(it.files[0]?.url);if(!ref)continue;
    const x=entry(ref.kind,ref.repo);if(x){x.extra=true;if(['blocked','changed'].includes(feed.checks?.[it.id]?.source))x.sourceHold=true;if(!x.refs.includes(ref.tag))x.refs.push(ref.tag)}
 }
 for(const src of load('watch',[])){
    if(typeof src!=='string')continue;
    if(src.includes(':'))entry(...src.split(':'));
    else if(![...all.values()].some(x=>x.repo===src))entry('models',src)
 }
 return all
}
function updateState(x){
 if(x.review?.held||x.review?.continuity?.stage==='blocked'||x.review?.disabled===true||x.sourceHold)return ['Source conflict','warning'];
 const check=x.observation, latest=check?.versions?.[0]?.tag;
 if(!check)return ['Not checked yet',''];
 if(!check.available)return ['Unavailable','warning'];
 if(x.refs.length)return x.refs.every(v=>v===latest)?['Version matches','']:['Different release','warning'];
 if(check.versions.length>1)return ['Change recorded','warning'];
 return ['Baseline saved','']
}
function followButton(x){
 const on=savedSource(x.key);
 return btn('followSource',on?'Following':'Follow','fav','soft '+(on?'isFollowed':''),x.key)
}
function sourceLinks(x){
 return '<div class="actions spaced">'+(x.kind==='github'?btn('gh-open','View project','right','soft',x.repo):btn('mf-files','Choose a version','right','soft',x.key.slice(7)))+followButton(x)+ic('hideSource','close','Hide from results',x.key)+'</div>'
}
function localSources(kind){
 return [...sources().values()].filter(x=>x.local.length||x.extra||x.observation||x.review||x.tagged||savedSource(x.key)).filter(x=>!kind||x.kind===kind)
    .filter(x=>!savedSource(x.key,'ignore')).sort((a,b)=>Number(savedSource(b.key))-Number(savedSource(a.key))||a.repo.localeCompare(b.repo))
}
// Saved on this PC, added by the user, or followed. The rest is the built-in list.
const mySource=x=>x.extra||savedSource(x.key)||x.local.some(ready);
function sourceList(rows){
 return rows.map(x=>{
    const [label,cl]=updateState(x),last=x.observation?.versions?.[0]?.tag;
    const count=x.local.filter(ready).length;
    const git=x.kind==='github',tag=git?x.refs.join(' · '):'',checked=x.observation?.checked;
    return '<div class="srcRow"><div class="grow"><small>'+nameOfSource(x.kind)+' · '+(x.local.length?count+' of '+x.local.length+' catalog items on disk':x.extra?'Addition':'Tracked source')+'</small><b>'+esc(x.repo)+'</b>'+
    '<small>'+esc([tag&&'Listed version '+tag,git&&last&&'Latest seen '+last,checked&&'Checked '+stampText(checked)].filter(Boolean).join(' · '))+'</small></div><span class="'+cl+'">'+label+'</span><div class="actions">'+btn('openSource','Details','right','soft',x.key)+ic('followSource','fav',savedSource(x.key)?'Unfollow':'Follow',x.key,savedSource(x.key)?'bookmark saved':'bookmark')+'</div></div>'
 }).join('')||'<p>'+(desk.filter==='mine'&&!desk.query?'Nothing here yet. Items you save or follow will appear in this list.':'No matching sources. Change the filter or the search.')+'</p>'
}
function monitorRows(){
 const matches=localSources().filter(x=>x.repo.toLowerCase().includes(desk.query.toLowerCase())&&(
   desk.filter==='all'||desk.filter==='mine'&&mySource(x)||x.kind===desk.filter||desk.filter==='watch'&&savedSource(x.key)||desk.filter==='changed'&&['Different release','Change recorded'].includes(updateState(x)[0])||desk.filter==='failed'&&x.observation?.available===false));
 desk.visible=matches;
 return '<div class="row srcCounter"><small>'+matches.length+' sources</small>'+(canDiscover()&&matches.length?btn('reviewChecks','Check for updates','search','soft'):'')+'</div>'+sourceList(matches)+
  (['mine','all'].includes(desk.filter)?'<div class="actions spaced">'+(desk.filter==='mine'?btn('showSources','Show all sources','list','soft','all'):btn('showSources','Show only mine','list','soft','mine'))+'</div>':'')
}
function updateMonitor(){
 const all=localSources(),changed=all.filter(x=>['Different release','Change recorded'].includes(updateState(x)[0])).length;
 return '<section class="section sourceIntro"><div class="label">Updates</div><h2>Check for newer versions</h2><p>These are the GitHub and Hugging Face pages your saved items came from. Vault looks for newer versions only when you ask. Your saved files stay as they are. A change can be as small as an edited description.</p>'+
 '<div class="srcStats"><b>'+all.filter(mySource).length+' saved or followed</b><b>'+changed+' with changes</b><b>'+all.length+' in the full list</b></div><div class="actions">'+generationShortcut()+privacyHint()+'</div></section>'+
 '<div class="section"><div class="srcFilter"><label class="search">'+icon('search')+'<input aria-label="Filter repositories" type="search" id="repoFilter" placeholder="Filter by project or publisher" value="'+esc(desk.query)+'"></label><select aria-label="Filter releases" id="repoScope">'+[['mine','Saved or followed'],['all','All sources'],['watch','Following'],['changed','Changes'],['models','Models'],['github','GitHub'],['failed','Unavailable']].map(([v,label])=>'<option value="'+v+'"'+(v===desk.filter?' selected':'')+'>'+label+'</option>').join('')+'</select></div><div id="checkStatus">'+checkStatus()+'</div><div id="monitorRows">'+monitorRows()+'</div></div>'
}
function privacyHint(){
 return '<div class="actions">'+(state.preview?'<small>Offline preview · Local catalog and saved results only</small>':canDiscover()?'<small>Online · Checks run only when requested</small>':btn('network','Network settings','cloud','soft'))+(load('ignore',[]).length?btn('resetHidden','Show hidden ('+load('ignore',[]).length+')','','soft'):'')+'</div>'
}
function checkStatus(){
 return '<div class="row"><small role="status">'+esc(desk.progress)+'</small>'+(desk.busy?btn('stopChecks','Stop checks','','soft'):'')+'</div>'
}
function checkPrompt(rows){
 const ids=rows.map(x=>x.key);
 if(!ids.length||desk.busy||!canDiscover())return;
 desk.toCheck=ids;
 show('<div class="inside review"><h2>Check '+ids.length+' sources?</h2><p>This sends each listed repository name to its provider to check the current revision or stable tag. No library files, searches or device profiles are sent. Requests use api.github.com or huggingface.co.</p>'+metadataNotice()+'<div class="summary">'+rows.map(x=>'<div class="line"><b class="grow">'+esc(x.repo)+'</b><small>'+nameOfSource(x.kind)+'</small></div>').join('')+'</div><p>Large lists can reach provider rate limits. You can filter the list or check only followed projects.</p><div class="actions">'+btn('runChecks','Check now','search','primary')+btn('close','Cancel')+'</div></div>')
}
async function runChecks(){
 if(!desk.toCheck?.length||desk.busy||!canDiscover())return;
 const batch=desk.toCheck.slice();desk.toCheck=null;desk.busy=true;desk.stop=false;$('#modal').close();
 let done=0,unavailable=0;const report=message=>{desk.progress=message;if($('#checkStatus'))$('#checkStatus').innerHTML=checkStatus()};
 try{
   for(const key of batch){
     if(desk.stop||!canDiscover())break;
     const [source,repo]=key.split(':');
     report('Checking '+(done+1)+' of '+batch.length+' · '+repo);
     if(source==='publisher'){
        try{await call('refresh',{source:'models',term:repo,approved:true})}
        catch(e){unavailable++;if(!canDiscover())break;toast(repo+' · '+e.message)}
     }else{
        const result=await call('checkSource',{source,repo,approved:true});
        if(!result.available)unavailable++
     }
     done++
   }
 }finally{
   desk.busy=false;report((done===batch.length?'Finished':'Stopped')+' · '+done+' checked · '+unavailable+' unavailable');if(['updates','models'].includes(page))await panel()
 }
}
function quant(name){
 const match=String(name).match(/(?:^|[.\-_])((?:I?Q\d|BF16|F16|F32|MXFP4)(?:_[A-Z\d]+)*)(?:[.\-]|$)/i);
 return match?match[1].toUpperCase():'Unknown'
}
// Siblings are explicit catalog mappings. A matching name alone never establishes byte equality.
const variantSets=[
 ['q38','q38-8bit','src27'],['gem26','gem26-8bit','srcgem'],['qwen4','qwen4-8bit','src35'],
 ['q9b','src9'],['q4b','src4'],['coder','srccode'],['embed','srcembed']
];
const comparisonRatings=new Map();
function weightPins(files){
 const valid=files.length&&files.every(f=>f.method==='sha256'&&/^[a-f0-9]{64}$/i.test(f.digest)&&Number.isSafeInteger(f.size)&&f.size>0);
 return valid?files.map(f=>f.size+'-'+f.digest.toLowerCase()).sort().join('|'):''
}
// Compare catalog items, durable additions and unqueued saved listings.
// A newer listing must never replace an existing addition's file records.
function modelOptions(snapshot=feed){
 const opts=[],used=new Set();
 function add(it,origin,review=null,adapter=null){
   if(used.has(it.id))return;
   const local=origin==='catalog',added=origin==='addition',original=local&&it.type==='weights';
   const project=f=>/mmproj|projector/i.test(f.path.split('/').pop());
   const weights=it.files.filter(f=>!project(f)&&
      (original?/\.safetensors$/i:/\.(gguf|safetensors|onnx|bin)$/i).test(f.path));
   if(!weights.length)return;
   const ref=sourceRef(weights[0].url)||(review&&{repo:review.repo,tag:review.tag,key:topicKey('models',review.repo)});
   if(!ref)return;
   const adapters=adapter?.files||it.files.filter(project);
   const sum=files=>files.reduce((s,f)=>s+f.size,0);
   const filename=weights[0].path.split('/').pop();
   const format=original?'Original weights':[...new Set(weights.map(f=>f.path.split('.').pop().toUpperCase()))].join(' + ');
   const meta=added?shelfModel(it):null;
   const title=local?it.name:added?[meta.title,meta.variant].filter(Boolean).join(' · '):it.name.split(' / ').pop();
   const uses=local?aiPurposes(it):added?aiPurposes({...it,name:meta.title,added:true,info:meta,vision:adapter}):['Unconfirmed'];
   const check=added?snapshot.checks?.[it.id]:null;
   const stateText=local?(stat(it.id).state==='conflict'?'File conflict':ready(it.id)?(stat(it.id).verified?'Verified':'On disk'):'In catalog'):
     added?(check?.level==='warning'&&checkState(check)!=='drive'?checkStates[checkState(check)][2]:({verified:'Verified','on disk':'On disk',queued:'Queued',partial:'Partial',disconnected:'Drive offline'})[check?.status||snapshot.status?.[it.id]]||'Check status'):
     review?.continuity?.stage==='blocked'?'Source conflict':'Saved listing';
   const note=local?it.role:added?'Added by you':'Reviewed option';
   const index=local?modelLabel(it)?.index:meta?.index??coverFamilies.findIndex(([n])=>title.toLowerCase().startsWith(n.toLowerCase()));
   const variant=variantSets.findIndex(ids=>ids.includes(it.id));
   const purposes=original&&variant>=0&&by[variantSets[variant][0]]?aiPurposes(by[variantSets[variant][0]]):uses;
   opts.push({id:it.id,title,filename,local,added,original,format,weights,adapters,bytes:sum(weights),adapterBytes:sum(adapters),
     parts:weights.length,uses:purposes,stateText,note,index,variant,pins:weightPins(weights),...ref});
   used.add(it.id)
 }
 for(const it of items)if(isModel(it))add(it,'catalog');
 const extras=(snapshot.extras||[]).filter(it=>it.role==='Models'&&it.files?.length);
 const pairs=adapterMap(extras.map(x=>({id:x.id,x,info:additionInfo(x)})));
 for(const x of extras)add(x,'addition',null,pairs.get(x.id)?.x);
 for(const r of snapshot.reviews||[])if(r.kind==='models')for(const x of r.options||[])if(x.files?.length)add(x,'review',r);
 return opts
}
function modelDifference(a,b){
 if(a.id===b.id)return 'Same selection';
 if(a.pins&&a.pins===b.pins)return 'Identical weight pins';
 if(a.pins&&b.pins&&a.pins.split('|').some(p=>b.pins.split('|').includes(p)))return 'Some shared weight files';
 const group=a.variant>=0&&a.variant===b.variant;
 const sameRepo=a.repo.toLowerCase()===b.repo.toLowerCase();
 if(group&&a.original!==b.original)return 'Original and converted weights';
 if(sameRepo&&a.tag!==b.tag)return 'Different repository revisions';
 if(group||sameRepo){
    const qa=quant(a.filename),qb=quant(b.filename);
    if(qa!==qb&&qa!=='Unknown'&&qb!=='Unknown')return 'Different quantizations';
    return 'Different weight records'
 }
 return ''
}
function compareRelations(selected){
 const pairs=[];
 for(let i=0;i<selected.length;i++)for(let j=i+1;j<selected.length;j++){
   const a=selected[i],b=selected[j];if(!a||!b)continue;
   const kind=modelDifference(a,b);
   if(kind)pairs.push('<div><span>Models '+(i+1)+' &amp; '+(j+1)+'</span><b>'+esc(kind)+'</b></div>')
 }
 return pairs.length?'<section class="modelRelations"><div class="label">File comparison</div>'+pairs.join('')+
  '<small>Matching weight pins require the same size and SHA-256 for every weight file. This compares expected files only. Keep all original paths and supporting files.</small></section>':''
}
function qualityKey(x){return JSON.stringify([x.id,x.tag,x.pins])}
function modelEvidence(x,i){
 const sample=x.local&&typeof runner!=='undefined'&&runner.samples.find(s=>s.id===x.id&&Number.isFinite(s.wallRate));
 const rating=comparisonRatings.get(qualityKey(x))||'';
 const choices=['Unrated','1 · Poor','2 · Limited','3 · Adequate','4 · Good','5 · Excellent'];
 return '<div class="compareEvidence"><small>Measured on this PC</small><b>'+(sample?sample.wallRate.toFixed(1)+' tokens/s · '+esc(engineName(sample.backend)):'No speed sample')+'</b>'+
   (sample?.example?'<details><summary>Sample answer</summary><p>'+esc(sample.example)+'</p></details>':'')+
   '<label>Your quality rating<select aria-label="Your quality rating for model '+(i+1)+'" class="qualityPick" data-slot="'+i+'">'+
   choices.map((label,n)=>'<option value="'+(n||'')+'"'+(String(n||'')===rating?' selected':'')+'>'+label+'</option>').join('')+'</select></label></div>'
}
// Recorded test runs, tied to the exact catalog weight pin.
// They say nothing about the chosen memory profile or a third-party runtime.
const vaultTrials={
 tiny:['811843840-0ad885ffd4bb022fc4f0d33a3308fa108ef8613159d3b3a67e23abca056b7a6c','CPU and Vulkan · text sample'],
 q4b:['2740937888-00fe7986ff5f6b463e62455821146049db6f9313603938a70800d1fb69ef11a4','Vulkan · text sample'],
 embed:['639150592-06507c7b42688469c4e7298b0a1e16deff06caf291cf0a5b278c308249c3e439','Vulkan · embedding search']
};
function runtimeFacts(x){
 const known=x.local&&vaultTrials[x.id],active=state.launcher;
 const launch=x.local&&catalog.launchable?.includes(x.id)?'Text chat':x.local&&x.id==='embed'?'Semantic search':'No Vault launcher';
 const sample=x.local&&runner.samples.find(s=>s.id===x.id&&s.tokens>0&&Number.isFinite(s.wallRate));
 const test=active?.active&&active.phase==='ready'&&x.local&&active.id===x.id?'Loaded now · '+engineName(active.backend):
    sample?'This session · '+engineName(sample.backend):known&&known[0]===x.pins?'Past Vault test · '+known[1]:'No recorded test';
 return {launch,test}
}
function variantLabel(x){
 if(x.original)return 'Original weights';
 const values=[...new Set(x.weights.map(f=>quant(f.path.split('/').pop())))];
 return values.join(' + ')
}
function fitSummary(x,pc){
 const total=x.bytes+(desk.withVision?x.adapterBytes:0),budget=(pc.gb-pc.reserve)*1e9;
 const [label,color]=memoryBand(total,pc),margin=total<=budget?size(budget-total)+' left':size(total-budget)+' over';
 return {total,budget,label,color,margin}
}
function compareDesk(){
 const opts=modelOptions(),pcs=computerList();desk.pc=Math.min(desk.pc,pcs.length-1);
 const sourceMap=sources(),pc=pcs[desk.pc];
 const selected=desk.chosen.map(id=>opts.find(x=>x.id===id));
 const groups=variantSets.map((ids,i)=>'<option value="'+i+'"'+(ids.join(',')===desk.chosen.filter(Boolean).join(',')?' selected':'')+'>'+esc(by[ids[0]]?.name||ids[0])+'</option>').join('');
 const cards=desk.chosen.map((id,i)=>{
    const x=selected[i];
    const options=opts.map(o=>'<option value="'+esc(o.id)+'"'+(o.id===id?' selected':'')+'>'+esc((o.original?'Original · ':o.local?'':o.added?'Added · ':'Reviewed · ')+o.title+' · '+o.repo.split('/')[0]+' · '+size(o.bytes))+'</option>').join('');
    const select='<label class="pickLabel">Model '+(i+1)+'<select aria-label="Model '+(i+1)+'" class="comparePick" data-slot="'+i+'"><option value="">Select model</option>'+options+'</select></label>';
    if(!x)return '<article class="compareCard">'+select+'<p>Pick from the catalog, your additions or saved listings.</p></article>';
    const fit=fitSummary(x,pc),runtime=runtimeFacts(x),review=sourceMap.get(x.key)?.review;
    const license=review?.tag===x.tag?review.info?.license:null;
    const advice=x.original?'Check conversion and runtime requirements before use.':
       fit.total>fit.budget?'Try a smaller variant or a larger budget.':'Allow room for context and runtime memory.';
    const facts=[['Typical use',x.uses.join(' · ')],['Quantization',variantLabel(x)],['Weights',size(x.bytes)+' · '+x.parts+(x.parts===1?' file':' files')],
     ['Vision file',x.adapterBytes?size(x.adapterBytes)+(desk.withVision?' included':' excluded'):'None linked'],['Vault launcher',runtime.launch],['Runtime test',runtime.test]];
    return '<article class="compareCard">'+select+compareCover(x)+'<div class="label">'+esc(x.stateText)+' · '+esc(x.format)+'</div><h3>'+esc(x.title)+'</h3>'+
      '<strong>'+size(fit.total)+'</strong><small>'+esc(x.repo.split('/')[0])+' · '+esc(x.note)+'</small>'+
      bar(fit.total,fit.budget)+'<span class="fitText '+fit.color+'">'+fit.label+' · '+fit.margin+'</span><p class="fitAdvice">'+advice+'</p><dl>'+
      facts.map(([k,v])=>'<dt>'+k+'</dt><dd>'+esc(v)+'</dd>').join('')+'</dl>'+
      '<details class="modelOrigin"><summary>Source &amp; file details</summary><b>'+esc(x.repo)+'</b><small>Revision · '+esc(refText('models',x.tag))+'</small><small>Reported license · '+esc(license||'Unknown')+'</small>'+
      x.weights.map(f=>'<small>'+esc(f.path.split('/').pop())+' · '+size(f.size)+'</small>').join('')+'</details>'+
      modelEvidence(x,i)+'<div class="actions spaced">'+btn('openSource','Source','verify','soft',x.key)+
      (x.local?btn('detail','Details','right','soft',x.id):x.added?btn('shelfReview','Details','right','soft',x.id):'')+'</div></article>'
 }).join('');
 const total=selected.filter(Boolean).map(x=>fitSummary(x,pc).total);
 const diff=total.length>1?Math.max(...total)-Math.min(...total):0;
 return '<section class="section modelBoard"><div class="row compareTitle"><h2>Compare models</h2>'+btn('matchModels','Check LM Studio files','verify','soft')+'</div>'+
   '<div class="modelControls"><label>Compare variants<select id="compareVariants"><option value="">Custom selection</option>'+groups+'</select></label>'+
   '<label>Memory profile<select id="comparePC" aria-label="Memory profile">'+pcs.map((p,i)=>'<option value="'+i+'"'+(i===desk.pc?' selected':'')+'>'+esc(p.name)+' · '+(p.gb-p.reserve)+' GB budget</option>').join('')+'</select></label>'+
   '<label class="visionToggle"><input type="checkbox" id="includeVision" '+(desk.withVision?'checked':'')+'> Include linked vision files</label></div>'+
   '<p class="modelHint">'+(diff?'<b>'+size(diff)+' difference</b> · Largest to smallest. ':'')+'Estimates use file sizes against '+(pc.gb-pc.reserve)+' GB of '+(pc.pool==='gpu'?'VRAM':'shared memory')+' after a '+pc.reserve+' GB reserve. Actual use varies with context and runtime.</p>'+
   compareRelations(selected)+'<div class="compareGrid">'+cards+'</div>'+
   '<p>Typical uses come from catalog labels or names. A past Vault test applies to that exact weight file. It cannot confirm LM Studio support or performance on the selected profile. Speed samples and ratings stay in this tab.</p>'+
   '<div class="actions spaced">'+btn('page','Edit computers','software','soft','machines')+btn('mf-open','Find a model','down','soft')+'</div></section>'
}

function selectedResults(kind){
 const term=desk.terms[kind]??feed[kind]?.term??'';
 const saved=(feed.searches||[]).find(x=>x.kind===kind&&x.term===term);
 return {term,data:saved||(feed[kind]?.term===term?feed[kind]:null)}
}
function discoveryResults(kind){
 const git=kind==='github', {term,data:a}=selectedResults(kind);
 const recent=(feed.searches||[]).filter(s=>s.kind===kind);
 const rows=(a?.items||[]).filter(x=>!savedSource(topicKey(kind,x.repo),'ignore'));
 const presets=git?['','rust','offline','machine-learning']:['','Qwen','unsloth','ggml-org'];
 const label=git?'Topic or owner/repository':'Publisher or owner/repository';
 const controls='<form id="providerSearch" class="srcFilter"><input aria-label="'+label+'" maxlength="180" id="termWeb" value="'+esc(term)+'" placeholder="'+label+'">'+(canDiscover()?'<button type="submit" class="primary">Check online</button>':'<button type="submit">Search saved</button>')+'</form><div class="actions spaced">'+[...new Set([...presets,...recent.map(t=>t.term)])].map(t=>btn('setProvider',t||'Trending','','soft '+(term===t?'isFollowed':''),t)).join('')+'</div>';
 const intro=git?'Explore public projects created in the past 30 days, ranked by stars. Growth is measured from your previous saved search. Popularity alone does not confirm identity or safety.':'Check a publisher for recent models, including new names outside your library. Each check saves up to 30 listings. First seen means absent from the previous saved results for this publisher.';
 const cached=a?'<p>Saved '+esc(stampText(a.at))+(a.previous?' · compared with '+esc(stampText(a.previous)):' · first snapshot')+'</p>':'<p>No saved results for this search. Use the regular app in Online mode for a manual check.</p>';
 const cards=rows.map(row=>{
    const x={...row,kind,key:topicKey(kind,row.repo)};
    const badge=row.new?'First seen':row.changed?'Revision changed':row.topic||nameOfSource(kind);
    const growth=row.growth?(row.growth>0?' +':' ')+row.growth+' since last check':'';
    return '<article class="pack srcResult"><div class="eyebrow">'+esc(badge)+'</div><h3>'+esc(row.repo)+'</h3><p>'+esc(String(row.text||'').slice(0,200))+'</p><small>'+Number(row.stars||0).toLocaleString()+(git?' stars':' likes')+esc(growth)+' · '+esc(row.license||'License unknown')+'</small>'+sourceLinks(x)+'</article>'
 }).join('');
 return '<section class="section sourceIntro"><h2>'+(git?'Rising GitHub projects':'Publisher releases')+'</h2><p>'+intro+'</p>'+controls+cached+privacyHint()+'</section><div class="packs">'+cards+'</div>'
}
function mountDiscovery(el,k){
 const models=k==='models',comparing=k==='compareAI',tab=comparing?'compare':models?desk.modelTab:desk.gitTab;
 const tabs=models?[['find','Search'],['generations','New generations'],['publishers','Publisher releases'],['library','Model sources']]:[['library','Library projects'],['trending','Rising projects']];
 const nav=k==='updates'||comparing?'':'<div class="actions sourceTabs">'+tabs.map(([key,label])=>btn('sourceTab',label,'',tab===key?'primary':'',key)).join('')+'</div>';
 const body=k==='updates'?updateMonitor():k==='github'&&tab==='library'?ghDashboard():tab==='compare'?compareDesk():models&&tab==='find'?modelFinder():tab==='generations'?generationDesk():tab==='library'?'<section class="section"><h2>'+(models?'Model sources':'GitHub sources')+'</h2><p>Review catalog references, saved releases and followed projects. Checks only run on request.</p>'+privacyHint()+sourceList(localSources(k))+'</section>':discoveryResults(k);
 el.innerHTML=nav+body+(comparing||k==='github'||tab==='find'?'':additions());
 if(k==='github'&&tab==='library')bindGithub();
 if(models&&tab==='generations')bindGenerations(el);
 if(models&&tab==='find')bindModelFinder();
 if($('#repoScope')){
    $('#repoFilter').oninput=e=>{desk.query=e.target.value;$('#monitorRows').innerHTML=monitorRows()};
    $('#repoScope').onchange=e=>{desk.filter=e.target.value;$('#monitorRows').innerHTML=monitorRows()}
 }
 if($('#comparePC')){
    $('#includeVision').onchange=e=>{desk.withVision=e.target.checked;mountDiscovery(el,k);$('#includeVision').focus({preventScroll:true})};
    $('#compareVariants').onchange=e=>{
      if(e.target.value==='')return;
      const ids=variantSets[Number(e.target.value)];if(!ids)return;
      desk.chosen=[ids[0],ids[1],ids[2]||''];mountDiscovery(el,k)
    };
    for(const field of $$('.qualityPick'))field.onchange=e=>{
      const x=modelOptions().find(o=>o.id===desk.chosen[Number(field.dataset.slot)]);
      if(!x)return;
      if(/^[1-5]$/.test(e.target.value))comparisonRatings.set(qualityKey(x),e.target.value);
      else comparisonRatings.delete(qualityKey(x))
    };
    $('#comparePC').onchange=e=>{desk.pc=Number(e.target.value);mountDiscovery(el,k)};
    for(const field of $$('.comparePick'))field.onchange=e=>{desk.chosen[Number(field.dataset.slot)]=e.target.value;mountDiscovery(el,k)}
 }
 if($('#providerSearch'))$('#providerSearch').onsubmit=async e=>{
    e.preventDefault();const term=$('#termWeb').value.trim(),button=e.target.querySelector('button');
    try{
       if(k==='github'&&term.includes('/')){await ghOpen(githubLink(term));return}
       if(term.includes('/')){
          if(!/^[\w+-][\w.+-]*\/[\w+-][\w.+-]*$/.test(term))throw Error('Enter an owner and repository name.');
          openSource(topicKey(k,term));return
       }
       desk.terms[k]=term;
       if(canDiscover()){listingPrompt(k,term,false);return}
       if(page===k)await panel()
    }catch(error){toast(error.message)}finally{button.disabled=false;button.textContent=canDiscover()?'Check online':'Search saved'}
 }
}
function metadataLine(key,label){
 return '<div class="evidenceRow"><small>'+esc(key)+'</small><span>'+esc(label||'Unknown')+'</span></div>'
}
function continuityHTML(v){
 const c=v.continuity;
 if(!c||c.version!==1)return '<div class="sourceStamp">Older review · Inspect again for identity and file comparisons.</div>';
 const labels={blocked:'Source conflict · Additions blocked',empty:'No eligible files to compare',first:'First observation',match:'File list matches an earlier inspection',new:'New version for this source'};
 const id=v.sourceId?metadataLine(v.kind==='github'?'Account / repository IDs':'Provider record ID',v.sourceId):'<p>No stable identifier reported. Only the repository path and file evidence are available.</p>';
 return '<div class="sourceStamp'+(c.stage==='blocked'?' alert':'')+'"><b>'+esc(labels[c.stage]||'Inspection required')+'</b>'+
   (c.issues||[]).map(issue=>'<p class="warning">'+esc(issue)+'</p>').join('')+id+
   (c.previousVersion?metadataLine('Previous accepted version',c.previousVersion):'')+
   (c.previousAt?metadataLine('Previous inspection',stampText(c.previousAt)):'')+
   (c.previousId&&!c.identityMatch?metadataLine('Previous identifier',c.previousId):'')+
   (c.identityMatch?'<p>Identifier matches the saved record.</p>':'')+
   '<p>'+esc(c.fileCount)+' eligible files · '+esc(c.pinned)+' match an existing catalog or queue URL, size and SHA-256.</p>'+
   '<p>This compares local inspection history. Publisher identity and signatures still need independent verification.</p></div>'
}
function evidence(v){
 const git=v.kind==='github',p=v.info||{};
 const adv=v.advisories;
 // A conflict or an outdated review needs attention, so it stays in view.
 const open=v.continuity?.version!==1||v.continuity.stage==='blocked';
 const signals=git?
   metadataLine('Release author',v.author)+metadataLine('Published',v.published?.slice(0,10))+
   metadataLine('Account type',p.ownerType)+metadataLine('Project created',p.created?.slice(0,10))+
   metadataLine('Repository status',p.archived?'Archived':p.disabled?'Disabled':p.fork?'Fork':p.fork===false?'Original repository':'Unknown')+
   metadataLine('Signature files',v.signatureListing!==1?'Older inspection · listing unconfirmed':v.signatureFiles?.length?v.signatureFiles.join(', ')+' · unverified':'None recognized')+
   '<h3>Advisory history</h3>'+(adv==null?'<p class="warning">Advisories unavailable. Review the repository manually.</p>':adv.length?adv.map(a=>'<p class="warning">'+esc(a.severity)+' · '+esc(a.id)+'<br>'+esc(a.title)+'</p>').join('')+'<p>Up to 20 public advisories are shown. Check which versions each one affects.</p>':'<p>No published advisories were returned. This does not establish safety.</p>'):
   metadataLine('Model task',p.text)+metadataLine('Downloads reported',typeof p.downloads==='number'?p.downloads.toLocaleString():'Unknown')+
   metadataLine('Signatures & advisories','Outside this model check')+
   metadataLine('Access',v.restricted?'Restricted':'Public listing')+metadataLine('Last modified',p.modified?.slice(0,10));
 return '<div class="evidence"><small>Saved review · '+esc(stampText(v.at))+'</small>'+(git?'<h3>Stable tag</h3><div class="hash">'+esc(v.tag)+'</div>':'')+(open?continuityHTML(v):'')+signals+
  (git&&open?'':'<details class="techDetails"><summary>Technical details</summary>'+(git?'':metadataLine('Model revision',v.tag))+(open?'':continuityHTML(v))+'</details>')+'</div>'
}
function noReleaseFiles(v){
 const listed=(sources().get(topicKey(v.kind,v.repo))?.local||[]).filter(k=>by[k]);
 return '<p>'+(v.kind==='models'?'This page can only add GGUF files, the type most local AI apps open. No GGUF files with complete details were found here.':'No downloads with a published checksum were found in this release.')+'</p>'+
  (listed.length?'<p>Vault already lists files from this project in Download & Store.</p><div class="actions">'+listed.map(k=>btn('store-find',by[k].name,'folder','soft',k)).join('')+'</div>':'')
}
function releaseFiles(v){
 const excluded=v.excluded||[], options=v.options||[];
 const current=sources().get(topicKey(v.kind,v.repo))?.observation;
 const blocked=v.held||v.continuity?.stage==='blocked';
 const stale=blocked||v.continuity?.version!==1||!['first','new','match'].includes(v.continuity?.stage)||!current?.available||!v.token||current.inspection!==v.token||current.versions?.[0]?.tag!==v.tag;
 const warning=blocked?'<p class="warning">Additions are disabled. Existing files and queue entries were kept.</p>':stale&&options.length?'<p class="warning">The latest check did not confirm this version. Look up the files again to add it.</p>':'';
 const list=options.map((x,i)=>{
    const multi=x.files.length>1,caption=x.name.split(' / ').slice(1).join(' / '),adapter=/mmproj|projector/i.test(caption);
    const names=x.files.map(f=>'<div class="fileEvidence"><b>'+esc(f.path.split('/').pop())+'</b><small>'+size(f.size)+'</small><div class="hash">SHA-256 · '+esc(f.digest)+'</div></div>').join('');
    const duplicate=typeof findDuplicate==='function'?findDuplicate(x):'';
    const already=feed.extras?.find(e=>e.id===x.id);
    const status=already?(already.files.map(f=>f.digest).join()===x.files.map(f=>f.digest).join()?'Already added':'Checksum changed · Existing copy preserved'):'';
    return '<details class="releaseChoice"><summary>'+esc(caption)+' · '+size(x.bytes)+(multi?' · '+x.files.length+' parts':'')+'</summary><p>'+esc(x.note)+'</p>'+(duplicate?'<p class="positive">'+esc(duplicate)+'</p>':'')+names+
    '<div class="actions spaced">'+(v.kind==='models'&&!adapter?btn('compareRelease','Compare','list','soft',i):'')+
    (already?'<small>'+esc(status)+'</small>':canDiscover()&&!stale?btn('reviewQueue',multi?'Review all parts':'Review addition','plus','soft',i):'')+'</div></details>'
 }).join('');
 return warning+'<h3>Files you can add · '+options.length+'</h3>'+(list||noReleaseFiles(v))+(excluded.length?'<details class="releaseChoice"><summary>Excluded · '+excluded.length+'</summary>'+excluded.map(e=>'<p class="canCopy">'+esc(e.file)+'<br><small>'+esc(e.reason)+'</small></p>').join('')+'</details>':'')
}
function openSource(key){
 const [kind,repo]=key.split(':');
 if(!['models','github'].includes(kind)||!/^[\w+-][\w.+-]*\/[\w+-][\w.+-]*$/.test(repo))throw Error('Invalid repository name.');
 const x=sources().get(key)||{kind,repo,key,info:{},refs:[],local:[]};
 const git=kind==='github',url='https://'+(git?'github.com':'huggingface.co')+'/'+repo;
 desk.source=key;desk.activeReview=x.review||null;
 const history=x.observation?.versions||[];
 const refs=x.refs.length?'<h3>Listed version</h3>'+x.refs.map(v=>'<div class="hash">'+esc(v)+'</div>').join(''):'';
 const latest=history.length?'<h3>Versions seen</h3>'+history.map(h=>metadataLine(stampText(h.at),h.tag)).join(''):'';
 const versions=refs+latest?'<details class="techDetails"><summary>Version history</summary>'+refs+latest+'</details>':'';
 const note=x.observation?.available===false?'<p class="warning">The last check failed. Showing previously saved information.</p>':'';
 show('<div class="inside review sourceReview"><div class="label">'+nameOfSource(kind)+'</div><h2>'+esc(repo)+'</h2><p>'+esc(String(x.info.text||'').slice(0,300))+'</p>'+
     metadataLine('Publisher account',repo.split('/')[0])+metadataLine('Reported license',x.info.license)+
     '<p>Verify the publisher independently. The app checks published hashes and repository paths. Signatures remain unverified. Files never run automatically.</p>'+
     '<div class="actions">'+followButton(x)+(canDiscover()?btn('inspectSource',git?'Look up latest release':'Look up files','search','primary',key)+'<a target="_blank" rel="noopener noreferrer" href="'+esc(url)+'">Open source ↗</a>':'')+'</div>'+
     (canDiscover()?'':'<p>Online access in the regular service is required to refresh release details.</p>')+note+versions+
     (x.review?evidence(x.review)+releaseFiles(x.review):'<p>Nothing looked up yet.</p>')+'</div>')
}
function inspectChoice(x){
 if(!x)throw Error('Reopen the saved release to review this selection.');
 const summary=x.files.map(f=>'<div class="fileEvidence"><b>'+esc(f.path.split('/').pop())+' · '+size(f.size)+'</b><div class="hash">'+esc(f.url)+'</div><div class="hash">SHA-256 · '+esc(f.digest)+'</div></div>').join('');
 const record=desk.activeReview;
 const observation=record?.requestedTag?record.observation:record?sources().get(topicKey(record.kind,record.repo))?.observation:null;
 const exact=!!record?.token&&observation?.available&&observation.inspection===record.token&&observation.versions?.[0]?.tag===record.tag
   &&!record.held&&(!record.requestedTag||record.requestedTag===record.tag)&&record.continuity?.version===1&&['first','match','new'].includes(record.continuity.stage)&&!record.disabled&&record.options?.some(item=>item.id===x.id);
 const code=x.role==='GitHub';
 const companions=code&&record?.signatureListing===1?record.signatureFiles?.filter(name=>x.files.some(f=>{
   const base=f.path.split('/').pop();return name.startsWith(base)&&/^\.(sig|asc|minisig|sigstore|bundle)$/i.test(name.slice(base.length))
 })):null;
 const r=record?.continuity||{};
 const c={source:exact?'matched':'outdated',status:'queued',level:'caution',reason:!exact?'limited':record.advisories?.length?'advisories':code?'software':'pending',
   signatures:companions?.length,reports:exact?record.advisories?.length:null,community:exact?record.info:null,license:record?.info?.license,
   revision:record?.tag,inspected:exact?record.at:null,identity:exact&&r.identityMatch,comparison:{state:r.stage,priorId:r.previousId,recordId:record?.sourceId,issues:r.issues,
   previous:r.previousVersion,previousAt:r.previousAt,latest:observation?.versions?.[0]?.tag,reviewTag:record?.tag,reviewAt:record?.at,checked:observation?.checked,available:observation?.available,
   matched:exact?x.files.length:null,total:x.files.length,signatureNames:companions,advisories:exact?record.advisories:null,author:record?.author,fork:record?.info?.fork}};
 const action=!exact?'<p class="warning">Review the current listing again before adding this file.</p>':canDiscover()?btn('confirmQueueRelease','Add to queue','plus','primary',x.id):'<p>Use Online mode in the regular application for this action.</p>';
 show('<div class="inside review sourceReview"><h2>'+esc(x.name)+'</h2><p>'+x.files.length+(x.files.length===1?' file':' files')+' · '+size(x.bytes)+' · '+esc(x.note)+'</p>'+checkPanel(c)+evidenceRows(additionInfo(x),c)+'<div class="summary">'+summary+'</div><p>Adding to the queue does not start a download.</p><div class="actions">'+action+btn('close','Cancel')+'</div></div>')
}
async function discoveryAction(a,id,b){
 switch(a){
 case 'publisherView':desk.modelTab='publishers';navigate('models');break;
 case 'compareOne':{
   const pair=variantSets.find(v=>v.includes(id));
   const values=[id,...(pair||desk.chosen).filter(v=>v&&v!==id)];
   desk.chosen=Array.from({length:3},(_,i)=>values[i]||'');
   $('#modal').close();navigate('compareAI');break
 }
 case 'generations':desk.modelTab='generations';navigate('models');break;
 case 'reviewPublishers':reviewPublishers();break;
 case 'checkPublishers':await startPublisherChecks();break;
 case 'publisherListings':desk.modelTab='publishers';desk.terms.models=id;mountDiscovery($('#panel'),'models');break;
 case 'sourceTab':if(id==='compare'){navigate('compareAI');break}if(page==='models')desk.modelTab=id;else desk.gitTab=id;mountDiscovery($('#panel'),page);break;
 case 'setProvider':desk.terms[page]=id;mountDiscovery($('#panel'),page);$('#termWeb').focus();break;
 case 'openSource':openSource(id);break;
 case 'hideSource':case 'resetHidden':case 'followSource':{
    changeSource(id,a==='followSource'?'watch':'ignore');
    if($('#modal').open&&a==='followSource'){
       if($('#modal .ghProject')&&gh.project)await ghOpen(gh.project,true);
       else openSource(id)
    }
    if(['models','updates','github'].includes(page))mountDiscovery($('#panel'),page);break
 }
 case 'showSources':
    desk.filter=id==='all'?'all':'mine';$('#repoScope').value=desk.filter;
    $('#monitorRows').innerHTML=monitorRows();$('#repoScope').focus();break;
 case 'reviewChecks':checkPrompt(desk.visible);break;
 case 'runChecks':await runChecks();break;
 case 'stopChecks':desk.stop=true;break;
 case 'inspectSource':{
    const [source,repo]=id.split(':');listingPrompt(source,repo,true);break
 }
 case 'reviewQueue':
    if(desk.activeReview?.kind==='models'){finding.repo=desk.activeReview.repo;await reviewChoice(desk.activeReview.options[Number(id)]?.id)}
    else inspectChoice(desk.activeReview?.options[Number(id)]);
    break;
 case 'compareRelease':{
    const x=desk.activeReview?.options[Number(id)];if(!x)throw Error('Review the model again.');
    desk.chosen[2]=x.id;$('#modal').close();navigate('compareAI');break
 }
 case 'confirmQueueRelease':{
    if(!canDiscover()||!desk.activeReview)return;
    const record=desk.activeReview;
    const tag=record.requestedTag?{tag:record.requestedTag,repo:record.repo,digest:record.options.find(x=>x.id===id)?.files?.[0]?.digest}:{};
    b.disabled=true;await call('addRelease',{key:id,review:record.token,...tag});
    viewDownload(id);toast('Saved in Downloads. No download started.');break
 }
 }
}

// A match only describes the selected bytes versus a saved file record.
// No filesystem locations or external applications are inspected.
function matchTargets(options){
 const targets=[];
 for(const x of options)for(const [kind,files] of [['Weights',x.weights],['Vision file',x.adapters]]){
   if(!files.length||!files.every(f=>/\.(gguf|safetensors)$/i.test(f.path)))continue;
   const pins=weightPins(files);
   if(pins)targets.push({id:x.id,title:x.title,kind,repo:x.repo,pins:pins.split('|')})
 }
 return targets
}
function matchedParts(targets,read){
 const unique=new Set(read);
 return targets.map(t=>{
   const remaining=new Set(unique);
   const found=t.pins.filter(pin=>remaining.delete(pin)).length;
   return {...t,found,complete:found===t.pins.length}
 }).filter(t=>t.found).sort((a,b)=>Number(b.complete)-Number(a.complete)||b.found-a.found)
}
function readModelFile(file,xhr,progress){
 return new Promise((resolve,reject)=>{
   if(location.protocol!=='http:'||location.hostname!=='127.0.0.1')return reject(Error('Use the local Vault app to check files.'));
   xhr.open('POST','/api/model-hash');
   xhr.setRequestHeader('X-Vault',catalog.key);
   xhr.setRequestHeader('X-Vault-File-Check','sha256');
   xhr.setRequestHeader('Content-Type','application/octet-stream');
   xhr.responseType='json';
   xhr.upload.onprogress=e=>progress(e.loaded);
   xhr.onerror=()=>reject(Error('Read interrupted. Check the drive and try again.'));
   xhr.onabort=()=>reject(Error('Check stopped.'));
   xhr.onload=()=>{
     const r=xhr.response;
     if(xhr.status!==200||r?.size!==file.size||!/^[a-f0-9]{64}$/.test(r.sha256))return reject(Error(r?.error||'Incomplete file check.'));
     resolve(r.size+'-'+r.sha256)
   };
   xhr.send(file.slice(0,file.size,'application/octet-stream'))
 })
}
async function openModelCheck(){
 const dialog=$('#modal');
 show('<div class="inside review modelCheck"><div class="label">On this PC only</div><h2>Check LM Studio files</h2>'+
   '<p>Choose local GGUF or Safetensors files from your model folder. Include every part of a split model. Vault compares their SHA-256 checksums with saved listings.</p>'+
   '<p>Only files with a matching size will be read by the local Vault service. No folder scan, import or download.</p>'+
   '<input type="file" id="modelFiles" multiple accept=".gguf,.safetensors" aria-label="Local model files" disabled>'+
   '<p role="status" id="modelRead">Loading saved records…</p><div id="modelBar"></div>'+
   '<div class="actions"><button id="startCheck" class="primary" disabled>Check files</button><button id="stopCheck" hidden>Stop</button></div>'+
   '<div id="modelMatches"></div><div id="modelNames"></div></div>');
 const host=$('#modal .modelCheck'),picker=$('#modelFiles'),status=$('#modelRead'),start=$('#startCheck'),stop=$('#stopCheck');
 const meter=$('#modelBar'),results=$('#modelMatches'),list=$('#modelNames');
 const snapshot=await data('/api/discover');
 if(!host.isConnected||!dialog.open)return;
 const targets=matchTargets(modelOptions(snapshot)),pins=new Set(targets.flatMap(x=>x.pins));
 const sizes=new Set([...pins].map(pin=>Number(pin.split('-')[0])));
 let rows=[],total=0,current=null,cancelled=false;
 const cancel=()=>{cancelled=true;current?.abort()};
 stop.onclick=cancel;
 // A close event from the previous dialog can arrive after this one opens.
 function releasePicker(){
    if(dialog.open&&host.isConnected)return;
    dialog.removeEventListener('close',releasePicker);
    cancel();picker.value='';rows=[];host.remove()
 }
 dialog.addEventListener('close',releasePicker);
 const render=()=>{
   const found=matchedParts(targets,rows.map(r=>r.pin).filter(Boolean));
   results.innerHTML=found.map(t=>'<div class="matchRecord"><div class="label">'+
    (t.complete?(t.kind==='Weights'?'All weights match':'Vision file matches'):'Partial match')+' · '+t.found+' of '+t.pins.length+'</div>'+
    '<b>'+esc(t.title)+'</b><small>'+esc(t.repo)+'</small>'+btn('compareOne','Compare','list','soft',t.id)+'</div>').join('')+
    (found.length?'<p>These bytes match saved records. This check does not test safety, compatibility or whether the file is already in Vault.</p>':'');
   list.innerHTML=rows.map(r=>'<div><b>'+esc(r.file.name)+'</b><small>'+size(r.file.size)+' · '+esc(r.label)+'</small></div>').join('')
 };
 picker.disabled=false;status.textContent='Choose up to 128 files to preview their sizes.';
 picker.onchange=()=>{
   rows=[];total=0;start.disabled=true;meter.innerHTML='';
   if(picker.files.length>128){render();status.textContent='Choose up to 128 files at a time.';return}
   rows=Array.from(picker.files,file=>{
      const reason=!/\.(gguf|safetensors)$/i.test(file.name)?'Unsupported file type':
        file.size>512*1024**3?'Over 512 GiB':!sizes.has(file.size)?'No matching size':'';
      if(!reason)total+=file.size;
      return {file,skip:!!reason,label:reason?'Skipped · '+reason:'Ready to check'}
   });
   const count=rows.filter(r=>!r.skip).length;
   start.disabled=!count;
   status.textContent=count?count+' to check · '+size(total)+' to read. Large files may take several minutes.':
     rows.length?'No matching file sizes in saved records.':'Choose files to check.';
   render()
 };
 start.onclick=async()=>{
   if(!total||current||start.disabled)return;
   cancelled=false;start.disabled=picker.disabled=true;stop.hidden=false;
   let done=0,checked=0,failed=0;
   const todo=rows.filter(r=>!r.skip);
   for(const r of todo){r.pin=null;r.label='Waiting'}
   render();
   try{
     for(const [i,row] of todo.entries()){
       if(cancelled||!host.isConnected||!dialog.open)break;
       const progress=n=>{
         if(!host.isConnected||!dialog.open){cancel();return}
         const bytes=done+Math.min(row.file.size,n);
         status.textContent='Checking '+(i+1)+' of '+todo.length+' · '+size(bytes)+' / '+size(total)+' · '+row.file.name;
         meter.innerHTML=bar(bytes,total)
       };
       current=new XMLHttpRequest();progress(0);
       try{
         row.pin=await readModelFile(row.file,current,progress);
         row.label=pins.has(row.pin)?'Checksum matched':'Different checksum';
         checked++;done+=row.file.size;
       }catch(err){
         row.label=cancelled?'Stopped':err.message;
         if(!cancelled)failed++;
       }finally{current=null}
       render()
     }
   }finally{
     for(const r of todo)if(r.label==='Waiting')r.label='Unchecked';
     status.textContent=(cancelled?'Stopped · ':'')+checked+' checked · '+rows.filter(r=>pins.has(r.pin)).length+' matched · '+(rows.length-todo.length)+' skipped'+(failed?' · '+failed+' read errors':'');
     meter.innerHTML='';stop.hidden=true;start.disabled=picker.disabled=false;start.textContent='Check again';render()
   }
 }
}
