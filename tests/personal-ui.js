'use strict';
// Synthetic counts only. Never copy a real profile, private paths or user files.
window.addEventListener('load',async()=>{
 const wait=()=>new Promise(r=>setTimeout(r,90));
 const check=(test,label)=>{if(!test)throw Error(label)};
 const go=async id=>{navigate(id);await wait();fit(id)};
 const fit=id=>check(document.documentElement.scrollWidth<=innerWidth+1,id+' overflow');
 const measures=()=>Array.from(document.querySelectorAll('#savedHealth .metric strong'),v=>v.textContent).join(',');
 const setFilter=id=>{const filter=$('#filefilter');filter.value=id;filter.dispatchEvent(new Event('change'))};
 try{
   await wait();
   mock.library.rows=[];
   catalog.independent=true;
   const totals={verified:0,unchecked:0,missing:0,offline:0,partial:0,conflicts:0,bytes:0};
   const empty={present:0,partial:0,missing:325,conflict:0,verified:0,saved:0,blocked:false,library:totals};
   for(const x of items)Object.assign(st.stats[x.id],{state:'missing',n:0,verified:false,done:0});
   state.stats=st.stats;
   st.summary=state.summary=mock.audit.summary=empty;
   await go('home');
   check(filter==='ready'&&$('#hero').innerText.includes('Your Vault is ready')&&!$('#shelf .card'),'empty personal shelf');
   await go('health');
   check(measures()==='0,0,0,0,0'&&!$('#catalogScope').open&&!$('#inventory .fileLine'),'empty health');
   check(!$('#savedHealth').innerText.includes('325'),'empty full catalog leaked');
   await go('dashboard');
   check($('.personalDash').textContent.includes('0 saved titles')&&!$('#panel').innerText.includes('unfinished'),'empty dashboard');
   const saved=['base-en','devdocs-6','ubuntu','mac','arm','winarm','piper'];
   const savedBytes=saved.reduce((n,id)=>n+by[id].bytes,0);
   check(size(savedBytes)==='341.2 MB','fixture size');
   const partial=['q9b',items.find(x=>x.files.length===1&&!saved.includes(x.id)).id];
   for(const id of saved)Object.assign(st.stats[id],{state:'ready',verified:true,n:by[id].bytes,done:by[id].files.length});
   for(const id of partial)Object.assign(st.stats[id],{state:'partial',n:id==='q9b'?0:4200000});
   const counted=new Set();
   for(const f of mock.audit.files){
     f.state=saved.includes(f.id)?'verified':partial.includes(f.id)&&!counted.has(f.id)?'partial':'missing';
     f.saved=f.state==='verified'?f.size:f.state==='partial'&&f.id!=='q9b'?4200000:0;
     counted.add(f.id)
   }
   check(mock.audit.files.filter(f=>f.state==='verified').length===13,'fixture count');
   Object.assign(empty,{present:13,verified:13,saved:savedBytes+4200000,partial:2,missing:310});
   Object.assign(totals,{verified:13,bytes:savedBytes,partial:2});
   await go('home');
   check($('#hero').innerText.includes('7 saved titles')&&$$('#shelf .card').length===7,'only seven titles');
   check($('#hero').innerText.includes('341.2 MB')&&!$('#hero').innerText.includes('Featured'),'personal size');
   check(!items.some(x=>/7900 XTX|your Radeon|for the Radeon/i.test(x.note)),'device guidance');
   const previous=storeView.info;
   storeView.info=mock.discover;
   check(storeStatus(by.q9b).includes('0 B'),'zero bytes');
   storeView.info=previous;
   if(innerWidth>940){
     const side=$('#side'),home=$('#nav [data-id="home"]'),store=$('#nav [data-id="store"]');
     side.scrollTop=side.scrollHeight;
     check(home.getBoundingClientRect().top>=($('.brand').getBoundingClientRect().bottom-1),'home behind logo');
     store.focus(); store.scrollIntoView({block:'nearest'}); await wait();
     check(store.getBoundingClientRect().top>=home.getBoundingClientRect().bottom-1,'focus covered')
   }
   await go('dashboard');
   check($('.personalDash').innerText.includes('13 verified files')&&$('.personalDash').innerText.includes('2 partial files'),'dashboard totals');
   check(!$('#panel').innerText.includes('1.36 TB')&&!$('#panel').innerText.includes('312 files unfinished'),'optional progress');
   await go('health');
   check(measures()==='13,0,2,0,0'&&$$('#inventory .fileLine').length===15,'saved health');
   check(!$('#catalogScope').open&&!$('#panel').innerText.includes('1.36 TB'),'catalog collapsed');
   $('#catalogScope summary').click();await wait();fit('catalog');
   check($('#filefilter').value==='All'&&$$('#inventory .fileLine').length===325,'all original files available');
   setFilter('missing');await wait();
   check($$('#inventory .fileLine').length===310,'catalog count');
   const lost=archiveReport.files.find(f=>f.state==='missing');
   lost.previouslyVerified=true;
   archiveReport.summary.library.missing=1;
   refreshPersonalHealth();setFilter('expected');await wait();
   check(measures()==='13,0,2,1,0'&&$$('#inventory .fileLine').length===1&&$('#inventory').textContent.includes(lost.path),'previously saved file missing');
   if(captureView){
     delete lost.previouslyVerified;
     totals.missing=0;
     await go(captureView)
   }
   document.title='Library checks passed'
 }catch(e){document.title='Failed '+e.message+' '+e.stack?.slice(0,100)}
});
