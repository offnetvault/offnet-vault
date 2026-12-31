'use strict';
// User choices and benchmark samples stay in the tab. Server ownership
// and the one-use review are checked by Rust even for stale tabs.
const runner={id:'tiny',backend:'cpu',review:null,bench:null,samples:[],testing:false};
const engineName=k=>k==='vulkan'?'Vulkan':'CPU';
const chatModelLabel=target=>target.server==='managed'?(target.name||'Vault model'):target.model;
const serverLabel=target=>target.server==='managed'?'Vault session on this PC':'127.0.0.1:'+target.server;
function runOptions(){
 return (catalog.launchable||[]).map(id=>by[id]).filter(x=>x&&stat(x.id)&&['partial','ready','present'].includes(stat(x.id).state))
   .map(x=>({id:x.id,name:x.name,file:x.files.find(f=>/\.gguf$/i.test(f.path)&&!/mmproj|projector/i.test(f.path))}))
   .filter(x=>x.file).sort((a,b)=>a.file.size-b.file.size)
}
// Draw-only decoration. Each path is local, with no external assets or pixel reads.
function studioWave(){
 let lines='';
 for(let i=0;i<23;i++){
   lines+='<path d="M0 '+(103-i*1.8)+' C105 '+(107-i*3)+' 134 '+(-65+5*i)+' 230 '+(47+2*i)+' S338 '+(3+4*i)+' 445 '+(44-3*i)+'"/>';
 }
 return '<svg aria-hidden="true" class="studioWave" viewBox="0 0 440 134" fill="none" stroke="currentColor" stroke-width="1.2">'+lines+'</svg>'
}
function placementLabel(v){
 if(v.backend!=='vulkan')return 'CPU only';
 const p=v.placement;
 if(p?.noGpu||p?.offloaded===0)return 'No GPU layers reported';
 if(!(p?.offloaded>0))return 'GPU use unconfirmed';
 return p.offloaded+' of '+p.total+' layers on GPU'
}
function sessionInfo(v){
 const p=v.placement;
 const devices=(p?.devices||[]).map(d=>esc(d.name)+' · '+d.mib.toFixed(1)+' MiB model buffer').join('<br>');
 const stats=[['Runtime',engineName(v.backend)],['Model size',size(v.size)],['Server startup',(v.loadMs/1000).toFixed(2)+' s']];
 const confirmed=v.backend==='cpu'||(p?.offloaded>0&&!p.noGpu);
 return '<div class="runtimeStats">'+stats.map(([k,x])=>'<div><small>'+k+'</small><strong>'+x+'</strong></div>').join('')+'</div>'+
    '<div class="runtimeDetails'+(confirmed?'':' uncertain')+'">'+icon(v.backend==='cpu'?'software':'ai',21)+'<div><b>'+placementLabel(v)+'</b>'+
    (devices?'<small>'+devices+'</small>':'')+(!confirmed?'<small>Vulkan was requested. CPU processing may be in use.</small>':'')+'</div></div>'+
    '<p class="runtimeNote">'+icon('verify',16)+' Model and runtime verified · Stop here or exit Vault to end the session.</p>'
}
function sampleHistory(){
 if(!runner.samples.length)return '';
 const high=Math.max(1,...runner.samples.map(x=>x.wallRate));
 const rows=runner.samples.map(x=>'<div class="runResult"><div class="row deviceHead"><b>'+esc(x.name)+' · '+engineName(x.backend)+'</b><strong>'+x.wallRate.toFixed(1)+' tokens/s</strong></div>'+
   bar(x.wallRate,high)+'<small>'+x.tokens+' output tokens · '+x.elapsedMs+' ms total'+(x.decodeRate?' · '+x.decodeRate.toFixed(1)+' tokens/s during generation':'')+'</small>'+
   '<small class="samplePlacement">'+esc(placementLabel(x))+'</small>'+
   (x.example?'<details><summary>Sample answer</summary><p>'+esc(x.example)+'</p></details>':'<small>No visible text returned.</small>')+'</div>').join('');
 return '<section class="section"><div class="row deviceHead"><h3>Speed samples</h3>'+btn('forgetSamples','Clear results','','soft')+'</div><p>Output tokens divided by request time, including prompt processing. The last six runs stay in this tab. Short results vary with the model and system load.</p>'+rows+'</section>'
}
function activeModel(v){
 const labels={runtime:'Checking the runtime archive',checking:'Verifying the model',loading:'Loading model',ready:v.id==='embed'?'Ready for search':'Ready for questions',stopping:'Stopping the model'};
 const canUse=v.phase==='ready'&&!runner.testing&&!study.asking;
 return '<section class="section lens studio">'+studioWave()+'<div class="row deviceHead"><div class="label">'+icon('ai')+' Local session</div><small class="sessionState'+(v.phase==='ready'?' ready':'')+'" role="status">'+esc(labels[v.phase]||'Starting')+'</small></div>'+
    '<h2>'+esc(v.name)+'</h2>'+
    (v.phase==='checking'?bar(v.checked,v.size)+'<small>SHA-256 · '+size(v.checked)+' / '+size(v.size)+'</small>':
     v.phase==='ready'?sessionInfo(v):
     '<p>Only the selected runtime and text weights are used.</p>')+
    (runner.testing?'<p role="status">Running the short sample…</p>':'')+
    '<div class="actions">'+(canUse?v.id==='embed'?btn('openMeaning','Search by meaning','search','primary'):btn('managedAsk','Ask your library','read','primary',v.session)+btn('sampleReview','Test speed','clock','soft',v.session):'')+
    (v.phase!=='stopping'?btn('stopVaultModel',v.phase==='ready'?'Stop model':'Cancel launch','close','soft',v.session):'')+'</div></section>'
}
function launchPanel(){
 const v=state.launcher||{};
 if(v.active)return activeModel(v)+sampleHistory();
 const list=runOptions();
 if(!list.some(x=>x.id===runner.id))runner.id=list[0]?.id||'tiny';
 const controls=list.length?'<div class="serverInput"><label>Text weights<select id="startWeight">'+
    list.map(x=>'<option value="'+esc(x.id)+'"'+(runner.id===x.id?' selected':'')+'>'+esc(x.name)+' · '+size(x.file.size)+'</option>').join('')+
    '</select></label><label>Runtime<select id="startBackend"><option value="cpu">CPU</option><option value="vulkan"'+(runner.backend==='vulkan'?' selected':'')+'>Vulkan · GPU</option></select></label>'+
    btn('reviewLaunch','Review launch','verify','primary')+'</div>':'<p>No supported original chat models are on disk.</p>'+btn('page','Browse models','ai','soft','ai');
 return '<section class="section lens modelServer studio">'+studioWave()+'<div class="label">'+icon('ai')+' From your archive</div><h2>Run a local model</h2><p>Choose a model and runtime. Vault verifies both files before launch. Everything runs on this PC.</p>'+
   (v.message?'<p class="warning" role="alert">'+esc(v.message)+'</p>':'')+controls+
   '<small>'+(state.preview?'Preview lets you review files. Launch and speed tests require the regular app.':'CPU is the default. Vulkan requires a compatible driver and enough graphics memory.')+'</small></section>'+sampleHistory()
}
function mountLauncher(){
 if(page!=='localAI'||!$('#launchPanel'))return;
 $('#launchPanel').innerHTML=launchPanel();
 if($('#startWeight'))$('#startWeight').onchange=e=>runner.id=e.target.value;
 if($('#startBackend'))$('#startBackend').onchange=e=>runner.backend=e.target.value;
}
function launchReview(v){
 const files=[[onLinux?'Runtime archive':'Runtime ZIP',v.runtime],[v.id==='embed'?'Search weights':'Text weights',v.model]].map(([label,f])=>'<div class="fileEvidence"><b>'+label+' · '+size(f.size)+'</b><div class="filepath">'+esc(f.path)+'</div><div class="hash">SHA-256 · '+esc(f.digest)+'</div></div>').join('');
 return '<div class="inside review"><div class="label">Local launch · '+engineName(v.backend)+'</div><h2>'+esc(v.name)+'</h2>'+
   (v.id==='embed'?'<p>For semantic search only. Launching the model does not index any books. Choose a book and review the number of titles separately.</p>':'')+
   '<p>This runs '+(onLinux?'llama-server from the pinned llama.cpp b13368 archive':'llama-server.exe from the pinned llama.cpp b13368 ZIP')+' in a temporary folder. Only proceed if you trust the runtime and model.</p>'+files+
   '<p>Vault checks both catalog hashes. The server uses 127.0.0.1 and receives its session key through a one-use '+(onLinux?'':'Windows ')+'pipe. Vault writes no key file. A crash can leave temporary runtime files.</p>'+
   '<p>The server handles text only, with 8,192 context tokens. It can use substantial memory. You can stop it from Local AI.</p>'+
   (state.preview?'<p>Launch is disabled in preview.</p>':state.job?.active?'<p>Wait for the current drive task to finish.</p>':btn('approveLaunch','Verify and start','ai','primary'))+
   ' '+btn('close','Cancel')+'</div>'
}
async function launchAction(a,id,b){
 const v=state.launcher||{};
 if(a==='forgetSamples'){runner.samples=[];mountLauncher();return}
 if(a==='reviewLaunch'){
    b.disabled=true;
    try{
       const choice={id:runner.id,backend:runner.backend};
       const review=await call('reviewModel',choice);
       if(page==='localAI'&&choice.id===runner.id&&choice.backend===runner.backend){
          runner.review=review;show(launchReview(review))
       }
    }finally{b.disabled=false}
    return
 }
 if(state.preview)return;
 if(a==='approveLaunch'){
    const r=runner.review;
    if(!r?.token)throw Error('Review this model again.');
    b.disabled=true;
    state.launcher=await call('startModel',{id:r.id,backend:r.backend,token:r.token,consent:true});
    runner.review=null;$('#modal').close();mountLauncher();refreshMeaning();return
 }
 if(!v.active||v.session!==id)throw Error('The model session changed. Open Local AI again.');
 if(a==='stopVaultModel'){
    b.disabled=true;state.launcher=await call('stopModel',{session:id});
    if(localChat.selection?.model===id)localChat.selection=null;
    mountLauncher();mountServer();refreshMeaning();return
 }
 if(v.id==='embed'||v.phase!=='ready'||runner.testing||study.asking)return;
 if(a==='managedAsk'){
    localChat.selection={server:'managed',model:v.session,name:v.name};navigate('study');return
 }
 if(a==='sampleReview'){
    runner.bench=v.session;
    show('<div class="inside review"><div class="label">Local speed test</div><h2>'+esc(v.name)+'</h2><p>Send this fixed prompt once to the running '+engineName(v.backend)+' model, with a limit of 48 output tokens.</p><blockquote>In one short sentence, describe a sunrise over a lake.</blockquote><p>No library passages or personal questions are included. The result stays in this tab.</p><div class="actions">'+btn('runSample','Run sample','clock','primary',v.session)+btn('close','Cancel')+'</div></div>');return
 }
 if(a==='runSample'&&runner.bench===id){
    runner.bench=null;runner.testing=true;$('#modal').close();mountLauncher();
    try{
       const result=await call('benchmarkModel',{session:id,consent:true});
       runner.samples.unshift({...result,id:v.id,name:v.name,backend:v.backend,placement:v.placement});runner.samples=runner.samples.slice(0,6)
    }finally{runner.testing=false;mountLauncher()}
 }
}
