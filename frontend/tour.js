'use strict';
// Only offer on launch. A returning user can always request the guide in place.
function tourEligible(){
 return !catalog.ui.firstTour&&!state.preview&&!state.temporary&&!state.job.active&&
   !state.diagnosing&&!state.launcher?.active&&!state.summary.blocked&&!legacy()&&
   !state.planner.plan&&!['running','interrupted','paused','error'].includes(state.last?.state)&&
   !$('#modal').open&&!$('#reader').open
}
function rememberTour(value){
 if(state.preview||state.temporary)return;
 queueSetting(async()=>{
   if(catalog.ui.firstTour==='completed'||catalog.ui.firstTour===value)return;
   await call('save',{key:'firstTour',value});
   catalog.ui.firstTour=value
 },()=>toast('Couldn’t save your tour choice. You may see the invitation again.'))
}
const tourStops=[
 ['#nav [data-id="store"]','folder','Download & Store',
  'Start here to keep files on this drive. Try Help me choose for a suggestion by task and size, or open Ready-made sets for several at once. You can save a model without running it.'],
 ['#storeBar .storeSearch','search','Find a file',
  'Try typing a name or topic like “Python” in Download & Store. Clear the search to browse again. Ctrl + K puts the cursor in search.','#search'],
 ['.storeTabs [data-id="ai"]','ai','Choose an AI model',
  'Open AI models, then a name such as Qwen or Gemma. Each version shows its size and whether this PC has the memory to run it. You can save any of them.','#nav [data-id="ai"]'],
 ['#storeResults [data-act="store-add"]','list','Add to your selection',
  'Choose Add beside an available item. It goes into Your selection, where you can remove it or check how much space will be left. No download starts yet.','#nav [data-id="store"]'],
 ['#storePlan [data-act="store-review"]','verify','Review before downloading',
  'Choose Review files to check the source, size and destination. You can review offline. To download, choose Restricted in Network settings and approve the files yourself.','#policy'],
 ['#nav [data-id="down"]','down','Pause and resume',
  'Open Downloads to see progress or pause a transfer. When you resume, Vault can reuse matching files and partial downloads.'],
 ['#nav [data-id="home"]','drive','Find your saved files',
  'My library shows everything you saved. Open a title to read it or find its folder. Use Backup & recovery to make a second copy on another drive.'],
 ['#nav [data-id="health"]','verify','Check your files',
  'Open Security & health for file checks. A matching checksum confirms the bytes match the record. Only run software you trust. Replay this tour anytime from Library guide.']
];
// Skip buttons inside a closed group. Point only at something on the page.
const tourTarget=selector=>$$(selector).find(el=>!el.checkVisibility||el.checkVisibility());
function openTour(invite){
 const dialog=$('#tour'),frame=$('#tourFrame'),card=$('#tourCard'),side=$('#side');
 if(dialog.open)return;
 const origin={focus:document.activeElement,menu:document.body.classList.contains('menu'),
    x:scrollX,y:scrollY,side:side.scrollTop,plan:$('#storePlan')?.scrollTop||0};
 // Only leave an unfiltered landing page. For a replay from another
 // workspace, use its visible controls and preserve the page and any draft.
 const visit=page==='home'&&filter==='ready'&&
    !$('#query').value&&$('#finder').hidden&&!library.family&&!library.purpose&&
    library.group<0&&library.facet==='all'&&!storeView.chosen.size&&storeView.tab==='picks';
 let index=invite?-1:0,visited=false;
 document.body.classList.remove('menu');
 function currentStop(){
    const stop=tourStops[index];
    if(!stop)return;
    if(page==='store'&&$('#storeResults')&&index===3&&!tourTarget(stop[0])){
       return ['#storePlan h3','list','Your selection',
          'No Add button is showing right now. Open a group or clear your search to see one. Saved titles already have a copy here. What you add is listed here with the space it needs.']
    }
    if(page!=='store'&&index===2){
       return [stop[4],'ai',stop[2],
          'Use AI Hub to compare models. In Download & Store, open a model title to check drive space. Memory estimates help if you want to run it here.']
    }
    return stop
 }
 function place(){
    if(!dialog.open)return;
    const w=dialog.clientWidth,h=dialog.clientHeight,gap=20,pad=12;
    const stop=currentStop();
    const target=stop&&((page==='store'||!stop[4]?tourTarget(stop[0]):null)||(stop[4]&&tourTarget(stop[4])));
    if(stop&&$('#tourTitle').textContent!==stop[2]){
       $('#tourTitle').textContent=stop[2];
       $('#tourText').textContent=stop[3]
    }
    document.body.classList.toggle('tourNav',!!target?.closest('#side'));
    frame.hidden=!target;
    card.style.maxHeight=(h-2*pad)+'px';
    const cw=card.offsetWidth,ch=card.offsetHeight;
    let left=(w-cw)/2,top=(h-ch)/2;
    if(target){
       target.scrollIntoView({block:'nearest',inline:'nearest',behavior:'instant'});
       const r=target.getBoundingClientRect();
       Object.assign(frame.style,{left:r.left+'px',top:r.top+'px',width:r.width+'px',height:r.height+'px'});
       const below=h-r.bottom-gap-pad,above=r.top-gap-pad;
       if(w-r.right>=cw+pad+gap||r.left>=cw+pad+gap){
          left=w-r.right>=cw+pad+gap?r.right+gap:r.left-gap-cw;
          top=r.top+(r.height-ch)/2
       }else{
          left=r.left+(r.width-cw)/2;
          const under=below>=ch||below>=above;
          card.style.maxHeight=Math.max(96,under?below:above)+'px';
          top=under?r.bottom+gap:r.top-gap-card.offsetHeight
       }
    }
    card.style.left=Math.max(pad,Math.min(left,w-pad-cw))+'px';
    card.style.top=Math.max(pad,Math.min(top,h-pad-card.offsetHeight))+'px'
 }
 const resize=new ResizeObserver(place);
 function exit(value){
    if(!dialog.open)return;
    resize.disconnect();
    window.removeEventListener('resize',place);
    document.body.classList.remove('tourNav');
    dialog.close();
    dialog.onkeydown=dialog.oncancel=dialog.onclick=null;
    card.replaceChildren();
    if(visited)navigate('home');
    document.body.classList.toggle('menu',origin.menu);
    if($('#storePlan'))$('#storePlan').scrollTop=origin.plan;
    side.scrollTop=origin.side;
    window.scrollTo(origin.x,origin.y);
    const focus=origin.focus;
    if(focus!==document.body&&focus.isConnected)focus.focus({preventScroll:true});
    else if(!invite)(origin.menu||innerWidth>940?$('#helpBtn'):$('#menu')).focus({preventScroll:true});
    rememberTour(value)
 }
 function draw(){
    const stop=currentStop(),n=tourStops.length;
    const count=stop?'Step '+(index+1)+' of '+n:'Offline Vault';
    const title=stop?stop[2]:'Take a quick tour?';
    const copy=stop?stop[3]:'See how to find a model, save it for later and check your files. The tour won’t start a download or run anything. You can replay it from Library guide.';
    const next=!stop?'Start tour':index===n-1?'Finish':'Next';
    card.innerHTML='<div class="tourTop"><span>'+(stop?icon(stop[1],21):'<img width="25" height="25" src="'+esc($('.brand img').src)+'" alt="">')+
      count+'</span><button type="button" class="icon" data-tour="skip" aria-label="Close tour">'+icon('close',18)+'</button></div>'+
      (stop?'<div class="tourProgress" aria-hidden="true">'+tourStops.map((_,i)=>'<i class="'+(i<=index?'filled':'')+'"></i>').join('')+'</div>':'')+
      '<div class="tourWords" tabindex="0"><h2 id="tourTitle">'+esc(title)+'</h2><p id="tourText">'+esc(copy)+'</p></div>'+
      '<div class="tourActions"><button data-tour="skip">Skip'+(stop?'':' tour')+'</button>'+
      (index>0?'<button data-tour="back">Back</button>':'')+
      '<button data-tour="next" class="primary" autofocus>'+next+icon(next==='Finish'?'ok':'right',16)+'</button></div>';
    if(!dialog.open)dialog.showModal();
    place();
    card.querySelector('[data-tour="next"]').focus({preventScroll:true})
 }
 function action(key){
    if(key==='skip')return exit('skipped');
    if(key==='back'){
       if(index<=0)return;
       index--
    }else{
       if(index===tourStops.length-1)return exit('completed');
       if(index===-1&&visit){visited=true;navigate('store')}
       index++
    }
    draw()
 }
 dialog.onclick=e=>{
    const button=e.target.closest('[data-tour]');
    if(button)action(button.dataset.tour)
 };
 dialog.oncancel=e=>{e.preventDefault();action('skip')};
 dialog.onkeydown=e=>{
    if(e.key==='Tab'){
       const buttons=Array.from(card.querySelectorAll('button,.tourWords'));
       if(document.activeElement===buttons[e.shiftKey?0:buttons.length-1]){
          e.preventDefault();buttons[e.shiftKey?buttons.length-1:0].focus()
       }
    }
    if((e.ctrlKey||e.metaKey)&&e.key.toLowerCase()==='k')e.preventDefault();
    if(e.ctrlKey||e.metaKey||e.altKey)return;
    const key={Escape:'skip',ArrowRight:'next',ArrowLeft:'back'}[e.key];
    if(key){
       e.preventDefault();e.stopPropagation();
       if(!e.repeat)action(key)
    }
 };
 if(!invite&&visit){visited=true;navigate('store')}
 draw();
 resize.observe(dialog);resize.observe(card);resize.observe($('#panel'));resize.observe($('#nav'));
 window.addEventListener('resize',place)
}

