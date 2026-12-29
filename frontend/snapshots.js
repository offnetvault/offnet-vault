'use strict';

// All links are text. Only an explicit Check online consumes a one-use server review.
function ghPlanList(){
 if(feed.githubPlansUnavailable)return '<p class="warning">Saved plans could not be read. Check your profile backup. Projects and Downloads are still available.</p>';
 const plans=feed.githubPlans||[];
 if(!plans.length)return '';
 return '<section class="section ghPlans"><details><summary>Saved file plans · '+plans.length+'</summary>'+
  '<small>Only the selections are saved. Review again to check current storage and local copies.</small>'+
  plans.map((p,i)=>'<div class="ghAsset"><div><b>'+esc(p.repo)+'</b><small>'+esc(p.commit.slice(0,12))+
    (p.tag?' · '+esc(p.tag):'')+' · '+ghPlanCount(p)+'</small><small>'+esc(p.docs.join(' · '))+'</small></div>'+
    btn('gh-reopen-plan','Open plan','right','soft',String(i))+'</div>').join('')+'</details></section>'
}
function ghPlanCount(p){
 return [p.docs.length?p.docs.length+(p.docs.length===1?' document':' documents'):'',p.source?'Source ZIP':''].filter(Boolean).join(' + ')
}
function ghPlanContext(repo,reference,tag){
 return '<div class="ghPlanContext"><b>'+esc(repo)+'</b>'+
   (reference&&!/^[a-f0-9]{40}$/i.test(reference)?'<small>Ref in link · '+esc(reference)+' · Can change</small>':'')+
   (tag?'<small>Selected release · '+esc(tag)+'</small>':'')+'</div>'
}
function ghPlanEditor(link,draft=null,saved=link?null:draft){
 const repo=link?.repo||draft.repo,reference=link?.ref??draft.reference,tag=link?.tag??draft.tag;
 const pinned=/^[a-f0-9]{40}$/i.test(reference);
 const commit=draft?.commit||(pinned?reference.toLowerCase():'');
 const known=link&&gh.record?.commit;
 const linked=link&&['Documentation','Project file'].includes(link.kind)&&/\.(mdx?|txt|rst|adoc)$|(?:^|\/)(readme|licen[cs]e|notice|copying)$/i.test(link.path)?link.path:'';
 const presets=[...new Set([linked,'README.md','LICENSE'].filter(Boolean))];
 const custom=(draft?.docs||[]).filter(path=>!presets.includes(path));
 function option(id,name,detail,checked){
    return '<label class="ghOption"><input type="checkbox" id="'+id+'"'+(checked?' checked':'')+'><span><b>'+esc(name)+'</b><small>'+esc(detail)+'</small></span></label>'
 }
 show('<div class="inside review ghProject ghPlan"><div class="label">GitHub · Local plan</div><h2>Plan offline files</h2>'+
   ghPlanContext(repo,reference,'')+
   '<p>Choose a fixed snapshot. This stays on your PC. Nothing enters Downloads.</p>'+
   '<form id="ghPlanForm"><label for="ghCommit"><b>Full commit ID</b></label>'+
   '<input id="ghCommit" class="ghField" aria-describedby="ghCommitHelp" spellcheck="false" autocomplete="off" maxlength="41" placeholder="Paste 40 hexadecimal characters" value="'+esc(commit)+'"'+(pinned?' readonly':'')+'>'+
   '<small id="ghCommitHelp">'+(pinned?'Taken from your link. Open another commit link to change it.':'Copy the full ID from the commit you want. A branch or release name can point to different code over time.')+'</small>'+
   (known&&!pinned?'<button type="button" class="soft" id="ghUseLocal">Use saved commit · '+esc(known.slice(0,12))+'</button>':'')+
   '<details class="ghCustom"'+(tag?' open':'')+'><summary>Include a release · optional</summary>'+
   '<label for="ghPlanTag">Exact release tag</label><input class="ghField" id="ghPlanTag" autocomplete="off" spellcheck="false" maxlength="181" value="'+esc(tag)+'" placeholder="e.g. v1.2.3">'+
   '<small>After a separate online check, compare a release file with this snapshot. Clear the tag for a snapshot alone.</small></details>'+
   '<fieldset><legend>Files to review</legend>'+
   presets.map((path,i)=>option('ghDoc'+i,path,path===linked?(pinned?'Guide from your commit link':'From your link · Check the path if the branch contains a slash.'):path==='LICENSE'?'Proposed license path':'Proposed introduction and setup notes',draft?.docs.includes(path))).join('')+
   option('ghZip','Source ZIP','Project files at this commit, without Git history',draft?.source)+
   '<details class="ghCustom"'+(custom.length?' open':'')+'><summary>Other document paths</summary>'+
   '<label for="ghDocPaths">One path per line, up to eight documents in total</label>'+
   '<textarea id="ghDocPaths" class="ghField" rows="3" autocomplete="off" spellcheck="false" maxlength="1610" placeholder="docs/setup.md&#10;COPYING">'+esc(custom.join('\n'))+'</textarea>'+
   '<small>Use simple file names with .md, .mdx, .rst, .txt or .adoc. README, LICENSE, LICENCE, NOTICE and COPYING also work.</small></details></fieldset>'+
   '<small>This step uses local records only. Check the exact spelling of every path.</small>'+
   '<p id="ghPlanNote" role="status"></p><div class="actions"><button class="primary" id="ghReviewPlan" type="submit">Review plan</button>'+
   (link?btn('gh-back','Back to project','left','soft'):btn('close','Close'))+'</div></form>'+
   (saved?'<details class="ghOther"><summary>Remove saved plan</summary><p>Only this selection will be removed from your profile. Your files and queue stay as they are.</p><button id="ghForget" class="soft">Remove this plan</button></details>':'')+'</div>');
 const form=$('#ghPlanForm'),pin=$('#ghCommit'),note=$('#ghPlanNote'),review=$('#ghReviewPlan');
 let busy=false;
 const collect=()=>({repo,reference,tag:$('#ghPlanTag').value,commit:pin.value.trim().toLowerCase(),source:$('#ghZip').checked,
    docs:[...presets.filter((_,i)=>$('#ghDoc'+i).checked),...$('#ghDocPaths').value.split('\n').filter(v=>v.trim())]});
 function update(){
   const p=collect(),valid=/^(?!0{40}$)[a-f0-9]{40}$/.test(p.commit);
   const error=p.tag&&!ghValidTag(p.tag)?'Check the exact tag or clear it.':!valid?'Enter the full 40-character commit ID.':!p.source&&!p.docs.length?'Choose at least one file.':p.docs.length>8?'Choose up to eight documents.':'';
   pin.setAttribute('aria-invalid',String(!!p.commit&&!valid));
   review.disabled=busy||!!error;
   note.textContent=error||ghPlanCount(p)+' selected'
 }
 if($('#ghUseLocal'))$('#ghUseLocal').onclick=()=>{pin.value=known;update();pin.focus()};
 if(saved)$('#ghForget').onclick=e=>ghChangePlan('forgetPlan',saved,e.currentTarget);
 form.oninput=update;update();
 form.onsubmit=async e=>{
    e.preventDefault();
    if(review.disabled)return;
    const p=collect();
    busy=review.disabled=true;
    try{
       const result=await call('githubLocal',{op:'reviewPlan',plan:p});
       if(form.isConnected&&$('#modal').open&&JSON.stringify(p)===JSON.stringify(collect()))ghPlanReview(result,link,saved)
    }catch(error){if(form.isConnected)note.textContent=error.message}
    finally{
       busy=false;
       if(form.isConnected){
          if(JSON.stringify(p)!==JSON.stringify(collect()))update();
          else review.disabled=false
       }
    }
 };
 if(!pin.value)pin.focus({preventScroll:true})
}
async function ghChangePlan(op,plan,button){
 button.disabled=true;
 try{
    const plans=await call('githubLocal',{op,plan,approved:true});
    feed.githubPlans=plans;
    const list=$('#ghSavedPlans');
    if(list){list.innerHTML=ghPlanList();if(list.firstChild)list.querySelector('details').open=true}
    if(button.isConnected)$('#modal').close();
    toast(op==='savePlan'?'Plan saved under GitHub · Library projects':'Plan removed. Files unchanged.')
 }catch(error){button.disabled=false;toast(error.message)}
}
function ghPlanBytes(n){
 return size(n)+' ('+n.toLocaleString()+' bytes)'
}
function ghPlanFile(f,remote){
 const status={present:'Already in Vault · by size',different:'Different revision',related:'Saved branch guide · Commit unconfirmed',unknown:'No matching local record',missing:'Missing from Vault',changed:'Local size changed'}[f.status];
 return '<article class="ghPlanFile"><b>'+esc(f.name)+'</b><small>'+esc(status)+' · '+
   (remote?.bytes!=null?'Listed size '+ghPlanBytes(remote.bytes):f.bytes==null||remote?'Size unknown':f.bytes.toLocaleString()+' bytes on record')+' · Limit '+ghPlanBytes(f.limit)+'</small>'+
   (remote?'<small class="'+(remote.status==='listed'?'':'warning')+'">'+esc(ghDocResult[remote.status]||'Check this path')+'</small>':'')+
   (remote?.blob?'<details><summary>Git blob ID</summary><code>'+esc(remote.blob)+'</code><small>Git object reference only. This is separate from a publisher checksum.</small></details>':'')+
   (f.localFile?'<small>Local record · '+esc(f.localFile)+(f.localRef?' · '+esc(f.localRef):'')+'</small>':'')+
   (f.over&&remote?.status!=='over'?'<p class="warning">Above the proposed limit. Review a smaller file.</p>':'')+
   (f.occupied?'<p class="warning">Destination or partial already exists. Keep it intact and check for a duplicate.</p>':'')+
   '<small>Proposed destination</small><code>'+esc(f.destination)+'</code>'+
   '<details><summary>File request · '+esc(f.url.split('/')[2])+'</summary><code>'+esc(f.url)+'</code></details></article>'
}

const ghDocResult={
 listed:'Listed as a regular file at this commit',missing:'Missing at this commit',
 case:'Capitalization differs. Check the path.',ambiguous:'Multiple paths share this name on Windows.',
 unsupported:'Unsupported entry. Check for a link, directory or executable.',
 over:'Above the document limit',unknown:'Listed without a size'
};
const ghTreeHints={
 submodule:'Submodules may require separate repositories.',
 attributes:'Check .gitattributes for Git LFS pointers. Large file contents are unconfirmed.',
 container:'Container files found. Check the required images.',
 python:'Python project files found. Check Python and its packages.',
 node:'JavaScript package files found. Check the runtime and packages.',
 rust:'Cargo.toml found. Check the Rust toolchain and crates.'
};
function ghCheckSummary(p,c,fresh){
 if(!c)return '<p>Commit and paths unconfirmed. Review the proposed requests to check them with GitHub.</p>';
 const issues=c.docs.filter(d=>d.status!=='listed').length;
 const changed=(label,id)=>id&&id!==p.commit?'<p class="warning">'+label+' points to a different commit. Your pin is unchanged.</p><code>'+esc(id)+'</code>':'';
 return '<section class="ghOrigin" id="ghPlanEvidence"><b>'+(fresh?'GitHub check':'Previous check')+' · '+esc(stampText(c.at))+'</b>'+
   '<small>Commit found · '+(p.docs.length?c.docs.filter(d=>d.status==='listed').length+' of '+p.docs.length+' documents within limits':'Source ZIP size unknown')+'</small>'+
   (issues?'<small class="warning">Check the highlighted paths before relying on this plan.</small>':'')+
   (c.archived?'<p class="warning">The repository is archived.</p>':'')+
   (c.branchMissing?'<p class="warning">Branch unavailable. The commit stays pinned.</p>':changed('Branch',c.branchCommit))+
   (c.branchCommit===p.commit?'<small>Branch matched the fixed commit.</small>':'')+
   (p.tag?c.tagCommit===p.commit?'<small>Release tag matched the fixed commit.</small>':changed('Release tag',c.tagCommit):'')+
   (c.releaseBlocked?'<p class="warning">This release is unavailable or conflicts with previous evidence. Review the source separately.</p>':'')+
   '<details><summary>Repository and tree IDs</summary><small>Owner ID / repository ID · '+esc(c.sourceId)+'</small><code>'+esc(c.tree)+'</code>'+
   '<small>'+c.received.toLocaleString()+' metadata bytes received. A tree listing does not verify file contents.</small></details></section>'
}
function ghPlanBudget(result,release){
 const remote=result.check?.docs||[];
 let known=release?.bytes||0,unknown=0,maximum=known;
 for(const f of result.files){
    if(f.status==='present')continue;
    const doc=remote.find(v=>v.name===f.name);
    const n=doc?doc.bytes:f.bytes;
    if(n==null)unknown++;else known+=n;
    maximum+=f.limit
 }
 return '<b>'+ghPlanCount(result.plan)+(release?' + 1 release file':'')+'</b><small>Additional files · '+known.toLocaleString()+' known bytes · '+unknown+' unknown sizes</small>'+
   '<strong>Up to '+size(maximum)+'</strong><small>'+maximum.toLocaleString()+' bytes at the proposed limits. Excludes metadata and matching copies already on disk. Missing and oversized selections need revision.</small>'
}
function ghPlanRelease(result,release){
 const p=result.plan;
 if(!p.tag||!release||result.check?.tagCommit!==p.commit||result.check?.releaseBlocked)return '';
 const options=release.options||[];
 const files=ghFiles(ghSource(p.repo));
 const choices=options.map((x,i)=>{
    const f=x.files[0],leaf=f.path.split('/').pop();
    const exists=files.some(r=>r.id===x.id||r.tag===p.tag&&r.f.path.split('/').pop()===leaf)||findDuplicate(x);
    return '<option value="'+i+'"'+(exists?' disabled':'')+'>'+esc(leaf)+' · '+size(f.size)+(exists?' · Already listed':'')+'</option>'
 });
 return '<section class="ghVersions"><b>Release · '+esc(p.tag)+'</b>'+
   (choices.length?'<label for="ghAssetPick"><small>Compare one eligible release file with this plan</small></label>'+
    '<select id="ghAssetPick" class="ghField"><option value="">No release file selected</option>'+choices.join('')+'</select>':
    '<small>No eligible release files with a published checksum.</small>')+
   '<small>Only the release file can enter Downloads. Documents and source stay in the plan.</small>'+
   '<div id="ghAssetSummary"></div></section>'
}
function ghBindRelease(result,release){
 const picker=$('#ghAssetPick');if(!picker)return;
 picker.onchange=()=>{
   const item=picker.value===''?null:release.options[Number(picker.value)];
   $('#ghCombinedBudget').innerHTML=ghPlanBudget(result,item);
   const target=$('#ghAssetSummary');
   if(!item){target.innerHTML='';return}
   const f=item.files[0],destination=result.githubRoot?result.githubRoot.replace(/[\\/]$/,'')+'\\'+f.path.replaceAll('/','\\'):'Check Storage before adding';
   target.innerHTML='<small>'+esc(ghPlatform(f.path.split('/').pop(),gh.platform).label)+' · Published SHA-256</small><code>'+esc(f.digest)+'</code>'+
     '<small class="canCopy">'+esc(f.url)+'</small><small>Proposed release destination</small><code>'+esc(destination)+'</code><div class="actions spaced"><button id="ghReleaseOnly" class="soft">Review release only</button></div>';
   $('#ghReleaseOnly').onclick=()=>{
       if(!canDiscover()||!$('#modal').open)return;
       if(!ghSavedTags(release.repo).some(v=>v.token===release.token&&v.observation?.available)){
          toast('The release review changed. Check the plan again.');return
       }
       desk.activeReview=release;
       inspectChoice(item)
   }
 }
}
function ghPlanReview(result,link,saved,fresh=false,release=null,problem=''){
 const p=result.plan,x=ghSelection(ghSource(p.repo),p.tag),c=result.check;
 const already=feed.githubPlans?.some(v=>JSON.stringify(v)===JSON.stringify(p));
 const conflict=x.review?.held||x.sourceHold||x.review?.continuity?.stage==='blocked';
 const writable=!state.preview&&!state.temporary&&!feed.githubPlansUnavailable;
 const online=canDiscover()&&!state.temporary;
 const hints=(c?.hints||[]).map(k=>ghTreeHints[k]).filter(Boolean);
 show('<div class="inside review ghProject ghPlan"><div class="label">GitHub · File plan</div><h2>Review offline files</h2>'+
   ghPlanContext(p.repo,p.reference,p.tag)+'<small>Fixed commit</small><code>'+esc(p.commit)+'</code>'+
   (result.previous&&result.previous.toLowerCase()!==p.commit?'<small>Previous snapshot · '+esc(result.previous)+'</small>':'')+
   (problem?'<p class="warning" role="alert">'+esc(problem)+' No files were queued. Earlier results are historical.</p>':'')+
   (result.historyUnavailable?'<p class="warning">Previous metadata checks could not be read.</p>':'')+
   ghCheckSummary(p,c,fresh)+
   (online?'<div class="actions spaced"><button class="soft" id="ghReviewRequests">Review GitHub requests</button></div><small>Check the request list first. Nothing goes online yet.</small>':
    '<small>Online metadata checks require Online mode in the regular app.</small>')+
   (fresh&&release&&release.observation?.available?ghPlanRelease(result,release):!fresh&&p.tag?'<small>Compare eligible release files after an online check of the exact tag.</small>':'')+
   '<div id="ghCombinedBudget" class="ghBudget">'+ghPlanBudget(result,null)+'</div>'+
   result.files.map(f=>ghPlanFile(f,c?.docs?.find(d=>d.name===f.name))).join('')+
   '<h3>Publisher &amp; integrity</h3><p>Repository owner · '+esc(p.repo.split('/')[0])+'. Identity unconfirmed. No independent publisher checksum or signature for these documents or source ZIP. Local records and sizes cannot prove origin or safety.</p>'+
   (conflict?'<p class="warning">Saved release evidence has a conflict. Review the source before taking any further action.</p>':'')+
   (hints.length?'<div class="ghOrigin"><b>Setup clues from the file list</b>'+hints.map(h=>'<small>'+esc(h)+'</small>').join('')+'</div>':'')+
   ghRequirements(p.repo,true)+
   '<p>'+(feed.githubPlansUnavailable?'Saved plans could not be read. Check your profile backup.':!writable?'Preview only. Open the regular app to save a plan.':already?'This selection is already saved.':'Save document paths, the commit, source choice and tag in this profile. Release file selection is for this review only.')+' Saving a plan starts no transfer.</p>'+
   '<div class="actions">'+(writable&&!already?'<button id="ghSavePlan" class="primary">Save plan</button>':'')+
   '<button id="ghEditPlan" class="soft">Edit selection</button>'+btn('close','Close')+'</div></div>');
 ghBindRelease(result,release);
 $('#ghEditPlan').onclick=()=>ghPlanEditor(link,p,saved);
 if($('#ghSavePlan'))$('#ghSavePlan').onclick=e=>ghChangePlan('savePlan',p,e.currentTarget);
 if(online)$('#ghReviewRequests').onclick=e=>ghRequestReview(result,link,saved,e.currentTarget)
}
async function ghRequestReview(result,link,saved,button){
 const p=result.plan;
 button.disabled=true;
 let permit;
 try{permit=await call('reviewGithubPlan',{plan:p})}
 catch(error){button.disabled=false;toast(error.message);return}
 if(!button.isConnected||!$('#modal').open)return;
 show('<div class="inside review ghProject ghPlan"><div class="label">Online metadata · GitHub</div><h2>Check this snapshot?</h2>'+
   ghPlanContext(p.repo,p.reference,p.tag)+'<code>'+esc(p.commit)+'</code>'+
   '<p>GitHub will see your IP address, project, commit and any branch or tag shown. Vault compares document paths locally with the file listing. It requests no document contents, ZIPs or programs.</p>'+
   '<div class="ghBudget"><b>Up to '+permit.requests.length+' requests · api.github.com</b><small>Response sizes unknown. Total limit of '+permit.limit.toLocaleString()+' bytes. No redirects.</small></div>'+
   '<p>Vault keeps up to 24 recent check summaries here, including selected paths and size evidence.'+(p.tag?' A matching tag refreshes its release review and public advisories. A failed check disables that tag review. The tag object request uses the ID returned for an annotated tag. A mismatched tag stops the release and advisory requests.':'')+' Nothing enters Downloads.</p>'+
   '<small>Saved metadata</small><code>'+esc(catalog.settingsFile||'Local vault.sqlite')+'</code>'+
   '<h3>Requests in order</h3>'+permit.requests.map(url=>'<code class="ghEndpoint">'+esc(url)+'</code>').join('')+
   '<p id="ghCheckStatus" role="status">Approval expires in five minutes and covers this selection once.</p>'+
   '<div class="actions"><button id="ghCheckNow" class="primary">Check online</button><button id="ghGoBack" class="soft">Back to plan</button></div></div>');
 const now=$('#ghCheckNow'),back=$('#ghGoBack');
 back.onclick=()=>ghPlanReview(result,link,saved);
 now.onclick=async()=>{
    if(now.disabled||!canDiscover())return;
    now.disabled=back.disabled=true;
    $('#ghCheckStatus').textContent='Checking GitHub metadata…';
    try{
        const v=await call('checkGithubPlan',{plan:p,token:permit.token,approved:true});
        if(!now.isConnected||!$('#modal').open)return;
        const current=await call('githubLocal',{op:'reviewPlan',plan:p});
        if(p.tag)feed=await data('/api/discover');
        if(now.isConnected&&$('#modal').open)ghPlanReview({...current,check:v.check},link,saved,true,v.release)
    }catch(error){
        if(p.tag&&now.isConnected&&$('#modal').open){
           try{feed=await data('/api/discover')}catch{}
        }
        if(now.isConnected&&$('#modal').open)ghPlanReview(result,link,saved,false,null,error.message)
    }
 }
}
