// Download & Store: five tabs, groups that open, one search and the way to more titles.
// Loaded by tests/workspace_ui.py --aisles. captureStep stops early for a picture.
window.addEventListener('load',async()=>{
 const wait=(ms=70)=>new Promise(r=>setTimeout(r,ms));
 const ok=(v,why)=>{if(!v)throw Error(why)};
 const click=q=>{const b=typeof q==='string'?$(q):q;ok(b,'missing '+q);b.click()};
 const tab=async id=>{click('.storeTabs [data-id="'+id+'"]');await wait()};
 const group=key=>$('[data-aisle="'+key+'"]');
 const shown=key=>[...group(key).querySelectorAll(':scope>.aisleRow .storeItem')].map(b=>b.dataset.id);
 const open=async key=>{click(group(key).querySelector(':scope>summary'));await wait()};
 const words=id=>$('#storeResults .storeItem[data-id="'+id+'"]').innerText.replace(/\s+/g,' ');
 const seen=el=>!!el&&el.checkVisibility();
 const type=(q,text)=>{const box=$(q);box.focus();box.value=text;box.dispatchEvent(new Event('input',{bubbles:true}))};
 const fit=where=>{
   ok(document.documentElement.scrollWidth<=innerWidth+1,'layout '+where+' '+document.documentElement.scrollWidth);
   ok([...$$('#nav .nav')].every(b=>b.offsetHeight<41),'menu on one line '+innerWidth);
   for(const e of $$('#storeBar,.storeSearch,.aisle,.aisle>summary,.aisleRow,.aisleRow .storeItem,.aisleMore,.storeEmpty,#modal[open]'))
     if(e.clientWidth&&seen(e))ok(e.scrollWidth<=e.clientWidth+2,'overflow '+where+' '+e.className+' '+e.scrollWidth+'/'+e.clientWidth)
 };
 const stop=async name=>{if(captureStep===name){await wait(120);document.title='picture';throw null}};
 try{
   await wait();
   for(const s of [state,st]){
     s.mode='restricted';s.root='C:\\My Vault';s.free=420e9;s.last=null;
     for(const x of items)Object.assign(s.stats[x.id],{state:'missing',done:0,n:0,verified:false})
   }
   sampleCalls.length=0;
   click('#nav [data-id="store"]');await wait();
   // It opens on a few suggestions and reads nothing about this PC.
   ok($$('.storeTabs button').map(b=>b.innerText.trim()).join()==='Suggested,AI models,Books & guides,Software,Ready-made sets','five tabs');
   ok($('.storeTabs [aria-pressed="true"]').dataset.id==='picks'&&$$('.pickRow').length===7&&!$('.aisle'),'opens on suggestions');
   ok(sampleCalls.join()==='storeInfo'&&!storeView.pc,'nothing automatic '+sampleCalls);
   click('.storeTabs [data-id="sets"]');await wait();
   ok($$('.storeTabs button').filter(b=>getComputedStyle(b).backgroundColor!==getComputedStyle($('.storeTabs [data-id="read"]')).backgroundColor).length===1,'only the open tab stands out');
   click('.storeTabs [data-id="picks"]');await wait();
   ok(!seen($('#search'))&&$$('input[type=search]').filter(seen).length===1,'one search box');
   ok(!/Vault pick/i.test(document.body.innerText)&&!$('#panel').innerText.includes('On disk'),'one name');
   fit('suggested');await stop('suggested');
   type('#storeSearch','ollama');await wait();
   ok($('#query').value==='ollama'&&!$('.pickRow')&&words('ollama').includes('isn’t a model itself'),'suggested finds every title');
   type('#storeSearch','qwen');await wait();
   ok($$('.pickRow').length>2&&words('qwen4').includes('three parts')&&$('.aislePart').innerText.toLowerCase()==='other titles','suggestions first');
   ok(document.activeElement===$('#storeSearch'),'typing keeps its place');
   fit('suggested search');

   await tab('ai');
   ok(!$('#query').value&&!$('#storeSearch').value,'a new tab starts clean');
   ok(sampleCalls.filter(a=>a==='computer').length===1&&storeView.pc,'one local memory reading '+sampleCalls);
   ok($$('.aisle').length===10&&!$('.aisle[open]')&&$('#storeMatches').innerText==='33 models','ten closed groups '+$('#storeMatches').innerText);
   ok(['Qwen','GPT','Gemma','GLM','Llama','Mistral','Speech','Pictures','Video','Search helpers'].join()===$$('.aisle>summary .storeWords b').map(b=>b.innerText).join(),'names');
   ok(group('ai:qwen').innerText.includes('10 versions')&&group('ai:llama').innerText.includes('1 version'),'counts');
   fit('models');await stop('models');
   await open('ai:qwen');
   ok(shown('ai:qwen').join()==='tiny,q4b,q8b,q9b,q38,q38-8bit,qwen4,qwen4-8bit,coder,next','versions');
   ok(shown('ai:qwen').every(id=>seen($('#storeResults [data-act="store-add"][data-id="'+id+'"]'))),'every version has Add');
   // 64 GB of memory with a 4 GB card.
   ok(/1\.02 GB · Should fit$/.test(words('tiny'))&&words('q9b').endsWith('Should fit, but slower')&&words('qwen4-8bit').endsWith('Tight fit'),'fit '+[words('tiny'),words('q9b'),words('qwen4-8bit')]);
   ok(words('q9b').includes('Suggested')&&!words('q8b').includes('Suggested'),'suggested tag');
   const color=q=>getComputedStyle($(q)).color.match(/[\d.]+/g).map(Number);
   await open('ai:mistral');
   ok(words('mistral119').endsWith('Too big for this PC')&&$('#storeResults [data-act="store-add"][data-id="mistral119"]'),'too big can still be saved');
   const good=color('.aisle[open] .fitText.positive'),bad=color('.aisle[open] .fitText.over');
   ok(good[1]>good[0]&&bad[0]>bad[1],'green and red '+good+' '+bad);
   fit('open family');await stop('family');
   const extra=group('ai:qwen+');
   ok(!extra.open&&!seen(extra.querySelector('.aisleRow')),'original files stay folded');
   await open('ai:qwen+');ok(seen(extra.querySelector('.aisleRow'))&&extra.innerText.includes('most people don’t need them'),'original files');
   fit('original files');
   click('#storeResults [data-act="store-add"][data-id="q4b"]');
   ok(storeSelection().join()==='q4b'&&!pendingDownload&&group('ai:qwen').open&&group('ai:mistral').open&&group('ai:qwen+').open,'adding keeps groups open');
   ok(document.activeElement.dataset.id==='q4b'&&group('ai:qwen').innerText.includes('1 selected'),'focus and count');
   await panel();await wait();
   ok(group('ai:qwen').open&&storeSelection().join()==='q4b','a refresh keeps groups open');
   await open('ai:qwen');await tab('read');await tab('ai');
   ok(!group('ai:qwen').open&&group('ai:mistral').open&&sampleCalls.filter(a=>a==='computer').length===1,'left as it was, no second reading');
   click($('#storeResults .storeItem[data-id="devstral"]'));await wait();
   ok($('#modal').innerText.includes('For fixing code across several files.')&&$('#storeHardware'),'details');fit('details');click('#modal .exit');
   type('#storeSearch','gemma');await wait();
   ok($$('.aisle').length===1&&group('ai:gemma').open&&shown('ai:gemma').length===5,'search opens its group');
   type('#storeSearch','ollama');await wait();
   ok($('.storeEmpty').innerText.includes('ollama')&&$('.storeEmpty [data-act="mf-open"]')&&$('.storeEmpty [data-act="store-look"][data-id="software"]'),'points to the right list');
   fit('no match');await stop('elsewhere');
   click('.storeEmpty [data-act="store-look"][data-id="software"]');await wait();
   ok(storeView.tab==='software'&&$('#query').value==='ollama'&&$('#storeSearch').value==='ollama'&&seen($('#storeResults [data-act="store-add"][data-id="ollama"]')),'keeps the word');
   ok($('.storeTabs [aria-pressed="true"]').dataset.id==='software'&&document.activeElement===$('#storeSearch'),'tab and cursor follow');
   click('.aisle [data-act="store-add"][data-id="ollama"]');

   await tab('read');
   ok($$('.aisle>summary .storeWords b').map(b=>b.innerText).join()==='Encyclopedias,Books,Learning,Home & repair,Computer help,Programming manuals'&&$('#storeMatches').innerText==='30 titles','book groups');
   ok(shown('read:encyclopedias').join()==='wiki,dictionary,travel'&&!shown('read:books').includes('devdocs-6')&&shown('read:manuals')[0]==='devdocs-6','manuals have their own group');
   ok(seen($('#storeSearch'))&&!$('#storeBar button'),'search box, no download search');
   fit('books');await stop('books');
   type('#storeSearch','cars');await wait();
   ok($$('.aisle').length===1&&shown('read:home').join()==='practical-3','search by plain word '+$$('.aisle').length);
   type('#storeSearch','python');await wait();
   ok(shown('read:manuals').includes('devdocs-6')&&$('#storeHelp [data-act="store-look"][data-id="software"]'),'manual and program are apart');
   $('#storeSearch').dispatchEvent(new KeyboardEvent('keydown',{key:'Enter',bubbles:true,cancelable:true}));
   ok(document.activeElement.tagName==='SUMMARY','Enter moves to the results');
   document.dispatchEvent(new KeyboardEvent('keydown',{key:'k',ctrlKey:true,bubbles:true,cancelable:true}));ok(document.activeElement===$('#storeSearch'),'Ctrl K');

   await tab('software');
   ok($$('.aisle>summary .storeWords b').map(b=>b.innerText).join()==='Run AI models,Everyday tools,Backup & rescue,Coding,For other computers'&&$('#storeMatches').innerText==='21 programs','software groups');
   ok($('#storeHelp').innerText.includes('never installs')&&$('#storeBar [data-act="find-online"]').innerText.includes('Find more on GitHub'),'more software');
   await open('software:run');fit('software');await stop('software');
   type('#storeSearch','DeepSeek');await wait();
   click('.storeEmpty [data-act="find-online"]');
   ok($('#modal').textContent.includes('Restricted')&&!$('#modal [data-act="find-review"]')&&$('#modal [data-id="software"]').getAttribute('aria-pressed')==='true','needs Online mode');
   click('#modal .exit');
   state.mode=st.mode='online';
   click('#storeBar [data-act="find-online"]');click('#modal [data-act="find-review"]');await wait();
   ok(!sampleCalls.includes('lookup')&&$('#modal').textContent.includes('DeepSeek'),'review comes first');
   click('#modal [data-act="find-go"]');await wait(150);
   ok(page==='github'&&seen($('#search'))&&sampleCalls.filter(a=>a==='lookup').length===1&&!$('#finder').hidden&&$('#finder').innerText.includes('Demo/DeepSeek'),'results are shown '+page);
   fit('online results');
   click('#nav [data-id="store"]');await wait();await tab('ai');
   type('#storeSearch','deepseek');await wait();
   click('.storeEmpty [data-act="mf-open"]');await wait();
   ok(page==='models'&&$('#mfTerm').value==='deepseek'&&sampleCalls.filter(a=>a==='lookup').length===1,'the word comes along, nothing is sent');

   click('#nav [data-id="store"]');await wait();await tab('picks');
   click('#storeBar [data-id="guide"]');await wait();
   ok($('#guideTask')&&seen($('#storeSearch'))&&$('.storeTabs [aria-pressed="true"]').dataset.id==='picks','guide is part of suggested');
   click('#storeBar [data-id="picks"]');await wait();ok($$('.pickRow').length===7,'back');
   await tab('sets');fit('sets');
   ok(document.querySelectorAll('.storeGroup').length===10,'sets');
   ok(storeSelection().join()==='q4b,ollama'&&!pendingDownload&&!state.job.active,'only the choices made here');
   document.body.classList.add('light');await tab('ai');await open('ai:gpt');fit('light');
   ok(sampleCalls.every(a=>['storeInfo','computer','fileEvidence','reviewLookup','lookup','alerts'].includes(a)),'unexpected command '+sampleCalls);
   document.title='Library checks passed'
 }catch(e){if(e)document.title='Failed '+e.message+' '+String(e.stack).split('\n')[1]?.slice(-60)}
});
