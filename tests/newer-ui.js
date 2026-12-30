// From "is there anything newer?" to one approved download. Synthetic data only.
window.addEventListener('load',()=>setTimeout(async()=>{
 const wait=(n=70)=>new Promise(r=>setTimeout(r,n)),ok=(v,msg)=>{if(!v)throw Error(msg)};
 const click=s=>{const el=$(s);ok(el&&!el.disabled,'missing '+s);el.click()};
 const text=()=>$('#modal').innerText,panelText=()=>$('#panel').innerText,count=name=>sampleCalls.filter(x=>x===name).length;
 const fit=name=>{
   const wide=[...document.body.querySelectorAll('main *')].find(e=>e.getBoundingClientRect().right>innerWidth+1);
   ok(document.documentElement.scrollWidth<=innerWidth,name+' page overflow '+(wide?.className||wide?.tagName)+' '+wide?.innerText?.slice(0,40));
   if($('#modal').open){const m=$('#modal');ok(m.scrollWidth<=m.clientWidth+1,name+' dialog overflow')}
 };
 const paintOf=s=>getComputedStyle($(s)),green=()=>{const probe=document.createElement('i');probe.style.color='var(--green)';document.body.append(probe);const c=getComputedStyle(probe).color;probe.remove();return c};
 // A small library: six saved titles, nothing added yet.
 const mine=['ollama','sd-win','whisper-win','llama-win','piper','zimage'];
 mock.library.rows.length=mock.discover.extras.length=0;mock.library.newer=[];
 for(const x of cat.items){const on=mine.includes(x.id);Object.assign(st.stats[x.id],{state:on?'ready':'missing',n:on?x.bytes:0,done:on?x.files.length:0,verified:on})}
 const at=1798575000,listed=(repo,tag,name,size,published)=>({source:'github:'+repo,name,size,url:'https://github.com/'+repo+'/releases/download/'+tag+'/'+name,tag,published,add:true});
 const ollama='ollama/ollama',sd='leejet/stable-diffusion.cpp',fresh=[
   listed(ollama,'v0.40.26','ollama-windows-amd64-rocm.zip',344537155,'2026-12-24T04:43:37Z'),listed(ollama,'v0.40.26','ollama-windows-amd64.zip',1812044673,'2026-12-24T04:43:37Z')];
 const results={
   ollama:{state:'newer',have:{id:'ollama',tag:'v0.40.25'},files:fresh},
   'sd-win':{state:'newer',have:{id:'sd-win',tag:'master-1281-b76a6c3'},files:[listed(sd,'master-1352-400a530','sd-master-400a530-bin-win-vulkan-x64.zip',23999917,'2026-12-27T17:04:22Z')]},
   'whisper-win':{state:'same',newest:{id:'whisper-win',tag:'b5907'},later:'v1.9.6'},'llama-win':{state:'same',newest:{id:'llama-win',tag:'b13368'},trial:'b13805'},piper:{state:'same',newest:{id:'piper',tag:null}},zimage:{state:'same',newest:{id:'zimage',tag:null}}
 };
 const line=id=>mock.discover.newer.find(x=>x.id===id);
 const base=window.fetch,asked=[],fetched=[];
 let fail={},token='page-1',refuse='',hold=null,reviewed;
 const options=fresh.map((f,i)=>({id:'extra-'+String(i+1).repeat(24),name:ollama+' / '+f.name,role:'GitHub',link:'https://github.com/'+ollama,note:'Check the publisher.',bytes:f.size,
   files:[{path:'Additions/GitHub/extra-'+(i+1)+'/'+f.name,url:f.url,size:f.size,method:'sha256',digest:String(i+1).repeat(64)}]}));
 window.fetch=async(endpoint,params)=>{
   if(params?.method!=='POST')return base(endpoint,params);
   const input=JSON.parse(params.body);
   const reply=v=>{sampleCalls.push(input.action);return new Response(JSON.stringify(v),{status:200,headers:{'Content-Type':'application/json'}})};
   const refused=error=>{sampleCalls.push(input.action);return new Response(JSON.stringify({error}),{status:400,headers:{'Content-Type':'application/json'}})};
   if(input.action==='checkSource'){
     const key=input.source+':'+input.repo,why=fail[key];
     ok(input.approved===true,'approved check');asked.push(key);
     if(hold)await hold;
     for(const row of mock.discover.newer.filter(x=>x.sources.includes(key))){
       if(why)row.failed=why;else Object.assign(row,{at,failed:null},results[row.id]||{state:'same',newest:{id:row.id,tag:null}})
     }
     mock.library.newer=mock.discover.newer.filter(x=>x.state==='newer');
     return reply({kind:input.source,repo:input.repo,available:!why,why:why||null,versions:[]})
   }
   if(input.action==='release'){
     ok(input.approved===true&&input.source==='github'&&input.repo===ollama&&!input.tag,'one approved page');
     if(refuse){line('ollama').failed='limit';return refused(refuse)}
     line('ollama').failed=null;
     mock.discover.reviews=[{kind:'github',repo:ollama,tag:'v0.40.26',token,at,published:fresh[0].published,author:'ollama',info:{license:'mit',ownerType:'Organization',fork:false},options,signatureListing:1,signatureFiles:[],
       excluded:[{file:'ollama-linux.tar.zst',reason:'Missing SHA-256'}],advisories:Array.from({length:20},(_,i)=>({id:'GHSA-'+i,severity:'high',title:'<b>Older problem '+i+'</b>'})),continuity:{stage:'new',version:1,issues:[],fileCount:2,pinned:0}}];
     mock.discover.observations=[{kind:'github',repo:ollama,available:true,checked:at,inspection:token,versions:[{tag:'v0.40.26',at}]}];
     return reply(mock.discover.reviews[0])
   }
   if(input.action==='reviewDownload'&&input.pick){
     ok(input.pick===token,'current page');reviewed=input;
     const chosen=input.ids.map(id=>options.find(x=>x.id===id));
     return reply({...input,root:st.root,mode:st.mode,token:'approve-me',unsaved:input.ids,
       checks:Object.fromEntries(input.ids.map(id=>[id,{status:'queued',level:'caution',reason:'software',source:'matched',ready:false,revision:'v0.40.26',inspected:at,reports:20}])),
       storage:{...sampleStorage,movable:[],enough:true,needed:{archive:chosen.reduce((n,x)=>n+x.bytes,0)},roles:{archive:['GitHub']}},
       files:chosen.flatMap(x=>x.files.map(asset=>({asset,item:x.id,name:x.name,role:x.role,saved:0,destination:st.root+'\\'+asset.path.replaceAll('/','\\'),partial:'sample.part',nameRisk:false})))})
   }
   if(input.action==='fetch'||input.action==='addRelease'){
     if(input.action==='fetch')fetched.push(input);
     mock.discover.extras=options;for(const x of options){mock.discover.checks[x.id]={status:'queued',level:'caution',reason:'software',source:'matched'};mock.discover.status[x.id]='queued';mock.discover.stored[x.id]=0}
     Object.assign(line('ollama'),{state:'same',files:[],added:options.map(x=>x.id),newest:{id:options[0].id,tag:'v0.40.26'}});mock.library.newer=mock.discover.newer.filter(x=>x.state==='newer');
     return reply({ok:true})
   }
   return base(endpoint,params)
 };
 try{
  await refresh();navigate('updates');await wait();
  ok($('#heading').innerText==='Settings'&&$('#workspace [aria-pressed="true"]').dataset.id==='updates'&&$('.nvTop').classList.contains('unchecked')&&/Nothing checked yet/.test(panelText()),'first look');
  ok(/Restricted mode/.test(panelText())&&$('#panel [data-act="network"]')&&!$('#panel [data-act="reviewChecks"]'),'how to start in Restricted mode');fit('restricted');
  ok(!$('#nav .navNew')&&!/up to date/i.test($('.nvTop').innerText),'no result is claimed');
  st.mode='online';await refresh();await wait();
  ok($$('#monitorRows .srcRow').length===mine.length&&$$('#monitorRows .nvMark.unchecked').length===mine.length,'own titles by name');
  ok($('#monitorRows').innerText.includes('Ollama for Windows')&&!/[0-9a-f]{12}/.test($('#monitorRows').innerText),'title names, no codes');fit('start');
  if(captureStep==='start')return;
  const before=sampleCalls.length;
  click('[data-act="reviewChecks"]');await wait();fit('question');
  ok(sampleCalls.length===before&&/Check 8 projects\?/.test(text())&&text().includes(ollama)&&/IP address/.test(text())&&/No files download/.test(text()),'question first '+text().slice(0,30));
  if(captureStep==='question')return;
  // One project doesn't answer. Progress and Stop stay visible meanwhile.
  const lost=line('zimage').sources.at(-1);fail={[lost]:'connection'};
  let release;hold=new Promise(r=>release=r);
  click('#modal [data-act="runChecks"]');await wait();
  ok(!$('#modal').open&&/Checking 1 of 8/.test($('#checkStatus').innerText)&&$('#checkStatus .bar')&&$('#checkStatus [data-act="stopChecks"]')&&!$('#panel [data-act="reviewChecks"]')&&$('.nvTop h2').innerText==='Checking…','progress in place');fit('running');
  if(captureStep==='running')return;
  hold=null;release();await wait(250);
  ok(asked.length===8&&new Set(asked).size===8,'each project once '+asked.length);
  ok($('.nvTop').classList.contains('newer')&&$('.nvTop h2').innerText==='2 newer versions'&&/2 newer versions found\. 1 project couldn.t be checked/.test($('#toast').innerText)&&!$('#checkStatus').innerText,'clear answer '+$('#toast').innerText);
  ok(paintOf('.nvTop h2').color===green()&&paintOf('.nvRow .nvMark.newer').backgroundColor===green(),'newer is green');
  const entry=$('#nav [data-id="storage"]');
  ok($('#nav .navNew').innerText==='2'&&paintOf('#nav .navNew').backgroundColor===green()&&entry.offsetHeight<48&&entry.scrollWidth<=entry.clientWidth,'menu count on one line '+entry.offsetHeight+' '+entry.scrollWidth+'/'+entry.clientWidth);
  ok($('#workspace [data-id="updates"] .navNew').innerText==='2','count on the tab');
  const rows=$$('#monitorRows .nvRow'),row=name=>rows.find(r=>r.innerText.includes(name));
  ok(rows[0].classList.contains('newer')&&rows[1].classList.contains('newer')&&!rows[2].classList.contains('newer'),'newer first');
  ok(/You have v0\.40\.25 · New: v0\.40\.26 from .*2026 · 2\.16 GB/.test(row('Ollama').innerText)&&row('Ollama').querySelector('.primary[data-act="newer-get"]'),'what is new '+row('Ollama').innerText);
  for(const name of ['Piper','whisper.cpp','llama.cpp']){
    const mark=row(name).querySelector('.nvMark');
    ok(mark.innerText==='Up to date'&&mark.innerHTML.includes(glyphs.thumb)&&mark.getBoundingClientRect().height>20&&getComputedStyle(mark).backgroundColor!==green()&&!row(name).querySelector('[data-act="newer-get"]'),name+' thumbs up')
  }
  ok(/v1\.9\.6 is out, but it has no file like this one/.test(row('whisper.cpp').innerText)&&/Couldn.t check/.test(row('Z-Image').innerText)&&/No answer from Hugging Face/.test(row('Z-Image').innerText),'plain reasons');
  ok(/You have b13368/.test(row('llama.cpp').innerText)&&/A test version, b13805, is out\. Vault doesn.t offer test versions/.test(row('llama.cpp').innerText),'a test version is only named '+row('llama.cpp').innerText);
  ok(/3 up to date/.test($('.nvChips').innerText)&&/1 couldn.t check/.test($('.nvChips').innerText)&&!/Different release|Unavailable|Baseline/.test(panelText()),'counts');fit('result');
  if(captureStep==='light')document.body.classList.add('light');
  if(['result','light'].includes(captureStep))return;
  // Two refusals in a row: GitHub is left alone, the other site is still asked.
  asked.length=0;fail=Object.fromEntries(mock.discover.newer.flatMap(x=>x.sources).filter(k=>k.startsWith('github:')).map(k=>[k,'limit']));
  desk.toCheck=['github:'+ollama,'github:'+sd,'github:ggml-org/whisper.cpp','models:rhasspy/piper-voices'];await runChecks();await wait();
  ok(asked.join()==='github:'+ollama+',github:'+sd+',models:rhasspy/piper-voices'&&/GitHub is limiting requests/.test($('#checkStatus').innerText),'respect the limit '+asked);
  ok(/limiting requests right now/.test($('#monitorRows').innerText)&&$$('#monitorRows [data-act="newer-get"]').length===2,'known results stay');fit('limit');
  fail={};desk.toCheck=['github:'+ollama,'github:'+sd,...line('zimage').sources];await runChecks();await wait();
  // Filters.
  const choose=async v=>{$('#repoScope').value=v;$('#repoScope').dispatchEvent(new Event('change'));await wait()};
  await choose('newer');ok($$('#monitorRows .nvRow').length===2,'newer only');
  await choose('failed');ok(/Every check worked/.test($('#monitorRows').innerText),'none failed');
  await choose('all');ok($$('#monitorRows .nvRow').length>50&&$$('#monitorRows .nvRow.newer').length===2,'all titles');fit('all titles');
  await choose('mine');
  // Details: the answer on top, project notices folded and calm.
  click('#monitorRows .nvRow.newer [data-act="openSource"]');await wait();
  ok($('#modal .nvBox.newer [data-act="newer-get"]')&&$$('#modal .primary').length===1&&text().indexOf('Newer version')<text().indexOf('Publisher account'),'answer first in details');fit('details');
  $('#modal').close();
  // The button leads to Download & Store with one complete review on top.
  const saved=sampleCalls.length,pages=count('release');
  click('#monitorRows [data-act="newer-get"][data-id="ollama"]');await wait(180);
  ok(page==='store'&&$('#modal').open&&count('release')===pages+1,'opens Download & Store');fit('review');
  const body=text();
  ok(body.includes('Ollama for Windows')&&body.includes('v0.40.26')&&/You have\s+v0\.40\.25\. It stays where it is/.test(body)&&body.includes('github.com/'+ollama)&&body.includes('2.16 GB')&&body.includes(st.root+'\\Additions\\GitHub')&&body.includes('ollama-windows-amd64-rocm.zip + ollama-windows-amd64.zip'),'facts together '+body.slice(0,240));
  ok(body.indexOf('github.com/')<body.indexOf('Approve download')&&!$('#modal .mfSteps')&&!$('#modal [data-act="mf-back"]')&&/Includes software/.test(body),'facts and warning before approval');
  ok(pendingDownload.fields.pick===token&&pendingDownload.fields.ids.length===2&&pendingDownload.fields.onlySelected===true&&!sampleCalls.slice(saved).some(a=>['fetch','addRelease'].includes(a)),'nothing saved yet');
  if(captureStep==='review')return;
  click('#modal [data-act="dl-policy"]');await wait();ok(reviewed.onlySelected===false&&reviewed.ids.length===2&&/You have/.test(text()),'network choice keeps the version');
  click('#modal [data-act="dl-policy"]');await wait();ok(reviewed.onlySelected===true,'and can be changed back');
  click('#modal .actions [data-act="close"]');await wait();
  ok(!fetched.length&&$$('#storeNewer .nvBox').length===2&&/^2 newer versions/.test($('#storeNewer').innerText),'waiting in Download & Store');fit('store');
  if(captureStep==='store')return;
  storeDetails('ollama');await wait();ok($('#modal .nvBox.newer [data-act="newer-get"]'),'also in the title');fit('title');$('#modal').close();
  openSource('github:'+ollama);await wait();
  const notices=$$('#modal .techDetails').find(d=>/Security notices/.test(d.querySelector('summary').innerText));
  ok(notices&&!notices.open&&/20 or more/.test(notices.innerText)&&!$('#modal .evidence > p.warning')&&!notices.querySelector('b b'),'calm notices');notices.open=true;fit('notices');
  if(captureStep==='details'){notices.open=false;return}
  $('#modal').close();
  // A page that doesn't answer, and a page that no longer has the file.
  refuse='GitHub responded with 403';click('#storeNewer [data-act="newer-get"][data-id="ollama"]');await wait(120);
  ok(/limiting requests right now\. Try again in an hour/.test(text())&&/403/.test(text())&&/Nothing was downloaded/.test(text())&&!$('#modal [data-act="approveTransfer"]')&&$('#modal [data-act="newer-get"]'),'try again');fit('failed page');
  refuse='';const kept=options.splice(0);click('#modal [data-act="newer-get"]');await wait(120);
  ok(/no longer offers this file/.test(text())&&!$('#modal [data-act="approveTransfer"]')&&!pendingDownload,'gone from the page');options.push(...kept);
  $('#modal').close();
  // Restricted mode explains itself and asks nothing online.
  const online=count('release');state.mode=st.mode='restricted';click('#storeNewer [data-act="newer-get"][data-id="ollama"]');await wait();
  ok(count('release')===online&&/needs Online mode/.test(text())&&$('#modal [data-act="network"]'),'needs Online mode');fit('needs online');$('#modal').close();
  state.mode=st.mode='online';
  // Save for later keeps the owner in Download & Store, ready for the next title.
  const before2={...line('ollama')};
  click('#storeNewer [data-act="newer-get"][data-id="ollama"]');await wait(150);click('#modal [data-act="mf-later"]');await wait(200);
  ok(!$('#modal').open&&page==='store'&&count('addRelease')===2&&!fetched.length&&/Saved in Downloads\. Nothing was downloaded/.test($('#toast').innerText),'saved for later '+page);
  ok($$('#storeNewer .nvBox').length===1&&$('#storeNewer').innerText.includes('stable-diffusion.cpp')&&$('#nav .navNew').innerText==='1','next one waits '+$('#storeNewer').innerText.slice(0,60));fit('later');
  mock.discover.extras=[];for(const x of options)delete mock.discover.checks[x.id];Object.assign(line('ollama'),before2);mock.library.newer=mock.discover.newer.filter(x=>x.state==='newer');feed=await data('/api/discover');await refreshShelf();await wait();
  // One approval starts exactly these files. The result shows it is on its way.
  click('#storeNewer [data-act="newer-get"][data-id="ollama"]');await wait(150);click('#modal [data-act="approveTransfer"]');await wait(200);
  const sent=fetched[0];
  ok(fetched.length===1&&sent.approved===true&&sent.token==='approve-me'&&sent.pick===token&&sent.ids.join()===options.map(o=>o.id).join()&&sent.onlySelected===true,'one exact approval');
  ok(!$('#modal').open&&page==='down'&&count('addRelease')===2,'progress in Downloads');
  // Nothing else is newer: the headline says where the new one is.
  const other=line('sd-win'),kept2={...other};Object.assign(other,{state:'same',files:[],newest:{id:'sd-win',tag:'x'}});navigate('updates');await wait(120);
  ok($('.nvTop').classList.contains('queue')&&$('.nvTop h2').innerText==='1 newer version in Downloads'&&$('.nvTop p').innerText==='Ollama for Windows','in Downloads '+$('.nvTop').innerText);
  Object.assign(other,kept2);navigate('store');await wait();
  navigate('updates');await wait(120);
  ok($('.nvTop h2').innerText==='1 newer version'&&/In Downloads/.test($('#monitorRows .nvRow.queue').innerText)&&$('#monitorRows .nvRow.queue [data-act="viewDownload"]'),'on its way');fit('queued');
  // Everything current: a thumbs up and nothing green.
  Object.assign(line('sd-win'),{state:'same',files:[],have:null,newest:{id:'sd-win',tag:'master-1352-400a530'}});for(const x of options)mock.discover.checks[x.id].status=mock.discover.status[x.id]='verified';
  mock.library.newer=[];await panel();await wait();
  ok($('.nvTop').classList.contains('same')&&$('.nvTop h2').innerText==='Everything is up to date'&&$('.nvIcon').innerHTML.includes(glyphs.thumb)&&!$('#nav .navNew')&&!$('#panel .nvMark.newer')&&!$('.nvChips')&&!$('#checkStatus').innerText&&/You have v0\.40\.26/.test($('#monitorRows').innerText),'thumbs up');fit('current');
  if(captureStep==='current')return;
  document.body.classList.add('light');fit('light');
  ok(!sampleCalls.some(a=>['settings','queueEdit','schedule','refresh'].includes(a)),'side effects '+sampleCalls);
  document.title='Library checks passed'
 }catch(e){document.title='Failed '+e.message+' '+String(e.stack).split('\n')[1]?.slice(-40)}
},160));
