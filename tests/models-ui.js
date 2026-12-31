// The short path from a model name to one approved download. Synthetic data only.
window.addEventListener('load',()=>setTimeout(async()=>{
 const wait=(n=70)=>new Promise(r=>setTimeout(r,n)),ok=(v,msg)=>{if(!v)throw Error(msg)};
 const click=s=>{const el=$(s);ok(el&&!el.disabled,'missing '+s);el.click()};
 const text=()=>$('#modal').innerText,count=name=>sampleCalls.filter(x=>x===name).length;
 const fit=name=>{
   ok(document.documentElement.scrollWidth<=innerWidth,name+' page overflow');
   if($('#modal').open){const m=$('#modal');ok(m.scrollWidth<=m.clientWidth+1,name+' dialog overflow')}
 };
 const repo='Demo/Qwen-Test-GGUF',rev='c'.repeat(40);
 const option=(n,name,sizes)=>({id:'extra-'+String(n).padStart(24,'a'),name:repo+' / '+name,role:'Models',link:'https://huggingface.co/'+repo,note:'',
   bytes:sizes.reduce((a,b)=>a+b),files:sizes.map((size,i)=>{const leaf=sizes.length>1?name.replace('.gguf','-0000'+(i+1)+'-of-0000'+sizes.length+'.gguf'):name;
   return {path:'Additions/Models/x/'+leaf,url:'https://huggingface.co/'+repo+'/resolve/'+rev+'/'+leaf,size,method:'sha256',digest:String(n%10).repeat(64)}})});
 const options=[option(1,'Qwen-Test-Q2_K.gguf',[4e9]),option(2,'Qwen-Test-Q3_K_M.gguf',[6e9]),option(3,'Qwen-Test-Q4_K_S.gguf',[7e9]),option(4,'Qwen-Test-Q4_K_M.gguf',[5e9,3e9]),
   option(5,'Qwen-Test-Q5_K_M.gguf',[10e9]),option(6,'Qwen-Test-Q6_K.gguf',[17e9]),option(7,'Qwen-Test-Q8_0.gguf',[21e9]),option(8,'Qwen-Test-BF16.gguf',[52e9]),option(9,'mmproj-Qwen-Test-F16.gguf',[8e8]),
   option(10,'MTP/dflash-Qwen-Test-Q4_K_M.gguf',[24e7]),option(11,'MTP/mtp-Qwen-Test-Q4_K.gguf',[16e8])];
 let token='list-1',refuse=false,found=[{name:repo,count:4100,text:'text-generation',license:'apache-2.0'},{name:'Demo/Gated-GGUF',gated:true},{name:'Evil/<img src=x>',text:'<img onerror=alert(1)>'}];
 if(captureStep)found=[{name:repo,count:41200,text:'text-generation',license:'apache-2.0'},{name:'Example/Qwen-Test-8B-GGUF',count:9800,text:'text-generation',license:'mit'},{name:'Demo/Gated-GGUF',count:90,gated:true}];
 const base=window.fetch,fetched=[];
 let looked,reviewed;
 window.fetch=async(endpoint,params)=>{
   if(params?.method!=='POST')return base(endpoint,params);
   const input=JSON.parse(params.body);
   const reply=v=>{sampleCalls.push(input.action);return new Response(JSON.stringify(v),{status:200,headers:{'Content-Type':'application/json'}})};
   if(input.action==='reviewLookup'){looked=input;return reply({term:input.term,token:'permit',limit:6e6,url:'x'})}
   if(input.action==='lookup'){ok(input.token==='permit'&&input.approved===true&&input.term===looked.term&&input.source==='gguf','bound search');return reply({source:'gguf',items:found})}
   if(input.action==='release'&&input.source==='models'){
     ok(input.approved===true,'approved listing');
     mock.discover.reviews=[{kind:'models',repo:input.repo,tag:rev,token,at:1783000000,info:{license:'apache-2.0'},options:input.repo===repo?options:[],excluded:[{file:'part-<b>.gguf',reason:'Incomplete set'}],continuity:{stage:'first',version:1,issues:[]}}];
     mock.discover.observations=[{kind:'models',repo:input.repo,available:true,inspection:token,versions:[{tag:rev,at:1}]}];
     return reply(mock.discover.reviews[0])
   }
   if(input.action==='reviewDownload'&&input.pick){
     ok(input.pick===token,'current listing');reviewed=input;
     const chosen=input.ids.map(id=>options.find(x=>x.id===id)),bytes=chosen.reduce((n,x)=>n+x.bytes,0);
     return reply({...input,root:st.root,mode:st.mode,token:'approve-me',unsaved:input.ids,
       checks:Object.fromEntries(input.ids.map(id=>[id,{status:'queued',level:refuse?'warning':'caution',reason:refuse?'filename':'pending',source:'matched',ready:!refuse}])),
       storage:{...sampleStorage,movable:[],enough:true,needed:{models:bytes},roles:{models:['Models']}},
       files:chosen.flatMap(x=>x.files.map(asset=>({asset,item:x.id,name:x.name,role:x.role,saved:0,destination:'H:\\Local models\\'+asset.path,partial:'sample.part',nameRisk:refuse})))})
   }
   if(input.action==='fetch'){fetched.push(input);return reply({ok:true})}
   if(input.action==='addRelease'){
     const x=options.find(o=>o.id===input.key);ok(input.review===token&&x,'saved choice');
     mock.discover.extras.push(x);mock.discover.checks[x.id]={status:'queued',level:'caution',reason:'pending',source:'matched',ready:true};
     mock.discover.status[x.id]='queued';mock.discover.stored[x.id]=0;
     return reply({ok:true})
   }
   return base(endpoint,params)
 };
 try{
  // An empty list in My models points to the search.
  navigate('ai');await wait();
  $('#query').value='zzzz nothing';findInput();await wait();
  ok($('#shelf [data-act="mf-open"]'),'way out of an empty list');
  $('#query').value='';findInput();
  await modelAction('open');await wait();
  ok(page==='models'&&$('.mfFind')&&/Restricted mode/.test($('.mfFind').innerText)&&!$('#mfSearch'),'needs Online mode');fit('restricted');
  state.mode=st.mode='online';mountDiscovery($('#panel'),'models');
  ok(/huggingface\.co/.test($('.mfFind').innerText)&&/IP address/.test($('.mfFind').innerText),'says what is sent before the click');
  const before=sampleCalls.length;
  $('#mfTerm').value='qwen test';$('#mfTerm').dispatchEvent(new Event('input'));await wait();
  ok(sampleCalls.length===before,'typing sends nothing');
  click('#mfSearch button');await wait();fit('results');
  if(captureStep==='find')return;
  ok($$('.mfRow').length===3&&!$('.mfRow img')&&$$('.mfRow [data-act="mf-result"]').length===2,'plain text results, no button for gated models');
  ok(count('lookup')===1&&count('release')===0,'one search');
  click('[data-act="mf-result"]');await wait();fit('versions');
  ok(count('release')===1,'one list request');
  if(captureStep==='choose')return;
  ok($('.mfSuggested b').innerText==='Q4_K_M'&&/Complete set of 2 files/.test($('.mfSuggested').innerText)&&/first choice/.test($('.mfSuggested').innerText),'suggested complete set');
  ok(/Too big|Tight fit/.test(text())&&!$('#modal .mfMore p b'),'memory estimate and escaped names');
  ok($$('.mfMore').length===4,'less common versions are folded');
  // A helper file has the same version name as the model. It must never look like one.
  const helpers=$$('.mfMore').find(x=>/Helper files/.test(x.querySelector('summary').textContent));
  ok(helpers&&!helpers.open&&helpers.querySelectorAll('.mfRow').length===2&&!/fit/i.test(helpers.textContent)&&/can.t chat on its own/.test(helpers.textContent),'helper files apart');
  ok($$('#modal .mfRow').filter(x=>!x.closest('.mfMore')).every(x=>!/dflash|mtp-/i.test(x.textContent)),'no helper among the versions');
  ok(suggestedVersion([{id:'tiny',version:'Q4_K_M',bytes:24e7},{id:'full',version:'Q4_K_M',bytes:35e9}],{gb:24,reserve:6})==='','a small odd file is never suggested');
  ok(!text().includes('-of-0000'),'parts are not offered one by one');
  click('.mfSuggested [data-act="mf-choose"]');await wait();fit('review');
  const bar=$('#modal .dlReview .actions:last-of-type').getBoundingClientRect(),box=$('#modal').getBoundingClientRect();
  ok(bar.height>30&&bar.bottom<=box.bottom+1&&bar.top>box.top,'approval buttons in view '+[bar.top,bar.bottom,box.bottom].map(Math.round));
  if(captureStep==='review')return;
  ok(!sampleCalls.includes('addRelease')&&!fetched.length,'choosing saves and downloads nothing');
  const body=text();
  ok(body.includes('huggingface.co/'+repo)&&body.includes('Complete set of 2 files')&&body.includes('H:\\Local models\\Additions\\Models')&&body.includes('8.00 GB'),'source, size and folder together');
  ok(body.indexOf('huggingface.co/')<body.indexOf('Approve download'),'facts before approval');
  ok($('#modal [data-act="approveTransfer"]')&&$('#modal .securityGlance')&&pendingDownload.fields.pick===token&&pendingDownload.fields.onlySelected===true,'explicit approval');
  // Opened checks use the full width of the screen, at every size.
  const proof=$('#modal .dlEvidence');proof.open=true;await wait();
  const wide=proof.querySelector('section').getBoundingClientRect().width,room=$('#modal .dlReviewItem').getBoundingClientRect().width;
  ok(wide>room*.95,'squashed checks '+[wide,room].map(Math.round));fit('open checks');
  if(captureStep==='checks'){for(let x=$('#modal .dlReviewList').previousElementSibling;x;x=x.previousElementSibling)x.style.display='none';return}
  proof.open=false;
  click('#modal [data-act="dl-adapter"]');await wait();
  ok(reviewed.ids.length===2&&text().includes('image support file'),'image support is optional');
  click('#modal [data-act="dl-adapter"]');await wait();ok(reviewed.ids.length===1,'and can be removed');
  click('#modal [data-act="dl-policy"]');await wait();ok(reviewed.onlySelected===false&&reviewed.ids.length===1,'network choice keeps the version');
  click('#modal [data-act="dl-policy"]');await wait();ok(reviewed.onlySelected===true,'and can be changed back');
  click('#modal [data-act="mf-back"]');await wait();ok($('.mfSuggested')&&!pendingDownload&&count('release')===1,'back without another request');
  await reviewChoice(options[9].id);await wait();
  ok(/not the full model/.test(text())&&text().includes('Helper file')&&!$('#modal [data-act="dl-adapter"]'),'helper warning before approval');fit('helper');
  if(captureStep==='helper')return;
  click('#modal [data-act="mf-back"]');await wait();
  // Nothing fits a small computer: say so instead of leaving only "Too big".
  const sizes=options.map(o=>o.bytes);options.forEach(o=>o.bytes*=60);mock.discover.reviews[0].options=options;feed=await data('/api/discover');
  showVersions(modelListing(repo));ok(/smaller model/.test(text())&&!$('.mfSuggested'),'nothing fits');
  options.forEach((o,i)=>o.bytes=sizes[i]);feed=await data('/api/discover');showVersions(modelListing(repo));
  // A stopped file has no approval button, and neither does a running job.
  refuse=true;click('.mfSuggested [data-act="mf-choose"]');await wait();
  ok(!$('#modal [data-act="approveTransfer"]')&&!pendingDownload,'warning stays blocked');refuse=false;
  click('#modal [data-act="mf-back"]');await wait();state.job={...state.job,active:true,ids:[]};
  click('.mfSuggested [data-act="mf-choose"]');await wait();
  ok(!$('#modal [data-act="approveTransfer"]')&&$('#modal [data-act="mf-later"]'),'busy: save for later only');state.job=st.job;
  click('#modal [data-act="close"]');ok(!sampleCalls.includes('addRelease')&&!fetched.length,'cancel keeps nothing');
  // An old list cannot be used.
  mock.discover.observations[0].inspection=null;feed=await data('/api/discover');
  showVersions(modelListing(repo));ok(!$('#modal [data-act="mf-choose"]')&&$('#modal [data-act="mf-load"]'),'read again first');
  token='list-2';click('#modal [data-act="mf-load"]');await wait();
  click('.mfSuggested [data-act="mf-choose"]');await wait();
  click('#modal [data-act="approveTransfer"]');await wait(150);
  const sent=fetched[0];
  ok(fetched.length===1&&sent.approved===true&&sent.token==='approve-me'&&sent.pick==='list-2'&&sent.ids.join()===options[3].id&&sent.onlySelected===true,'one exact approval');
  ok(!$('#modal').open&&page==='down'&&!sampleCalls.includes('addRelease'),'progress in Downloads');
  // Save for later is a separate, named choice. It starts nothing.
  await modelFiles(repo);await wait();click('#modal [data-id="'+options[4].id+'"][data-act="mf-choose"]');await wait();
  click('#modal [data-act="mf-later"]');await wait(150);
  ok(count('addRelease')===1&&fetched.length===1&&page==='down','saved without starting');
  await modelFiles(repo);await wait();fit('saved');click('#modal [data-act="close"]');
  // From other pages, say what will be sent before the first request.
  const requests=count('release');await modelFiles('Demo/Another-GGUF');
  ok(count('release')===requests&&/IP address/.test(text())&&$('#modal [data-act="mf-load"]'),'ask first elsewhere');
  click('#modal [data-act="mf-load"]');await wait();ok(/no file Vault can save/.test(text()),'plain dead end');
  document.body.classList.add('light');fit('light');
  ok(!sampleCalls.some(a=>['settings','queueEdit','schedule'].includes(a)),'side effects '+sampleCalls);
  document.title='Library checks passed'
 }catch(e){document.title='Failed '+e.message+' '+String(e.stack).split('\n')[1]?.slice(-40)}
},160));
