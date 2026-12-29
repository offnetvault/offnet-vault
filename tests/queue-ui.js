'use strict';
// All responses, disk readings and connectivity changes are synthetic.
window.addEventListener('load',async()=>{
 const wait=()=>new Promise(r=>setTimeout(r,110));
 const check=(test,label)=>{if(!test)throw Error(label)};
 const click=async selector=>{check($(selector),'missing '+selector);$(selector).click();await wait()};
 const row=id=>$('.dlItem[data-dl-id="'+id+'"]');
 const fit=label=>{
   check(document.documentElement.scrollWidth<=innerWidth+1,label+' page overflow');
   for(const el of $$('.dlItem,.dlControls,.dlIdentity,.dlTools,.dlExplain')){
     check(el.scrollWidth<=el.clientWidth+2,label+' overflow '+el.className)
   }
 };
 try{
   await wait();
   const q='q9b',manual=items.find(x=>x.files.some(f=>/ifixit/i.test(f.path)))?.id,extra=mock.discover.extras.at(-1);
   mock.discover.roots={[extra.id]:'V:\\My models'};
   extra.files[0].path='Additions/Models/'+extra.id+'/sample.gguf';
   for(const x of items)Object.assign(st.stats[x.id],{state:'missing',n:0,verified:false,done:0});
   check(st.stats[manual]&&st.stats[q],'fixture '+manual+' '+q);
   Object.assign(st.stats[q],{state:'partial',n:0});
   Object.assign(st.stats[manual],{state:'partial',n:4200000});
   mock.discover.issues=mock.library.issues={[manual]:{reason:'other',seq:18,state:'stopped'}};
   Object.assign(st.summary,{present:0,verified:0,missing:323,partial:2,saved:4200000});
   state.stats=st.stats;
   await refresh();
   check(!deckRows(mock.discover).some(r=>r.id===q),'empty partial silently queued');
   deck.tab='done';navigate('ai');await wait();detail(q);
   await click('#modal [data-act="pick"]');
   check(picked.has(q)&&$('#modal').open,'saved catalog choice');
   await click('#modal [data-act="viewDownload"]');
   check(page==='down'&&deck.tab==='queue'&&row(q).contains(document.activeElement),'focus AI selection');
   check(row(q).innerText.includes('Not started')&&row(q).innerText.includes('0 B saved')&&!row(q).innerText.includes('Resume'),'empty partial progress');
   check(row(q).innerText.includes(st.root)&&row(extra.id).innerText.includes('V:\\My models\\Additions\\Models'),'assigned drives');
   check($('#nav [data-id="down"] small').innerText==='2','navigation count');
   await click('[data-act="dl-all"]');
   check(deckTotals(deckRows()).chosen.map(r=>r.id).join()===extra.id,'mixed approval');
   await click('[data-act="dl-clear"]');
   navigate('store');await wait();
   await storeAction('add',q);
   check($('#storePlan [data-act="viewDownload"]'),'Store confirmation');
   await click('#storePlan [data-act="viewDownload"]');
   check($$('.dlItem').length===2&&row(q).innerText.includes('this window'),'deduplicate');
   fit('both');
   await click('[data-dl-id="q9b"] [data-act="dl-options"]');
   await click('[data-act="dl-unpick"]');
   check(row(q)&&!picked.has(q)&&storeView.chosen.has(q),'independent removal');
   $('#query').value='Qwen';renderDeck();
   check($$('.dlItem').length===1&&row(q),'filter');
   await click('[data-dl-id="q9b"] [data-act="review"]');
   check($('#modal').open&&review.join()===q&&!pendingDownload,'catalog review only');
   $('#modal').close();
   let online=false;
   Object.defineProperty(navigator,'onLine',{configurable:true,get:()=>online});
   window.dispatchEvent(new Event('offline'));
   await click('.dlTab.attention');
   check(row(manual).innerText.includes('4.2 MB saved')&&row(manual).innerText.includes('no network connection'),'disconnected iFixit');
   fit('attention');
   state.mode='offline';renderDeck();
   check($('.dlExplain').innerText.includes('Vault is in Offline mode')&&!blockReason(true),'local verification');
   state.mode='restricted';
   pendingDownload={fields:{ids:[q]},token:'test'};
   await approveTransfer(document.createElement('button'));
   check(!pendingDownload&&$('#modal').innerText.includes('Download not started'),'disconnect after review');
   $('#modal').close();online=true;window.dispatchEvent(new Event('online'));
   check(!row(manual).innerText.includes('no network connection'),'no stale OS diagnosis');
   for(const [reason,label] of [['timeout','timed out'],['server','server returned'],['missing','unavailable'],['dns','resolved'],['connection','connection failed']]){
     check(issueSummary({reason}).includes(label),reason)
   }
   await click('.dlTab.queue');
   const job=state.job;
   state.job={active:true,current:q,ids:[q],seq:99,file:by[q].files[0].path,checked:1200000};renderDeck();
   check(row(q).innerText.includes('In progress')&&row(q).innerText.includes('1.2 MB saved')&&!row(q).querySelector('[data-act="review"]'),'in progress');
   state.job=job;
   state.stats[q].n=1200000;state.last={kind:'fetch',state:'paused',ids:[q]};
   await click('.dlTab.paused');
   check(row(q).innerText.includes('1.2 MB saved')&&!$('.dlPauseBar'),'catalog pause');
   Object.assign(state.stats[q],{state:'ready',n:by[q].bytes,verified:true});
   await click('.dlTab.done');
   check(row(q).innerText.includes('Verified on disk')&&!storeSelection().length,'complete');
   // A paused download can be cancelled. It asks first, with the exact amount.
   const g='gem26',G='[data-dl-id="'+g+'"] ',modal=$('#modal'),cancels=()=>sampleCalls.filter(a=>a==='cancelDownload').length;
   const paused=async (id,parts,last)=>{
     const x=by[id]||extra,n=parts.reduce((sum,f)=>sum+f.saved,0);
     window.sampleSaved={[id]:x.files.map((_,i)=>({saved:0,complete:null,...parts[i]}))};
     if(by[id])Object.assign(st.stats[id],{state:'partial',n,verified:false,done:0});
     else{mock.discover.stored={[id]:n};mock.discover.status[id]='partial'}
     st.last=last;state.last=null;
     await refresh();await loadDownloads();await click('.dlTab.paused')
   };
   const visible=el=>el&&el.getClientRects().length>0;
   for(const id of [q,manual])Object.assign(st.stats[id],{state:'missing',n:0,verified:false});
   mock.discover.issues=mock.library.issues={};
   await paused(g,[{saved:1980000000}],{seq:31,kind:'fetch',state:'paused',ids:[g,q]});
   picked.add(g);storeView.chosen.add(g);save('lastQueue',[g,'books']);
   renderDeck();
   check(row(g).innerText.includes('1.98 GB saved')&&row(g).querySelector('.dlLater').innerText==='Cancel','cancel beside resume');
   check(innerWidth<1000||visible(row(g).querySelector('.dlLater')),'cancel in sight');
   await click(G+'[data-act="dl-options"]');
   check(modal.innerText.includes('Cancel download')&&modal.innerText.includes('deletes the 1.98 GB')&&!modal.innerText.includes('Remove from queue'),'menu');
   check([...modal.querySelectorAll('.dlMenu button')].at(-1).innerText==='Close','menu closes with Close');
   check(modal.scrollWidth<=modal.clientWidth+2,'menu width');
   await click('#modal [data-act="dl-cancel"]');
   check($('#modal h2').innerText==='Cancel this download?'&&modal.innerText.includes(by[g].name)&&modal.innerText.includes('deletes the 1.98 GB saved so far'),'question');
   check(!$('#cancelFinished')&&!cancels()&&modal.scrollWidth<=modal.clientWidth+2,'asks first');
   if(captureQueue==='question'){document.title='Library checks passed';return}
   await click('#modal .actions [data-act="close"]');
   check(!modal.open&&row(g)&&!cancels(),'keep it');
   // A refusal stays on the page, and the same button tries again.
   window.sampleRefusal='Another program is using X:\\OfflineVault\\Models\\gem26\\model.gguf. Close it and try again.';
   await click(G+'[data-act="dl-cancel"]');await click('#modal [data-act="dl-cancel-now"]');
   check(modal.open&&visible($('#cancelProblem'))&&$('#cancelProblem').innerText.includes('Another program')&&!$('[data-act="dl-cancel-now"]').disabled&&picked.has(g),'refusal');
   check(modal.scrollWidth<=modal.clientWidth+2,'refusal width');
   window.sampleRefusal='';
   await click('#modal [data-act="dl-cancel-now"]');await wait();
   check(!modal.open&&sampleCancel.id===g&&sampleCancel.bytes===1980000000&&sampleCancel.finished===0&&$('#toast').innerText.includes('1.98 GB deleted'),'cancelled');
   check(!row(g)&&!picked.has(g)&&!storeView.chosen.has(g)&&load('lastQueue',[]).join()==='books','gone from every list');
   check(deck.tab==='paused'&&row(q),'the other paused title waits');
   // Nothing saved yet, so nothing to ask. No empty tab is left behind.
   window.sampleSaved={[q]:by[q].files.map(()=>({saved:0,complete:null}))};
   await click('[data-dl-id="'+q+'"] [data-act="dl-options"]');await click('#modal [data-act="dl-cancel"]');await wait();
   check(!modal.open&&sampleCancel.id===q&&sampleCancel.bytes===0&&$('#toast').innerText.includes('Nothing was saved')&&deck.tab==='queue'&&!row(q),'nothing saved');
   check(state.last.state==='cancelled'&&lastJobNotice(state.last)===''&&!storeLast()&&!inboxEntries().some(x=>x.key.startsWith('job-31')),'no reminder');
   // Finished files of the set need their own tick.
   const full=by[g].files[1].size;
   await paused(g,[{saved:5e8},{saved:full,complete:[full,1]}],{seq:32,kind:'fetch',state:'paused',ids:[g]});
   await click(G+'[data-act="dl-cancel"]');
   const yes=()=>$('#modal [data-act="dl-cancel-now"]');
   check(yes().disabled&&modal.innerText.includes('the finished file, '+size(full))&&modal.querySelectorAll('.summary .line').length===2,'finished files');
   check(modal.scrollWidth<=modal.clientWidth+2,'finished width');
   if(captureQueue==='finished'){document.title='Library checks passed';return}
   $('#cancelFinished').click();check(!yes().disabled,'ticked');
   $('#cancelFinished').click();check(yes().disabled,'unticked');
   $('#cancelFinished').click();yes().click();await wait();await wait();
   check(sampleCancel.finished===1&&sampleCancel.bytes===5e8+full,'both amounts');
   // An added model waits under Removed. Its leftover files can go from there too.
   mock.discover.layout={order:[],later:[],hidden:[],paused:[extra.id],revision:1};
   await paused(extra.id,[{saved:900}],{seq:33,kind:'fetch',state:'paused',ids:[extra.id]});
   const E='[data-dl-id="'+extra.id+'"] ';
   await click(E+'[data-act="dl-cancel"]');yes().click();await wait();await wait();
   check(sampleCancel.id===extra.id&&$('#toast').innerText.includes('Restore it from Removed'),'added model');
   await click('.dlTab.removed');
   check(row(extra.id)&&!row(extra.id).querySelector('[data-act="dl-cancel"]'),'removed');
   await click(E+'[data-act="dl-options"]');
   check(!modal.innerText.includes('Cancel download')&&modal.innerText.includes('Restore to queue'),'nothing left to cancel');
   modal.close();
   // Not while it runs, not when a file needs a look, not when it is complete.
   const menu=change=>{deckOptions({...deckRows().find(r=>r.id===g),...change});const text=modal.innerText;modal.close();return text};
   await paused(g,[{saved:5e8}],{seq:34,kind:'fetch',state:'paused',ids:[g]});
   const idle=state.job;state.job={active:true,ids:[g],current:g,seq:35};
   check(!menu().includes('Cancel download')&&menu().includes('pause it first'),'running');
   state.job=idle;
   check(menu().includes('Cancel download')&&!menu({c:{status:'conflict',level:'warning'}}).includes('Cancel download')&&!menu({done:true}).includes('Cancel download'),'only unfinished');
   // Windows that only close say so.
   confirmQueue([g]);
   check(modal.innerText.includes('Not now')&&!/\bCancel\b/.test(modal.innerText),'review closes with Not now');
   modal.close();
   const report={kind:'fetch',state:'paused',files:[{id:g,state:'cancelled'},{id:q,state:'unavailable'},{id:manual,state:'queued'}]};
   check(groupFor('cancelled')==='cancelled'&&fileLabels.cancelled==='Cancelled'&&progressRail(report).includes('Cancelled · 1'),'report');
   check(splitStoppedJob(report).ids.join()===manual&&splitStoppedJob(report).held.join()===q,'report offers only the others');
   fit('after cancelling');
   check(!sampleCalls.some(a=>['fetch','schedule','release','addRelease'].includes(a)),'unexpected transfer');
   if(captureQueue===true){
      Object.assign(state.stats[q],{state:'partial',n:0,verified:false});
      state.last=null;
      picked.add('base-en');state.summary=st.summary;updateOriginalTotals(st.summary,st.size);nav();await click('.dlTab.queue')
   }
   document.title='Library checks passed'
 }catch(e){document.title='Failed '+e.message+' '+e.stack?.slice(0,110)}
});
