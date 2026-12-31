'use strict';
const $=s=>document.querySelector(s), $$=s=>Array.from(document.querySelectorAll(s));
const glyphs={
 heart:'M20 5.6a5.6 5.6 0 0 0-8 .7 5.6 5.6 0 0 0-8-.7c-2.4 2.3-2.3 5.9 0 8.2l8 7.2 8-7.2c2.3-2.3 2.4-5.9 0-8.2Z',
 feedback:'M21 13a4 4 0 0 1-4 4h-6l-6 4v-4a3.8 3.8 0 0 1-3-4V7a4 4 0 0 1 4-4h11a4 4 0 0 1 4 4v6ZM7 8h9m-9 4h5',
 tune:'M3 7h3m4 0h11M3 17h11m4 0h3M10 7a2 2 0 1 1-4 0 2 2 0 1 1 4 0M18 17a2 2 0 1 1-4 0 2 2 0 1 1 4 0',
 bell:'M18 9a6 6 0 0 0-12 0c0 6-2.5 6-2.5 8H20.5C20.5 15 18 15 18 9M10 20q2 2.6 4 0M12 2v1',
 dots:'M5 12h.2 M12 12h.2 M19 12h.2',up:'M12 20V4 M5 11l7-7 7 7',alert:'M10 4Q12 1 14 4L22 19Q23 21 20 21H4Q1 21 2 19Z M12 9v5 M12 17v.2',
 dashboard:'M3 3h7v10H3z M14 3h7v6h-7z M3 17h7v4H3z M14 13h7v8h-7z',
 clock:'M21 12a9 9 0 1 1-18 0 9 9 0 1 1 18 0 M12 7v5l4 2',
 recover:'M3 11a9 9 0 1 1 2 7 M3 4v7h7 M12 8v8 M8 12h8',
 home:'M3 3h7v7H3z M14 3h7v7h-7z M3 14h7v7H3z M14 14h7v7h-7z',
 ai:'M12 2l2.7 7.3L22 12l-7.3 2.7L12 22l-2.7-7.3L2 12l7.3-2.7z M4 2v4 M2 4h4',
 read:'M12 6Q7 3 2 5v14q5-2 10 1 5-3 10-1V5q-5-2-10 1v14',
 software:'M3 4h18v16H3z M7 9l3 3-3 3 M13 15h4',
 weights:'M2 7l10-5 10 5-10 5z M2 12l10 5 10-5 M2 17l10 5 10-5',
 fav:'M12 2.8l2.8 6 6.5.8-4.8 4.5 1.3 6.5L12 17.4l-5.8 3.2 1.3-6.5L2.7 9.6l6.5-.8z',
 store:'M4.5 11.5V20h15v-8.5 M3 8.5L5 4h14l2 4.5a3 3 0 0 1-6 0 3 3 0 0 1-6 0 3 3 0 0 1-6 0z M9.5 20v-5h5v5',
 nodes:'M7.1 5.5a2.1 2.1 0 1 1-4.2 0 2.1 2.1 0 0 1 4.2 0 M20.6 7a2.1 2.1 0 1 1-4.2 0 2.1 2.1 0 0 1 4.2 0 M13.1 12.5a2.1 2.1 0 1 1-4.2 0 2.1 2.1 0 0 1 4.2 0 M7.6 19a2.1 2.1 0 1 1-4.2 0 2.1 2.1 0 0 1 4.2 0 M20.6 18.5a2.1 2.1 0 1 1-4.2 0 2.1 2.1 0 0 1 4.2 0 M6.5 7l3 3.9 M12.9 11.5l3.8-3 M9.6 14l-2.7 3.4 M12.8 13.6l4.2 3.5',
 code:'M7.5 6.5L2 12l5.5 5.5 M16.5 6.5L22 12l-5.5 5.5 M14 4l-4 16',
 cube:'M12 2.5l8.5 4.6v9.8L12 21.5l-8.5-4.6V7.1z M3.5 7.1L12 11.7l8.5-4.6 M12 11.7v9.8',
 undo:'M3.5 4v5.5h5.5 M4.3 9.5a8.6 8.6 0 1 1-.6 4.6',
 gear:'M10.1 5 10.4 2.5 13.6 2.5 13.9 5 15.6 5.6 17.5 4.2 19.8 6.5 18.4 8.4 19 10.1 21.5 10.4 21.5 13.6 19 13.9 18.4 15.6 19.8 17.5 17.5 19.8 15.6 18.4 13.9 19 13.6 21.5 10.4 21.5 10.1 19 8.4 18.4 6.5 19.8 4.2 17.5 5.6 15.6 5 13.9 2.5 13.6 2.5 10.4 5 10.1 5.6 8.4 4.2 6.5 6.5 4.2 8.4 5.6z M15.1 12a3.1 3.1 0 1 1-6.2 0 3.1 3.1 0 0 1 6.2 0',
 down:'M12 3v12 M6 10l6 6 6-6 M3 16v4q0 1 2 1h14q2 0 2-1v-4',
 drive:'M2 14l3-10h14l3 10v6H2z M2 14h20 M6 17h1 M10 17h1',
 help:'M22 12a10 10 0 1 1-20 0 10 10 0 1 1 20 0 M9 9a3 3 0 1 1 5 2l-2 2v1 M12 17h.01',
 search:'M17 10a7 7 0 1 1-14 0 7 7 0 1 1 14 0 M15 15l6 6',
 left:'M15 6l-6 6 6 6',right:'M9 6l6 6-6 6',close:'M6 6l12 12 M18 6L6 18',
 compact:'M4 4h16 M4 9h16 M4 14h16 M4 19h16',
 list:'M8 5h13 M8 12h13 M8 19h13 M3 5h.2 M3 12h.2 M3 19h.2',
 ok:'M4 12l5 5L20 6',cloud:'M7 19a5 5 0 0 1-1-10 7 7 0 0 1 13 1 4.6 4.6 0 0 1-1 9z',
 pause:'M8 5v14 M16 5v14',folder:'M2 6q0-2 2-2h6l3 3h7q2 0 2 2v9q0 2-2 2H4q-2 0-2-2z',
 verify:'M12 2l8 3v6q0 7-8 11-8-4-8-11V5z M8 12l3 3 5-6',
 thumb:'M3 11h4v10H3z M7 12l4-9q3 0 3 3l-1 4h6q2 0 2 2l-2 7q-.5 2-2.5 2H7',
 menu:'M3 6h18 M3 12h18 M3 18h18',
 sun:'M17 12a5 5 0 1 0-10 0 5 5 0 0 0 10 0 M12 2v2 M12 20v2 M2 12h2 M20 12h2 M5 5l1 1 M18 18l1 1 M5 19l1-1 M18 6l1-1',
 copy:'M9 9h12v12H9z M15 6V3H3v12h3',
 arrow:'M4 12h16 M14 6l6 6-6 6',plus:'M12 4v16 M4 12h16'
};
const icon=(name,size=19)=>'<svg width="'+size+'" height="'+size+'" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="'+glyphs[name]+'"/></svg>';
const esc=x=>String(x??'').replaceAll('&','&amp;').replaceAll('<','&lt;').replaceAll('>','&gt;').replaceAll('"','&quot;');
const btn=(a,label,ico='',cl='',id='',title='')=>'<button class="'+cl+'" data-act="'+a+'" data-id="'+esc(id)+'" '+(title?'title="'+esc(title)+'" aria-label="'+esc(title)+'"':'')+'>'+(ico?icon(ico):'')+esc(label)+'</button>';
const ic=(a,ico,title,id='',cl='')=>btn(a,'',ico,'icon '+cl,id,title);
const size=n=>n===0?'0 B':n>=1e12?(n/1e12).toFixed(2)+' TB':n>=1e9?(n/1e9).toFixed(2)+' GB':n>=1e6?(n/1e6).toFixed(1)+' MB':Math.ceil(n/1000)+' KB';
const eta=s=>s<60?'<1 min':(s>=3600?Math.floor(s/3600)+'h ':'')+Math.floor(s/60%60)+'m';
const bar=(n,d)=>'<div class="bar"><i style="width:'+Math.min(100,n*100/Math.max(1,d))+'%"></i></div>';
const transientUI=new Map();
// The desktop profile already saves its settings through the local service.
// Keep its working copy in memory, including on original installations.
const memoryCache=()=>state?.temporary||catalog?.desktop||catalog?.independent;
const load=(k,d)=>{try{return JSON.parse(memoryCache()?transientUI.get(k)??'null':localStorage.getItem(k))??d}catch{return d}};
function cacheSetting(k,v){
 try{const value=JSON.stringify(v);if(memoryCache())transientUI.set(k,value);else localStorage.setItem(k,value)}catch{}
}
function save(k,v){cacheSetting(k,v);if(catalog)persist(k,v)}
let catalog, state, items, by, page='home', filter='all', sort='top', view='grid', slide=0, favorites=new Set(), picked=new Set(), last='', review=[], request=0, timer;
// The ring from the logo.
const appMark=n=>'<svg aria-hidden="true" width="'+n+'" height="'+n+'" viewBox="0 0 40 40"><rect width="40" height="40" rx="9.5" fill="#151311"/><path fill="#f3b26d" d="M28.00 9.25A13.4 13.4 0 0 1 14.14 32.05L17.17 27.05A7.6 7.6 0 0 0 24.96 14.24zM25.86 7.95A13.4 13.4 0 0 0 12.00 30.75L15.04 25.76A7.6 7.6 0 0 1 22.83 12.95z"/></svg>';
const names={home:'My library',ai:'AI models',read:'Reading room',software:'Software',weights:'Original weights',fav:'Favorites',down:'Downloads'};
const featured=['wiki','repair-0','travel'], prioritized=['q38','repair-0','gem26','travel','wiki','oss20','devdocs-6','coder',onLinux?'ubuntu':'llama-win','practical-0','books','q9b','education-0','turbo','ocr'];
const stat=id=>state.stats[id], ready=id=>stat(id).state==='ready', legacy=()=>items.find(x=>stat(x.id).busy&&(!state.job.active||state.job.verify||state.job.current!==x.id));
const toast=t=>{let el=$('#toast');el.textContent=t;el.hidden=false;clearTimeout(timer);timer=setTimeout(()=>el.hidden=true,5000)};
const data=async(url,opts)=>{const r=await browserSession.request(url,opts),j=await r.json();if(!r.ok)throw Error(j.error||'Reload this page and try again.');return j};
const post=(action,ids=[])=>data('/api/action',{method:'POST',headers:{'Content-Type':'application/json','X-Vault':catalog.key},body:JSON.stringify({action,ids})});
function bookmark(id){return ic('fav','fav',favorites.has(id)?'Remove from favorites':'Save to favorites',id,'bookmark'+(favorites.has(id)?' saved':''))}
function canvas(x,id=''){return '<canvas aria-hidden="true" '+(id?'id="'+id+'"':'')+' data-art="'+x.id+'" data-type="'+x.type+'"></canvas>'}
const observer=new IntersectionObserver(a=>a.forEach(t=>{if(t.isIntersecting&&t.target.isConnected&&!t.target.dataset.painted){observer.unobserve(t.target);t.target.dataset.coverWidth=t.boundingClientRect.width;paint(t.target);t.target.dataset.painted='1'}}),{rootMargin:'250px'});
function nav(){
 $('#nav').innerHTML=vaultNavigation();drawBell();
 policy();const used=state.total-state.free;
 const drive=$('#capacity'),key=[state.root,state.free,state.total].join('/');
 if(drive.dataset.key===key)return;
 drive.dataset.key=key;
 drive.innerHTML='<button data-act="page" data-id="storage" title="'+esc(size(state.free)+' free of '+size(state.total))+'">'+icon('drive',23)+'<b>'+(onLinux?'Vault drive':'Drive '+esc(state.root.slice(0,2)))+'</b><span>'+(state.total?Math.round(used*100/state.total)+'% used':'')+'</span>'+bar(used,state.total)+'</button>';
}
function feature(){
 let hero=$('#hero'),x=by[featured[slide]];
 const personal=filter==='ready'&&!!(items.some(x=>ready(x.id))||shelfData.cards.length);
 hero.hidden=library.group>=0||library.facet!=='all'&&!personal||page!=='home'||!!$('#query').value.trim();
 // The landscape belongs to your own library. The catalog keeps its banner.
 const own=filter==='ready';
 document.body.classList.toggle('scene',own&&!hero.hidden);
 if(hero.hidden)return;
 hero.classList.toggle('savedHero',own);
 if(personal){savedBanner(hero);return}
 if(own){
   if(hero.dataset.rendered==='new')return;
   hero.dataset.rendered='new';
   hero.innerHTML='<div class="feature"><h2 class="sceneTitle">Your Vault is ready</h2><p class="sceneFacts">Choose what to keep offline. You can save AI models even if you don’t plan to run them here.</p><div class="actions">'+btn('store-guide','Help me choose','ai','primary')+btn('page','Download & Store','store','soft','store')+btn('browseCatalog','Browse catalog','list','soft')+'</div></div>';
   return
 }
 const key=[x.id,ready(x.id),state.reader,favorites.has(x.id)].join('/');
 if(hero.dataset.rendered===key&&hero.querySelector('#vista'))return;
 hero.dataset.rendered=key;
 hero.innerHTML=heroArt(x)+'<div class="fade"></div><div class="feature"><div class="label"><i></i>Featured archive</div><h2>'+esc(x.name)+'</h2><div class="desc">'+esc(x.note)+'</div><div class="actions">'+(ready(x.id)&&state.reader?btn('read','Read offline','read','primary',x.id):btn('detail','View details','read','primary',x.id))+bookmark(x.id)+'</div></div><div class="arrows">'+featured.map((_,i)=>'<button data-act="slide" data-id="'+i+'" title="'+by[featured[i]].name+'" class="dot '+(i===slide?'selected':'')+'"></button>').join('')+ic('prev','left','Previous archive')+ic('next','right','Next archive')+'</div>';
 if($('#vista').tagName==='CANVAS')paint($('#vista'))
}
function badge(id){
 const s=stat(id), t=s.verified?'Verified':s.busy?'In progress':({ready:'On disk',partial:'Partial',conflict:'Check file',missing:'Available'})[s.state];
 return '<span class="badge '+s.state+'">'+(ready(id)?'<i class="live"></i>':icon(s.state==='missing'?'cloud':'down',15))+t+'</span>'
}
function card(x){
 return '<article class="card"><button data-act="detail" data-id="'+x.id+'" class="item"><div class="cover">'+coverArt(x)+'</div><div class="info">'+cardLabel(x)+'<strong>'+esc(x.name)+'</strong><div class="meta">'+badge(x.id)+'<span>'+size(x.bytes)+'</span></div></div></button>'+bookmark(x.id)+'</article>'
}
// The catalog is immutable for this page. Keep the same card and canvas
// through filtering and sorting, and repaint only the status or bookmark.
const searchText=new Map(),cardPool=new Map();
function keyForCard(x){
 if(x.added)return [x.check.level,x.check.status,x.vision?.id].join('/');
 const s=stat(x.id);
 return [s.state,!!s.busy,!!s.verified].join('/')
}
function getCard(x){
 let r=cardPool.get(x.id);
 const key=keyForCard(x),saved=x.added?shelfData.saved.has(x.id):favorites.has(x.id);
 if(!r){
    const template=document.createElement('template');
    template.innerHTML=x.added?additionCard(x):card(x);
    const node=template.content.firstElementChild;
    node.dataset.card=x.id;
    r={node,art:node.querySelector('canvas'),key,saved};
    cardPool.set(x.id,r)
 }else{
    if(r.key!==key){r.node.querySelector('.badge').outerHTML=badge(x.id);r.key=key}
    if(r.saved!==saved){r.node.querySelector('.bookmark').outerHTML=x.added?starAddition(x.id):bookmark(x.id);r.saved=saved}
 }
 return r
}
function showCards(list){
 const shelf=$('#shelf'),wanted=new Set(list.map(x=>x.id));
 if(shelf.className!==view)shelf.className=view;
 if(!shelf.firstElementChild||!shelf.firstElementChild.dataset.card)shelf.replaceChildren();
 for(const node of Array.from(shelf.children)){
   if(!wanted.has(node.dataset.card)||cardPool.get(node.dataset.card)?.node!==node){
      const art=cardPool.get(node.dataset.card)?.art;
      if(art)observer.unobserve(art);
      node.remove()
   }
 }
 if(!list.length){
   if(filter==='ready'&&page==='home'&&!$('#query').value.trim()&&library.group<0&&library.facet==='all'){
      shelf.innerHTML='<div class="empty">'+icon('folder',28)+'<h3>No saved items yet</h3>Completed downloads will appear here.</div>';return
   }
   const none=page==='ai'&&filter==='missing'&&!$('#query').value.trim();
   shelf.innerHTML='<div class="empty">'+icon('search',28)+'<h3>'+(none?'Nothing here is waiting to download':page==='fav'&&!favorites.size?'Your favorites will appear here':'No matching items')+'</h3>'+(library.group>=0?'Use Edit group to add items or clear your search.':page==='fav'&&!favorites.size?'Use the star on a cover to save it.':none?'This page lists models you already chose. To get a new one, search for it.':'Try a different search or filter.')+(page==='ai'?'<p>'+btn('mf-open','Find a model','down','primary')+'</p>':'')+'</div>';return
 }
 let before=shelf.firstElementChild;
 const batch=document.createDocumentFragment();
 for(const x of list){
    const {node,art}=getCard(x);
    if(before===node){before=before.nextElementSibling;continue}
    const detached=!node.isConnected;
    if(before)shelf.insertBefore(node,before);else batch.appendChild(node);
    if(detached&&art&&!art.dataset.painted)observer.observe(art)
 }
 if(batch.childElementCount)shelf.appendChild(batch)
}
function results(){
 const q=$('#query').value.trim().toLowerCase().split(/\s+/);
 const info=x=>x.added?{state:'ready',verified:x.check.status==='verified',update:x.updated||0}:stat(x.id);
 const list=[...items,...shelfData.cards].filter(x=>{
   if(!shelfFacet(x)||!inLibraryScope(x))return false;
   if(page==='ai'&&library.purpose&&!aiPurposes(x).includes(library.purpose))return false;
   if(!(page==='home'||page==='media'&&x.group==='media'||x.type===page||page==='fav'&&(x.added?shelfData.saved:favorites).has(x.id)))return false;
   const s=info(x);
   if(!(filter==='all'||filter==='ready'&&s.state==='ready'||filter==='missing'&&s.state!=='ready'||filter==='partial'&&s.state==='partial'||filter==='verified'&&s.verified||filter==='conflict'&&(s.state==='conflict'||x.check?.level==='warning')))return false;
   return !q[0]||findMatch(x.added?x.terms:searchText.get(x.id),q.join(' '))
 });
 const score=x=>x.added?0:(ready(x.id)?0:1000)+(prioritized.includes(x.id)?prioritized.indexOf(x.id)+1:100);
 list.sort((a,b)=>sort==='az'?a.name.localeCompare(b.name):sort==='big'?b.bytes-a.bytes:sort==='small'?a.bytes-b.bytes:sort==='recent'?info(b).update-info(a).update:score(a)-score(b)||(a.added&&b.added?info(b).update-info(a).update:0));
 viewSummary(list);
 $('#total').textContent=list.length;
 showCards(list);
 if(finderTerm())drawFinder()
}
// On My library the tabs and the list tools share one line. Other lists keep
// their tools above the cards.
function placeToolbar(){
 const bar=$('#toolbar');
 if(page==='home')$('#libraryRow').append(bar);else $('#browse').prepend(bar)
}
const layouts=[['grid','Covers','home'],['list','List','list'],['compact','Compact list','compact']];
const shows=[['all','All items + catalog'],['ready','On disk'],['missing','To download'],['partial','Partial'],['verified','Verified'],['conflict','Check file']];
const sorts=[['top','Recommended'],['az','Name A–Z'],['recent','Recently updated'],['big','Largest first'],['small','Smallest first']];
const choices=list=>list.map(([key,name])=>'<option value="'+key+'">'+name+'</option>').join('');
function viewMenu(open){
 return '<details class="viewMenu"'+(open?' open':'')+'><summary title="View options" aria-label="View options">'+icon(layouts.find(([key])=>key===view)[2],21)+'</summary><div class="viewPanel">'+
   '<div class="viewLine"><b>Layout</b><div class="switch" role="group" aria-label="Library layout">'+layouts.map(([key,name,ico])=>
     ic(key,ico,name,'',key===view?'on':'').replace('<button ','<button aria-pressed="'+(key===view)+'" ')).join('')+'</div></div>'+
   '<label class="viewLine"><b>Show</b><select id="filter" aria-label="Filter">'+choices(shows)+'</select></label><hr>'+
   btn('recentHub','Recent','clock')+btn('libraryHub','My groups','folder')+btn('saveView','Save this view','plus')+
   (page==='home'?btn('store-picks','Suggestions','ai')+btn('store-start','Start here','tune'):'')+
   (page==='ai'?btn('matchModels','Check LM Studio files','verify')+btn('page','Compare memory','drive','','machines'):'')+'</div></details>'
}
function toolbar(){
 $('#pages')?.remove();
 if(page==='fav'){$('#toolbar').insertAdjacentHTML('beforebegin','<div id="pages"></div>');savedPages()}
 $('#toolbar').innerHTML='<h2>'+(page==='home'?'Browse library':'Items')+' <small id="total"></small></h2><div class="tools">'+aiUses()+familyPicker()+
   '<label class="sortBy"><span>Sort:</span><select id="sort" aria-label="Sort">'+choices(sorts)+'</select></label>'+viewMenu(!!$('#toolbar .viewMenu[open]'))+'</div>';
 if($('#aiPurpose'))$('#aiPurpose').onchange=e=>{library.purpose=e.target.value;results()};
 if($('#familyPicker'))$('#familyPicker').onchange=e=>{library.family=e.target.value;results()};
 $('#sort').value=sort;$('#filter').value=filter;
 $('#sort').onchange=e=>{sort=e.target.value;results()};$('#filter').onchange=e=>{filter=e.target.value;feature();results()};results()
}
// The view menu closes like any other menu: a click elsewhere, a choice, or Escape.
document.addEventListener('click',e=>{
 const menu=$('.viewMenu[open]');
 if(menu&&(!menu.contains(e.target)||e.target.closest('.viewPanel>button')))menu.open=false
});
function navigate(k,clear=true,scope=null){
 $('#continueBook').hidden=true;
 if(!desk.busy)desk.progress='';
 resetLibraryScope();page=k;placeToolbar();filter=k==='home'?'ready':'all';$('#panel').hidden=!sections[k]||k==='media';$('#heading').textContent=workspaceTabs(k)===hubTabs?'AI Hub':workspaceTabs(k)===settingsTabs?'Settings':k==='health'?'Security & health':k==='read'?'Knowledge & books':names[k]||sections[k].name;document.body.classList.remove('menu');
 $('#browse').hidden=k==='down'||!$('#panel').hidden;$('#downloads').hidden=k!=='down';
 findReset();
 if(clear)$('#query').value='';
 if(scope){
    library.group=scope.group??-1;library.family=scope.family||'';library.facet=scope.facet||'all';library.purpose=scope.purpose||'';
    filter=scope.filter||'all';sort=scope.sort||sort;$('#query').value=scope.query||'';
    if(scope.query){finder.last=scope.query.trim();finder.scope=true}
 }
 // Download & Store has its own search box above the list.
 $('#search').hidden=k==='store';
 $('#query').placeholder=k==='down'?'Filter downloads…':k==='github'?'Find projects or tools…':k==='ai'||k==='models'?'Find models or publishers…':k==='read'?'Find books or topics…':'Search your Vault…';
 workspaceBar();nav();feature();transfer();if(k==='down')downloads();else if(!$('#panel').hidden)panel();else toolbar();
 if(['home','store','ai','dashboard','health','fav','software','machines','localAI','storage'].includes(k))refreshShelf();
 window.scrollTo(0,0)
}
function transfer(){drawActivity();releaseLock()}
function selection(ids){return [...new Set(ids)].filter(k=>by[k]&&!ready(k)&&!deskHeld(k))}
const remain=ids=>ids.reduce((s,k)=>s+by[k].bytes-stat(k).n,0);
function downloads(){
 const partial=selection(items.filter(x=>stat(x.id).state==='partial'&&stat(x.id).n>0).map(x=>x.id)).filter(k=>!feed?.issues?.[k]),saved=selection(state.last?.kind==='fetch'&&state.last.state!=='cancelled'?state.last.ids:load('lastQueue',[])).filter(k=>!feed?.issues?.[k]),sel=selection([...picked]),done=items.filter(x=>ready(x.id));
 let packs=Object.entries(catalog.presets).map(([name,val])=>[name.replace('.txt','').replaceAll('-',' '),items.filter(x=>val.includes(x.package)), 'Preset']);
 packs.push(...catalog.groups.map(g=>[g.title,items.filter(x=>x.group===g.id),g.note]),['Entire catalog',items,'All batches and original weights']);
 const shell=downloadShell(sel.length),tools=downloadTools();
 $('#downloads').innerHTML=shell+'<div class="section"><h2>Fast downloads</h2><p>Items follow your reviewed order. Saved files with matching sizes are skipped. Each newly completed file must pass its checksum.</p><div class="actions">'+(partial.length?btn('review','Resume partial ('+partial.length+')','down','primary',partial.join(',')):'')+(saved.length?btn('review','Last queue','list','',saved.join(',')):'')+(done.length?btn('verifyAll','Verify on disk ('+done.length+')','verify'):'')+'</div></div><div class="section"><div class="row"><h2>Saved queue order <small>'+sel.length+'</small></h2>'+(sel.length?btn('review','Review · '+size(remain(sel)),'down','primary',sel.join(',')):'')+'</div>'+(sel.map(queueLine).join('')||'<p>Open an item in the library to add it here, or select batches below.</p>')+'</div><h2>Download batches</h2><div class="packs">'+packs.map(([title,arr,note])=>{
  const ids=selection(arr.map(x=>x.id)),all=ids.every(k=>picked.has(k));
  return '<div class="pack"><h3>'+esc(title)+'</h3><p>'+esc(note)+'</p><div class="row">'+(ids.length?'<small>'+size(remain(ids))+' left</small>'+btn('pick',all?'Remove':'Add',all?'ok':'plus','soft',ids.join(',')):'<span class="badge ready">'+(arr.some(x=>!ready(x.id))?'Set aside':'On disk')+'</span>')+'</div></div>'
 }).join('')+'</div></details>'+tools;
 if(feed?.extras)renderDeck();
 queueExtras();refreshReport()
}
function show(content){
 const m=$('#modal');m.innerHTML=ic('close','close','Close','','exit')+content;if(!m.open)m.showModal();m.scrollTop=0
}
function detail(id){
 const x=by[id],s=stat(id),ok=ready(id);
 show('<div class="banner">'+coverArt(x)+btn('editCover','Edit cover','ai','soft editCover',id)+'</div><div class="inside"><div class="row">'+badge(id)+'<small>'+size(x.bytes)+' · '+x.files.length+' file'+(x.files.length===1?'':'s')+'</small></div><h2>'+esc(x.name)+'</h2><div class="eyebrow">'+esc(x.role)+' · '+esc(names[x.type])+'</div>'+newerNote(id)+modelFacts(x)+'<p>'+esc(x.note)+'</p>'+(s.state==='partial'?bar(s.n,x.bytes)+'<p>'+size(s.n)+' saved</p>':'')+securityGlance(x,s)+'<div class="actions">'+(ok&&x.type==='read'&&state.reader?btn('read','Read offline','read','primary',id):'')+(ok?btn('folder','Open folder','folder',x.type==='read'?'':'primary',id)+btn('verify','Verify','verify','',id):s.busy?btn('goto','View download','down','primary','down'):btn('review',s.state==='partial'&&s.n?'Resume':'Download','down','primary',id)+btn('pick',picked.has(id)?'Remove from queue':'Add to queue',picked.has(id)?'ok':'plus','',id)+(picked.has(id)?btn('viewDownload','View in Downloads','right','soft',id):''))+bookmark(id)+btn('addToGroup','Organize','folder','soft',id)+'</div><h3>Files &amp; checksums</h3>'+x.files.map((f,i)=>'<details><summary>'+esc(f.path.split('/').pop())+'</summary><div class="filepath">'+esc(joinPath(state.root,localPath(f.path)))+'</div><div class="hash">'+esc(f.method.toUpperCase())+' · '+esc(f.digest)+'</div>'+btn('copy','Copy path','copy','soft',id+','+i)+'</details>').join('')+'<p>'+(state.mode==='online'?'<a target="_blank" rel="noopener noreferrer" href="'+esc(x.link)+'">Publisher or source ↗</a>':'Source · '+esc(new URL(x.link).hostname))+'</p></div>');
 if($('#modal canvas'))paint($('#modal canvas'));
 detailExtra(x);rememberItem(id);loadSecurityGlance(id)
}
function confirmQueue(ids,verify=false,smart=false){
 review=verify?ids:selection(ids);
 if(!review.length){$('#modal').close();return toast(verify?'No files are available to check.':ids.some(deskHeld)?'Restore this item from Later in Downloads.':'These files are already on disk.')}
 const remainBytes=remain(review),busy=state.diagnosing||state.job.active||state.summary.blocked||state.preview||(!verify&&(networkBlock()||state.planner.plan));
 show('<div class="inside review"><h2>'+(smart?'Check changes':verify?'Full verification':'Review download')+'</h2><p>'+review.length+(review.length===1?' item · ':' items · ')+size(verify?review.reduce((s,k)=>s+stat(k).n,0):remainBytes)+(verify?' selected. Only present files will be read from disk.':' remaining · '+size(state.free)+' free on this drive.')+'</p>'+(state.last?.scan?'<p class="warning">Starting a new job replaces the paused scan. To keep its completed checks, '+(verify?'cancel and choose':'choose Not now, then')+' Review paused scan.</p>':'')+(verify?'':forecastLine(remainBytes))+'<div class="summary">'+review.map(k=>'<div class="line">'+esc(by[k].name)+'<small>'+size(verify?stat(k).n:by[k].bytes-stat(k).n)+'</small></div>').join('')+'</div>'+(busy?'<p>'+esc(blockReason(verify))+'</p>':!verify&&remainBytes+5e9>state.free?'<p>Not enough free space. Choose fewer items.</p>':'<p>'+(smart?'Reuse successful checks only when file identity, size, modification time and catalog checksum match. This can miss silent damage. Use full verification to read every byte.':verify?'Read every available file from the beginning. Large SHA-256 files save progress every 256 MiB and on pause.':'This will use your internet connection. Any completed files will stay in place and downloads resume at the saved offset. The final checksum covers all bytes. An unavailable source can be set aside while other files continue. Three consecutive source failures stop the job.')+'</p>'+btn(smart?'smartStart':verify?'check':'start',smart?'Check changes':verify?'Start verification':'Review sources',verify?'verify':'down','primary')+(!verify?' '+btn('schedule','Schedule','down') :''))+' '+btn('close',verify?'Cancel':'Not now')+'</div>')
}
function help(){guide()}
let reading='', trail=[], previous='', searchTimer;
async function searchBook(){
 const id=reading,term=$('#term').value.trim(), seq=++request, out=$('#matches');
 out.textContent='Searching the archive… The first search can take a moment on a hard drive.';
 try{
  const d=await data('/api/search?id='+encodeURIComponent(id)+'&q='+encodeURIComponent(term)+'&full='+Number($('#full').checked));
  if(seq!==request)return;
  $('#full').disabled=!d.full;$('#count').textContent=d.count.toLocaleString()+' entries';
  if(!d.title&&d.full)$('#full').checked=true;
  out.innerHTML=term?d.results.map(r=>btn('article',r[0]||r[1],'','result',r[1])).join('')||'<p>No matches. Try another phrase.</p>':'<p>Search inside this archive. Select a result to read it here.</p>';
 }catch(e){out.innerHTML='<p class="canCopy">'+esc(e.message)+'</p>'}
}
// Resolve links against the actual document, including browser normalization
// of relative paths. Keep only destinations in the currently open book.
function articlePath(url,id){
 const prefix='/book/'+id+'/';
 if(url.origin!==location.origin||url.username||url.password||!url.pathname.startsWith(prefix))return null;
 try{
  const path=decodeURIComponent(url.pathname.slice(prefix.length));
  return path===''||validArticlePath(path)?path:null
 }catch{return null}
}
function restrictArticleLinks(doc,id){
 const xlink='http://www.w3.org/1999/xlink';
 for(const link of doc.querySelectorAll('a,area')){
  const raw=link.getAttribute('href')??link.getAttributeNS(xlink,'href');
  if(raw===null)continue;
  link.removeAttributeNS(xlink,'href');
  for(const attr of ['target','ping','download'])link.removeAttribute(attr);
  let url;
  try{url=new URL(raw,doc.URL)}catch{}
  if(!url||raw==='#'||articlePath(url,id)===null){
   link.removeAttribute('href');
   link.setAttribute('aria-disabled','true');
   link.setAttribute('title','Unavailable in this offline book')
  }else link.setAttribute('href',url.href)
 }
}
function openEntry(path){
 if(path!==''&&!validArticlePath(path))return toast('This article is unavailable. Try a title search.');
 $('#savearticle').disabled=true;
 $('#frame').title='Loading article from the drive';$('#frame').classList.add('pending');
 $('#frame').src='/book/'+reading+'/'+path.split('/').map(encodeURIComponent).join('/');
 $('#reader').classList.remove('showmatches')
}

function savedPages(){
 const host=$('#pages');
 if(page!=='fav'||!host)return;
 const a=savedList();
 host.innerHTML='<div class="actions queueTools">'+btn('exportPrefs','Export settings','down','soft')+btn('importPrefs','Import','folder','soft')+'</div>'+(a.length?'<div class="section"><h2>Saved articles <small>'+a.length+'</small></h2>'+a.map((x,i)=>'<div class="line"><button class="result" data-act="reopen" data-id="'+i+'">'+icon('read')+'<span>'+esc(x.title)+'<br><small>'+esc(by[x.id].name)+(ready(x.id)?'':' · Book missing · View details')+'</small></span></button>'+ic('forget','close','Remove article',i)+'</div>').join('')+'</div>':'')
}
function savedList(){return load('articles',[]).filter(x=>by[x.id]?.type==='read')}
function articleStatus(toggle=false){
 if(!reading||!$('#savearticle'))return;
 const doc=$('#frame').contentDocument;
 const path=doc&&articlePath(doc.location,reading);
 if(path==null)return;
 const list=load('articles',[]),i=list.findIndex(x=>x.id===reading&&x.path===path);
 let saved=i!==-1;
 if(toggle){
  if(saved)list.splice(i,1);
  else list.unshift({id:reading,path,title:doc.title||doc.querySelector('h1')?.innerText||path});
  save('articles',list);saved=!saved;
  savedPages();nav()
 }
 const btn=$('#savearticle');
 btn.classList.toggle('saved',saved);btn.disabled=false;
 btn.title=saved?'Remove saved article':'Save article to Favorites';btn.setAttribute('aria-label',btn.title)
}

function read(id,initial='',resume=null){
 if(by[id]?.type!=='read'||(initial!==''&&!validArticlePath(initial)))return toast('This article is unavailable. Try a title search.');
 $('#modal').close();reading=id;trail=[];previous='';
 let r=$('#reader');
 r.innerHTML='<div class="readhead">'+ic('back','left','Previous article')+btn('article',by[id].name,'read','soft')+'<span id="count"></span><div class="push"></div><button disabled class="icon bookmark" id="savearticle" data-act="savearticle" aria-label="Save article">'+icon('fav')+'</button>'+ic('matches','search','Find articles','','mobile')+btn('exit','Close','close')+'</div><div class="readbody"><div class="find"><label class="search">'+icon('search')+'<input type="search" id="term" maxlength="120" placeholder="Search '+esc(by[id].name)+'" aria-label="Search archive"></label><label class="full"><input type="checkbox" id="full"> Search full text</label><div id="matches"></div></div><iframe id="frame" title="Offline reader" sandbox="allow-same-origin"></iframe></div>';
 r.showModal();$('#term').oninput=()=>{clearTimeout(searchTimer);searchTimer=setTimeout(searchBook,320)};
 $('#term').onkeydown=e=>{if(e.key==='Enter'){clearTimeout(searchTimer);searchBook()}};
 $('#full').onchange=searchBook;
 $('#frame').onload=()=>{
  try{
   const w=$('#frame').contentWindow;$('#frame').classList.remove('pending');$('#frame').title='Offline reader';
   $('#savearticle').disabled=true;
   if(articlePath(w.location,reading)===null)return;
   restrictArticleLinks(w.document,reading);
   const path=w.location.pathname;
   if(previous&&previous!==path)trail.push(previous);
   previous=path;articleStatus();
   trackReading(reading,w,resume);resume=null;
   w.document.addEventListener('keydown',e=>{if(e.key==='Escape')r.close()});
  }catch{}
 };
 openEntry(initial);searchBook()
}
// Discard at dismissal. A queued close event can arrive during a newer review.
function discardStoreReview(){
 if(pendingDownload?.fields.storeOnly)pendingDownload=null
}
$('#modal').addEventListener('cancel',discardStoreReview);
$('#reader').onclose=()=>{finishReading();++request;clearTimeout(searchTimer);$('#reader').innerHTML='';reading=''};
document.addEventListener('click',async e=>{
 const b=e.target.closest('[data-act]');if(!b)return;
 const a=b.dataset.act,id=b.dataset.id||'',ids=id.split(',');
 try{
  if(a.startsWith('release-')){await releaseAction(a.slice(8),b);return}
  if(a.startsWith('store-')){await storeAction(a.slice(6),id,b);return}
  if(a.startsWith('gh-')){await githubAction(a.slice(3),id,b);return}
  if(a.startsWith('loc-')){await locationAction(a.slice(4),id,b);return}
  if(a.startsWith('find-')){await findAction(a.slice(5),id,b);return}
  if(a.startsWith('security-')){await securityAction(a,Number(id),b);return}
  if(a.startsWith('mf-')){await modelAction(a.slice(3),id,b);return}
  if(a.startsWith('newer-')){await newerAction(a.slice(6),id,b);return}
  if(a.startsWith('dl-')){await downloadAction(a.slice(3),id,b);return}
  // A review uses a fresh inventory even when another app changed a file
  // between polls. The engine repeats its own checks at job start.
  if(['review','retryReport','reviewOthers','original','verify','verifyAll','verifySet','resumeJob','verifyDrive','smartDrive'].includes(a)){
    await refresh();
    if(a==='verifyDrive'||a==='smartDrive')archiveReport=await data('/api/audit')
  }
  switch(a){
   case 'inbox':showInbox();break;
   case 'alertOptions':alertOptions();break;
   case 'snooze':await snoozeAlerts(Number(id));break;
   case 'readNotices':readNotices();showInbox();break;
   case 'noticeLink':await openNotice(Number(id));break;
   case 'facet':
    library.facet=id;workspaceBar();feature();results();
    $('#workspace [aria-pressed=true]')?.focus({preventScroll:true});break;
   case 'shelfReview':await shelfReview(id);break;
   case 'additionStar':toggleAddition(id);break;
   case 'refreshShelf':await refreshShelf();break;
   case 'downloadTab':deck.tab=id;navigate('down');break;
   case 'editCover':showCoverEditor(id);break;
   case 'extraList':extraList();break;
   case 'recentHub':case 'recentOpen':case 'recentPause':case 'recentClear':case 'recentConfirm':case 'recentDismiss':
    await recentAction(a,id);break;
   case 'libraryHub':case 'newGroup':case 'editGroup':case 'saveGroup':case 'openGroup':case 'removeGroup':case 'saveView':case 'storeView':case 'openView':case 'removeView':case 'addToGroup':case 'assignGroup':case 'clearScope':
    await libraryAction(a,id,b);break;
   case 'estimateTime':estimateDialog(id);break;
   case 'scanRecovery':case 'exportRecovery':case 'checkRepair':case 'verifyRepairNow':case 'localReview':case 'restoreNow':await recoveryAction(a,id,b);break;
   case 'inventoryFiles':case 'openReport':case 'saveReport':case 'retryReport':case 'speedDialog':case 'runSpeed':await monitorAction(a,id,b);break;
   case 'tuning':case 'useTuning':case 'saveTuning':await tuningAction(a,id,b);break;
   case 'verifySet':case 'repair':case 'network':case 'switch':case 'apply':case 'dailyLimit':case 'audit':case 'verifyDrive':case 'smartDrive':case 'driveInfo':case 'original':case 'export':case 'extraRun':case 'extraStart':case 'reveal':case 'sortQueue':case 'fullQueue':case 'resumeJob':case 'resumeScan':case 'retryLoad':case 'health':case 'openHub':
    await commandUI(a,id,b);break;
   case 'firstInQueue':case 'schedule':case 'armPlan':case 'scheduleInfo':case 'dropPlan':case 'jobLog':case 'pastJob':case 'mergeJob':case 'exportPrefs':case 'importPrefs':case 'mergePrefs':await plannerAction(a,id,b);break;
   case 'backupSet':case 'pickVisible':case 'pickNone':case 'backupRefresh':case 'restoreSelection':case 'backupExport':case 'backupReview':case 'beginBackup':await backupAction(a,id,b);break;
   case 'matchModels':await openModelCheck();break;
   case 'publisherView':case 'compareOne':case 'generations':case 'reviewPublishers':case 'checkPublishers':case 'publisherListings':case 'sourceTab':case 'setProvider':case 'openSource':case 'hideSource':case 'resetHidden':case 'followSource':case 'reviewChecks':case 'showSources':case 'runChecks':case 'stopChecks':case 'inspectSource':case 'reviewQueue':case 'compareRelease':case 'confirmQueueRelease':await discoveryAction(a,id,b);break;
   case 'readerCheck':case 'readerReport':case 'readerSample':await readerAction(a);break;
   case 'jumpIndex':case 'changeSearch':case 'reviewEmbed':case 'openMeaning':case 'indexReview':case 'confirmIndex':case 'pauseIndex':case 'clearReview':case 'reloadIndex':await semanticAction(a,id,b);break;
   case 'showPair':case 'leavePair':case 'chooseBooks':case 'haltSearch':case 'toggleSource':case 'viewSource':case 'reviewAsk':case 'askOnce':case 'saveNotes':await studyAction(a,id);break;
   case 'reviewLaunch':case 'approveLaunch':case 'stopVaultModel':case 'managedAsk':case 'sampleReview':case 'runSample':case 'forgetSamples':await launchAction(a,id,b);break;
   case 'readHardware':case 'focusPool':case 'fitScope':case 'useBudget':case 'listLocal':case 'chooseLocal':case 'clearLocal':await localAction(a,id,b);break;
   case 'editComputer':case 'removeComputer':case 'confirmRemove':case 'saveComputer':await computerAction(a,id,b);break;
   case 'menu':document.body.classList.toggle('menu');break;
   case 'theme':save('light',document.body.classList.toggle('light'));break;
   case 'browseCatalog':navigate('home',true,{filter:'all'});break;
   case 'viewDownload':viewDownload(id);break;
   case 'page':case 'goto':$('#modal').close();if(id==='down')deck.tab='queue';navigate(id);break;
   case 'grid':case 'list':case 'compact':view=a;save('view',view);toolbar();$('#toolbar .switch .on')?.focus({preventScroll:true});break;
   case 'close':discardStoreReview();$('#modal').close();break;
   case 'slide':case 'prev':case 'next':slide=a==='slide'?Number(id):(slide+(a==='prev'?2:1))%3;feature();break;
   case 'fav':
    if(favorites.has(id))favorites.delete(id);else favorites.add(id);
    save('saved',[...favorites]);nav();
    const cached=cardPool.get(id);if(cached&&cached.node.isConnected)cached.saved=favorites.has(id);
    $$('button.bookmark').filter(el=>el.dataset.id===id).forEach(el=>el.outerHTML=bookmark(id));if(page==='fav')results();break;
   case 'detail':detail(id);break;
   case 'copy':await navigator.clipboard.writeText(joinPath(state.root,localPath(by[ids[0]].files[Number(ids[1])].path)));b.textContent='Copied';break;
   case 'pick':{
    const all=ids.every(k=>picked.has(k));ids.forEach(k=>all?picked.delete(k):picked.add(k));save('pick',[...picked]);nav();
    if($('#modal').open)detail(id);
    if(page==='down'){if(!all&&!$('#modal').open)deck.tab='queue';downloads()}else toast(all?'Removed from saved queue':'Saved in Downloads. Nothing started.');if(finderTerm())drawFinder();break
   }
   case 'review':confirmQueue(ids);break;
   case 'verifyAll':confirmQueue(items.filter(x=>ready(x.id)).map(x=>x.id),true);break;
   case 'verify':confirmQueue(ids,true);break;
   case 'start':b.disabled=true;await reviewDownload([...review]);break;
   case 'checkFilter':filterAdditions(b,id);break;
   case 'checkExtra':confirmExtraCheck(id);break;
   case 'verifyExtra':await verifyExtra(id,b);break;
   case 'inspectLocal':await reviewDownload(ids,null,true);break;
   case 'inspectOriginal':{
    const row=archiveReport.files[Number(id)];
    const result=await call('fileEvidence',{ids:[row.id]});
    const which=result.files.findIndex(f=>f.asset.path===row.path);
    if(which<0)throw Error('Reopen this file in the inventory.');
    pendingDownload=null;
    showInspection(result,which);break
   }
   case 'reviewPin':reviewPin(Number(id));break;
   case 'confirmPin':await confirmPin(Number(id),b);break;
   case 'reviewOthers':await reviewOthers(id);break;
   case 'approveTransfer':await approveTransfer(b);break;
   case 'verifySigner':await verifyLocalSigner(b,id);break;
   case 'privacyGuide':privacyGuide();break;
   case 'componentReport':await componentReport();break;
   case 'approveListing':await approveListing(b);break;
   case 'check':case 'smartStart':
    b.disabled=true;await post(a==='smartStart'?'verifySmart':'verify',review);
    $('#modal').close();navigate('down');await refresh();break;
   case 'folder':await post('folder',ids);break;
   case 'pause':await post('pause');toast('Pausing after the current read…');break;
   case 'read':read(id);break;
   case 'savearticle':articleStatus(true);break;
   case 'reopen':{const x=savedList()[Number(id)];if(x){if(ready(x.id))read(x.id,x.path);else detail(x.id)}break}
   case 'forget':{const x=savedList()[Number(id)];save('articles',load('articles',[]).filter(y=>x.id!==y.id||x.path!==y.path));savedPages();nav();break}
   case 'exit':$('#reader').close();break;
   case 'article':openEntry(id);break;
   case 'matches':$('#reader').classList.toggle('showmatches');$('#term').focus();break;
   case 'back':if(trail.length){previous='';$('#frame').src=trail.pop()}else openEntry('');break;
   case 'help':help();break;
   case 'supportVault':case 'vaultFeedback':case 'reportProblem':$('#modal').close();document.body.classList.remove('menu');openCommunity(a==='supportVault'?'support':a==='reportProblem'?'bug':'choose');break;
   case 'replayTour':$('#modal').close();openTour(false);break;
   case 'quit':
      if(catalog.desktop)await post('quit');
      else browserSession.open();
      break
  }
 }catch(err){
  b.disabled=false;
  if($('#modal').open){let t=$('#modal .problem');if(!t){t=document.createElement('p');t.className='notice error problem';$('#modal').append(t)}t.textContent=err.message;t.scrollIntoView()}
  else toast(err.message)
 }
});
document.addEventListener('keydown',e=>{
 if(browserSession.ended||$('#sessionStop')?.open)return;
 if($('#modal').open||$('#reader').open||$('#tour')?.open||$('#community')?.open)return;
 if((e.ctrlKey||e.metaKey)&&e.key.toLowerCase()==='k'||e.key==='/'&&e.target.tagName!=='INPUT'){
  e.preventDefault();if(page!=='store'&&page!=='down'&&(page!=='home'||library.facet!=='all'||library.group>=0||filter!=='all'))navigate('home');
  const box=page==='store'&&$('#storeSearch')||$('#query');box.focus();box.select()
 }
 if(e.key==='Escape'){
  document.body.classList.remove('menu');
  const menu=$('.viewMenu[open]');if(menu){menu.open=false;menu.firstElementChild.focus()}
 }
});
// Full status owns identity, inventory, free space and durable queue state.
// Lightweight polls update counters between reconciliations. Skip them when
// a legacy writer is active because its progress comes from file metadata.
let inventoryAt=-Infinity,refreshChain=Promise.resolve();
function sameWork(a,b){
 return a.active===b.active&&a.seq===b.seq&&a.file===b.file&&a.index===b.index&&a.current===b.current&&a.phase===b.phase
}
function shouldInspect(previous,age){
 return !previous||age>=15000||(!previous.job.active&&previous.summary.blocked)
}
function mergeProgress(previous,pulse){
 const j=pulse.job;
 if(!sameWork(previous.job,j))return null;
 const merged={...previous,...pulse};
 // Advance only a known active original partial. A verification cursor
 // can rewind and must never be confused with bytes saved to disk.
 if(j.active&&!j.verify&&!j.backup&&!j.recovery&&j.phase==='Downloading'&&by[j.current]){
   if(previous.activeSaved==null)return null;
   const record=previous.stats[j.current];
   if(!record||record.state!=='partial'||j.checked<previous.activeSaved||j.checked>j.limit)return null;
   const delta=j.checked-previous.activeSaved;
   merged.activeSaved=j.checked;
   merged.summary={...previous.summary,saved:previous.summary.saved+delta};
   merged.stats={...previous.stats,[j.current]:{...record,n:record.n+delta,speed:j.speed}};
 }
 return merged
}
function refresh(full=true){
 const run=()=>updateStatus(full);
 // Serialize explicit refreshes behind polls, so a late reply can't replace
 // the result of a pause, job start or change of settings.
 const result=refreshChain.then(run,run);
 refreshChain=result.catch(()=>{});
 return result
}
async function updateStatus(full){
 if(browserSession.ended)return;
 let d;
 if(!full&&!shouldInspect(state,performance.now()-inventoryAt)){
    d=mergeProgress(state,await data('/api/progress'))
 }
 const reconciled=!d;
 if(reconciled){d=await data('/api/status');inventoryAt=performance.now()}
 if(!$('#offline').hidden){
   if(catalog.desktop){location.reload();return}
   $('#offline').hidden=true
 }
 refreshAlertClock();
 if(state.job.active&&!d.job.active&&d.job.seq===state.job.seq&&d.job.message&&allowJobAlert(d.job)){
    if(!d.job.error)toast(d.job.message);
    if(document.hidden){
      const normal=document.title;
      document.title=(d.job.error?'Needs attention':d.last?.state==='paused'?'Paused':'Finished')+' · OffNet Vault';
      document.addEventListener('visibilitychange',()=>{document.title=normal},{once:true})
    }
 }
 const shelfChanged=d.job.active!==state.job.active||d.last?.seq!==state.last?.seq||d.last?.state!==state.last?.state||d.job.current!==state.job.current;
 const sessionChanged=JSON.stringify(state.launcher)!==JSON.stringify(d.launcher);
 state=d;
 if(sessionChanged&&page==='localAI')mountLauncher();
 if(sessionChanged&&page==='study'&&meaning.on)refreshMeaning();
 const sig=JSON.stringify([Object.values(d.stats).map(s=>s.state+Number(s.busy)+Number(s.verified)),d.job.active,d.job.current,d.last?.seq,d.last?.state,d.mode,d.performance,d.cap,d.summary.blocked,d.planner.plan]);
 transfer();policy();
 if(shelfChanged&&page!=='down')refreshShelf();
 if(sig!==last){last=sig;nav();if(finderTerm())drawFinder();if(page==='down')downloads();else if(page==='releases'&&$('#relMode'))$('#relMode').textContent=releaseNetwork();else if(!$('#panel').hidden)panel();else{feature();results()}}
 else if(page==='store'&&reconciled){if(!storeView.info&&$('[data-act="store-retry"]'))panel();else updateStoreSpace()}
 else if(page==='dashboard'&&d.job.active)$('#panel').innerHTML=dashboard();
 else if(page==='down'){
    if((reconciled||$('#reportBody'))&&(d.job.active||d.last?.state==='running'))refreshReport();
    if(d.job.active||legacy())renderDeck();
    const live=$('#downloads .planLive');
    if(live&&d.planner.plan)live.innerHTML=livePlanDetails(d.planner.plan);
    if(reconciled&&!d.job.active&&!legacy()&&d.job.message==='')nav()
 }
}
async function poll(){
 if(browserSession.ended)return;
 try{await refresh(false)}catch(e){if(page==='store')storeOffline(e);else $('#offline').hidden=false}
 setTimeout(poll,document.hidden?7000:state.job.active?1300:2200)
}
async function init(){
 $('#reportBtn').innerHTML=icon('feedback',16)+'Report a problem';$('#supportBtn').innerHTML=icon('heart',16)+'Donate';
 $('#menu').innerHTML=icon('menu');$('#mode').innerHTML=icon('sun');$('#helpBtn').innerHTML=icon('help',20);
 $('#search').innerHTML=icon('search')+'<input aria-label="Search library" type="search" id="query" autocomplete="off" spellcheck="false" disabled placeholder="Search your library…"><kbd>Ctrl K</kbd>'+btn('find-online','Search online','cloud','soft');
 $('#search button').disabled=true;
 deckEvents();
 for(const event of ['online','offline'])window.addEventListener(event,()=>{
   if(!state)return;
   if(page==='down')renderDeck();
   if(page==='store')updateStoreSpace()
 });
 $('#query').oninput=findInput;
 $('#query').onkeydown=e=>{
    if(e.key==='Escape'){e.preventDefault();$('#query').value='';findInput()}
    if(e.key==='Enter'&&!e.isComposing&&finderTerm()){
       e.preventDefault();finder.scope=false;drawFinder();$('#finder [data-act="find-open"]')?.focus()
    }
 };
 [catalog,state]=await Promise.all([data('/api/catalog'),data('/api/status')]);
 if(!catalog.desktop)browserSession.mount({
   label:state.temporary?'Temporary reader':state.preview?'Browser preview':'Browser session',
   temporary:state.temporary,
   quit:()=>post('quit'),status:vaultCloseStatus,
   busy:()=>state.job.active?'Pause the active job in Downloads first.':
     state.diagnosing?'Wait for the current check to finish.':
     state.launcher?.active?'Stop the local model first.':''
 });
 // Saved filter queries and group names stay in this settings database.
 for(const [key,value] of Object.entries(catalog.ui))if(key!=='notificationSettings'&&key!=='libraryViews'&&key!=='libraryRecent'&&key!=='firstTour')cacheSetting(key,value);
 favorites=new Set(catalog.ui.saved||load('saved',[]));picked=new Set(catalog.ui.pick||load('pick',[]));view=catalog.ui.view||load('view','grid');if(!['grid','list','compact'].includes(view))view='grid';document.body.classList.toggle('light',catalog.ui.light??load('light',false));
 if(state.temporary){
    $('#panel').insertAdjacentHTML('beforebegin','<p class="section">Temporary Vault settings · Use Save sources to keep notes. Your browser may remember site data.</p>')
 }
 document.title='OffNet Vault '+catalog.version+(state.preview?' · Preview':'');
 // The original recovery catalog is immutable. Project neutral device
 // guidance into this view without changing archive records or downloads.
 const first=catalog.groups.find(group=>group.id==='first');
 if(first)first.note='Optional Windows tools and models.'+(onLinux?' The tools don’t run on Linux.':'')+' Includes Vulkan and CPU builds, Qwen3.8 27B, Qwen3.5 9B and a 4B alternative.';
 const guidance={
    'llama-win':'Keep the two ZIPs separate. Use the CPU build or Vulkan with compatible graphics drivers. Release b13368.',
    q38:'Check your memory budget in Computers before running this model. Include the projector to inspect screenshots.',
    q8b:'Text chat and lookups on a modest desktop.',
    oss120:'Large text reasoning model. Works best on a PC with a lot of memory, for example 128 GB. Leave space for the system and context.',
    python:'Full installer for Windows x64. AI libraries may require another Python version.',
    qwen4:'Keep the three numbered parts together and open part 1. Use an SSD and a recent llama.cpp build with qwen4_moe support. It reads some weights from disk as needed.'
 };
 items=catalog.items.map(x=>Object.hasOwn(guidance,x.id)?{...x,note:guidance[x.id]}:x);
 by=Object.fromEntries(items.map(x=>[x.id,x]));
 inbox.read=new Set(Array.isArray(catalog.ui.notificationRead)?catalog.ui.notificationRead:[]);
 initLibrary();refreshAlertClock();
 shelfData.saved=new Set(Array.isArray(catalog.ui.additionStars)?catalog.ui.additionStars:[]);
 for(const x of items)searchText.set(x.id,[modelSearch(x),x.name,x.role,x.group,x.note,x.id,...x.files.map(f=>f.path)].join(' ').toLowerCase());
 $('#query').disabled=false;$('#search button').disabled=false;
 inventoryAt=performance.now();
 document.addEventListener('visibilitychange',()=>{if(!document.hidden)refresh().catch(()=>$('#offline').hidden=false)});
 picked=new Set(selection([...picked]));
 const restore=catalog.independent&&location.hash==='#restore';
 if(restore)history.replaceState(null,'','/');
 const start=state.preview||state.temporary?'home':catalog.ui.startPage;
 if(restore)navigate('restore');
 else if(start==='everything')navigate('home',true,{filter:'all'});
 else navigate(['store','ai','backup'].includes(start)?start:'home');
 last=JSON.stringify([Object.values(state.stats).map(s=>s.state+Number(s.busy)+Number(s.verified)),state.job.active,state.job.current,state.last?.seq,state.last?.state,state.mode,state.performance,state.cap,state.summary.blocked,state.planner.plan]);
 setTimeout(poll,2100);
 if(!restore&&tourEligible())openTour(true)
}
init().catch(err=>$('#shelf').textContent='Unable to load the library. '+err.message).finally(()=>document.body.classList.add('ready'))
