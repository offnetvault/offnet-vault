'use strict';
// Ephemeral hardware readings and endpoint selection. Only a reviewed
// memory profile uses the existing profile save action.
const machine={info:null,loading:false,error:'',index:0,showAll:false};
const localChat={port:'8080',ids:[],choice:'',checked:false,busy:false,error:'',selection:null};
const ports=['8080','1234','11434'];
const selectedChat=()=>localChat.selection||{server:'8080',model:'local-model'};
const displayMemory=n=>Number.isFinite(n)?(n/1073741824).toFixed(1)+' GiB':'Unknown';
function detectedProfiles(info){
 if(!info)return [];
 const pools=[{name:'System RAM',pool:'shared',bytes:info.ram},
    ...(info.adapters||[]).map((x,i)=>({name:x.name||'Adapter '+(i+1),pool:'gpu',bytes:x.dedicated}))];
 return pools.filter(x=>Number.isFinite(x.bytes)&&x.bytes>=1e9).map(x=>{
    const gb=Math.min(4096,Math.floor(x.bytes/1e9));
    const reserve=Math.min(gb-1,Math.max(x.pool==='gpu'?2:6,Math.ceil(gb*(x.pool==='gpu' ? 0.2 : 0.25))));
    return {...x,gb,reserve}
 })
}
function fitCandidates(pc,all){
 const options=[];
 for(const it of items){
    if(!['ai','weights'].includes(it.type)||(!all&&!ready(it.id)))continue;
    const weights=it.files.filter(f=>/\.gguf$/i.test(f.path)&&!/projector|mmproj/i.test(f.path));
    if(!weights.length||stat(it.id).state==='conflict')continue;
    const bytes=weights.reduce((total,f)=>total+f.size,0);
    if(bytes>0&&memoryBand(bytes,pc)[1]==='positive')options.push({it,bytes})
 }
 return options.sort((a,b)=>Number(ready(b.it.id))-Number(ready(a.it.id))||b.bytes-a.bytes)
}
function hardwareBlock(){
 const h=machine.info, retry=btn('readHardware','Refresh','recover','soft');
 if(machine.loading||(!h&&!machine.error))return '<div class="section" role="status">Reading system memory and graphics adapters…</div>';
 if(!h)return '<div class="section"><h3>Hardware unavailable</h3><p class="canCopy">'+esc(machine.error)+'</p>'+retry+'</div>';
 const profiles=detectedProfiles(h);
 machine.index=Math.max(0,Math.min(profiles.length-1,machine.index));
 const focus=profiles[machine.index];
 const head='<div class="row deviceHead"><div><div class="label">This PC · '+esc(h.arch)+' · '+(h.threads||'Unknown')+' logical processors available</div><h2>Memory for local models</h2></div>'+retry+'</div>';
 const ram=h.ram?displayMemory(h.available)+' available of '+displayMemory(h.ram)+' system memory':'RAM reading unavailable';
 const gfx=h.adapters?.length?h.adapters.map(a=>esc(a.name||'Graphics adapter')+' · '+(Number.isFinite(a.dedicated)?displayMemory(a.dedicated)+' dedicated':'own memory unknown')).join('<br>'):h.gpuScan?'No hardware adapters reported':'Graphics information unavailable';
 const summary='<div class="hardwareNotes"><div>'+icon('software')+'<span>'+ram+'</span></div><div>'+icon('ai')+'<span>'+gfx+'</span></div></div>';
 if(!focus)return '<section class="section">'+head+summary+'<p>Use a manual profile to estimate model sizes.</p></section>';
 const list=fitCandidates(focus,machine.showAll);
 const budget=focus.gb-focus.reserve;
 const cards=profiles.map((p,i)=>'<button class="poolChoice" data-act="focusPool" data-id="'+i+'" aria-pressed="'+(machine.index===i)+'"><small>'+esc(p.name)+'</small><strong>'+(p.gb-p.reserve)+' GB</strong><span>Model budget · '+p.reserve+' GB reserved</span>'+bar(p.gb-p.reserve,p.gb)+'</button>').join('');
 const rows=list.slice(0,5).map(({it,bytes})=>'<button class="fitRow" data-act="detail" data-id="'+esc(it.id)+'"><span><b>'+esc(it.name)+'</b><small>'+(!ready(it.id)?'Catalog':stat(it.id).verified?'Checksum verified':'On disk · Size matched')+'</small></span><span>'+size(bytes)+'<small>'+size(budget*1e9-bytes)+' spare</small></span>'+icon('right')+'</button>').join('');
 return '<section class="section lens">'+head+summary+'<div class="poolGrid">'+cards+'</div>'+
 '<p>Choose one memory pool. Budgets round down to whole decimal GB and reserve space for the system, runtime and context. Shared graphics memory is already part of system RAM.</p>'+
 (focus.pool==='shared'&&Number.isFinite(h.available)&&budget*1e9>h.available?'<p class="warning">Less RAM is available right now than the estimated budget.</p>':'')+
 '<div class="row deviceHead"><h3>GGUF weights within budget · '+list.length+'</h3>'+btn('fitScope',machine.showAll?'On disk only':'Include catalog','list','soft')+'</div>'+
 (rows||'<p>No matching GGUF weights in this selection.</p>')+
 '<small>Up to five matches, largest on-disk weights first. Size alone cannot predict speed, compatibility or whether a model will load. Extra adapters may need more space.</small>'+
 '<div class="actions spaced">'+(page==='machines'?(computerList().length<6?btn('useBudget','Review new profile','plus','soft'):'<small>Six profiles saved. Edit an existing one below.</small>'):btn('page','Compare computers','software','soft','machines'))+btn('page','Compare models','ai','soft','models')+'</div></section>'
}
function drawHardware(){
 if(['machines','localAI'].includes(page)&&$('#pcSnapshot'))$('#pcSnapshot').innerHTML=hardwareBlock();
}
async function readHardware(refresh=false){
 if(machine.loading||(!refresh&&(machine.info||machine.error)))return;
 machine.loading=true;machine.error='';drawHardware();
 try{machine.info=await call('computer')}
 catch(e){machine.info=null;machine.error=e.message}
 finally{machine.loading=false;drawHardware()}
}
function serverPanel(){
 const s=localChat, pick=selectedChat(), blocked=state.preview||s.busy||study.asking;
 const endpoint=serverLabel(pick);
 const controls='<div class="serverInput"><label>Server on this PC<select id="modelServer"'+(blocked?' disabled':'')+'>'+ports.map(p=>'<option value="'+p+'"'+(s.port===p?' selected':'')+'>127.0.0.1:'+p+'</option>').join('')+'</select></label>'+
    (blocked?'':btn('listLocal','Check server','search','primary'))+'</div>';
 const models=s.checked&&s.ids.length?'<div class="serverInput"><label>Reported models · '+s.ids.length+'<select id="localModel"'+(blocked?' disabled':'')+'>'+s.ids.map((id,i)=>'<option value="'+i+'"'+(s.choice===id?' selected':'')+'>'+esc(id)+'</option>').join('')+'</select></label>'+(blocked?'':btn('chooseLocal','Use for questions','ok','soft'))+'</div>':'';
 const note=state.preview?'Server requests are disabled in preview. Hardware estimates and book search work here.':s.busy?'Requesting model names…':s.error|| (s.checked&&!s.ids.length?'The server reported no usable model IDs.':'');
 return '<section class="section modelServer"><div class="label">Ask your library</div><h2>Local model server</h2>'+
    '<p>Start a trusted OpenAI-compatible server on this PC. Check server requests model names only. Questions and excerpts require a separate review. A server can log or forward what it receives.</p>'+
    controls+models+'<div role="status" class="'+(s.error?'warning':'')+'">'+esc(note)+'</div>'+
    '<div class="chosenModel"><span>'+icon('ai',20)+'</span><div><small>'+(s.selection?'Selected for this tab':'Default for single-model servers')+' · '+endpoint+'</small><b>'+esc(chatModelLabel(pick))+'</b></div></div>'+
    '<div class="actions">'+btn('page','Ask your library','read','soft','study')+(s.selection&&!blocked?btn('clearLocal','Use default','','soft'):'')+'</div>'+
    '<small>Model IDs come from the server. They do not confirm which file is loaded. No server starts automatically.</small></section>'
}
function mountServer(){
 if(page!=='localAI'||!$('#serverPanel'))return;
 $('#serverPanel').innerHTML=serverPanel();
 $('#modelServer').onchange=e=>{
    localChat.port=e.target.value;localChat.ids=[];localChat.choice='';localChat.checked=false;localChat.error='';mountServer()
 };
 if($('#localModel'))$('#localModel').onchange=e=>localChat.choice=localChat.ids[Number(e.target.value)]
}
function mountLocal(el){
 el.innerHTML='<div id="launchPanel"></div><div id="pcSnapshot">'+hardwareBlock()+'</div><div id="serverPanel"></div>';
 mountLauncher();mountServer();readHardware()
}
async function localAction(a,id,b){
 if(a==='readHardware')return readHardware(true);
 if(a==='focusPool'){machine.index=Number(id);drawHardware();return}
 if(a==='fitScope'){machine.showAll=!machine.showAll;drawHardware();return}
 if(a==='useBudget'){
    const p=detectedProfiles(machine.info)[machine.index];
    if(!p||computerList().length>=6)return;
    await computerAction('editComputer','new',b);
    $('#pcName').value=(p.pool==='shared'?'This PC · RAM':p.name).slice(0,48);
    $('#pcType').value=p.pool;$('#pcGB').value=p.gb;$('#pcReserve').value=p.reserve;return
 }
 const s=localChat;
 if(state.preview||s.busy||study.asking)return;
 if(a==='listLocal'){
    s.busy=true;s.error='';s.checked=false;s.ids=[];s.choice='';mountServer();
    try{
        const v=await call('localModels',{server:s.port,localConsent:true});
        s.checked=true;s.ids=v.ids;s.choice=s.ids[0]||''
    }catch(e){s.error=e.message}
    finally{s.busy=false;mountServer()}
 }else if(a==='chooseLocal'&&s.ids.includes(s.choice)){
    s.selection={server:s.port,model:s.choice};mountServer();toast('Selected for this tab.')
 }else if(a==='clearLocal'){s.selection=null;mountServer()}
}
