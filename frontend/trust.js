// Only local manifest and disk metadata are read until an explicit approval.
let pendingDownload=null,pendingListing=null,localEvidence=null;
const trustRow=(key,value,tone='')=>'<div class="trustRow"><small>'+esc(key)+'</small><span'+(tone?' class="'+tone+'"':'')+'>'+esc(value)+'</span></div>';
const fileRisk=path=>/\.gguf$/i.test(path)?'Model data · load only in a trusted runtime':/\.(exe|msi|msix|sh|cmd|bat|js|dll|ps1|py|appimage|com|scr|vbs|jar|apk|deb|rpm|run|whl|msp)$/i.test(path)?'Program or script':/\.(zip|7z|gz|xz|tgz|tar|rar|iso|bz2|zst)$/i.test(path)?'Archive · may contain programs':'Other file · contents untrusted';
function fileSecurityBox(f,index){
 const r=f.security||{}, bad=r.hold||f.nameRisk||f.evidence?.stage==='blocked';
 const date=at=>at?' · '+new Date(at*1000).toLocaleString():'';
 const type=({match:'Header matches the extension',unknown:'Unrecognized format',mismatch:'Header does not match the extension'})[r.format]||'Not checked';
 const av=({'no-alert':'No threats reported',attention:'Alert or scan error. Check Windows Security.',inconclusive:'Result unclear. Check Windows Security.'})[r.defender]||'No scan recorded by Vault';
 const complete=f.complete&&f.saved===f.asset.size&&!f.conflict;
 const reason=!complete?'Requires a complete file with no conflicts.':state.preview||state.temporary?'Open the regular app to check a file.':
   state.planner?.plan?'A schedule is active. Wait until it ends.':blockReason(true);
 const unavailable=typeof localEvidence==='undefined'||!localEvidence?.defenderAvailable;
 const offline=state.mode!=='online';
 const explanation=unavailable?'Microsoft Defender command unavailable on this PC.':offline?'Defender requires Online mode and a separate approval.':'Defender may use cloud protection. Review first.';
 return '<section class="fileInspect" data-inspect="'+index+'"><div class="label">'+icon('verify',16)+' Individual checks</div>'+
 (bad?'<strong class="warning">Keep this file closed. '+(f.nameRisk?'The filename could hide its type.':'Review this file and its source before use.')+'</strong>':
 r.defender==='inconclusive'?'<strong class="warning">Defender could not confirm the result.</strong>':r.stale?'<strong class="warning">File changed or unavailable. Check it again.</strong>':'')+
 '<div><b>File type</b><small>'+esc(type+date(r.checked))+'</small>'+
 (reason?'':'<p>Reads the first 4 KB or less offline.</p>'+btn('security-type','Check file type','search','soft',String(index)))+'</div>'+
 (onLinux?'<div><b>Virus scan</b><p>Vault can’t scan files on Linux. Use a scanner you trust, for example ClamAV.</p>':
 '<div><b>Microsoft Defender</b><small>'+esc(av+date(r.scanned))+'</small>'+
 (reason?'<p class="canCopy">'+esc(reason)+'</p>':'<p>'+explanation+'</p>'+(unavailable?'':offline?btn('network','Network settings','cloud','soft'):btn('security-review','Review Defender scan','verify','soft',String(index)))))+
 '</div><output aria-live="polite"></output></section>'
}
function fileProof(f,index,open,readOnly){
 const a=f.asset,e=f.evidence,filename=a.path.split('/').pop(),isBad=f.conflict||f.nameRisk||f.security?.hold||e?.stage==='blocked';
 const digest=f.mark===false?'Last check failed':f.conflict?'File conflict':f.mark===true?'Matched at last check':f.complete?'Present · unchecked':f.part?(f.saved===a.size?'All bytes saved · awaiting local check':'Partial · unchecked'):'Missing';
 const source=e?.stage==='blocked'?'Source conflict · keep on hold':e&&!e.current?'Past inspection only':e?.identity===true?(e.kind==='github'?'Owner and project IDs matched':'Repository ID matched'):'No confirmed identity match';
 const signature=e?.companions?.length?'Listed only · '+e.companions.join(', ')+' · unverified':Array.isArray(e?.companions)?'No matching signature listed':'No confirmed signature listing';
 return '<details class="trustFile" '+(open?'open':'')+'><summary><b>'+esc(filename)+'</b><small class="'+(isBad?'warning':'')+'">'+(f.security?.hold||f.nameRisk?'Review warning · ':'')+esc(digest)+' · '+size(a.size)+'</small></summary>'+
 (readOnly?fileSecurityBox(f,index)+'<details class="fileSources"><summary>Source, location &amp; checksum</summary>':'')+trustRow('Purpose',f.name+' · '+f.role)+trustRow('By extension',fileRisk(a.path))+trustRow('File size',a.size.toLocaleString()+' bytes')+
 trustRow('Source',a.url)+(f.mirrors||[]).filter(m=>m!==a.url).map(m=>trustRow('Mirror',m)).join('')+
 trustRow('Save to',f.destination)+trustRow('While saving',f.partial)+trustRow('Local bytes',f.saved.toLocaleString())+
 trustRow('File check',digest)+trustRow(a.method==='sha256'?'SHA-256 pin':'Git blob SHA-1',a.digest)+
 trustRow('Source history',source)+(e?.repo?trustRow('Repository',e.repo+' · '+e.tag)+trustRow('Inspected',stampText(e.at))+trustRow('License',e.license||'Unknown')+
 trustRow('Advisories',e.kind==='models'?'Outside this model check':e.reports==null?'No current record':e.reports+' project notices returned · up to 20'):'')+
 trustRow('Detached signatures',signature)+(readOnly?(f.authenticode?'':signerControls(f,index))+'</details>'+pinnedControls(f,index)+(f.authenticode?signerControls(f,index):''):'')+'</details>'
}
function trustView(view,readOnly,hold=false){
 const {plan,files}=view;
 const bytes=files.reduce((n,f)=>n+f.asset.size-f.saved,0);
 const programs=files.filter(f=>fileRisk(f.asset.path).startsWith('Program')).length;
 const bundles=files.filter(f=>fileRisk(f.asset.path).startsWith('Archive')).length;
 const checks=Object.values(view.checks||{});
 const blocked=checks.some(c=>c.level==='warning')||files.some(f=>f.evidence?.stage==='blocked'||f.conflict);
 const hosts=[...new Set(files.map(f=>f.asset.url.split('/')[2]))];
 const title=readOnly?'File security':plan?'Approve a schedule':'Approve a download';
 return '<div class="inside review trustView'+(readOnly?' fileReview':'')+'"><div class="label">'+(readOnly?'Local records':'Transfer review')+'</div><h2>'+title+'</h2>'+
 '<div class="trustHead"><strong>'+(readOnly?esc(files[0].name.split(' / ')[0]):size(bytes)+' remaining')+'</strong><small>'+files.length+' file'+(files.length===1?'':'s')+' · '+programs+' programs or scripts · '+bundles+' archives</small></div>'+
 (readOnly?'':approvalGlance(view,view.storeOnly?'store':'approval'))+
 (checks.length===1?(readOnly?checkPanel(checks[0]):'')+sourceChanges({provider:files[0].role==='GitHub'?'github':'models'},checks[0]):'')+
 (readOnly?(files.length>1?'<p>Expand any file to check its type'+(onLinux?'':' or review a Defender scan')+'.</p>':''):
 trustRow('From',hosts.join(', '))+trustRow('Archive',view.root)+trustRow('Limit',view.cap?size(view.cap)+'/s':'No speed cap')+
 (plan?trustRow('Daily window',clockText(plan.from)+' – '+clockText(plan.until)+' local · '+(plan.daily?size(plan.daily)+' target':'unlimited')):'')+
 '<p>'+(plan?'The saved schedule can start now if the window is open. It continues until completion, suspension or cancellation. ':'Vault saves this queue and can resume interrupted work on relaunch. ')+
 'Retries, listed mirrors and approved redirects can use extra data. Completed files and partials stay on disk. Nothing is installed or run.</p>')+
 (blocked&&!readOnly?'<p class="warning">'+approvalStop(view)+'</p>':'')+
 '<div class="trustList">'+files.map((f,i)=>fileProof(f,i,files.length===1&&(readOnly||!checks.length),readOnly)).join('')+'</div>'+
 (readOnly?'':'<p>Review expires in 10 minutes. Only approve sources you trust. Archives may contain code.</p>')+
 '<div class="actions spaced">'+btn('close',readOnly?'Close':plan?'Cancel':'Not now')+(readOnly||blocked||hold?'':btn('approveTransfer',plan?'Approve schedule':'Approve download','down','primary'))+'</div></div>'
}
async function reviewDownload(ids,plan=null,readOnly=false){
 pendingDownload=null;
 const fields=plan?{plan}:{ids};
 const view=await call(readOnly?'fileEvidence':'reviewDownload',fields);
 localEvidence=readOnly?view:null;
 if(!readOnly&&!Object.values(view.checks||{}).some(c=>c.level==='warning')&&!view.files.some(f=>f.conflict||f.evidence?.stage==='blocked'))pendingDownload={fields,token:view.token};
 show(trustView(view,readOnly))
}
async function approveTransfer(b){
 const approval=pendingDownload;
 if(!approval||!approval.token)throw Error('Reopen the selection for a fresh review.');
 const warned=approval.warned?{warned:$('#storeWarned')?.checked===true}:{};
 if(warned.warned===false)throw Error('Read the file warning and tick its box first.');
 b.disabled=true;pendingDownload=null;
 const {fields,token}=approval;
 if(!fields.plan&&networkBlock()){
    show('<div class="inside review"><h2>Download not started</h2><p>'+esc(networkBlock())+'</p>'+btn('close','Close')+'</div>');
    return
 }
 await call(fields.plan?'schedule':'fetch',{...fields,...warned,token,approved:true});
 if('onlySelected' in fields){for(const id of fields.ids)deck.chosen.delete(id);deck.tab='queue'}
 if(!fields.plan&&fields.ids.every(id=>by[id])){
   save('lastQueue',fields.ids);
   for(const id of fields.ids)storeView.chosen.delete(id);
   deck.tab='queue'
 }
 $('#modal').close();
 if(fields.storeOnly)storeStarted(fields.ids);
 else navigate('down');
 await refresh()
}
function metadataNotice(rows=''){
 return '<p>Size unknown, up to 6 MB per response. Only these details are saved, in Vault’s settings file. No program runs.</p>'+
  '<details class="techDetails"><summary>Technical details</summary>'+rows+trustRow('Save to',catalog.settingsFile||'Local vault.sqlite database')+'</details>'
}
function listingPrompt(source,term,release,tag=''){
 if(tag&&(!release||source!=='github'||!ghValidTag(tag)))throw Error('Check the release tag.');
 const github=source==='github';
 const endpoint=github?'https://api.github.com/'+(release?'repos/'+term:'search/repositories'):'https://huggingface.co/api/models'+(release?'/'+term+'?blobs=true':'');
 pendingListing={source,term,release,tag};
 show('<div class="inside review trustView"><div class="label">Online metadata</div><h2>'+(!release?'Refresh listings?':github?'Look up this release?':'Look up this model’s files?')+'</h2>'+
 trustRow('Website',github?'GitHub · api.github.com':'Hugging Face · huggingface.co')+(release&&github?trustRow('Version',tag?'Exact tag · '+tag:'Latest stable'):'')+trustRow(release?'Repository':'Search',term||'Popular listings')+
 '<p>'+(release?github?'GitHub will see your IP, the repository'+(tag?' and the requested tag. Check only this release, the project and public advisories. No fallback to latest.':'. Check the latest stable release, the project and public advisories.')+' No code, guides or assets will be downloaded.':'Read the public model record and file list.':'Send this search to the provider to update your saved results.')+'</p>'+
 metadataNotice(trustRow('Address',endpoint)+(release&&github?trustRow('Release',endpoint+'/releases/'+(tag?'tags/'+encodeURIComponent(tag):'latest'))+trustRow('Advisories',endpoint+'/security-advisories?state=published&per_page=20'):''))+'<div class="actions">'+btn('close','Cancel')+btn('approveListing','Check online','search','primary')+'</div></div>')
}
async function approveListing(b){
 const request=pendingListing;pendingListing=null;
 if(!canDiscover()||!request)throw Error('Review the source again in Online mode.');
 b.disabled=true;
 const {source,term,release}=request;
 if(release){
   try{await call('release',{source,repo:term,approved:true,...(request.tag?{tag:request.tag}:{})})}
   catch(err){
      if(request.project&&b.isConnected&&$('#modal').open){
         feed=await data('/api/discover');
         if(b.isConnected&&$('#modal').open)await ghOpen(request.project,true)
      }
      throw err
   }
 }
 else await call('refresh',{source,term,approved:true});
 feed=await data('/api/discover');
 if(typeof finder!=='undefined'){finder.cache=null;finder.failed=false;if(finderTerm())drawFinder()}
 if($('#modal').open&&b.isConnected){
    if(request.project&&source==='github'&&release&&request.project.repo===term)await ghOpen(request.project,true);
    else if(release)openSource(topicKey(source,term));else $('#modal').close()
 }
 if(['models','github','updates'].includes(page))mountDiscovery($('#panel'),page)
}
function signerControls(f,index){
 if(!f.authenticode)return trustRow('Embedded signature','Unsupported here · Windows EXE up to 512 MiB only');
 if(!f.complete||f.part)return trustRow('Embedded signature','Needs a complete local file');
 return '<div class="signerBox"><b>Windows signature</b><p>Reads this EXE once using cached Windows trust. No execution or online revocation check. Enter a certificate SHA-256 fingerprint you independently confirmed for this repository and release. Leave both fields blank to inspect only.</p>'+
 '<label>Trusted certificate fingerprint<input class="signPin" maxlength="64" autocomplete="off" spellcheck="false" placeholder="Optional · 64 hex characters"></label>'+
 '<label>Date confirmed (UTC)<input class="signDay" type="date" max="'+new Date().toISOString().slice(0,10)+'"></label>'+
 '<small>Vault accepts a confirmation up to 30 days old. This input and result are temporary.</small>'+
 '<p>'+btn('verifySigner','Check locally','verify','soft',String(index))+'</p><div class="signResult" aria-live="polite"></div></div>'
}
const signerMessages={
 'wrong-file':'File digest or size mismatch. Signature check stopped.',
 'wrong-signer':'Certificate fingerprint mismatch. Do not run this file.',
 'certificate-time':'Signing certificate is outside its current validity period. Publisher unconfirmed.',
 'no-signature':'No embedded signature found.',
 'unsupported':'Windows could not verify this file format.',
 'failed':'Windows could not establish trust from its local cache.',
 'stale':'A current independent reference is missing or out of date.',
 'unconfirmed':'Embedded signature passed the Windows check. No trusted fingerprint supplied.',
 'matched':'The file hash, Windows signature and supplied certificate fingerprint matched.'
};
async function verifyLocalSigner(b,index){
 const f=localEvidence?.files[Number(index)];
 if(!f||!f.authenticode)throw Error('Reopen File security.');
 const box=b.closest('.signerBox'),pin=box.querySelector('.signPin'),day=box.querySelector('.signDay'),result=box.querySelector('.signResult');
 const value=pin.value.trim();
 pin.oninput=day.oninput=()=>{result.textContent='Reference changed. Check again.'};
 if((value||day.value)&&(!/^[0-9a-f]{64}$/i.test(value)||!day.value||!day.checkValidity()))throw Error('Enter both a 64-character fingerprint and the confirmation date, or leave both blank.');
 b.disabled=pin.disabled=day.disabled=true;
 result.textContent='Reading file and checking Windows trust…';
 try{
  const x=await call('verifySigner',{id:f.item,index:Number(index),path:f.asset.path,digest:f.asset.digest,
     source:f.asset.url,pin:value,day:day.value?day.valueAsNumber/86400000:null});
  result.innerHTML='<strong>'+esc(signerMessages[x.status]||'Unknown result')+'</strong>'+
    trustRow('File SHA-256',x.digest?'Match':'Mismatch')+(x.code?trustRow('Windows code',x.code):'')+
    (x.fingerprint?trustRow('Observed signer',x.name||'Unknown')+trustRow('Certificate SHA-256',x.fingerprint):'')+
    (x.at?trustRow('Checked',stampText(x.at)):'')+
    '<p>Signing does not establish that code is harmless or prove ownership of a repository. No revocation update was requested.</p>';
  result.scrollIntoView({block:'nearest'})
 }catch(err){result.innerHTML='<p class="canCopy">'+esc(err.message)+'</p>'}
 finally{b.disabled=pin.disabled=day.disabled=false}
}
async function componentReport(){
 const list=await data('/components.json'),parts=x=>onLinux?x.linux:x.windows;
 const {native}=list,crates=list.crates.filter(x=>parts(x).length);
 const rows=crates.map(x=>'<details class="trustFile"><summary><b>'+esc(x.name)+' '+esc(x.version)+'</b><small>'+esc(x.license)+' · '+esc(parts(x).join(' + '))+'</small></summary>'+trustRow('Crates.io SHA-256',x.sha256)+'</details>').join('');
 show('<div class="inside review trustView"><div class="label">Local build · '+esc(catalog.version)+'</div><h2>Components &amp; licenses</h2>'+
 '<p>'+(onLinux?'Linux x64 build inventory. The window uses WebKitGTK from your system. The browser edition works without it. The reader is part of the service. No Python installation is needed.':'Windows x64 build inventory. Desktop needs an installed WebView2 runtime. The browser launcher works without it. Keep the native reader DLLs and their notices beside the service. No Python installation is needed.')+'</p>'+
 '<div class="trustHead"><strong>'+crates.length+' Rust packages'+(onLinux?'':' · '+native.length+' reader DLLs')+'</strong><small>'+(onLinux?'Linux Cargo lockfiles':'Windows Cargo lockfiles and bundled file hashes')+'</small></div>'+
 '<p>Includes transitive and build dependencies. The license labels come from package metadata. License texts are in '+joinPath('App','THIRD-PARTY-NOTICES.txt')+', which also lists any that are still missing. No current vulnerability feed was queried.</p>'+
 '<div class="trustList"><details class="trustFile"><summary><b>Reader runtime</b><small>libzim 9.8.2 · GPL · ICU 74 · Unicode license</small></summary>'+
 (onLinux?trustRow('Also inside','Xapian, Zstandard, xz, zlib'):native.map(x=>trustRow(x.name,x.sha256)).join(''))+'</details>'+rows+'</div><p>Downloaded tools and models have separate requirements. Review their source and license before use.</p>'+btn('close','Close')+'</div>')
}
function pinnedControls(f,index){
 if(!f.githubPin)return '';
 const source=f.githubPin;
 return '<section class="pinBox"><div class="label">Original release</div><b>'+esc(source.repo)+' · '+esc(source.tag)+'</b>'+
   '<p>Compare this exact file with GitHub’s release record. The original selection and checksum stay fixed.</p>'+
   (canDiscover()?btn('reviewPin','Review metadata request','search','soft',String(index)):'<small>Requires Online mode. Opening this record makes no external request.</small>')+'</section>'
}
function reviewPin(index){
 const f=localEvidence?.files[index];
 if(!f?.githubPin||!canDiscover())throw Error('Open the original file in Online mode.');
 const g=f.githubPin;
 show('<div class="inside review trustView"><div class="label">Public GitHub metadata</div><h2>Check the original release?</h2>'+
 '<div class="trustHead"><strong>'+esc(g.repo)+' · '+esc(g.tag)+'</strong><small>'+esc(f.asset.path.split('/').pop())+'</small></div>'+
 g.endpoints.map((url,i)=>trustRow(['Project','Exact release','Advisories'][i],url)).join('')+
 '<p>GitHub will see your IP address and these public requests. Response size is unknown, up to 6 MB each. Results stay in this window. The local network meter records usage.</p>'+
 '<p>No redirects, program files, keys or signatures. No code runs. Your queue stays unchanged.</p>'+
 '<div class="actions">'+btn('close','Cancel')+btn('confirmPin','Check metadata only','search','primary',String(index))+'</div></div>')
}
const pinLabels={
 'release-404':['Release not found','GitHub returned 404 for this exact tag. It may be unavailable or inaccessible. Keep the original on the checklist.'],
 'absent':['File not listed','The release exists but the expected filename was absent.'],
 'ambiguous':['Multiple matching names','Several listed assets have the same name. The original entry stays unchanged.'],
 'wrong-url':['Source mismatch','The reported filename or download URL differs from the original.'],
 'wrong-size':['Size mismatch','The listed byte count differs from the catalog.'],
 'wrong-digest':['Checksum mismatch','GitHub lists a different SHA-256 for this name. Do not substitute it.'],
 'no-digest':['No usable checksum','The release lacks a usable SHA-256 for this file.'],
 'unavailable':['Release needs review','The release or upload is ineligible for automatic comparison.'],
 'match':['Metadata matches','Repository, tag, filename, URL, size and SHA-256 agree. This checks the listing only. No file or publisher signature was verified.']
};
function pinResult(x,id){
 const [title,note]=pinLabels[x.status]||['Unknown result','No conclusion is available.'];
 return '<div class="inside review trustView"><div class="label">Original release · '+esc(stampText(x.at))+'</div><h2>'+title+'</h2><div class="trustHead"><strong>'+esc(x.repo)+' · '+esc(x.tag)+'</strong><small>'+esc(x.file)+'</small></div><p>'+note+'</p>'+
 trustRow('Expected',x.bytes.toLocaleString()+' bytes')+trustRow('SHA-256 pin',x.pin)+
 (x.reportedBytes!=null?trustRow('Reported size',x.reportedBytes.toLocaleString()+' bytes'):'')+
 (x.reportedDigest?trustRow('Listed SHA-256',x.reportedDigest):'')+
 trustRow('Account ID',x.ownerId)+trustRow('Project ID',x.projectId)+trustRow('Advisories',x.advisories==null?'Unavailable':x.advisories+' returned · project-wide')+
 '<p>Advisories may cover other versions. This check changes no files, jobs or sources.</p><div class="actions">'+btn('inspectLocal','Back to evidence','verify','soft',id)+btn('close','Close')+'</div></div>'
}
async function confirmPin(index,b){
 const f=localEvidence?.files[index];
 if(!f?.githubPin||!canDiscover())throw Error('Review the source again in Online mode.');
 b.disabled=true;b.textContent='Checking…';
 try{
    const x=await call('checkPinnedRelease',{approved:true,id:f.item,source:f.asset.url,path:f.asset.path,digest:f.asset.digest,endpoints:f.githubPin.endpoints});
    if($('#modal').open&&b.isConnected)show(pinResult(x,f.item))
 }finally{b.disabled=false;b.textContent='Check metadata only'}
}

let pendingScan=null;
async function securityAction(action,index,b){
 const view=localEvidence,f=view?.files?.[index];
 if(!f||!b.closest('#modal')||b.disabled)return;
 const target={id:f.item,index,path:f.asset.path,source:f.asset.url,digest:f.asset.digest};
 const dlg=$('#modal');
 const current=()=>dlg.open&&b.isConnected&&localEvidence===view;
 const msg=b.closest('.fileInspect,.scanReview')?.querySelector('output');
 const report=text=>{if(current()&&msg)msg.textContent=text};
 const old=b.innerHTML;
 b.disabled=true;
 try{
   if(action==='security-back'){pendingScan=null;return showInspection(view,index)}
   if(action==='security-review'){
     const review=await call('reviewDefender',target);
     if(!current())return;
     pendingScan={view,index,token:review.token};
     show('<div class="inside review scanReview"><div class="label">Microsoft Defender · One file</div><h2>Scan this file?</h2>'+
       '<div class="trustHead"><strong>'+esc(review.file)+'</strong><small>'+size(review.size)+'</small></div>'+
       trustRow('Location',review.destination)+
       '<p>Vault will ask Microsoft Defender to scan this file without opening it as a program. Large files can take a while.</p>'+
       '<p class="warning">Depending on your Windows settings, Defender may contact Microsoft or send samples. Windows protection can quarantine files. These actions are outside Vault’s network controls.</p>'+
       '<p>Vault requests a scan without repairs. It saves the result locally. A scan cannot guarantee a file is harmless.</p>'+
       '<output aria-live="polite"></output><div class="actions spaced">'+btn('security-back','Cancel','','',String(index))+btn('security-run','Scan this file','verify','primary',String(index))+'</div></div>');
     return
   }
   if(action==='security-run'){
     const permit=pendingScan;pendingScan=null;
     if(permit?.view!==view||permit.index!==index)throw Error('Reopen the scan review.');
     b.textContent='Scanning…';
     const cancel=dlg.querySelector('[data-act="security-back"]');
     if(cancel)cancel.disabled=true;
     report('Defender is working. Closing this dialog leaves the scan running.');
     await call('runDefender',{...target,token:permit.token,approved:true})
   }else if(action==='security-type'){
     b.textContent='Checking…';
     await call('checkHeader',target)
   }else return;
   report('Check recorded. Refreshing results…');
   const result=await call('fileEvidence',{ids:[f.item]});
   if(current())showInspection(result,index);
   await refreshShelf();
   if(page==='down')await loadDownloads();
   if(page==='health'){
     archiveReport=await data('/api/audit');
     if(page==='health'&&$('#inventory'))inventory()
   }
 }catch(e){
   if(current()&&msg){report(e.message);msg.classList.add('warning')}
   else throw e
 }finally{
   if(current()){
     const cancel=dlg.querySelector('[data-act="security-back"]');
     if(cancel){cancel.disabled=false;cancel.textContent='Back'}
     b.disabled=action==='security-run';b.innerHTML=old
   }
 }
}
function showInspection(view,index){
 localEvidence=view;
 show(trustView(view,true));
 const target=$('#modal [data-inspect="'+index+'"]');
 if(target){
    target.closest('details').open=true;
    target.scrollIntoView({block:'nearest'})
 }
}
