'use strict';
// The Rust service orders name matches by numeric version. Choose the baseline
// here because which catalog files are present can change while Vault is open.
const generations={family:'',base:new Map()};
function generationRows(){
 return (feed.generations||[]).flatMap(line=>{
    const originals=line.entries.filter(x=>x.id&&by[x.id]);
    const base=originals.find(x=>x.id===generations.base.get(line.name))||originals.find(x=>ready(x.id))||originals[0];
    if(!base)return [];
    const higher=line.entries.filter(x=>x.rank>base.rank&&(x.id?!!by[x.id]:!savedSource(topicKey('models',x.repo),'ignore')));
    const top=higher[0]||base;
    return [{...line,originals,base,higher,top}]
 }).sort((a,b)=>Number(!!b.higher.length)-Number(!!a.higher.length)||a.name.localeCompare(b.name))
}
function generationShortcut(){
 const n=generationRows().filter(x=>x.higher.length).length;
 return btn('generations',n?'New generations · '+n:'New generations','ai','soft')
}
function publisherDate(owner){
 const hits=[...(feed.searches||[]),feed.models].filter(x=>x?.kind==='models'&&x.term?.toLowerCase()===owner.toLowerCase());
 return Math.max(0,...hits.map(x=>x.at||0))
}
function generationListing(x){
 if(x.id){
    const item=by[x.id];
    return '<div class="srcRow"><div class="grow"><small>Original catalog · '+(ready(x.id)?'On disk':'Pending')+'</small><b>'+esc(item.name)+'</b><small>'+esc(x.repo)+' · '+size(item.bytes)+'</small></div>'+
      btn('detail','Details','right','soft',x.id)+'</div>'
 }
 const key=topicKey('models',x.repo);
 const failed=feed.observations?.some(r=>r.kind==='models'&&r.repo===x.repo&&!r.available);
 return '<div class="srcRow"><div class="grow"><small>'+(x.conversion?'Third-party listing':'Publisher name match')+' · Saved '+esc(stampText(x.at))+'</small><b>'+esc(x.repo)+'</b>'+
   (failed?'<small class="warning">Unavailable at the last check</small>':'')+'</div>'+sourceLinks({key})+'</div>'
}
function generationCard(line){
 const {base,top,higher,originals,name,publisher}=line;
 const saved=publisherDate(publisher);
 const status=!higher.length?'No newer match':top.id?(ready(top.id)?'Also on disk':'In your catalog'):'Newer listing';
 const versions=higher.length?'<span>'+esc(base.version)+'</span>'+icon('right',16)+'<strong>'+esc(top.version)+'</strong>':'<span>'+esc(base.version)+'</span>';
 return '<article class="section generation"><div class="genHead"><div><h3>'+esc(name)+'</h3><small>'+esc(publisher)+' · '+(saved?'Checked '+esc(stampText(saved)):'No saved publisher check')+'</small></div>'+
    '<div class="genVersion">'+versions+'</div></div><div class="genBase"><label>Compare from<select class="genPick" data-family="'+esc(name)+'">'+originals.map(x=>'<option value="'+esc(x.id)+'"'+(x.id===base.id?' selected':'')+'>'+esc(by[x.id].name)+' · '+(ready(x.id)?'On disk':'Catalog')+'</option>').join('')+'</select></label>'+
    btn('publisherListings','View publisher','search','soft',publisher)+'</div>'+
    (higher.length?'<details'+(generations.family?' open':'')+'><summary><b>'+status+'</b> · '+higher.length+' option'+(higher.length===1?'':'s')+'</summary>'+higher.map(generationListing).join('')+'</details>':
    '<small class="genNone">'+status+' in this catalog or saved results.</small>')+'</article>'
}
function generationDesk(){
 const lines=generationRows(),shown=lines.filter(x=>!generations.family||x.name===generations.family);
 const matchCount=lines.filter(x=>x.higher.length).length;
 const checked=new Set(lines.filter(x=>publisherDate(x.publisher)).map(x=>x.publisher)).size;
 return '<section class="section sourceIntro"><div class="label">Model discovery</div><h2>New generations</h2><p>Compare a model you have with higher version numbers in the catalog and saved Hugging Face results. Start with the newest version on disk, or choose another model below.</p>'+
 '<div class="srcStats"><b>'+lines.length+' families</b><b>'+matchCount+(matchCount===1?' family with a newer match':' families with newer matches')+'</b><b>'+checked+(checked===1?' publisher checked':' publishers checked')+'</b></div>'+
 '<div class="actions"><select aria-label="Model family" id="genFamily"><option value="">All families</option>'+lines.map(x=>'<option'+(generations.family===x.name?' selected':'')+'>'+esc(x.name)+'</option>').join('')+'</select>'+
 (canDiscover()?btn('reviewPublishers','Review publisher checks','search','primary'):'')+privacyHint()+'</div>'+
 '<div id="checkStatus">'+checkStatus()+'</div><details><summary>How matches work</summary><p>Each manual publisher check saves up to 30 recent listings. This view recognizes selected names from the listed publishers, unsloth and ggml-org. It separates Qwen Coder and Embedding, ignores file revisions and compares version numbers independently of parameter size. Unknown names may be missed. A match cannot establish authenticity, performance or compatibility. Review the source before adding files. The original collection stays separate.</p></details></section>'+
 '<div class="generationGrid'+(generations.family?' single':'')+'">'+shown.map(generationCard).join('')+'</div>'
}
function bindGenerations(el){
 const field=$('#genFamily');if(!field)return;
 field.onchange=e=>{generations.family=e.target.value;mountDiscovery(el,'models')};
 for(const select of $$('.genPick'))select.onchange=()=>{
    const name=select.dataset.family;
    generations.base.set(name,select.value);
    mountDiscovery(el,'models');
    $('.genPick').find(x=>x.dataset.family===name)?.focus({preventScroll:true})
 }
}
function reviewPublishers(){
 if(!canDiscover()||desk.busy)return;
 const lines=generationRows().filter(x=>!generations.family||x.name===generations.family);
 const names=[...new Set(lines.map(x=>x.publisher))];
 const choices=[...names,'unsloth','ggml-org'];
 show('<div class="inside review"><h2>Check model publishers?</h2><p>Send the selected account names to Hugging Face. Each request saves up to 30 listings. No files, device details or lists of installed models are sent. Listings come from huggingface.co/api/models.</p>'+metadataNotice()+
   choices.map(n=>'<label class="prefLine"><input type="checkbox" name="publisherCheck" value="'+esc(n)+'"'+(names.includes(n)?' checked':'')+'><span><b>'+esc(n)+'</b><small>'+(names.includes(n)?'Publisher':'Third party')+' · '+esc(stampText(publisherDate(n)))+'</small></span></label>').join('')+
   '<div class="actions spaced">'+btn('checkPublishers','Check selected','search','primary')+btn('close','Cancel')+'</div></div>');
 desk.publishers=choices
}
async function startPublisherChecks(){
 if(!canDiscover()||desk.busy||!desk.publishers)return;
 const selected=$$('input[name="publisherCheck"]:checked').map(x=>x.value);
 const owners=desk.publishers.filter(x=>selected.includes(x));
 if(!owners.length)throw Error('Choose at least one publisher.');
 desk.publishers=null;
 desk.toCheck=owners.map(owner=>'publisher:'+owner);
 await runChecks()
}
