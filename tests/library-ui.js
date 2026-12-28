'use strict';
(async()=>{
 const frame=()=>new Promise(resolve=>requestAnimationFrame(resolve));
 const insist=(v,label)=>{if(!v)throw Error(label)};
 const send=r=>fetch('/complete',{method:'POST',body:JSON.stringify(r)});
 const fits=name=>{
    const el=$('#modal').open?$('#modal'):document.documentElement;
    insist(el.scrollWidth<=el.clientWidth+1,name+' exceeds width '+el.scrollWidth+' > '+el.clientWidth);
 };
 const wait=async()=>{for(let i=0;i<180&&(library.busy||!items?.length);i++)await frame();await frame()};
 const choose=(target,v)=>{const el=$(target);el.value=v;el.dispatchEvent(new Event('change'))};
 const tap=async target=>{const el=$(target);insist(el&&!el.disabled,target);el.focus();insist(document.activeElement===el,'focus '+target);el.click();await wait()};
 const action=(name)=>tap('#modal [data-act="'+name+'"]');
 try{
   await wait();
   insist(items.length===91&&library.groups[0].ids.join()==='q38'&&library.groups[0].name==='Fixture only','restored collection');
   insist(!localStorage.getItem('libraryViews'),'do not cache collections in browser storage');
   if(typeof driveResult==='function'){
      speedDialog();
      insist($('#sampleDrive').value==='off','no drive reads by default');
      choose('#sampleDrive','compare');
      const sample={profile:{checks:4},full:2740e6,one:2875e6,parallel:10300e6,connection:{link:'High speed (USB 2.0)',limited:true},read:{direct:true,file:'gutenberg_en_all_2025-11.zim',bytes:268435456,passes:[43.902e6,42.894e6,43.397e6],rate:43.397e6}};
      $('#testContent').innerHTML=testResults(sample);
      insist($('#testContent').textContent.includes('8 h 43 min')&&$('#testContent').textContent.includes('43.4 MB/s'),'drive read estimate');
      fits('drive comparison');
      if(window.captureDrive){
         document.activeElement.blur();await frame();await frame();
         await send({width:innerWidth,contrast:matchMedia('(forced-colors: active)').matches,drive:'comparison'});
         return
      }
      await action('close');
   }
   choose('#filter','all');
   favorites.add('q38');
   await tap('#toolbar [data-act=libraryHub]');await action('editGroup');await action('removeGroup');await action('removeGroup');
   insist(favorites.has('q38')&&items.length===91&&!picked.size,'remove only the list');
   favorites.delete('q38');await action('close');
   const ids=items.filter(isModel);
   insist(ids.length===40&&ids.every(x=>coverIndex.has(x.id)),'family map');
   insist($('#familySymbols').sheet.cssRules.length===15,'one shared sheet');
   insist($$('#shelf .familyScene').length===40,'cover count');
   for(const x of ids){
      const art=$('[data-card="'+x.id+'"] .familyScene');
      insist(art.classList.contains('scene'+coverIndex.get(x.id).index)&&art.offsetWidth>0&&getComputedStyle(art).backgroundImage.includes('data:image/svg+xml'),x.id+' artwork');
      insist(modelLabel(x).format!=='Unspecified','format '+x.id);
   }
   for(const rule of $('#familySymbols').sheet.cssRules){
      const img=new Image();img.src=rule.style.backgroundImage.slice(5,-2);await img.decode()
   }
   const unsafe={id:'future',name:'<svg onload=bad>',type:'ai',files:[]};
   insist(familyScene(unsafe).includes('Other model')&&!familyScene(unsafe).includes('onload'),'safe fallback');
   fits('home');await tap('#notifications');fits('bell');
   insist(!$('#modal [data-act=alertOptions]')&&!$('#modal [data-act=snooze]'),'preview shows read-only bell');
   await action('close');state.preview=false;
   await tap('#notifications');await action('alertOptions');await tap('#alert-quiet');fits('alert options');
   insist(!$('#alert-sound').checked&&!$('#quietRange').hidden,'silent default and schedule');
   await action('inbox');await action('close');state.preview=true;
   navigate('ai');await frame();fits('ai');
   choose('#familyPicker','Qwen');
   insist($$('#shelf .card').length===11&&$('#shelf [data-card=coder]')&&$('#shelf [data-card=embed]'),'Qwen dropdown');
   insist($('#shelf [data-card=q38] .weightTag').textContent==='UD-Q4_K_M','Q4 format');
   insist($('#shelf [data-card=q38-8bit] .weightTag').textContent==='Q8_0','Q8 format');
   await tap('[data-card=q38] .item');fits('details');
   insist($('#modal .scene0')&&$('#modal .modelFacts').textContent.includes('27B'),'detail facts');
   await action('addToGroup');await action('newGroup');fits('member dialog');
   $('#organizeName').value='GPU <b>set</b>';$('#memberQuery').value='qwen 8-bit';$('#memberQuery').dispatchEvent(new Event('input'));
   await action('groupMark');
   insist($$('.groupMember:checked').length===3,'selection survives filter');
   await action('saveGroup');fits('collection');
   insist(library.group===0&&$('#viewSummary b').textContent==='GPU <b>set</b>'&&$('#total').textContent==='3','collection');
   await tap('[data-card=q38] .item');await action('addToGroup');$('.memberList input').click();await action('assignGroup');
   insist($('#total').textContent==='2'&&!$('#shelf [data-card=q38]'),'removed from group');
   await tap('#viewSummary [data-act=editGroup]');$('#organizeName').value='My set';await action('saveGroup');
   navigate('weights');choose('#familyPicker','Qwen');choose('#sort','small');choose('#filter','missing');
   insist($('#total').textContent==='6'&&$('#shelf .weightTag').textContent==='Original','originals');
   await tap('#viewSummary [data-act=saveView]');$('#organizeName').value='Missing Qwen originals';await action('storeView');
   fits('hub');await action('openGroup');insist(library.shown.length===2,'reopen group');
   await tap('#toolbar [data-act=libraryHub]');await action('openView');
   insist(sort==='small'&&page==='weights'&&library.family==='Qwen'&&filter==='missing'&&library.shown.length===6,'saved filter');
   const key=library.shown[0],stat0=state.stats[key];state.stats[key]={...stat0,state:'ready',verified:true};
   results();insist(library.shown.length===5,'dynamic filter');state.stats[key]=stat0;
   insist(!localStorage.getItem('libraryViews'),'private filter settings');
   const raw=JSON.parse(JSON.stringify(catalog.ui.libraryViews));
   const restored=readLibrary(raw);
   insist(restored.groups.length===1&&restored.groups[0].name==='My set'&&restored.groups[0].ids.join()===raw.groups[0].ids.join()&&
      restored.views.length===1&&Object.entries(raw.views[0]).every(([k,v])=>restored.views[0][k]===v),'roundtrip names');
   await tap('#toolbar [data-act=libraryHub]');await action('removeView');await action('removeView');
   insist(library.views.length===0,'remove filter');await action('editGroup');await action('removeGroup');await action('removeGroup');
   insist(!library.groups.length,'remove group');await action('close');
   const item=cardPool.get('q38').node;
   favorites.add('q38');navigate('fav');insist($('#shelf .card')===item&&$('#shelf .familyName').textContent==='Qwen','favorite artwork');
   await tap('[data-act=compact]');fits('compact');
   insist($('#shelf.compact .card')===item&&$('#toolbar .switch .on').dataset.act==='compact','compact keeps card');
   await tap('[data-act=list]');fits('list');await tap('[data-act=grid]');fits('grid');
   await tap('#mode');fits('light');insist(document.body.classList.contains('light'),'theme');
   const initialBook=state.stats.books,initialReader=state.reader;
   state.reader=true;state.stats.books={...initialBook,state:'ready'};
   navigate('read');await frame();
   const until=async test=>{for(let i=0;i<120&&!test();i++)await frame();insist(test(),'reader wait')};
   read('books','A/Sample page');
   await until(()=>recentShelf.rows[0]?.article?.title==='Test <one>');
   const scroll=()=>$('#frame').contentDocument.scrollingElement;
   scroll().scrollTop=3600;await frame();await frame();
   $('#reader').close();await until(()=>!reading);
   const pos=recentShelf.rows[0].article;
   insist(pos.position>2000&&pos.position<5000&&!$('#continueBook').hidden,'reading position '+pos.position);
   insist(!$('#continueBook one')&&!localStorage.getItem('libraryRecent'),'escaped local position');
   await tap('#continueBook [data-act=recentOpen]');
   await until(()=>$('#frame')?.contentDocument?.title==='Test <one>');
   await frame();insist(Math.abs(scroll().scrollTop-3600)<=2,'resumed at scroll position');
   $('#reader').close();await until(()=>!reading);
   await tap('#toolbar [data-act=recentHub]');fits('recent');
   await action('recentPause');insist(recentShelf.paused&&$('#continueBook').hidden,'paused');
   const kept=JSON.stringify(recentShelf);rememberItem('books',{...pos,position:0});insist(JSON.stringify(recentShelf)===kept,'no paused updates');
   await action('recentClear');
   insist(document.activeElement===$('#modal [data-act=recentHub]'),'default to cancel clearing history');
   await action('recentHub');
   insist(JSON.stringify(recentShelf)===kept,'cancel keeps paused reading position');
   await action('recentClear');await action('recentConfirm');
   insist(recentShelf.paused&&!recentShelf.rows.length&&$('#continueBook').hidden,'clear keeps history paused');
   await action('recentPause');
   insist(!recentShelf.paused&&!recentShelf.rows.length,'resume does not restore cleared history');
   rememberItem('books',pos);
   await action('close');await tap('#toolbar [data-act=recentHub]');
   await action('recentClear');await action('recentConfirm');await action('close');
   insist(!recentShelf.paused&&!recentShelf.rows.length&&$('#continueBook').hidden,'clear active history');
   state.reader=initialReader;state.stats.books=initialBook;navigate('fav');await frame();
   const job=state.job;
   state.job={active:true,phase:'Verifying',index:2,count:5,checked:12,limit:100,verify:true};
   const prevSummary=state.summary;
   state.summary={...prevSummary,library:undefined,saved:17,verified:1,present:2,partial:3};
   drawActivity();
   const measures=dashboard();
   insist($('#transfer').innerText.includes('Verifying')&&$('#transfer').innerText.includes('2 of 5')&&measures.includes('1 verified file')&&!measures.includes('323 files unfinished'),'separate job and archive counters');
   state.summary=prevSummary;
   const activeCard=$('#shelf .card');
   results();insist($('#shelf .card')===activeCard,'retained cards during verification');
   state.job=job;
   navigate('dashboard');await frame();fits('dashboard');
   extraList();fits('extras');
   insist($$('[data-extra]').length===30&&!$('.extraList a')&&$('.extraList .relatedExtra'),'30 offline extras');
   await action('exampleExtras');insist(plannedExtraBytes()===208e9,'extra example');
   $('.extraList details').open=true;fits('expanded extras');
   const field=$('.extraList [data-extra]');field.value='-30';field.dispatchEvent(new Event('input'));
   insist(plannedExtraBytes()===null,'invalid extra allowance');
   await action('clearExtras');insist(!extraAllowances.size,'clear example');await action('close');
   // Exercise the actual isolated Rust service through the fixture relay.
   const edit=async id=>{detail(id);await action('editCover');fits('editor')};
   const clickCover=async s=>{await tap(s);await frame()};
   const saveCover=async()=>{
      await clickCover('#applyCover');
      for(let i=0;i<150&&$('.coverEditor')&&$('.coverAlert').hidden;i++)await frame();
      insist(!$('.coverEditor'),'saving cover '+($('.coverAlert')?.textContent||'timed out'))
   };
   const originalFixture=document.createElement('div');originalFixture.innerHTML=originalPlan();
   document.body.appendChild(originalFixture);
   const rail=$('#originalBar i'),fresh={saved:1000000000,present:2,partial:1,missing:322,verified:2};
   updateOriginalTotals(fresh,4000000000);updateOriginalTotals({...fresh,saved:3000000000},4000000000);
   insist(rail===$('#originalBar i')&&rail.style.width==='75%'&&$('#originalBytes').textContent==='1.00 GB left'&&
      $('#originalCaption').textContent.startsWith('3.00 GB of 4.00 GB saved'),'consistent incremental totals');
   originalFixture.remove();
   const initial=catalog.covers.revision;
   await edit('q38');
   await clickCover('[data-art-index="1"]');
   await clickCover('#cancelCover');
   insist(catalog.covers.revision===initial&&$('#modal .scene0'),'cancel untouched');
   await action('editCover');
   await clickCover('[data-art-index="2"]');await saveCover();
   insist($('#modal .scene2')&&$('[data-card=q38] .scene2')&&$('[data-card=q38] .familyName').textContent==='Qwen','individual art');
   await action('close');navigate('ai');await frame();
   await tap('#toolbar [data-act=matchModels]');await until(()=>$('#modelFiles')&&!$('#modelFiles').disabled);
   const chosen=new DataTransfer();
   for(const [name,bytes] of [['renamed.gguf','known'],['sample.gguf','other'],['skip.gguf','bad'],['ignored.exe','known']])
      chosen.items.add(new File([bytes],name));
   const input=$('#modelFiles');input.files=chosen.files;input.dispatchEvent(new Event('change'));
   await frame();fits('match picker');
   insist($('#modelRead').innerText.includes('2 to check')&&!$('#modelMatches').innerText,'explicit local approval');
   await tap('#startCheck');await until(()=>!$('#startCheck').disabled);
   insist($('#modelRead').innerText.includes('2 checked · 1 matched · 2 skipped')&&$('#modelNames').innerText.includes('Different checksum')&&
     $('#modelMatches').textContent.includes('All weights match')&&$('#modelMatches').textContent.includes('Demo/Model'),'local match '+$('#modelMatches').textContent+' '+$('#modelRead').innerText+' '+$('#modelNames').innerText);
   fits('match results');
   // Abort synchronously, before the first file can finish. No second read.
   const pending=$('#startCheck').onclick();
   $('#stopCheck').click();await pending;
   insist($('#modelRead').textContent.startsWith('Stopped')&&!$('#modelMatches').textContent,'stop clears previous results');
   await action('close');await until(()=>!$('#modelFiles'));
   await edit('coder');await clickCover('#coverFamily');await clickCover('[data-art-index="3"]');
   insist($('.coverHint').textContent.includes('16 of 17'),'individual cover warning');await saveCover();
   insist($('#modal .scene3')&&$('[data-card=q38] .scene2')&&$('[data-card=embed] .scene3'),'family and override');
   await edit('q38');await clickCover('#restorePicture');await saveCover();
   insist($('#modal .scene0'),'original while family has overrides');
   await edit('q38');await clickCover('#useFamily');await saveCover();
   insist($('#modal .scene3'),'follow family');
   await edit('q38');
   function chooseFile(type,bytes){
      const transfer=new DataTransfer();
      transfer.items.add(new File([bytes],'temporary',{type}));
      $('#coverFile').files=transfer.files;$('#coverFile').dispatchEvent(new Event('change'))
   }
   chooseFile('image/svg+xml','<svg/>');await frame();
   insist(!$('.coverAlert').hidden&&$('#applyCover').disabled,'reject unsupported type');
   const png=Uint8Array.from(atob('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII='),c=>c.charCodeAt(0));
   chooseFile('image/png',png);
   for(let i=0;i<90&&$('#applyCover').disabled;i++)await frame();
   insist($('#coverSample img')&&!$('#coverCrop').hidden,'local preview');
   const slider=$('#coverCrop input');slider.value=24;slider.dispatchEvent(new Event('input'));
   await saveCover();await $('#modal .customPicture').decode();
   insist($('#modal img').style.objectPosition.startsWith('24%')&&catalog.covers.bytes===png.byteLength,'local save and framing');
   await edit('q38');await clickCover('#coverFamily');await clickCover('#replaceChoices');await clickCover('#restorePicture');await saveCover();
   insist($('#modal .scene0')&&$('[data-card=coder] .scene0')&&catalog.covers.bytes===0,'family reset releases bytes');
   await action('close');navigate('home',true,{filter:'all'});
   await edit('wiki');await clickCover('[data-art-index="1"]');await saveCover();
   insist($('#vista .scene1')&&$('[data-card=wiki] .scene1'),'featured art');
   await edit('wiki');await clickCover('#restorePicture');await saveCover();
   insist($('canvas#vista')&&$('[data-card=wiki] canvas')&&!Object.keys(catalog.covers.choices).length,'restore canvas');
   await action('close');
   sort='top';favorites.clear();navigate('ai');await frame();window.scrollTo(0,0);$('#toast').hidden=true;
   if(innerWidth>600)await tap('#mode');
   document.activeElement.blur();await new Promise(r=>setTimeout(r,240));
   if(window.captureEditor){
       await edit('q38');await clickCover('#coverFamily');await clickCover('[data-art-index="0"]');
       $('#modal').scrollTop=0;document.activeElement.blur()
   }
   await frame();await frame();fits('last frame');
   await send({width:innerWidth,contrast:matchMedia('(forced-colors: active)').matches,library:'40 covers, 15 families, three layouts, reading resume and privacy, focus, filters, collections, dashboard, uploaded picture, family exceptions and restore'});
 }catch(e){await send({error:String(e),stack:e.stack})}
})();
