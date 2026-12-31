'use strict';
// Parse the paste as text. Never navigate to a pasted URL, persist the raw query,
// or use it as an API endpoint. Only the validated owner/project can be reviewed.
function githubLink(raw){
 const text=raw.trim(),fail=msg=>{throw Error(msg||'Use an https://github.com link or owner/project.')};
 if(!text||text.length>2048||/[\u0000-\u001f\u007f\\\u202a-\u202e\u2066-\u2069]/.test(text))fail();
 const m=/^(?:https:\/\/github\.com\/)?([a-z0-9](?:[a-z0-9-]{0,37}[a-z0-9])?)\/([a-z0-9_-][a-z0-9_.-]{0,103})(\/[^?#]*)?(?:\?([^#]*))?(?:#(.*))?$/i.exec(text);
 if(!m||(!/^https:\/\//i.test(text)&&(m[3]&&m[3]!=='/'||m[4]||m[5])))fail();
 const name=m[2].replace(/\.git$/i,'');
 if(name.length>100||name.endsWith('.')||/^(login|settings|orgs|users|topics|collections|features|marketplace|search|sponsors|notifications|explore|apps|issues|pulls|new|about|security|redirect)$/i.test(m[1]))fail('Enter a project link with an owner and repository name.');
 const item={repo:m[1]+'/'+name,kind:'Repository',ref:'',path:'',tag:'',file:'',section:'',target:''};
 function part(s){
   let v;try{v=decodeURIComponent(s)}catch{fail()}
   if(!v||v.length>250||v!==v.trim()||v==='.'||v==='..'||/[\\/%?#<>:"|\u0000-\u001f\u007f\u202a-\u202e\u2066-\u2069]/.test(v))fail('The path contains an unsupported or ambiguous character.');
   return v
 }
 if(m[5])item.section=part(m[5]);
 for(const pair of (m[4]||'').split('&')){
   const language=/^(?:language|platform|os)=(wsl2?|windows|linux|macos)$/i.exec(pair);
   if(language){
      const choice=language[1].toLowerCase().replace(/^wsl$/,'wsl2');
      if(item.target&&item.target!==choice)fail('Choose one operating system.');
      item.target=choice
   }
 }
 if(!item.target&&/\bwsl2?\b/i.test(item.section))item.target='wsl2';
 const rest=(m[3]||'').replace(/\/$/,'');
 if(!rest)return item;
 const path=rest.slice(1).split('/');
 // An encoded slash is valid only inside a release tag.
 const [action,ref,...more]=path.map((s,i)=>i===2&&path[0]==='releases'&&['tag','download'].includes(path[1])?s.split(/%2f/i).map(part).join('/'):part(s));
 if(action==='releases'){
   if(!ref||ref==='latest'&&!more.length)item.kind=ref?'Latest release':'Releases';
   else if(ref==='tag'&&more.length){item.kind='Release';item.tag=more.join('/')}
   else if(ref==='download'&&more.length===2){item.kind='Release file';[item.tag,item.file]=more}
   else fail('Use the release page or an individual release file link.');
   if(item.tag&&!ghValidTag(item.tag))fail('Unsupported release tag. Paste the project link and check the tag spelling.')
 }else if(action==='commit'&&/^[a-f0-9]{40}$/i.test(ref)&&!more.length){
   item.kind='Source commit';item.ref=ref
 }else if((action==='tree'||action==='blob')&&ref&&(action==='tree'||more.length)){
   item.kind=action==='tree'?'Source folder':/\.(mdx?|rst|txt|adoc)$/i.test(more.at(-1))?'Documentation':'Project file';
   item.ref=ref;item.path=more.join('/')
 }else if(action.toLowerCase()==='readme'&&!ref)item.kind='README';
 else fail('Paste a repository, README, guide, folder, commit or release link.');
 return item
}
function ghValidTag(v){
 return typeof v==='string'&&v.length>0&&v.length<=180&&!v.includes('..')&&
 v.split('/').every(t=>t.length>0&&t.length<160&&!t.startsWith('.')&&!t.endsWith('.')&&!/[^a-zA-Z0-9_.+-]/.test(t))
}
function githubMatch(text){
 try{return githubLink(text)}catch{return null}
}
const gh={query:'',scope:'all',project:null,platform:onLinux?'linux':'windows',record:null,serial:0};
const ghSystems={windows:'Windows x64',wsl2:'Windows with WSL2',linux:'Linux x64',macos:'macOS',all:'All platforms'};
function ghPlatform(file,selection){
 const name=file.toLowerCase();
 const windows=/(?:^|[._-])(?:win(?:dows)?(?:32|64)?|msvc)(?:[._-]|$)|\.(?:exe|msi|msix)$/.test(name);
 const linux=/linux|ubuntu|\.deb$|\.rpm$|\.appimage$/.test(name);
 const mac=/darwin|macos|osx|\.dmg$|\.pkg$/.test(name);
 const arm=/aarch64|arm64|armv[67]/.test(name);
 const x64=/x86[_-]64|x64|amd64|win64/.test(name);
 const other=/i[3-6]86|riscv|ppc64|win32/.test(name);
 const os=Number(windows)+Number(linux)+Number(mac)!==1?'':linux?'linux':mac?'macos':'windows';
 const label=os?({windows:'Windows',linux:'Linux',macos:'macOS'})[os]+(arm?' · ARM':x64?' · x64':other?' · other CPU':' · check CPU'):'Check platform';
 const target=selection==='wsl2'?'linux':selection;
 const fit=!os||selection==='all'?'unknown':os!==target||target!=='macos'&&(arm||other)?'other':x64&&target!=='macos'?'likely':'unknown';
 return {label,fit}
}
function ghSource(repo){
 const match=[...sources().values()].filter(x=>x.kind==='github'&&x.repo.toLowerCase()===repo.toLowerCase());
 return match.find(x=>x.review)||match.find(x=>x.repo===repo)||match[0]||{kind:'github',repo,key:topicKey('github',repo),info:{},local:[],refs:[]}
}
function ghSavedTags(repo){
 return (feed.tagReviews||[]).filter(r=>r.kind==='github'&&r.repo.toLowerCase()===repo.toLowerCase()&&r.requestedTag===r.tag&&ghValidTag(r.tag))
}
function ghSelection(base,tag){
 if(!tag)return base;
 const review=ghSavedTags(base.repo).find(r=>r.tag===tag);
 return {...base,review,observation:review?.observation,requestedTag:tag,info:review?.info||{},sourceHold:!!review?.held}
}
function ghFiles(x){
 const rows=[];
 for(const id of x.local)for(const f of by[id].files){
    const ref=sourceRef(f.url);if(ref?.kind!=='github'||ref.repo.toLowerCase()!==x.repo.toLowerCase())continue;
    const st=stat(id);
    rows.push({f,id,tag:ref.tag,status:st.state==='ready'?st.verified?'Verified':'On disk':st.state==='conflict'?'Needs review':st.state==='partial'?'Partial':'Catalog only'})
 }
 for(const item of feed.extras||[]){
   if(item.role!=='GitHub'||item.link.toLowerCase()!=='https://github.com/'+x.repo.toLowerCase())continue;
   const c=feed.checks?.[item.id]||{},status=c.status||feed.status?.[item.id];
   for(const f of item.files)rows.push({f,id:item.id,tag:sourceRef(f.url)?.tag,extra:true,status:c.level==='warning'&&checkState(c)!=='drive'?'Needs review':({verified:'Verified','on disk':'On disk',queued:'Queued',partial:'Partial',disconnected:'Drive offline'})[status]||'Check file'})
 }
 return rows
}
function ghSourceState(x,files){
 const check=updateState(x);
 if(x.review?.held||check[0]==='Source conflict'||files.some(r=>r.status==='Needs review'))return ['Review required','warning'];
 if(x.observation?.available===false)return ['Source unavailable','warning'];
 if(x.review&&x.review.token!==x.observation?.inspection)return ['Review expired','warning'];
 if(x.review?.advisories?.length)return ['Review advisories','warning'];
 if(x.review?.continuity?.stage==='match')return ['Listing matched',''];
 if(x.review)return ['Saved review',''];
 if(!x.requestedTag&&x.tagged)return ['Tag review saved',''];
 return ['Publisher unchecked','']
}
function ghStamp(repo){
 return '<span class="ghStamp" aria-hidden="true">'+esc(repo.slice(0,2).toUpperCase())+'</span>'
}
function ghRows(){
 const entries=localSources('github').map(x=>{
    const files=ghFiles(x),saved=files.filter(r=>['Verified','On disk'].includes(r.status));
    return {x,files,saved,signal:ghSourceState(x,files)}
 }).filter(({x,files,saved,signal})=>(gh.scope==='all'||gh.scope==='saved'&&saved.length||gh.scope==='watch'&&savedSource(x.key)||gh.scope==='attention'&&signal[1])&&
   [x.repo,x.info?.text,...files.map(r=>r.f.path)].join(' ').toLowerCase().includes(gh.query.toLowerCase().trim()))
 .sort((a,b)=>Number(!!b.x.extra)-Number(!!a.x.extra)||Number(!!b.saved.length)-Number(!!a.saved.length));
 return entries.map(({x,files,saved,signal})=>'<article class="ghRow">'+ghStamp(x.repo)+'<div class="ghName"><b>'+esc(x.repo)+'</b><small>'+
   esc(x.refs.slice(0,2).join(' · ')||'No version saved')+' · '+(files.length?saved.length+' of '+files.length+(files.length===1?' file':' files')+' on disk':'Tracked project')+'</small></div>'+
   '<div class="ghStatus '+signal[1]+'">'+icon('verify',16)+'<span>'+esc(signal[0])+'</span></div>'+
   '<div class="actions">'+btn('gh-open','View project','right','soft',x.repo)+ic('followSource','fav',savedSource(x.key)?'Unfollow':'Follow',x.key,savedSource(x.key)?'bookmark saved':'bookmark')+'</div></article>').join('')||
   '<p>No matching projects here. Clear the filters or paste a project link above.</p>'
}
function ghDashboard(){
 return '<section class="section ghHero"><div class="label">'+icon('software',16)+' GitHub · Local preview</div><h2>Open a project</h2>'+
  '<p>Paste a GitHub repository, release or setup guide. Check your Vault first.</p>'+
  '<form id="ghForm"><input id="ghInput" aria-label="GitHub link or owner and project" autocomplete="off" spellcheck="false" maxlength="2048" required placeholder="https://github.com/owner/project or owner/project">'+
  '<button class="primary" type="submit">'+icon('search',17)+'Preview link</button></form>'+
  '<div class="ghTip" role="status" id="ghTip">Stays on this PC. Nothing downloads or runs.</div></section>'+
  '<div id="ghSavedPlans">'+ghPlanList()+'</div>'+
  '<section class="section ghLibrary"><div class="ghControls"><h2>My projects</h2><input id="ghFilter" type="search" aria-label="Filter saved projects" placeholder="Filter projects or files" value="'+esc(gh.query)+'">'+
  '<select aria-label="Project view" id="ghScope">'+[['all','All projects'],['saved','On disk'],['watch','Following'],['attention','Needs review']].map(([v,t])=>'<option value="'+v+'" '+(gh.scope===v?'selected':'')+'>'+t+'</option>').join('')+'</select></div>'+
  '<div id="ghRows">'+ghRows()+'</div></section>'
}
function bindGithub(){
 const input=$('#ghInput');if(!input)return;
 $('#ghForm').onsubmit=e=>{
   e.preventDefault();
   try{
      const item=githubLink(input.value);
      input.value='';$('#ghTip').textContent='Preview opened locally. No online request was sent.';
      ghOpen(item)
   }catch(err){$('#ghTip').textContent=err.message;$('#ghTip').classList.add('warning');input.focus()}
 };
 input.oninput=()=>{$('#ghTip').classList.remove('warning');$('#ghTip').textContent='Stays on this PC. Nothing downloads or runs.'};
 $('#ghFilter').oninput=e=>{gh.query=e.target.value;$('#ghRows').innerHTML=ghRows()};
 $('#ghScope').onchange=e=>{gh.scope=e.target.value;$('#ghRows').innerHTML=ghRows()}
}

function ghLinkInfo(link){
 const commit=/^[a-f0-9]{40}$/i.test(link.ref);
 const refs=[['Opened',link.kind],['Tag in link',link.tag],['File in link',link.file],[commit?'Commit':'Ref in link',link.ref],['Path',link.path],['Section',link.section]];
 return '<div class="ghOrigin">'+refs.filter(([,value])=>value).map(([key,value])=>metadataLine(key,value)).join('')+'</div>'+
   (link.ref&&!commit?'<small>Branch contents can change. Check the path if the branch name contains a slash.</small>':'')
}
function ghSignals(x,files){
 const saved=x.review,[status,tone]=ghSourceState(x,files);
 const signed=saved?.signatureListing===1?saved.signatureFiles?.length?'Files listed · unverified':'None listed':'Not checked';
 const advisories=saved?.advisories;
 const checked=files.filter(f=>f.status==='Verified').length;
 return '<details class="ghSignals"'+(tone?' open':'')+'><summary class="'+tone+'">Source &amp; security · '+esc(status)+'</summary>'+
 metadataLine('Last inspection',stampText(saved?.at))+metadataLine('Publisher history',saved?.continuity?.identityMatch?'Saved IDs match':saved?.continuity?.stage==='blocked'?'Conflict · review required':'Identity unconfirmed')+
 metadataLine('File integrity',checked?checked+' of '+files.length+' saved checks passed':'No verified files shown')+
 metadataLine('Signatures',signed)+metadataLine('Public advisories',Array.isArray(advisories)?advisories.length?advisories.length+' reported · check affected versions':'None returned in this review':'Unknown')+
 metadataLine('Reported license',x.info?.license)+
 '<p>Checksums compare file contents. A match or a high star count cannot establish that a program is safe to run.</p>'+
 (x.requestedTag?(saved?evidence(saved):''):btn('openSource','Full source review','verify','soft',x.key))+'</details>'
}
function ghReleases(x,files,link){
 const review=x.review,tag=link.tag,req=link.file,choice=gh.platform;
 const belongs=(version,leaf)=>(!tag||version===tag)&&(!req||leaf===req);
 const saved=files.filter(r=>belongs(r.tag,r.f.path.split('/').pop()));
 const known=saved.map(r=>{
   const leaf=r.f.path.split('/').pop();
   return {leaf,status:r.status,local:true,tag:r.tag,size:r.f.size,control:btn(r.extra?'shelfReview':'detail',r.extra?'File review':'Details','right','soft',r.id)}
 });
 const permitted=review&&!review.held&&(!tag||review.requestedTag===tag)&&x.observation?.available&&review.token&&x.observation.inspection===review.token&&x.observation.versions?.[0]?.tag===review.tag&&
   review.continuity?.version===1&&['first','match','new'].includes(review.continuity.stage)&&!review.disabled&&!x.sourceHold;
 const options=(review?.options||[]).flatMap((option,i)=>{
    const f=option.files?.[0];if(!f)return [];
    const leaf=f.path.split('/').pop();
    if(!belongs(review.tag,leaf))return [];
    const identical=files.find(r=>r.f.size===f.size&&r.f.method==='sha256'&&r.f.digest.toLowerCase()===f.digest.toLowerCase());
    if(identical&&saved.includes(identical))return [];
    const collision=files.some(r=>r.id===option.id||r.tag===review.tag&&r.f.path.split('/').pop()===leaf);
    const duplicate=identical||findDuplicate(option);
    const status=collision?'File changed · review source':duplicate?'Matching file already listed':permitted?'Checksum available':'Inspect again';
    const control=permitted&&!duplicate&&!collision&&canDiscover()?btn('gh-choice','Review addition','plus','soft',String(i)):'';
    return [{leaf,status,tag:review.tag,size:f.size,control}]
 });
 const rows=[...known,...options].map(row=>({...row,...ghPlatform(row.leaf,choice)}));
 const html=row=>'<div class="ghAsset"><div><b>'+esc(row.leaf)+'</b><small>'+(row.local?'In Vault · ':'')+esc(row.tag||'Tag unknown')+' · '+size(row.size)+' · '+esc(row.label)+'</small><small class="'+(row.status==='Verified'?'positive':'')+'">'+esc(row.status==='Verified'?'Saved checksum matched':row.status)+'</small></div>'+row.control+'</div>';
 const visible=rows.filter(row=>row.fit!=='other'),other=rows.filter(row=>row.fit==='other');
 const exact=tag&&review?.tag&&tag!==review.tag;
 const excluded=review&&!exact?(review.excluded||[]).filter(e=>!req||e.file===req):[];
 return '<div class="ghPlatform"><b>Release files</b><select id="ghTarget" aria-label="Target computer">'+Object.entries(ghSystems).map(([k,v])=>'<option value="'+k+'"'+(choice===k?' selected':'')+'>'+v+'</option>').join('')+'</select></div>'+
   '<small>'+(choice==='wsl2'?'WSL2 uses Linux packages. Check your Linux distribution and CPU.':choice==='all'?'Review the operating system and CPU before choosing a file.':'Suggestions use filenames. Check requirements before running anything.')+'</small>'+
   (!tag&&saved.some(r=>r.tag!==review?.tag)?'<small>Vault records may include older versions. Check each file’s tag.</small>':'')+
   (exact?'<p class="warning">You requested '+esc(tag)+'. The saved inspection covers '+esc(review.tag)+'. Vault will keep those versions separate.</p>':'')+
   (visible.length?visible.sort((a,b)=>Number(b.fit==='likely')-Number(a.fit==='likely')).map(html).join(''):'<p>'+(other.length?'No clear match for this computer.':tag?'No matching release in your local records.':'No release files in your saved records yet.')+'</p>')+
   (other.length?'<details class="ghOther"><summary>Other platforms · '+other.length+'</summary>'+other.map(html).join('')+'</details>':'')+
   (excluded.length?'<details class="ghOther"><summary>Excluded from Downloads · '+excluded.length+'</summary>'+excluded.map(e=>'<p class="canCopy">'+esc(e.file)+'<small>'+esc(e.reason)+'</small></p>').join('')+'</details>':'')+
   (!canDiscover()&&options.length?'<p>To add a new release, review it in Online mode. The queue stays unchanged until you approve an addition.</p>':'')
}
function ghCompanions(v){
 const has=!!v?.available;
 const rows=[['guide','Setup guide','Read the saved instructions as plain text.'],['source','Source snapshot','A source ZIP contains project files. Building it may require other tools.']];
 return rows.map(([key,title,note])=>{
   const f=v?.[key],present=f?.status==='present';
   const status=f?({missing:'Missing',changed:'Size changed',present:'Present by size'})[f.status]||'Check file':has?'No record':v?.error?'Could not check':v?.loading?'Looking in Vault…':'No linked record';
   return '<div class="ghAsset"><div><b>'+title+'</b><small>'+esc(status)+(f?' · '+size(f.size):'')+'</small><small>'+esc(f?.leaf||note)+'</small></div>'+
     (key==='guide'&&present?btn('gh-guide','Read offline','read','soft'):'')+'</div>'
 }).join('')+(has?'<small class="canCopy">Snapshot commit · '+esc(v.commit)+'</small><p>These companion files use a local record and are separate from Downloads. The guide is checked when opened. The ZIP has not been rehashed.</p>':'')+
 (v?.error?'<p class="warning">'+esc(v.error)+'</p>':'')
}
function ghOffline(link){
 const pinned=/^[0-9a-f]{40}$/i.test(link.ref);
 const different=pinned&&gh.record?.commit&&link.ref.toLowerCase()!==gh.record.commit.toLowerCase();
 return '<h3>Offline materials</h3>'+ghCompanions(gh.record)+
 (different?'<p class="warning">The saved snapshot is from a different commit.</p>':'')+
 (link.path?'<small>A saved guide may cover a different path or revision from the pasted link.</small>':'')+
 ghRequirements(link.repo)
}
function ghRequirements(repo,expanded=false){
 const noca=repo.toLowerCase()==='nvidia/noca';
 return '<details class="ghOther"'+(noca||expanded?' open':'')+'><summary>What else will I need?</summary>'+
 (noca?'<p>For the archived Windows setup, use the Linux AMD64 CLI in Ubuntu on WSL2. Check Docker, Cosign, a model endpoint, the gateway and a separate desktop target. The source archive excludes Git history, the large demo video payload and container images. Match versions before setup.</p>':'<p>Check the runtime, libraries and any services the project needs. A ZIP may leave out submodules and contain Git LFS pointers in place of large files. Container images and Git history require separate copies.</p>')+
 '<small>Environment and dependencies have not been tested.</small></details>'
}
function ghVersions(x,link){
 const saved=ghSavedTags(x.repo);
 return '<section class="ghVersions" aria-label="Release selection"><div class="ghVersionHead"><b>Choose a release</b>'+
  (saved.length?'<select id="ghRecent" aria-label="Choose a saved tag"><option value="">Saved tags ('+saved.length+')</option>'+saved.map(r=>'<option value="'+esc(r.tag)+'">'+esc(r.tag)+(r.observation?.available?'':' · unavailable')+'</option>').join('')+'</select>':'')+'</div>'+
  '<div class="ghSwitch" role="group" aria-label="Release type"><button type="button" id="ghStable">Latest stable</button><button type="button" id="ghSpecific">Specific tag</button></div>'+
  '<form id="ghTagForm"><label for="ghTag">Exact tag · case sensitive</label><input id="ghTag" value="'+esc(link.tag)+'" autocomplete="off" spellcheck="false" placeholder="e.g. v1.2.3" maxlength="181"></form>'+
  '<div id="ghCheck"></div></section>'
}
function ghBindVersions(base,files,link){
 const input=$('#ghTag'),stable=$('#ghStable'),specific=$('#ghSpecific'),recent=$('#ghRecent');
 function select(exact,focus=false){
    stable.setAttribute('aria-pressed',String(!exact));specific.setAttribute('aria-pressed',String(exact));
    $('#ghTagForm').hidden=!exact;
    const tag=exact?input.value:'',valid=!exact||ghValidTag(tag);
    input.setAttribute('aria-invalid',String(!!tag&&!valid));
    if(focus)input.focus({preventScroll:true});
    const file=tag&&tag===link.tag?link.file:'';
    gh.project={...link,repo:base.repo,tag,file};
    gh.reviewToken=null;
    const box=$('#ghCheck'),rows=$('#ghReleases'),signal=$('#ghSecurity');
    if(!valid){
       box.innerHTML='<small role="status">'+(tag?'Use letters, digits, dots, +, -, _ or / and up to 180 characters. Check for extra spaces or dots.':'Enter a tag or paste a release link on the GitHub page.')+'</small>';
       rows.innerHTML=signal.innerHTML='';return
    }
    const x=ghSelection(base,tag),review=x.review;
    gh.reviewToken=review?.token;
    const label=review?'Saved '+(exact?'tag':'latest')+' review · '+review.tag+' · '+stampText(review.at):exact?'No saved review for '+tag+'.':'Latest release has not been reviewed.';
    const action=canDiscover()?btn(exact?'gh-tag':'gh-latest',exact?'Review tag online':'Review latest online','cloud','soft'):state.preview||state.temporary?'':btn('network','Network settings','cloud','soft');
    box.innerHTML='<small role="status">'+esc(label)+'</small>'+
       (file?'<small>File filter · '+esc(file)+'</small>':'')+
       '<div class="actions spaced">'+action+'</div><small>'+(canDiscover()?'Check the request before it goes online. Adding a file to the queue is a separate step.':'Showing local records only. Online review requires Online mode.')+'</small>'+
       (x.observation?.available===false?'<p class="warning">The last check failed. Review again before adding files.</p>':'');
    signal.innerHTML=ghSignals(x,tag?files.filter(r=>r.tag===tag):files);
    function render(){
       rows.innerHTML=ghReleases(x,files,gh.project);
       $('#ghTarget').onchange=e=>{gh.platform=e.target.value;render();$('#ghTarget').focus({preventScroll:true})}
    }
    render()
 }
 stable.onclick=()=>select(false);specific.onclick=()=>select(true,true);
 input.oninput=()=>select(true);
 $('#ghTagForm').onsubmit=e=>{e.preventDefault();$('#ghCheck [data-act=gh-tag]')?.click()};
 if(recent)recent.onchange=()=>{if(recent.value){input.value=recent.value;recent.value='';select(true)}};
 select(!!link.tag)
}
async function ghOpen(link,reuse=false){
 const x=ghSource(link.repo),files=ghFiles(x),serial=++gh.serial;
 gh.project={...link,repo:x.repo};
 if(!reuse){
    gh.platform=link.target||(onLinux?'linux':'windows');gh.record=null;
 }else if(gh.record?.loading)gh.record=null;
 const id=files.find(r=>r.extra)?.id;
 const load=!!id&&!gh.record;
 if(load)gh.record={loading:true};
 const description=String(x.info?.text||'').slice(0,240);
 show('<div class="inside review ghProject"><div class="label">Local preview · GitHub</div><h2>'+esc(x.repo).replace('/','/<wbr>')+'</h2>'+
   (description?'<p>'+esc(description)+'</p>':'')+ghLinkInfo(link)+
   '<div class="actions spaced">'+btn('gh-plan','Plan offline files','list','primary')+followButton(x)+'</div>'+
   '<small>Choose guides and a source ZIP at a fixed commit. Review locally without downloading.</small>'+ghVersions(x,link)+
   '<div id="ghSecurity"></div><div id="ghReleases"></div><div id="ghMaterials">'+ghOffline(link)+'</div>'+
   '<div class="actions spaced">'+btn('close','Close')+'</div></div>');
 const host=$('#modal .ghProject');
 ghBindVersions(x,files,link);
 if(load){
    let record;
    try{record=await call('githubLocal',{id,op:'summary'})}
    catch{record={error:'The saved archive record is unreadable or inconsistent. Check the local folder.'}}
    if(serial!==gh.serial)return;
    gh.record=record;
    if(host.isConnected&&$('#modal').open)$('#ghMaterials').innerHTML=ghOffline(link)
 }
}
async function githubAction(a,id,b){
 if(a==='open')return ghOpen(githubLink(id));
 if(a==='paste'){
    const link=githubLink(finderTerm());
    const next=await data('/api/discover');
    if(!b.isConnected)return;
    feed=next;return ghOpen(link)
 }
 if(a==='reopen-plan'){
    const plan=feed.githubPlans?.[Number(id)];
    if(plan)ghPlanEditor(null,plan);
    return
 }
 if(!gh.project)return;
 if(a==='plan'){
    if(!$('#ghTagForm').hidden&&!ghValidTag(gh.project.tag))throw Error('Check the release tag or choose Latest stable.');
    ghPlanEditor(gh.project);
    return
 }
 if(a==='back')return ghOpen(gh.project,true);
 const x=ghSelection(ghSource(gh.project.repo),gh.project.tag);
 if(a==='latest'||a==='tag'){
    if(a==='tag'?!ghValidTag(gh.project.tag):!!gh.project.tag)throw Error('Check the selected release.');
    if(!canDiscover())throw Error('Online review is unavailable.');
    listingPrompt('github',x.repo,true,gh.project.tag);
    pendingListing.project={...gh.project};return
 }
 if(a==='choice'){
    if(!canDiscover()||!x.review||x.review.held||x.sourceHold)return;
    if(x.review.token!==gh.reviewToken)throw Error('This review changed. Reopen the project to check the files.');
    desk.activeReview=x.review;inspectChoice(x.review.options[Number(id)]);return
 }
 if(a==='guide'){
    const key=ghFiles(x).find(r=>r.extra)?.id;
    if(!key)return;
    b.disabled=true;
    try{
       const v=await call('githubLocal',{id:key,op:'guide'});
       if(!b.isConnected||!$('#modal').open)return;
       if(v.commit!==gh.record?.commit||v.guide?.sha256!==gh.record?.guide?.sha256||typeof v.guide?.text!=='string')throw Error('Guide record changed. Reopen the project.');
       show('<div class="inside review ghProject"><div class="label">Local guide · Plain text</div><h2>'+esc(x.repo).replace('/','/<wbr>')+'</h2><p>Matched the local checksum. Review instructions before use. This reader runs no commands or embedded content.</p>'+
          '<div class="actions">'+btn('gh-back','Back to project','left','soft')+'</div><pre class="ghText" tabindex="0" dir="ltr"></pre></div>');
       $('.ghText').textContent=v.guide.text.replace(/[\u202a-\u202e\u2066-\u2069]/g,'')
    }finally{b.disabled=false}
 }
}
