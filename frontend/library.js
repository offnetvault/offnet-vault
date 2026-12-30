'use strict';
// Only curated catalog IDs get a family. Never infer a publisher from a title.
const coverIndex=new Map(coverFamilies.flatMap(([name,scene,ids],index)=>
 ids.split(' ').map(id=>[id,{index,name,scene}])));
const library={groups:[],views:[],facet:'all',purpose:'',family:'',group:-1,busy:false,shown:[]};
const isModel=x=>x.type==='ai'||x.type==='weights';
function modelLabel(x){
 if(!isModel(x))return null;
 const family=coverIndex.get(x.id);
 const original=x.type==='weights';
 const file=x.files.find(f=>!/(mmproj|projector)/i.test(f.path)&&
   (original?/\.safetensors$/i:/\.(gguf|safetensors|onnx|bin)$/i).test(f.path))?.path.split('/').pop()||'';
 const ext=file.split('.').pop().toLowerCase();
 const format=({gguf:'GGUF',safetensors:'Safetensors',onnx:'ONNX',bin:'BIN'})[ext]||'Unspecified';
 const quantization=file.match(/(?:UD-)?Q[2-8](?:_K(?:_[SML])?|_[01])|MXFP4|FP16/i)?.[0].toUpperCase();
 return {family:x.added?x.info.family:family?.name||'Other model',index:family?.index,format,original,quantization,
    parameters:x.name.match(/(?:^|[\s-])(\d+(?:\.\d+)?[BM])(?=\b|$)/i)?.[1]||'',
    tag:original?'Original':quantization||format}
}
// Built-in pictures. A title without one keeps its drawn cover, so the app
// works with any part of the set. The list comes from build.rs.
const pictureURL=(name,small)=>'/pictures/'+name+(small?'-small':'')+'.webp';
const hasPicture=name=>pictureFiles.includes(name)?name:'';
const familyPicture=name=>hasPicture('model-'+name.toLowerCase().replace(/[^a-z0-9]+/g,'-'));
const titlePictures=[
 ['model-qwen-coder','coder next srccode'],['model-bge','embed srcembed'],
 ['book-wikipedia','wiki'],['book-wiktionary','dictionary'],['book-wikivoyage','travel'],['book-gutenberg','books'],['book-stack-overflow','stack'],
 ['book-ifixit','repair-0 repair-1'],['book-workshop','practical-0 practical-2 practical-3'],['book-garden','practical-1 practical-4'],
 ['book-learning','education-0 education-1 education-2 education-3'],['book-computers','computers-0 computers-1 computers-2 computers-3 computers-4'],
 ['book-manuals','repair-2 devdocs-0 devdocs-1 devdocs-2 devdocs-3 devdocs-4 devdocs-7 zeal'],
 ['software-python','python uv devdocs-6'],['software-github','git devdocs-5'],['software-run-ai','llama-win whisper-win sd-win ollama kobold'],
 ['software-backup','restic rufus rescue'],['software-chips','ubuntu mac arm winarm']
];
const titlePicture=new Map(titlePictures.flatMap(([name,ids])=>ids.split(' ').map(id=>[id,name])));
function builtPicture(x){
 const own=hasPicture(titlePicture.get(x.id)||'');
 if(own)return own;
 const family=coverIndex.get(x.id);
 if(family)return familyPicture(family.name);
 if(x.added?x.type!=='ai':!isModel(x)){
    if(x.added)return hasPicture('software-github')||hasPicture('fallback-software');
    return x.type==='read'?hasPicture('fallback-book'):hasPicture('software-general')||hasPicture('fallback-software')
 }
 const name=(x.info?.title||x.name).toLowerCase();
 const known=/qwen.*coder/.test(name)?'qwen-coder':/embed|bge/.test(name)?'bge':
    name.match(/gpt-oss|qwen|gemma|granite|hermes|lfm|llama|glm|devstral|mistral|whisper|piper|kokoro|sdxl|z-image|flux|wan(?=[\s\d.-])/)?.[0];
 // An unknown model always gets the same one of the three spare covers.
 const spare=1+[...name].reduce((n,c)=>(n*31+c.codePointAt(0))%9973,7)%3;
 return known&&familyPicture(known)||hasPicture('fallback-model-'+spare)
}
function photo(name){
 return '<span class="familyScene photo" style="--small:url('+pictureURL(name,true)+');--large:url('+pictureURL(name)+')" aria-hidden="true"></span>'
}
// A family with its own picture is shown like any other picture, not dimmed like a drawing.
function sceneClass(i){return 'familyScene scene'+i+(familyPicture(coverFamilies[i][0])?' photo':'')}
function initLibrary(){
 // Cache one local background per family. An SVG <use> tree per card
 // would be rebuilt whenever sorting or filtering reattaches the card.
 const sheet=document.createElement('style');
 sheet.id='familySymbols';
 sheet.textContent=coverFamilies.map((row,i)=>{
   const image=illustration(i,row).replace('<symbol ','<svg xmlns="http://www.w3.org/2000/svg" ').replace('</symbol>','</svg>');
   const own=familyPicture(row[0]);
   return own?'.scene'+i+'{--small:url('+pictureURL(own,true)+');--large:url('+pictureURL(own)+')}':
    '.scene'+i+'{background-image:url("data:image/svg+xml,'+encodeURIComponent(image)+'")}'
 }).join('\n');
 document.head.appendChild(sheet);
 recentShelf=readRecent(catalog.ui.libraryRecent);
 Object.assign(library,readLibrary(catalog.ui.libraryViews))
}
function familyScene(x){
 const f=coverIndex.get(x.id)??(Number.isInteger(x.index)&&coverFamilies[x.index]?{index:x.index,name:coverFamilies[x.index][0]}:null);
 const pic=f?'<span class="'+sceneClass(f.index)+'" aria-hidden="true"></span>':
  '<span class="otherScene">'+icon('ai',44)+'</span>';
 return pic+'<span class="familyName">'+esc(f?.name||'Other model')+'</span>'
}
function coverArt(x){return savedArtwork(x)}
function cardLabel(x){
 const label=modelLabel(x);
 return '<div class="captionLine"><span class="eyebrow">'+esc(label?.original?label.format:x.role)+'</span>'+
    (label?'<span class="weightTag">'+esc(label.tag)+'</span>':'')+'</div>'
}
function modelFacts(x){
 const label=modelLabel(x);
 if(!label)return '';
 const details=[label.family,label.parameters,label.original?'Original weights':'',label.format,label.quantization];
 return '<div class="modelFacts">'+details.filter(Boolean).map(v=>'<span>'+esc(v)+'</span>').join('')+'</div>'
}
function modelSearch(x){
 const label=modelLabel(x);
 if(!label)return '';
 return [label.family,label.parameters,label.original?'original weights':'',label.format,label.quantization].join(' ')
}
function compareCover(x){
 return '<div class="compareCover" data-model="'+(x.local?esc(x.id):'')+'">'+(x.local?savedArtwork(by[x.id]):familyScene(x))+'</div>'
}
function familyPicker(){
 if(!['ai','weights','media'].includes(page))return '';
 const visible=[...items,...(typeof shelfData==='undefined'?[]:shelfData.cards)].filter(x=>page==='media'?x.group==='media':x.type===page);
 const families=[...new Set(visible.filter(isModel).map(x=>modelLabel(x).family))].sort((a,b)=>a.localeCompare(b));
 return '<select id="familyPicker" aria-label="Model family"><option value="">All families</option>'+
    families.map(v=>'<option'+(library.family===v?' selected':'')+'>'+esc(v)+'</option>').join('')+'</select>'
}
// Keep addition IDs even when the shelf hasn't loaded yet or a drive is away.
// A paired adapter follows the parent model without duplicating the card.
const shelfId=id=>typeof id==='string'&&(Object.hasOwn(by,id)||/^extra-[a-f0-9]{24}$/.test(id));
function libraryItem(id){
 if(Object.hasOwn(by,id))return by[id];
 return shelfData.cards.find(x=>x.id===id||x.vision?.id===id)
}
function memberTitle(x){
 return x.added?[x.name,x.info.variant].filter(Boolean).join(' · '):x.name
}
function groupMembers(group){
 const known=new Map(),absent=[];
 for(const id of group.ids){
   const x=libraryItem(id);
   if(x)known.set(x.id,x);else absent.push(id)
 }
 return {known,absent}
}
function resetLibraryScope(){library.family='';library.facet='all';library.purpose='';library.group=-1}
function inLibraryScope(x){
 const group=library.groups[library.group];
 return (!group||group.ids.includes(x.id)||(x.vision&&group.ids.includes(x.vision.id)))&&(!library.family||modelLabel(x)?.family===library.family)
}
function viewSummary(list){
 library.shown=list.map(x=>x.id);
 renderContinue(list);
 const g=library.groups[library.group],summary=$('#viewSummary');
 const unavailable=g?groupMembers(g).absent.length:0;
 // The tabs already name a topic, and My library starts with what is on disk.
 const filtered=!!g||library.purpose||library.family||filter!==(page==='home'?'ready':'all')||$('#query').value.trim();
 summary.hidden=!filtered;
 if(!filtered){summary.replaceChildren();return}
 const label=[g?.name,library.purpose,library.facet!=='all'?shelfFilters.find(([key])=>key===library.facet)?.[1]:'',library.family,filter==='all'&&(page!=='home'||g)?'':$('#filter')?.selectedOptions[0]?.textContent].filter(Boolean).map(esc);
 const total=list.reduce((n,x)=>n+x.bytes,0);
 summary.innerHTML='<div><b>'+ (label.join(' · ')||'Search results')+'</b><small>'+size(total)+' in this view'+(unavailable?' · '+unavailable+' unavailable':'')+'</small></div><div class="actions">'+
   (g?btn('editGroup','Edit group','folder','soft',library.group):btn('saveView','Save filter','plus','soft'))+
   btn('clearScope','Clear','','soft')+'</div>'
}

const libraryPages=['home','ai','read','software','weights','fav','media'];
const libraryOrder=['top','az','big','small','recent'];
const libraryFilters=['all','ready','missing','partial','verified','conflict'];
function cleanName(s){return typeof s==='string'?s.trim().replace(/\s+/g,' ').slice(0,48):''}
function readLibrary(data){
 const list=k=>(Array.isArray(data?.[k])?data[k]:[]).filter(x=>cleanName(x?.name)).slice(0,24);
 const groups=list('groups').filter(g=>Array.isArray(g.ids)).map(g=>({
   name:cleanName(g.name),ids:[...new Set(g.ids.filter(shelfId))]
 }));
 const views=list('views').filter(v=>libraryPages.includes(v.page)&&libraryOrder.includes(v.sort)&&libraryFilters.includes(v.filter))
   .map(v=>({name:cleanName(v.name),page:v.page,filter:v.filter,sort:v.sort,
      purpose:v.page==='ai'&&['Chat','Coding','Reasoning','Vision','Image & video','Audio','Embeddings','Translation','Other'].includes(v.purpose)?v.purpose:'',
      facet:v.page==='home'&&typeof shelfFilters!=='undefined'&&shelfFilters.some(([key])=>key===v.facet)?v.facet:'all',
      query:typeof v.query==='string'?v.query.slice(0,240):'',
      family:['ai','weights','media'].includes(v.page)&&(v.family==='Other model'||coverFamilies.some(f=>f[0]===v.family))?v.family:''}));
 return {groups,views}
}
async function storeLibrary(groups,views){
 if(library.busy)throw Error('Saving the previous change.');
 if(groups.length>24||views.length>24)throw Error('Keep up to 24 groups and 24 saved filters.');
 const value={groups,views};
 library.busy=true;
 try{
    await persistence;
    await call('save',{key:'libraryViews',value});
    catalog.ui.libraryViews=value;
    Object.assign(library,value)
 }finally{library.busy=false}
}
function showOrganizer(title,body,focus){
 show('<section class="inside review organize"><div class="label">My library</div><h2>'+esc(title)+'</h2>'+body+'</section>');
 if(focus)$(focus)?.focus()
}
function collectionHub(){
 const groupRows=library.groups.map((g,i)=>{
    const {known,absent}=groupMembers(g);
    const bytes=[...known.values()].reduce((sum,x)=>sum+x.bytes,0);
    return '<div class="organizeRow"><button data-act="openGroup" data-id="'+i+'">'+icon('folder',18)+'<span>'+esc(g.name)+
       '<small>'+known.size+(known.size===1?' item · ':' items · ')+size(bytes)+(absent.length?' · '+absent.length+' unavailable':'')+'</small></span></button>'+btn('editGroup','Edit','','soft',i)+'</div>'
 }).join('');
 const viewRows=library.views.map((v,i)=>{
   const description=[names[v.page]||sections[v.page]?.name,v.family,v.filter==='all'?'':v.filter,v.query].filter(Boolean).join(' · ');
   return '<div class="organizeRow"><button data-act="openView" data-id="'+i+'">'+icon('search',17)+'<span>'+esc(v.name)+
    '<small>'+esc(description)+'</small></span></button>'+ic('removeView','close','Remove filter '+v.name,i)+'</div>'
 }).join('');
 showOrganizer('My groups','<p>Keep catalog items, downloaded models and GitHub releases together in a group. Files stay where they are.</p><div class="actions">'+
   btn('newGroup','New group','plus','primary')+(!library.groups[library.group]?btn('saveView','Save current filter','search','soft'):'')+
   '</div>'+ (groupRows||'<p>Choose items from the library or use Organize in an item’s details.</p>')+
   '<h3>Saved filters</h3>'+(viewRows||'<p>Save a search, family or file status to see matching items as the library changes.</p>')+
   (state.temporary?'<p class="notice">Temporary session. Changes end when you close Vault.</p>':''),'#modal [data-act=newGroup]')
}
function nameInput(value){
 return '<label class="organizeName">Name<input type="text" id="organizeName" maxlength="48" autocomplete="off" value="'+esc(value)+'"></label>'
}
function validateName(list,i){
 const name=cleanName($('#organizeName').value);
 if(!name)throw Error('Give it a name first.');
 if(list.some((g,k)=>k!==i&&g.name.toLowerCase()===name.toLowerCase()))throw Error('That name is already in use.');
 return name
}
function editGroup(index,seed){
 const g=library.groups[index],{known,absent}=groupMembers(g||{ids:seed});
 const candidates=[...shelfData.cards,...items];
 const lookup=new Map(candidates.map(x=>[x.id,x]));
 const field=(id,title,note,on)=>'<label><input class="groupMember" type="checkbox" value="'+esc(id)+'"'+(on?' checked':'')+'>'+
    '<span>'+esc(title)+'<small>'+esc(note)+'</small></span></label>';
 const rows=candidates.map(x=>field(x.id,memberTitle(x),
    (x.added?(x.role==='GitHub'?'GitHub':'Added model')+' · '+x.info.owner:x.role)+' · '+size(x.bytes),known.has(x.id))).join('');
 const missing=absent.map(id=>{
   const entry=shelfData.entries.find(r=>r.item.id===id);
   return field(id,entry?.item.name||id,'Unavailable · Keep checked to remember this item',true)
 }).join('');
 showOrganizer(g?'Edit group':'New group',nameInput(g?.name||'')+
  (absent.length?'<p class="notice">'+absent.length+' unavailable. They stay in this group unless you uncheck them.</p>':'')+
  '<label class="organizeName">Find items<input type="search" id="memberQuery" placeholder="Search all items…"></label>'+
  '<div class="row"><small id="memberCount" aria-live="polite"></small>'+btn('groupMark','Select matches','','soft')+'</div>'+
  '<div class="memberList">'+missing+rows+'<p id="noMembers" hidden>No matching items. Try a name or publisher.</p></div><div class="actions">'+btn('saveGroup','Save group','ok','primary',index)+
  btn('libraryHub','Cancel','','soft')+(g?btn('removeGroup','Remove','','soft',index):'')+'</div>','#organizeName');
 const fields=$$('.groupMember'),matches=()=>fields.filter(el=>lookup.has(el.value)&&!el.parentElement.hidden);
 const refresh=()=>{
   const picked=fields.filter(el=>el.checked);
   $('#memberCount').textContent=picked.length+' selected · '+size(picked.reduce((n,el)=>n+(lookup.get(el.value)?.bytes||0),0));
   const visible=matches(),toggle=$('#modal [data-act=groupMark]');
   $('#noMembers').hidden=fields.some(el=>!el.parentElement.hidden);
   toggle.disabled=!visible.length;toggle.textContent=visible.every(f=>f.checked)&&visible.length?'Clear matches':'Select matches'
 };
 $('#memberQuery').oninput=e=>{
   const term=e.target.value.trim();
   for(const el of fields){
      const x=lookup.get(el.value),haystack=x?.terms||searchText.get(el.value)||'';
      el.parentElement.hidden=!!term&&!findMatch(haystack+' '+el.parentElement.textContent,term)
   }
   refresh()
 };
 $('#modal [data-act=groupMark]').onclick=()=>{
   const visible=matches(),check=!visible.every(f=>f.checked);
   visible.forEach(f=>f.checked=check);refresh()
 };
 $('.memberList').onchange=refresh;refresh()
}
function addToGroup(id){
 const item=libraryItem(id);
 if(!item)throw Error('Refresh the library to check this item.');
 const available=library.groups.map((g,i)=>'<label><input type="checkbox" value="'+i+'"'+(groupMembers(g).known.has(id)?' checked':'')+'><span>'+esc(g.name)+'</span></label>').join('');
 showOrganizer('Organize item','<p>'+esc(memberTitle(item))+'</p>'+(available?'<div class="memberList">'+available+'</div>':'')+
   '<div class="actions">'+(available?btn('assignGroup','Save changes','ok','primary',id):'')+
   btn('newGroup','New group','plus','soft',id)+btn(item.added?'shelfReview':'detail','Back','','soft',id)+'</div>','#modal .memberList input, #modal [data-act=newGroup]')
}
function openLibraryScope(info){
 $('#modal').close();navigate(info.page||'home',true,info)
}
function nameView(){
 if(!libraryPages.includes(page)||library.group>=0)return;
 const query=$('#query').value.trim();
 if(query.length>240)throw Error('Shorten this search to 240 characters before saving.');
 const summary=[$('#heading').textContent,library.family,$('#filter').selectedOptions[0].textContent,query].filter(Boolean).join(' · ');
 showOrganizer('Save filter',nameInput(summary.slice(0,48))+'<p>'+esc(summary)+'</p><p>Matching items update automatically. Search terms will be saved with your Vault settings.</p><div class="actions">'+btn('storeView','Save filter','ok','primary')+btn('close','Cancel','','soft')+'</div>','#organizeName');
 $('#organizeName').select()
}
async function libraryAction(action,id,button){
 if(library.busy)return;
 const {groups,views}=library,i=Number(id),g=groups[i];
 switch(action){
  case 'libraryHub':collectionHub();return;
  case 'openGroup':if(g)openLibraryScope({group:i});return;
  case 'openView':if(views[i])openLibraryScope(views[i]);return;
  case 'clearScope':openLibraryScope({page:page});return;
  case 'newGroup':editGroup(-1,id?[id]:[]);return;
  case 'editGroup':if(g)editGroup(i,[]);return;
  case 'addToGroup':addToGroup(id);return;
  case 'saveView':nameView();return;
  case 'storeView':{
    const name=validateName(views,-1);
    await storeLibrary(groups,[...views,{name,page,filter,sort,purpose:library.purpose,facet:library.facet,family:library.family,query:$('#query').value.trim()}]);
    collectionHub();return
  }
  case 'saveGroup':{
    const name=validateName(groups,i),ids=$$('.groupMember:checked').map(el=>el.value);
    const next=groups.slice();
    next[g?i:next.length]={name,ids};
    await storeLibrary(next,views);
    openLibraryScope({group:g?i:next.length-1});return
  }
  case 'assignGroup':{
    const selected=new Set($$('.memberList input:checked').map(el=>Number(el.value)));
    if(libraryItem(id)?.id!==id)throw Error('This item changed. Reopen its details.');
    const next=groups.map((x,k)=>{
       const keep=x.ids.filter(v=>v!==id&&libraryItem(v)?.id!==id);
       return {name:x.name,ids:selected.has(k)?[...keep,id]:keep}
    });
    await storeLibrary(next,views);
    $('#modal').close();if(!$('#browse').hidden)results();toast('Groups updated');return
  }
  case 'removeGroup':case 'removeView':{
    const group=action==='removeGroup',entry=group?g:views[i];
    if(!entry)return;
    if(!button.dataset.confirm){
       showOrganizer(group?'Remove group?':'Remove filter?', '<p>Remove “'+esc(entry.name)+'” from your saved lists? All files and bookmarks stay in place.</p><div class="actions">'+btn(action,'Remove','','primary',i)+btn('libraryHub','Cancel','','soft')+'</div>','#modal [data-act=libraryHub]');
       $('#modal .primary').dataset.confirm='yes';return
    }
    await storeLibrary(group?groups.filter((_,k)=>i!==k):groups,group?views:views.filter((_,k)=>i!==k));
    if(group&&library.group>=0){
       if(library.group===i)openLibraryScope({page:'home'});
       else{if(i<library.group)library.group--;results()}
    }
    collectionHub()
  }
 }
}
const extraAllowances=new Map();
function plannedExtraBytes(){
 let total=0;
 for(const val of extraAllowances.values()){
   const number=Number(val);
   if(!Number.isFinite(number)||number<0||number>100000)return null;
   total+=Math.round(number*1e9)
 }
 return total
}
function updateExtras(){
 const budget=plannedExtraBytes(),target=$('#extraBudget');
 if(budget===null){target.textContent='Enter 0 to 100,000 GB per row.';return}
 const available=state.free-Math.max(0,state.size-state.summary.saved)-budget;
 target.textContent=extraAllowances.size?
  size(budget)+' planned across '+extraAllowances.size+' of '+manualExtras.length+' entries · '+size(Math.abs(available))+(available<0?' short':' left')+' after the original archive':
  'No amounts entered. Exact sizes are unknown.'
}
function extraList(){
 const sections=[...new Set(manualExtras.map(row=>row.group))];
 const groups=sections.map(group=>{
    const entries=manualExtras.map((row,i)=>{
       if(row.group!==group)return '';
       const overlap=row.related.map(id=>by[id]).filter(Boolean).map(x=>esc(x.name)+' · '+size(x.bytes)+' · '+(ready(x.id)?'on disk':'in catalog')).join('<br>');
       return '<article><div class="row"><b>'+esc(row.name)+'</b><label><input type="number" min="0" max="100000" step="any" aria-label="Extra GB for '+esc(row.name)+'" data-extra="'+i+'" placeholder="GB" value="'+esc(extraAllowances.get(i)??'')+'"> GB</label></div>'+
        '<small class="canCopy">Manual / '+esc(row.folder)+'</small><p>'+esc(row.check)+'</p>'+
        (overlap?'<div class="relatedExtra"><b>Check existing items first</b><br>'+overlap+'</div>':'')+
        '<small class="extraSource">'+esc(row.source||'Local records')+'</small></article>'
    }).join('');
    return '<details><summary>'+esc(group)+' · '+manualExtras.filter(row=>row.group===group).length+'</summary>'+entries+'</details>'
 }).join('');
 show('<section class="inside review extraList"><div class="label">Storage planner</div><h2>Optional extras</h2>'+
   '<p>These 30 entries are separate from the original 325 files. Enter extra GB for this drive only. The example is a planning allowance. It excludes existing catalog files.</p>'+
   '<div class="actions">'+btn('exampleExtras','Use 208 GB example','list','soft')+btn('clearExtras','Clear amounts','','soft')+'</div>'+
   '<div id="extraBudget" role="status"></div><small>Amounts stay in this tab. No files or folders change.</small>'+
   '<p>Before any transfer, check the exact source, release, file sizes, destination, license, hashes and signature evidence. Review any code separately. Source addresses come from the original checklist and have not been checked online.</p>'+groups+'</section>');
 const fields=$$('[data-extra]');
 for(const el of fields)el.oninput=()=>{
    const i=Number(el.dataset.extra);
    if(el.validity.badInput)extraAllowances.set(i,NaN);
    else if(!el.value)extraAllowances.delete(i);
    else extraAllowances.set(i,el.valueAsNumber);
    updateExtras()
 };
 for(const key of ['exampleExtras','clearExtras'])$('#modal [data-act='+key+']').onclick=()=>{
    extraAllowances.clear();
    fields.forEach(el=>{
      const i=Number(el.dataset.extra);
      el.value=key==='exampleExtras'?manualExtras[i].example:'';
      if(el.value)extraAllowances.set(i,el.valueAsNumber)
    });
    updateExtras()
 };
 updateExtras()
}


// Store the last opened card or article per item only in this Vault profile.
// Never send the reading trail through the browser cache or preference export.
let recentShelf={paused:false,rows:[]},captureScroll=null;
function validArticlePath(path){
 return typeof path==='string'&&path.length>0&&path.length<4096&&new TextEncoder().encode(path).length<4096&&
    !path.startsWith('/')&&!/[\\\x00-\x1f\x7f-\x9f]/.test(path)&&!path.split('/').some(p=>p==='.'||p==='..')
}
function validPosition(a){
 return validArticlePath(a?.path)&&typeof a.title==='string'&&
    [...a.title].length<=160&&Number.isInteger(a.position)&&a.position>=0&&a.position<=10000
}
function readRecent(raw){
 const seen=new Set(),rows=[];
 for(const row of Array.isArray(raw?.rows)?raw.rows:[]){
   if(!shelfId(row?.id)||seen.has(row.id)||!Number.isSafeInteger(row.at)||row.at<1||row.at>8640000000000000)continue;
   const {id,at,article}=row;
   if(article!=null&&(by[id]?.type!=='read'||!validPosition(article)))continue;
   rows.push(article?{id,at,article:{title:article.title,path:article.path,position:article.position}}:{id,at});
   seen.add(id);
   if(rows.length===24)break
 }
 return {paused:raw?.paused===true,rows}
}
function setRecent(rows,paused=recentShelf.paused){
 recentShelf={paused,rows:rows.slice(0,24)};
 catalog.ui.libraryRecent=recentShelf;
 persist('libraryRecent',recentShelf);
 renderContinue()
}
function rememberItem(id,article){
 if(recentShelf.paused||!libraryItem(id))return;
 const prior=recentShelf.rows.find(x=>x.id===id);
 if(article&&(!validPosition(article)||by[id]?.type!=='read'))return;
 // Opening a book's information panel must never erase its article.
 if(!article&&prior?.article)return;
 const entry={id,at:Date.now()};
 if(article)entry.article=article;
 setRecent([entry,...recentShelf.rows.filter(x=>x.id!==id)])
}
function finishReading(){
 const fn=captureScroll;
 captureScroll=null;
 if(fn)fn()
}
function trackReading(id,w,resume){
 finishReading();
 const doc=w.document,prefix='/book/'+id+'/';
 if(!w.location.pathname.startsWith(prefix)||doc.contentType!=='text/html')return;
 const path=decodeURIComponent(w.location.pathname.slice(prefix.length));
 if(!path)return;
 const title=[...(doc.title||doc.querySelector('h1')?.innerText||path).trim()].slice(0,160).join('');
 const match=resume?.path===path&&validPosition(resume);
 const article={path,title,position:match?resume.position:0};
 if(!validPosition(article))return;
 const scroller=doc.scrollingElement||doc.documentElement;
 const extent=()=>Math.max(0,scroller.scrollHeight-scroller.clientHeight);
 if(match)scroller.scrollTop=extent()*resume.position/10000;
 if(recentShelf.paused)return;
 rememberItem(id,{...article});
 let timer,position=article.position,dirty=false;
 const flush=()=>{
    clearTimeout(timer);
    if(dirty&&position!==article.position&&reading===id){
       article.position=position;
       rememberItem(id,{path,title,position})
    }
    dirty=false
 };
 const update=()=>{
   if(captureScroll!==stop||!extent())return;
   position=Math.max(0,Math.min(10000,Math.round(scroller.scrollTop*10000/extent())));
   dirty=true;clearTimeout(timer);timer=setTimeout(flush,700)
 };
 const stop=()=>{
   doc.removeEventListener('scroll',update);
   flush()
 };
 stop.flush=flush;
 captureScroll=stop;
 doc.addEventListener('scroll',update,{passive:true})
}
function recentSubtitle(item,row){
 const when=new Date(row.at).toLocaleString(undefined,{month:'short',day:'numeric',hour:'numeric',minute:'2-digit'});
 if(!item)return 'Unavailable · '+when;
 if(row.article)return item.name+' · '+Math.round(row.article.position/100)+'% · '+when;
 return (item.added?item.info.owner:item.role)+' · '+when
}
function renderContinue(list){
 const host=$('#continueBook');
 if(!host)return;
 const scope=list?.map(x=>x.id)||library.shown;
 const row=['home','read','fav'].includes(page)&&!$('#query').value.trim()&&state.reader&&!recentShelf.paused&&
   recentShelf.rows.find(r=>r.article&&scope.includes(r.id)&&ready(r.id));
 host.hidden=!row;
 if(!row){host.replaceChildren();delete host.dataset.html;return}
 const pct=Math.round(row.article.position/100);
 const label=row.article.title||row.article.path;
 const html='<div class="readIcon">'+icon('read',22)+'</div><div class="readTitle"><small>Continue reading · '+esc(by[row.id].name)+'</small>'+
    '<b title="'+esc(label)+'">'+esc(label)+'</b></div><div class="readPosition">'+bar(pct,100)+'<small>'+pct+'%</small></div>'+
    btn('recentOpen','Resume','right','soft',row.id)+ic('recentDismiss','close','Remove from recent items',row.id);
 if(host.dataset.html!==html||!host.firstChild){host.dataset.html=html;host.innerHTML=html}
}
function showRecent(){
 const {paused,rows}=recentShelf;
 const list=rows.map(row=>{
   const x=libraryItem(row.id),title=row.article?.title||(x?memberTitle(x):row.id);
   const kind=row.article?'read':x?.type==='ai'?'ai':x?.type==='software'?'software':'folder';
   return '<div class="organizeRow"><button data-act="recentOpen" data-id="'+esc(row.id)+'"'+(x?'':' disabled')+'>'+icon(kind,18)+
     '<span>'+esc(title)+'<small>'+esc(recentSubtitle(x,row))+'</small></span>'+icon('right',16)+'</button>'+
     ic('recentDismiss','close','Remove '+title+' from recent items',row.id)+'</div>'
 }).join('');
 showOrganizer('Recently opened','<p>'+(paused?'History is paused. New activity stays out of this list.':'Vault remembers your last 24 items and one reading position per book.')+
   (state.temporary?' This session is temporary.':' Saved only in this profile.')+'</p><div class="actions">'+
   btn('recentPause',paused?'Resume history':'Pause history',paused?'clock':'pause','soft')+
   (rows.length?btn('recentClear','Clear history','','soft'):'')+'</div>'+
   (list||'<p>Open a card or read an article to see it here.</p>'),'#modal [data-act=recentPause]')
}
async function recentAction(action,id){
 const rows=recentShelf.rows,row=rows.find(r=>r.id===id);
 if(action==='recentOpen'){
   if(!row)return;
   const item=libraryItem(id);
   if(!item)throw Error('Reconnect the drive and reopen Recent.');
   if(row.article&&ready(id)&&state.reader)read(id,row.article.path,row.article);
   else if(item.added)await shelfReview(item.id);
   else detail(item.id);
   return
 }
 if(action==='recentDismiss'){
   setRecent(rows.filter(r=>r.id!==id));
   if(!$('#modal').open)return
 }
 if(action==='recentPause')setRecent(rows,!recentShelf.paused);
 if(action==='recentClear'){
   showOrganizer('Clear recent items?','<p>Remove recent items and reading positions from this profile. Your bookmarks, groups and files stay in place.</p><div class="actions">'+
     btn('recentConfirm','Clear history','','primary')+btn('recentHub','Cancel')+'</div>','#modal [data-act=recentHub]');return
 }
 if(action==='recentConfirm')setRecent([]);
 showRecent()
}
