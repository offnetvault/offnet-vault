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
   check(!sampleCalls.some(a=>['fetch','schedule','release','addRelease'].includes(a)),'unexpected transfer');
   if(captureQueue){
      Object.assign(state.stats[q],{state:'partial',n:0,verified:false});
      state.last=null;
      picked.add('base-en');state.summary=st.summary;updateOriginalTotals(st.summary,st.size);nav();await click('.dlTab.queue')
   }
   document.title='Library checks passed'
 }catch(e){document.title='Failed '+e.message+' '+e.stack?.slice(0,110)}
});
