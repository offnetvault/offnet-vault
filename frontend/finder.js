'use strict';
// Search the current catalog, the saved queue and cached metadata. Only the
// separately approved lookup sends text outside the local application.
const finder={tab:'all',category:'all',scope:false,limit:12,cache:null,loading:false,failed:false,remote:null,review:null,rows:[],last:''};
const finderSources={
 models:['AI models','Hugging Face','ai','Search model names. Review a repository to see its files.'],
 github:['GitHub','GitHub','software','Find public repositories, including older projects.'],
 books:['Books','Open Library','read','Find titles, authors and publication years. Book listings only.'],
 software:['Software','GitHub','folder','Find software projects on GitHub. Review release files separately.']
};
const finderTerm=()=>$('#query').value.trim();
const findNorm=v=>String(v??'').normalize('NFKD').toLowerCase().replace(/\p{M}/gu,'').replace(/[^\p{L}\p{N}+#]+/gu,' ').trim();
function findMatch(text,term){
 const key=findNorm(term),full=findNorm(text);
 if(!key)return !term.trim()||text.toLowerCase().includes(term.toLowerCase());
 return key.split(' ').every(t=>full.includes(t))||full.replaceAll(' ','').includes(key.replaceAll(' ',''))
}
function findRepo(text){
 if(/^https:\/\/github\.com\//i.test(text)){
    const link=githubMatch(text);
    return link?{source:'github',term:link.repo}:null
 }
 const m=/^https:\/\/(github\.com|huggingface\.co)\/([\w+-][\w.+-]*\/[\w+-][\w.+-]*)(?:[/?#]|$)/i.exec(text);
 if(!m)return null;
 return {source:m[1].toLowerCase()==='github.com'?'github':'models',term:m[2].replace(/\.git$/i,'')}
}
function findProvider(){
 if(finder.tab==='web'&&finder.remote)return finder.remote.source;
 if(finder.category!=='all')return finder.category;
 const area=page==='home'?library.facet:page==='store'?storeView.tab:page;
 return area==='github'?'github':area==='read'||area==='wiki'?'books':area==='software'?'software':'models'
}
function findReset(){
 Object.assign(finder,{tab:'all',category:'all',scope:false,limit:12,remote:null,review:null,rows:[],last:''});
 $('#finder').hidden=true;$('#finder').replaceChildren();
 document.body.classList.remove('findOpen')
}
function findInput(){
 findReset();
 if(page==='store'){drawStoreItems();return}
 if(page==='down')renderDeck();
 else if(!$('#browse').hidden){feature();results();return}
 drawFinder()
}
async function findSaved(){
 if(finder.cache||finder.loading||finder.failed)return;
 finder.loading=true;
 try{
    const v=await data('/api/discover');
    const cache=new Map();
    for(const snapshot of [...(v.searches||[]),...(v.reviews||[])]){
       if(!['models','github'].includes(snapshot.kind))continue;
       for(const rec of snapshot.items||[snapshot]){
          if(!rec.repo)continue;
          const key=topicKey(snapshot.kind,rec.repo);
          if(!cache.has(key)&&!savedSource(key,'ignore'))cache.set(key,{key,name:rec.repo,desc:nameOfSource(snapshot.kind)+' · '+stampText(snapshot.at),cat:snapshot.kind,tab:'cached',label:'Saved listing'})
       }
    }
    finder.cache=[...cache.values()]
 }catch{finder.failed=true}
 finally{finder.loading=false;drawFinder()}
}
function findLocal(term){
 const queue=new Map(shelfQueueRows().map(r=>[r.id,r]));
 const records=[],known=new Map();
 function index(x,extra){
   const r=queue.get(x.id),s=extra?null:stat(x.id),present=extra?r?.done:ready(x.id);
   if(extra&&(!r||r.tab==='removed'))return;
   const refs=[...new Map(x.files.map(f=>sourceRef(f.url)).filter(Boolean).map(o=>[o.key,o])).values()];
   const model=extra?x.role==='Models':isModel(x);
   const cat=model?'models':x.type==='read'?'books':extra||refs.some(o=>o.kind==='github')?'github':'software';
   const info=extra?additionInfo(x):null;
   const name=extra?info.provider==='github'?info.repo:info.title+(info.variant?' · '+info.variant:''):x.name;
   const githubVersion=refs.find(v=>v.kind==='github')?.tag;
   const note=(extra?info.owner+' · '+info.kind:x.type==='weights'?'Original weights':x.role)+(githubVersion?' · '+githubVersion:'');
   const queued=!present&&(r||picked.has(x.id)||s?.state==='partial'||s?.busy||state.job.active&&state.job.ids?.includes(x.id));
   const tab=present?'disk':queued?'queue':'catalog';
   const warning=r?.c.level==='warning'||s?.state==='conflict'||r?.tab==='attention';
   const label=warning?'Needs attention':present?'On disk':r?.inJob?'In progress':r?.tab==='later'?'Later':r?.tab==='paused'?'Paused':r?.c.status==='partial'||s?.state==='partial'?'Partial':queued?'Queued':'In catalog';
   const row={id:x.id,extra,cat,name,desc:note+' · '+size(x.bytes),label,tab,warning,refs,
      github:refs.some(v=>v.kind==='github')||cat==='github',software:extra?!model:x.type==='software'};
   for(const ref of refs){
       const key=ref.key.toLowerCase(),other=known.get(key);
       if(!other||tab==='disk'||other.tab==='catalog')known.set(key,row)
   }
   const text=[name,note,extra?x.name:searchText.get(x.id),...refs.map(v=>v.repo),...x.files.map(f=>f.path.split('/').pop())].join(' ');
   if(findMatch(text,term))records.push(row)
 }
 items.forEach(x=>index(x,false));
 shelfData.entries.forEach(({item})=>index(item,true));
 for(const m of finder.cache||[])if(!known.has(m.key.toLowerCase())&&findMatch(m.name,term))records.push(m);
 const normalized=findNorm(term);
 const rank=r=>(findNorm(r.name).startsWith(normalized)?0:findMatch(r.name,term)?10:20)+['disk','queue','catalog','cached'].indexOf(r.tab);
 records.sort((a,b)=>rank(a)-rank(b)||a.name.localeCompare(b.name));
 return {records,known}
}
function findRemote(rows,source,known){
 const cat=source==='software'?'github':source;
 return rows.map(x=>{
    const key=cat==='books'?'':topicKey(cat,x.name);
    const match=key&&known.get(key.toLowerCase());
    const desc=[x.text,x.year,x.license,Number.isSafeInteger(x.count)?x.count.toLocaleString()+(cat==='models'?' downloads':' stars'):''].filter(Boolean).join(' · ');
    return {cat,key,name:x.name,book:x.book,desc:desc||finderSources[source][1],match,
      label:x.archived?'Archived':x.gated?'Access limited':match?'Same source':x.book?'Book listing':'Online listing',tab:'web'}
 })
}
function findRow(r,i){
 const ico=finderSources[r.cat][2];
 return '<article class="findRow"><span class="findIcon '+r.cat+'">'+icon(ico,20)+'</span><div class="findName"><b>'+esc(r.name)+'</b><small>'+esc(r.desc)+'</small>'+
   (r.match?'<button data-act="find-related" data-id="'+i+'">'+icon('folder',14)+esc(r.match.label+' · '+r.match.name)+'</button>':'')+
   '</div><span class="findState '+(r.warning?'watch':r.tab)+'">'+esc(r.label)+'</span>'+
   btn('find-open',r.book?'Details':r.key?'Review':'View','right','soft',String(i),'View '+r.name)+'</article>'
}
function drawFinder(){
 if(page==='store'){drawStoreItems();return}
 const host=$('#finder'),term=finderTerm();
 if(!term||!state||!items){if(!host.hidden)findReset();return}
 if(finder.last!==term){
    finder.last=term;finder.limit=12;finder.remote=null;finder.tab='all';
    finder.scope=page==='down';
    if(page==='github'||page==='models')finder.category=page;
    const repo=findRepo(term);if(repo)finder.category=repo.source;
 }
 findSaved();
 const repo=findRepo(term);
 const {records,known}=findLocal(repo?.term||term);
 const inView=!$('#browse').hidden;
 const scope=inView||page==='down';
 const visible=new Set(inView?library.shown:[]);
 const elsewhere=records.filter(r=>r.id&&!visible.has(r.id)&&r.tab!=='queue').length;
 const filter=finder.category;
 const local=records.filter(r=>filter==='all'||r.cat===filter||filter==='github'&&r.github||filter==='software'&&r.software);
 const online=finder.remote?.term===term?finder.remote:null;
 const web=finder.tab==='web'&&online;
 const list=web?findRemote(online.items,online.source,known):local.filter(r=>finder.tab==='all'||r.tab===finder.tab);
 const title=web?finderSources[online.source][1]+' results':list.length?'Search results':finder.loading||!shelfData.loaded&&!shelfData.error?'Looking in your Vault…':'No matches '+(local.length?'in this group':records.length?'in this category':'in this Vault');
 const caption=web?(online.source==='books'?'Book metadata only. Check availability separately.':'A matching repository may contain other versions. Review files and checksums before downloading.'):
   'Local search · '+(shelfData.error?'Additions unavailable. ':!shelfData.loaded?'Loading additions… ':finder.failed?'Saved listings unavailable. ':finder.loading?'Checking saved listings… ':'')+
   (inView&&elsewhere?elsewhere+' outside the current view or filters. ':'')+(online?'Showing local matches.':'Nothing sent online.');
 const chips=[['all','All'],['disk','On disk'],['queue','Downloads'],['catalog','Catalog'],['cached','Saved listings']];
 if(online)chips.push(['web','Online results']);
 finder.rows=list;
 const compact=scope&&finder.scope;
 host.hidden=false;
 document.body.classList.toggle('findOpen',!compact);
 const body=compact?'<div class="findTop"><span>'+icon('search',17)+' Search within '+esc(page==='down'?'Downloads':'this view')+'</span>'+
   btn('find-scope','All Vault results · '+records.length,'right','soft')+'</div>':
 '<div class="findTop"><div><div class="label">'+(web?'Online · approved search':'Search across Vault')+'</div><h2>'+esc(title)+' <small>'+list.length+'</small></h2></div>'+
 '<div class="actions">'+(!web&&page!=='down'?pickShortcut(term):'')+(scope?btn('find-scope',page==='down'?'Filter downloads':'Current view · '+visible.size,page==='down'?'down':'home','soft'):'')+ic('find-clear','close','Clear search')+'</div></div>'+
 '<p role="status">'+esc(caption)+'</p>'+
 '<div class="findBar"><div role="group" aria-label="Search results">'+chips.map(([id,text])=>{
   const n=id==='all'?local.length:id==='web'?online.items.length:local.filter(r=>r.tab===id).length;
   return '<button data-act="find-tab" data-id="'+id+'" aria-pressed="'+(id===finder.tab)+'">'+text+' <small>'+n+'</small></button>'
 }).join('')+'</div>'+
 (!web?'<select id="findCategory" aria-label="Search category"><option value="all">Everything</option>'+Object.entries(finderSources).map(([key,v])=>'<option value="'+key+'"'+(filter===key?' selected':'')+'>'+v[0]+'</option>').join('')+'</select>':'')+'</div>'+
 '<div class="findCall"><div>'+icon('cloud')+'<span><b>'+esc(term)+'</b><small>'+(state.preview||state.temporary?'Local profile · Online search unavailable':state.mode==='online'?'Review provider and query first':esc(labelMode(state.mode))+' · Review network options')+'</small></span></div>'+
 ((repo?.source==='github'||page==='github'&&githubMatch(term))?btn('gh-paste','Preview link','software','soft'):'')+btn('find-online','Search online','search','primary')+'</div>'+
 (list.length?list.slice(0,finder.limit).map(findRow).join('')+(list.length>finder.limit?btn('find-more','Show more · '+(list.length-finder.limit),'plus','soft findMore'):''):
 '<div class="findEmpty">'+icon('search',25)+'<b>'+esc(web?'The provider returned no matches.':records.length?'Other results are available.':'Try another title, model family or repository.')+'</b>'+
 (web||records.length?btn('find-all','Show all local results','home','soft'):'<small>Search online to check a provider. Your library stays unchanged.</small>')+'</div>');
 if(host._body!==body||!host.childElementCount){host.innerHTML=body;host._body=body}
 const cat=$('#findCategory');
 if(cat)cat.onchange=()=>{finder.category=cat.value;finder.tab='all';finder.limit=12;drawFinder();$('#findCategory')?.focus({preventScroll:true})}
}

function lookupPicker(source=findProvider(),term=finderTerm()){
 finder.review=null;
 const can=canDiscover()&&!state.temporary;
 const selected=Object.hasOwn(finderSources,source)?source:'models';
 show('<div class="inside review findPicker"><div class="label">Search online</div><h2>Where should Vault look?</h2>'+
 '<p>Only the selected provider receives your search after approval.</p>'+
 '<div class="findChoices">'+Object.entries(finderSources).map(([key,[title,provider,glyph]])=>
   '<button data-act="find-source" data-id="'+key+'" aria-pressed="'+(key===selected)+'">'+icon(glyph)+'<span><b>'+title+'</b><small>'+provider+'</small></span></button>').join('')+'</div>'+
 '<label>Search words<input id="findTerm" type="search" maxlength="120" autocomplete="off" spellcheck="false" placeholder="Enter keywords or a repository URL" value="'+esc(term)+'"></label>'+
 '<p>'+esc(finderSources[selected][3])+'</p>'+
 (can?'':'<div class="notice">'+(state.preview||state.temporary?'Use the regular app to search online.':esc(labelMode(state.mode))+' mode keeps this search local. To look online, choose Online in Network settings, then search again.')+'</div>')+
 '<div class="actions spaced">'+(can?btn('find-review','Review search','right','primary',selected):state.preview||state.temporary?'':btn('network','Network settings','cloud','primary'))+btn('close','Cancel')+'</div></div>');
 const field=$('#findTerm');field.focus();field.setSelectionRange(field.value.length,field.value.length);
 field.onkeydown=e=>{if(e.key==='Enter'){e.preventDefault();$('#modal [data-act="find-review"]')?.click()}}
}
function showLookupReview(source,review){
 const [topic,provider]=finderSources[source];
 finder.review={source,term:review.term,token:review.token};
 show('<div class="inside review findPicker"><div class="label">One online search</div><h2>Search '+provider+'?</h2>'+
 '<div class="findCall"><div>'+icon('search')+'<span><b>'+esc(review.term)+'</b><small>'+topic+' · '+provider+'</small></span></div></div>'+
 '<p>'+provider+' will see your search and IP address. One request for up to 30 public listings, with a maximum response of '+size(review.limit)+'.</p>'+
 '<p>Vault keeps the results in memory. Searching adds nothing to Downloads and runs no files.</p>'+
 '<details><summary>Exact request</summary><div class="hash">'+esc(review.url)+'</div></details>'+
 '<div class="actions spaced">'+btn('find-go','Search '+provider,'search','primary')+btn('find-edit','Edit search')+btn('close','Cancel')+'</div></div>')
}
async function findAction(action,id,b){
 const row=finder.rows[Number(id)];
 if(action==='open'||action==='related'){
   const r=action==='related'?row?.match:row;
   if(!r)throw Error('Search again to reopen this item.');
   if(r.book){
     show('<div class="inside review"><div class="label">Open Library · Book listing</div><h2>'+esc(r.name)+'</h2><p>'+esc(r.desc)+'</p>'+
       trustRow('Work',r.book)+'<p>This listing includes publication details only. Search your saved books for this title or use the reader to look inside an archive.</p>'+
       '<div class="actions">'+btn('find-book','Find title in Vault','search','primary',id)+btn('close','Close')+'</div></div>');return
   }
   if(r.key){feed=await data('/api/discover');if(b.isConnected)await(r.key.startsWith('models:')?modelFiles(r.key.slice(7)):openSource(r.key));return}
   if(r.extra)await shelfReview(r.id);else detail(r.id);
   return
 }
 if(action==='online'){const repo=findRepo(finderTerm());if(repo)lookupPicker(repo.source,repo.term);else lookupPicker();return}
 if(action==='source'){lookupPicker(id,$('#findTerm').value);return}
 if(action==='review'){
    const term=$('#findTerm').value.trim(),repo=findRepo(term);
    if(repo){lookupPicker(repo.source,repo.term);return}
    if(!term){$('#findTerm').focus();throw Error('Enter a model, project or book name.')}
    if(!canDiscover()||state.temporary)throw Error('Online search is unavailable.');
    b.disabled=true;
    try{
       const v=await call('reviewLookup',{term,source:id});
       if(b.isConnected&&$('#modal').open&&term===$('#findTerm').value.trim())showLookupReview(id,v)
    }finally{b.disabled=false}
    return
 }
 if(action==='edit'){if(finder.review)lookupPicker(finder.review.source,finder.review.term);return}
 if(action==='go'){
    const request=finder.review;finder.review=null;
    if(!request||!canDiscover()||state.temporary)throw Error('Review the search again.');
    b.disabled=true;b.textContent='Searching…';
    const edit=$('#modal [data-act="find-edit"]');if(edit)edit.disabled=true;
    let result;
    try{result=await call('lookup',{...request,approved:true})}
    catch(error){
       if(b.isConnected&&$('#modal').open){
          lookupPicker(request.source,request.term);
          const note=document.createElement('p');note.className='notice error';
          note.textContent=error.message;$('#modal .findPicker').append(note)
       }
       return
    }
    if(!b.isConnected||!$('#modal').open||!canDiscover())return;
    $('#modal').close();
    // Download & Store only lists its own titles. Open a page that can show the answer.
    if(page==='store')navigate({models:'ai',books:'read'}[request.source]||'github');
    $('#query').value=request.term;findInput();
    finder.remote={...result,term:request.term};
    finder.scope=false;finder.tab='web';finder.limit=30;drawFinder();
    window.scrollTo(0,0);return
 }
 if(action==='book'&&row?.book){
   $('#modal').close();$('#query').value=row.name.slice(0,120);findInput();finder.category='books';finder.scope=false
 }
 if(action==='clear'){$('#query').value='';findInput();$('#query').focus();return}
 if(action==='tab'){finder.tab=id;finder.limit=12}
 if(action==='scope')finder.scope=!finder.scope;
 if(action==='all'){finder.tab='all';finder.category='all';finder.limit=12}
 if(action==='more')finder.limit+=24;
 drawFinder();
 if(action==='tab')$('#finder [aria-pressed="true"]')?.focus({preventScroll:true})
}
// An identical file is more specific than a match on the repository name.
// Show overlap without treating different variants as interchangeable.
function findDuplicate(option){
 const keys=option.files.map(f=>f.digest?.toLowerCase()+'|'+f.size);
 if(!keys.length)return '';
 const seen=new Set();
 for(const x of [...items,...shelfData.entries.map(r=>r.item)]){
    let c=shelfData.entries.find(r=>r.item.id===x.id)?.check;
    if(by[x.id]?(!stat(x.id)?.verified||!ready(x.id)):(!c||c.level==='warning'||c.status!=='verified'))continue;
    for(const f of x.files)if(f.method==='sha256')seen.add(f.digest.toLowerCase()+'|'+f.size)
 }
 const count=keys.filter(k=>seen.has(k)).length;
 return count===keys.length?'Same file checksums already verified in your Vault.':count?count+' of '+keys.length+' file checksums already verified in your Vault.':''
}
