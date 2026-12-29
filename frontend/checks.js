'use strict';
// Status comes from the same local Rust checks used at approval and resume.
// In particular, the presence of a hash in the listing never earns a pass.
// One vocabulary for every screen: [tone, symbol, label, effect]. Red means an
// existing rule stops the download. Amber is advice and leaves the choice open.
// Drive problems and absent records are neutral. They are not security results.
const checkStates={
 blocked:['warning','✕','Download blocked','Vault stops this'],
 drive:['drive','⇄','Drive offline','Storage, not security'],
 unchecked:['unchecked','?','Not checked yet','No saved result'],
 loading:['unchecked','…','Checking records','Reading'],
 unavailable:['unchecked','?','Records unavailable','No saved result'],
 closed:['caution','!','Keep closed','Advice · your choice'],
 review:['caution','!','Review first','Advice · your choice'],
 pending:['ready','↓','File check pending','Checked after download'],
 unverified:['ready','i','Not verified yet','Local check available'],
 passed:['passed','✓','Integrity passed','Checksum only']
};
const checkOrder=Object.keys(checkStates);
// The warning level keeps every existing approval gate closed. Only the words
// change when no check exists, because an absent record is not a finding.
const missingCheck=Object.freeze({level:'warning',reason:'unchecked',status:'unknown',missing:true});
function sourceConflict(c){return ['blocked','changed'].includes(c?.source)||c?.comparison?.state==='blocked'}
function checkState(c){
 if(!c?.level||c.missing)return 'unchecked';
 const tone=checkTone(c);
 // A disconnected drive must not hide a conflict already on record.
 if(tone==='warning')return c.reason==='disconnected'&&!sourceConflict(c)&&!c.nameRisk?'drive':'blocked';
 if(tone==='caution')return c.reason!=='pending'?'review':c.status==='on disk'?'unverified':'pending';
 return tone==='ready'?'pending':'passed'
}
function checkTone(c){
 if(sourceConflict(c))return 'warning';
 if(c.level==='caution'&&c.ready===true&&c.reason==='pending'&&c.source==='matched'&&['queued','partial'].includes(c.status))return 'ready';
 return ['passed','warning','caution'].includes(c.level)?c.level:'warning'
}
function evidenceCount(n){return Number.isSafeInteger(n)&&n>=0?n.toLocaleString('en-US'):''}
function popularityLine(c,software=false){
 if(c.source!=='matched')return '';
 const d=evidenceCount(c.community?.downloads),likes=evidenceCount(c.community?.stars);
 return [!software&&d?d+' downloads':'',likes?likes+(software?' stars':' likes'):''].filter(Boolean).join(' · ')
}
function communityPanel(c,code){
 const stats=popularityLine(c,code);
 const observed=c.inspected?new Date(c.inspected*1000).toLocaleDateString(undefined,{year:'numeric',month:'short',day:'numeric'}):'';
 return '<section class="marketInfo"><div><span>Repository activity</span><small>'+esc(observed?'Saved '+observed:'No dated record')+'</small></div><strong>'+esc(stats||'No saved activity counts')+'</strong>'+
   '<small>Counts cover the repository. They cannot establish safety or how many people used this file.</small></section>'
}
function integrityText(c){
 return c.status==='verified'?'Passed · Every part matched its saved checksum.':
   c.status==='conflict'?'Failed or conflicting files. Keep them closed.':
   c.status==='on disk'?'Unchecked · Use Verify locally to read the saved files.':
   c.status==='legacy split part'?'Incomplete set · Select all required parts.':
   c.status==='partial'?'Pending · Vault checks the complete file after resume.':
   'Pending · Vault checks every file after download.'
}
function fileSummary(c,kind){
 const files=c.security||[],seen=files.filter(r=>r?.[kind]);
 if(files.some(r=>r?.stale))return 'File changed or unavailable. Recheck the affected part.';
 if(kind==='format'&&c.nameRisk)return 'Potentially misleading filename. Keep closed.';
 if(kind==='defender'&&files.some(r=>r?.scanHold))return 'Needs attention. Check Windows Security before use.';
 if(!seen.length)return kind==='format'?'Not checked yet':'No scan recorded by Vault';
 const labels=kind==='format'?{match:'Header matched',unknown:'Unrecognized',mismatch:'Mismatch'}:
    {'no-alert':'No threats reported',attention:'Alert or scan error',inconclusive:'Inconclusive'};
 return Object.entries(labels).map(([key,label])=>{
    const n=seen.filter(r=>r[kind]===key).length;
    return n?label+(files.length>1?' · '+n+' of '+files.length:''):''
 }).filter(Boolean).join(' / ')
}
// The comparison is read-only. Saved observations never trigger a provider
// request. Keep each statement scoped to its source, version and file set.
function reviewDate(t){
 if(!Number.isSafeInteger(t)||t<1||t>8640000000000)return 'No date recorded';
 return new Date(t*1000).toLocaleDateString(undefined,{month:'short',day:'numeric',year:'numeric'})
}
function sourceSignals(m,c){
 const github=m.provider==='github',p=c.comparison||{},matched=c.source==='matched';
 const conflict=c.source==='blocked'||c.source==='changed'||p.state==='blocked';
 const idLabel=github?'Owner and repository IDs':'Repository ID';
 const listing=conflict?'Source conflict':p.available===false?'Latest lookup failed':
   p.latest&&c.revision&&p.latest!==c.revision?'Different version seen':
   c.source==='outdated'?'Inspection out of date':!matched?'No matching review':
   p.state==='first'?'First inspection':p.state==='new'?'New version seen':'Saved listing matches';
 const id=p.priorId&&p.priorId!==p.recordId?idLabel+' changed or disappeared':
    matched&&c.identity?idLabel+(github?' match':' matches')+' prior record':
    matched&&p.recordId?'First ID on file':'No confirmed ID match';
 const seen=matched&&c.inspected?reviewDate(c.inspected):p.reviewAt?reviewDate(p.reviewAt)+' · historical':'No matching inspection';
 const signature=!github?'Outside this model check':!matched?'No current record':
  p.legacySignatures?'Older record · listing unconfirmed':
  c.signatures==null?'Listing unavailable':c.signatures>0?'Listed · unverified':'No matching signature listed';
 const reports=matched?c.reports:null;
 const advisories=!github?'Outside this model check':!matched?'No current record':
  reports==null?'Advisory data unavailable':reports===0?'None returned at inspection':
  (reports>=20?'First 20':reports)+' project notice'+(reports===1?'':'s')+' · check affected versions';
 const neutral=['drive','unchecked'].includes(checkState(c));
 const stage=neutral?'review':c.level==='warning'||conflict?'stop':!matched||github||c.reason==='advisories'||c.reason==='stale'||c.reason==='unclear'?'review':c.status==='verified'?'checked':'listed';
 const title=neutral?checkStates[checkState(c)][2]:stage==='stop'?'Keep on hold':stage==='review'?'Review first':stage==='checked'?'Integrity passed':'Listing matched';
 const advice=neutral||stage==='stop'?checkCopy(c).advice:
    !matched?'Confirm the exact version with the publisher before proceeding.':
    c.reason==='unclear'||c.reason==='stale'||c.reason==='advisories'?checkCopy(c).advice:
    github?'Keep the software closed until you trust the publisher and check its signature.':
    c.status==='verified'?'The saved bytes matched. Check the file type and use a trusted model runtime.':
    'Confirm the uploader. Vault checks the finished file after download.';
 return {listing,id,seen,signature,advisories,stage,title,advice}
}
function sourceChanges(m,c){
 const p=c.comparison||{},sig=sourceSignals(m,c);
 const field={missing:'Missing from this listing',checksum:'SHA-256 changed',size:'Size changed',method:'Checksum type changed',url:'File address changed',count:'Number of parts changed'};
 const issue=(p.issues||[]).map(t=>'<p class="warning">'+esc(t)+'</p>').join('');
 const diffs=(p.differences||[]).map(d=>'<div class="changePart"><b>'+esc(d.name)+'</b><small>'+esc(field[d.field]||'Different file')+'</small>'+
   (d.field==='size'?trustRow('Expected',size(d.expectedSize))+trustRow('Listed',size(d.seenSize)):'')+
   (d.seenHash&&d.seenHash!==d.expectedHash?trustRow('Saved SHA-256',d.expectedHash)+trustRow('Listed SHA-256',d.seenHash):'')+'</div>').join('');
 const notices=(p.advisories||[]).map(a=>'<div class="changePart"><b>'+esc(a.id||'Project notice')+' · '+esc(a.severity||'Unrated')+'</b><small>'+esc(String(a.title||'No summary').slice(0,280))+'</small></div>').join('');
 const row=(key,value)=>value?trustRow(key,value):'';
 const same=p.matched!=null?p.matched+' of '+p.total+(p.total===1?' file matches':' files match'):'No same-version comparison';
 return '<div class="sourceChanges"><div class="changeHead"><strong>'+esc(sig.listing)+'</strong><small>'+esc(sig.seen)+'</small></div>'+
   '<small>'+esc(sig.id)+'. '+(m.provider==='github'?'An ID match tracks the same GitHub account and project.':'The repository ID alone cannot confirm the uploader.')+'</small>'+
   '<details '+(issue||diffs?'open':'')+'><summary>Compare saved records</summary>'+
   row('Your version',c.revision)+row('Previous inspection',p.previous)+(p.previousAt?row('Previous date',reviewDate(p.previousAt)):'')+
   row('Inspected version',p.reviewTag)+row('Last version seen',p.latest)+(p.checked?row('Last lookup',reviewDate(p.checked)+(p.available===false?' · Failed':'')):'')+
   row('File comparison',same)+row('Previous ID',p.priorId)+row('Inspected ID',p.recordId)+row('Release author',p.author)+
   (typeof p.fork==='boolean'?row('Repository',p.fork?'Fork':'Original repository'):'')+
   issue+diffs+(p.total-p.matched>6&&diffs?'<small>Showing the first six differences.</small>':'')+'</details>'+
   (notices?'<details class="noticeHistory"><summary>View project notices ('+p.advisories.length+')</summary><p>Check which versions are affected. The saved response covers up to 20 notices.</p>'+notices+'</details>':'')+'</div>'
}
function evidenceRows(m,c){
 const code=m.provider==='github',signals=sourceSignals(m,c),companions=c.comparison?.signatureNames;
 const signature=signals.signature+(companions?.length?' · '+companions.join(', '):'');
 return sourceChanges(m,c)+communityPanel(c,code)+'<div class="checkFacts">'+
    trustRow('File integrity',integrityText(c))+
    trustRow('File type',fileSummary(c,'format'))+
    trustRow('Antivirus',fileSummary(c,'defender'))+
    trustRow('Contents',code?'Software or archive · may contain code. Keep closed until you trust the publisher.':'Listed as GGUF · Vault saves the file without loading it.')+
    trustRow('Detached signature',signature)+trustRow('Advisories',signals.advisories)+
    trustRow('License',c.license||'No saved license')+'</div>'
}
// Two independent saved records, including completed or blocked items.
// Never change queue selection or issue a download token from this dialog.
function compareSources(rows,selected){
 const choices=rows.filter(r=>!r.original&&r.tab!=='removed'&&r.c);
 if(!choices.length)return;
 const all=[...choices.filter(r=>selected.has(r.id)),...choices.filter(r=>!selected.has(r.id))];
 const left=all[0],right=all.find(r=>r.info.provider!==left.info.provider&&selected.has(r.id))||
    all.find(r=>selected.has(r.id)&&r.info.repo!==left.info.repo)||all.find(r=>selected.has(r.id)&&r.id!==left.id)||
    all.find(r=>r.info.provider!==left.info.provider)||all.find(r=>r.info.repo!==left.info.repo)||all[1];
 const slots=right?[left,right]:[left];
 const choice=(r,i)=>'<label><small>'+['First item','Second item'][i]+'</small><select id="sourceChoice'+i+'">'+all.map((x,j)=>
   '<option value="'+j+'" '+(x===r?'selected':'')+'>'+esc((x.info.provider==='github'?'GitHub':'HF')+' · '+x.info.owner+' / '+x.info.title+' '+x.info.variant+' · '+size(x.x.bytes))+'</option>').join('')+'</select></label>';
 show('<div class="inside review sourceCompare"><div class="label">Saved records · Offline review</div><h2>Compare sources</h2>'+
   '<p>Compare queued and saved items. No online check runs here. A popular repository can still contain harmful files.</p>'+
   '<div class="sourcePick">'+slots.map(choice).join('')+'</div><div id="compareFacts" aria-live="polite"></div>'+
   '<div class="actions spaced">'+btn('close','Close')+'</div></div>');
 const picks=$$('.sourcePick select');
 function render(){
   const records=picks.map(sel=>all[Number(sel.value)]);
   const output=$('#compareFacts');
   if(records[0]===records[1]){output.innerHTML='<p>Choose two different items to compare.</p>';return}
   const signals=records.map(r=>sourceSignals(r.info,r.c));
   const cell=(label,fn)=>'<div class="sourcePair"><small>'+esc(label)+'</small>'+records.map((r,i)=>'<span>'+esc(fn(r,signals[i])||'No record')+'</span>').join('')+'</div>';
   output.innerHTML='<div class="sourceMatrix columns'+records.length+'">'+
    '<div class="compareTop">'+records.map((r,i)=>'<section class="sourceVerdict '+signals[i].stage+'"><small>'+esc(r.info.provider==='github'?'GitHub':'Hugging Face')+'</small><b>'+esc(r.info.repo)+'</b><strong>'+esc(signals[i].title)+'</strong><p>'+esc(signals[i].advice)+'</p></section>').join('')+'</div>'+
    cell('Selected item',r=>[r.info.title,r.info.variant,r.info.kind].filter(Boolean).join(' · '))+cell('Source',(r,v)=>v.listing)+cell('Inspected',(r,v)=>v.seen)+cell('Account or project',(r,v)=>v.id)+
    cell('Selected version',r=>r.c.revision)+cell('Latest seen',r=>r.c.comparison?.latest)+
    cell('Signature',(r,v)=>v.signature)+cell('Advisories',(r,v)=>v.advisories)+cell('File integrity',r=>integrityText(r.c))+
    cell('File type',r=>fileSummary(r.c,'format'))+cell('Antivirus',r=>fileSummary(r.c,'defender'))+
    cell('Repository activity',r=>popularityLine(r.c,r.info.provider==='github'))+cell('License',r=>r.c.license)+'</div>'+
    '<p>Matching a listing identifies the expected files. A checksum tests their contents. Neither verifies the publisher or scans for malware.</p>'
 }
 picks.forEach(sel=>sel.onchange=render);render()
}

let additionFilter='all';
function checkSignal(key){
 const [tone,mark,label]=checkStates[key];
 return '<span class="checkSignal '+tone+'" data-state="'+key+'"><span class="checkMark" aria-hidden="true">'+mark+'</span>'+label+'</span>'
}
// Speed helpers published next to a model, such as MTP/dflash-Model-Q4_K_M.gguf.
const helperFile=name=>/(^|\/)(mtp|dflash|draft|drafter)[-_.\/]/i.test(name);
function additionInfo(x){
 const model=x.role==='Models',path=x.name.split(' / ').pop(),name=model?path.split('/').pop():path,repo=x.link.split('/').slice(3).join('/');
 const vision=model&&/mmproj|projector/i.test(name),helper=model&&!vision&&helperFile(path);
 const quant=model&&name.match(/[-_.]((?:I?Q\d[\w_]*|B?F(?:16|32)))\.gguf$/i);
 const short=model?name.replace(/\.gguf$/i,'').replace(/^(mmproj|projector)[-_.]/i,'')
   .replace(/[-_.](I?Q\d[\w_]*|B?F(?:16|32))$/i,'').replace(/[-_.]UD$/,'').replace(/[-_]/g,' '):name;
 return {title:short||name,repo,owner:repo.split('/')[0],kind:vision?'Vision adapter':helper?'Helper file':model?'Model':'GitHub release',
   variant:quant?quant[1]:'',glyph:vision?'weights':model?'ai':'software',provider:model?'models':'github'}
}
function checkCopy(check){
 const {reason,status}=check;
 const matched=status==='verified';
 const file=reason==='source'&&!matched?'On hold until the source conflict is resolved.':matched?'Every part matched its saved checksum at the last check.':
    status==='conflict'?'File size, checksum or partial files conflict.':
    status==='on disk'?'On disk. Read the file again to check its contents.':
    status==='partial'?'Partially saved. The full file still needs checking.':
    status==='legacy split part'?'Only one part of a split model was selected.':
    'Vault will check each file against its saved checksum after download.';
 const messages={
  stale:['Check again','An earlier file inspection no longer applies. Reopen File security.'],
  unclear:['Scan inconclusive','Check Windows Security before using this file.'],
  filename:['Misleading filename','Keep this file closed. The name may hide the real extension.'],
  local:['File security warning','Keep this file closed. Open File security and check the affected file.'],
  conflict:['File conflict','Leave this file closed. Check the file evidence before making a repair.'],
  unchecked:['No saved check','Open the item to read its local records. This is not a warning or a clean result. Approval still needs a current check.'],
  disconnected:['Reconnect to continue','Reconnect the original drive and refresh Storage. Vault keeps your files assigned to that location. This is a storage problem, not a security finding.'],
  incomplete:['Missing parts','Open Find a model and select the complete set.'],
  source:['Source conflict','Download blocked. Check the original publisher and version before continuing.'],
  limited:['Source needs review','Check the publisher and exact version again before downloading or opening this file.'],
  advisories:['Security notices','Review the project notices first. They may affect other versions.'],
  software:[matched?'Hash matched · Review code':'May contain code','Check the publisher before use. Keep programs and archives closed until you trust their source.'],
  matched:['All files matched','The saved data matched at the last check. A checksum cannot prove the file is harmless.'],
  pending:status==='on disk'?['Verification needed','Use Verify locally to read every part on this drive.']:
          status==='partial'?['Check pending','Resume only if you recognize this source. Vault checks the finished files.']:
          ['File check pending','Vault checks the file after download. If you don’t recognize the uploader, pause here and check the source.']
 };
 const [summary,advice]=['blocked','changed'].includes(check.source)||check.comparison?.state==='blocked'?messages.source:messages[reason]||messages.limited;
 return {summary,advice,file}
}
function additionListRow(x,c){
 const m=additionInfo(x),copy=checkCopy(c);
 const stateLabel=({'verified':'Verified','queued':'Queued','on disk':'On disk','partial':'Partial','conflict':'Conflict','disconnected':'Drive offline','legacy split part':'Incomplete'})[c.status]||'Not checked yet';
 return '<article class="checkEntry" data-level="'+checkState(c)+'">'+
  '<div class="checkArt '+m.glyph+'">'+icon(m.glyph,21)+'</div>'+
  '<div class="checkName"><div><strong>'+esc(m.title)+'</strong>'+(m.variant?'<span>'+esc(m.variant)+'</span>':'')+'</div>'+
  '<small>'+esc(m.owner)+' · '+m.kind+' · '+stateLabel+'</small></div>'+
  '<div class="checkSize"><b>'+size(x.bytes)+'</b><small>'+x.files.length+(x.files.length===1?' file':' files')+'</small></div>'+
  '<div class="checkState">'+checkSignal(checkState(c))+'<small>'+(c.reason==='pending'&&c.status==='queued'&&c.source==='matched'?'Listing matched · file pending':copy.summary)+'</small></div>'+
  btn('extraRun','Review','right','soft',x.id,'Review '+m.title+' '+m.variant+' '+m.kind)+'</article>'
}
function additions(){
 if(!feed?.extras?.length)return '';
 const subset=feed.extras.filter(x=>typeof page==='undefined'||(page==='github'?x.role==='GitHub':page==='models'?x.role==='Models':true));
 if(!subset.length)return '';
 const found={};
 const rows=subset.map(x=>{
    const check=feed.checks?.[x.id]||missingCheck,key=checkState(check);
    found[key]=(found[key]||0)+1;
    return {x,check,key}
 });
 const counts={all:subset.length};
 for(const key of checkOrder)if(found[key])counts[key]=found[key];
 if(!counts[additionFilter])additionFilter='all';
 const filters=Object.keys(counts).map(k=>'<button class="soft" data-act="checkFilter" data-id="'+k+'" aria-pressed="'+(k===additionFilter)+'">'+
    (k==='all'?'All':checkSignal(k))+'<b>'+counts[k]+'</b></button>').join('');
 return '<section class="section additionList"><div class="checkHeading"><div><div class="label">Download checks</div><h2>Reviewed additions</h2></div>'+
  '<div class="checkFilters" role="group" aria-label="Filter by check result">'+filters+'</div></div>'+
  '<p>Review each source before downloading. Integrity means the saved files matched their checksums. It cannot guarantee safety.</p>'+
  '<div class="checkRows">'+(rows.filter(({key})=>additionFilter==='all'||key===additionFilter).map(({x,check})=>additionListRow(x,check)).join('')||
  '<p role="status">No items in this filter. Choose All to see the queue.</p>')+'</div></section>'
}
function filterAdditions(button,key){
 if(key!=='all'&&!checkStates[key])return;
 additionFilter=key;
 const host=button.closest('.additionList');
 const template=document.createElement('template');
 template.innerHTML=additions();
 const next=template.content.firstElementChild;
 if(!next)return;
 host.replaceWith(next);
 next.querySelector('[aria-pressed="true"]').focus({preventScroll:true})
}
function checkPanel(c){
 const copy=checkCopy(c),tone=checkTone(c);
 if(tone==='ready'){
   copy.summary='Saved source matches';
   copy.advice='Review the uploader before approving. Vault will compare the completed files with the saved SHA-256 checksums.'
 }
 return '<div class="checkPanel '+checkStates[checkState(c)][0]+'"><div>'+checkSignal(checkState(c))+'<b>'+copy.summary+'</b></div><p>'+copy.advice+'</p></div>'
}
function decisionHelp(m,c){
 const model=m.provider==='models';
 const tip=['drive','unchecked'].includes(checkState(c))?checkCopy(c).advice:c.level==='warning'?'Close this review. Check Source details for changes. Keep the existing files until you have confirmed the correct version.':
  model?'A community uploader can be different from the original model creator. If the name is unfamiliar, wait until you can confirm who published this copy.':
  'Software can contain scripts. Look for a verified publisher signature and check which versions the security notices cover before running anything.';
 return '<details class="decisionHelp"><summary>How do I decide?</summary><ol>'+
   '<li>Compare <b>'+esc(m.repo)+'</b> with the project you meant to save. Check the account before the slash. Similar names can belong to different people.</li>'+
   '<li>'+tip+'</li>'+
   '<li>Vault compares the saved bytes automatically. A match tells you the file arrived intact. It does not scan for malware.</li></ol></details>'
}
function additionDetails(x,c){
 const m=additionInfo(x);
 return '<div class="inside review sourceReview checkDetail"><div class="label">'+m.kind+' · '+size(x.bytes)+'</div>'+
  '<h2>'+esc(m.title)+(m.variant?' <span>'+esc(m.variant)+'</span>':'')+'</h2>'+
  '<div class="checkRepo">'+esc(m.provider==='models'?'Hugging Face':'GitHub')+' / <b>'+esc(m.repo)+'</b></div>'+
  checkPanel(c)+
  (c.location?trustRow('Folder',c.location):'')+
  (c.reason==='disconnected'?'':evidenceRows(m,c)+decisionHelp(m,c))+'<details class="checkTechnical"><summary>Files and SHA-256 checksums ('+x.files.length+')</summary>'+
  (c.revision?trustRow('Pinned version',c.revision):'')+(c.inspected?trustRow('Source checked',stampText(c.inspected)):'')+
  x.files.map(f=>'<div class="fileEvidence"><b>'+esc(f.path.split('/').pop())+' · '+size(f.size)+'</b><div class="hash">'+esc(f.url)+'</div><div class="hash">'+esc(f.digest)+'</div></div>').join('')+'</details>'+
  (typeof shelfData==='undefined'?'':attachedVision(x.id)+memorySummary(x.id))+additionActions(x,c,m)+'</div>'
}
function additionActions(x,c,m){
 if(c.reason==='disconnected')return '<div class="actions spaced">'+btn('page','Open Storage','drive','primary','storage')+btn('close','Close')+'</div>';
 const local=['on disk','verified'].includes(c.status);
 const blocked=checkTone(c)==='warning';
 const manager=typeof deckReason==='function';
 const reason=blocked?'':local?blockReason(true):manager?(deskHeld(x.id)?'Restore this item in Downloads first.':deckReason()):canDiscover()?blockReason():'Choose Online in Network settings to review a download.';
 const verify=local&&!blockReason(true)&&!state.last?.scan;
 const download=!blocked&&!local&&!reason;
 return (reason?'<p class="canCopy">'+esc(reason)+'</p>':'')+
  (local&&state.last?.scan?'<p>Finish the paused scan before starting another verification.</p>':'')+
  '<div class="actions spaced">'+(local&&typeof shelfData!=='undefined'?btn('folder','Open folder','folder','soft',x.id):'')+(verify?btn('checkExtra','Verify locally','verify','primary',x.id):'')+
  (m.kind==='Model'&&typeof desk!=='undefined'?btn('compareOne','Compare models','list','soft',x.id):'')+
  (local&&typeof libraryItem==='function'&&libraryItem(x.id)?.id===x.id?btn('addToGroup','Organize','folder','soft',x.id):'')+
  (typeof copyChoice==='function'&&verify&&c.status==='verified'&&!blocked&&!state.temporary&&!state.planner?.plan?btn('loc-from-item','Copy & switch','drive','soft',x.id):'')+
  (download?manager?deckButton('Download','download',x.id,'primary','down'):btn('extraStart','Review sources','down','primary',x.id):'')+
  (!local&&!blocked&&(!manager||state.mode==='offline')&&!canDiscover()&&!state.preview?btn('network','Network settings','cloud','soft'):'')+
  btn('openSource','Source details','search','soft',topicKey(m.provider,m.repo))+
  btn('inspectLocal','File security','verify','soft',x.id)+btn('close','Close')+'</div>'
}
async function reviewAddition(x){
 if(!x)throw Error('Reopen the saved queue to review this selection.');
 if(feed?.checks?.[x.id]?.reason==='disconnected')return show(additionDetails(x,feed.checks[x.id]));
 // Reread disk metadata on click. This never creates a download approval.
 const view=await call('fileEvidence',{ids:[x.id]});
 const check=view.checks?.[x.id];
 if(!check)throw Error('Reopen the queue. This file has no current check.');
 if(feed.checks && JSON.stringify(feed.checks[x.id])!==JSON.stringify(check)){
   feed.checks[x.id]=check;
   feed.status[x.id]=check.status;
   const current=$('.additionList');
   if(current)current.outerHTML=additions();
   if(typeof renderDeck==='function'&&typeof page!=='undefined'&&page==='down')renderDeck()
 }
 show(additionDetails(x,check))
}
function confirmExtraCheck(id){
 const x=feed.extras.find(t=>t.id===id);
 if(!x||blockReason(true)||state.last?.scan)throw Error('Reopen this review when the current job has finished.');
 show('<div class="inside review"><div class="label">Local only</div><h2>Verify saved files?</h2><p>Read '+size(x.bytes)+' from disk and compare every part with its saved SHA-256 checksum. Large files may take several minutes.</p><p>Nothing is downloaded, opened as a program or replaced.</p><div class="actions">'+
  btn('verifyExtra','Start verification','verify','primary',id)+btn('close','Cancel')+'</div></div>')
}
async function verifyExtra(id,b){
 if(!feed.extras.some(t=>t.id===id)||blockReason(true)||state.last?.scan)throw Error('Reopen this review when the current job has finished.');
 b.disabled=true;
 await post('verify',[id]);
 $('#modal').close();navigate('down');await refresh()
}

// 0.46.20 · Security at a glance. Display only: it reads the catalog entry,
// saved checks and at most one read-only fileEvidence snapshot per opened
// title. It never issues a review token, changes a selection, scans or grants
// permission. The review and Rust approval checks stay authoritative.
// Row tones: stop = an existing rule refuses the download, warn and review =
// advice, drive = storage. Keep stop for enforced results only.
function checkStat(c,stored=0){
 return c.status==='verified'?{state:'ready',verified:true,n:stored}:c.status==='on disk'?{state:'ready',n:stored}:
   ['partial','conflict','disconnected'].includes(c.status)?{state:c.status,n:stored}:{state:'missing',n:stored}
}
// Reviewed additions already carry their checks. Reuse them without a request.
function checkView(x,c){
 const done=['verified','on disk'].includes(c.status);
 return {summary:true,checks:{[x.id]:c},files:x.files.map((asset,i)=>({item:x.id,asset,security:c.security?.[i]||{},nameRisk:c.nameRisk===true,
   complete:done?[asset.size,0]:null,conflict:c.status==='conflict'}))}
}
function checkEvidence(x,c){
 if(!c?.source||c.source==='unknown')return [];
 const link=x.files[0].url.split('/'),matched=c.source==='matched',p=c.comparison||{};
 return [{repo:link.slice(3,5).join('/'),kind:link[2]==='github.com'?'github':'models',tag:c.revision,at:matched?c.inspected:p.reviewAt,
   current:matched,stage:sourceConflict(c)?'blocked':p.state,companions:p.signatureNames||[],reports:matched?c.reports:null}]
}
function glanceRows(x,s,view,where=''){
 const files=(view?.files||[]).filter(f=>f.item===x.id),c=view?.checks?.[x.id],own=c?checkState(c):'',offline=own==='drive'||s?.state==='disconnected';
 const direct=files.map(f=>f.evidence).filter(e=>e?.repo),ev=direct.length?direct:checkEvidence(x,c);
 const n=x.files.length,plural=n===1?' file':' files',saved=Number(s?.n)||0,onDisk=s?.state==='ready',rows=[];
 const row=(check,tone,word,text)=>rows.push({check,tone,word,text});
 const known=view&&!view.failed;
 if(offline)row('Storage','drive','Drive offline','Reconnect the assigned drive and refresh Storage. Vault can’t read or save these files until then. This is not a security finding.');
 // Source and version
 if(files.some(f=>f.evidence?.stage==='blocked')||sourceConflict(c))
   row('Source & version','stop','Conflict','A publisher or release mismatch is on record for this version. Vault won’t approve a download until the source is reviewed.');
 else if(!known)row('Saved records','none',view?.failed?'Unavailable':'Reading',
   view?.failed?'Saved records could not be read. Check that the Vault drive is connected, then reopen this title.':'Reading saved local records…');
 else if(own==='unchecked')row('Source & version','none','Not checked yet','No saved check exists for this item. That is not a warning or a clean result.');
 else if(ev.length&&ev.every(e=>e.current))
   row('Source & version','good','Review matches',[ev[0].repo,ev[0].tag,ev[0].at?'reviewed '+reviewDate(ev[0].at):''].filter(Boolean).join(' · ')+'. This confirms the listing, not the publisher’s intentions.');
 else if(ev.length)row('Source & version','review','Out of date','The saved source review'+(ev[0].at?' ('+reviewDate(ev[0].at)+')':'')+' doesn’t match the latest inspection. Check the publisher and version again.');
 else if(x.id.startsWith('extra-'))row('Source & version','review','No current review','No current source review is saved for this version. Check the publisher and exact version.');
 else row('Source & version','info','Catalog pin','Pinned in the original catalog'+(x.files[0]?.url?' · '+x.files[0].url.split('/')[2]:'')+'. No saved source review for this exact version.');
 // File integrity. A partial set is never reported as checked.
 const sha=x.files.every(f=>f.method==='sha256'),ref=(sha?'Published SHA-256':'Published checksum')+' on file for '+n+plural;
 const failedCheck=files.some(f=>f.mark===false),conflict=s?.state==='conflict'||files.some(f=>f.conflict);
 if(conflict||failedCheck)row('File integrity','stop',failedCheck?'Failed':'Conflict',(failedCheck?'The last checksum check failed. ':'Saved size or checksum conflicts with the catalog. ')+'Leave the files closed and review them in Downloads.');
 else if(offline)row('File integrity','none','Unavailable','Vault can’t read the files while their drive is offline.');
 else if(onDisk&&s.verified)row('File integrity','good','Passed',(n===1?'The file matched its ':'All '+n+' files matched their ')+(sha?'SHA-256 checksum':'checksum')+(n===1?'':'s')+' at the last check. That shows the bytes arrived intact. It can’t prove the source or program is safe.');
 else if(onDisk)row('File integrity','info','Not verified','On disk but not verified yet. Verify to read every file.');
 else if(s?.state==='partial'&&saved>0){
   const open=files.filter(f=>!f.complete).length;
   row('File integrity','info','Partial',size(saved)+' of '+size(x.bytes)+' saved'+(known&&!view.summary&&n>1&&open?' · '+open+' of '+n+plural+' incomplete':'')+'. '+ref+'. Vault checks the complete set after resume.')
 }else row('File integrity','info','Pending',(s?.state==='partial'?'Not started · 0 B saved. An empty placeholder isn’t progress. ':'Not downloaded. ')+ref+'. Vault checks each file after download.');
 if(!known)return rows;
 // Publisher evidence. A listed signature filename is not a verified signature.
 const listed=[...new Set(ev.flatMap(e=>e.companions||[]))],code=x.files.some(f=>/^(Program|Archive)/.test(fileRisk(f.path)));
 if(listed.length)row('Publisher signature','info','Listed only','Signature file listed ('+listed.slice(0,3).join(', ')+') but not verified by Vault.');
 else if(files.some(f=>f.authenticode))row('Publisher signature','none','Not checked yet','No saved Windows signature check for these files.');
 else row('Publisher signature','none','No record',code?'No publisher signature on record for these files.':'No publisher signature on record. Model and document files rarely have one. Confirm who published this copy.');
 // Security notices from the current GitHub review only.
 const gh=ev.filter(e=>e.kind==='github'),rep=gh.map(e=>e.reports).filter(Number.isSafeInteger);
 if(rep.some(r=>r>0)){const k=Math.max(...rep);row('Security notices','review','Notices saved',(k>=20?'At least 20':k)+' project notice'+(k===1?'':'s')+' saved at the last review. Vault hasn’t confirmed whether this version is affected.')}
 else if(rep.length)row('Security notices','info','None returned','No project notices were returned at the last review ('+reviewDate(gh[0].at)+'). That isn’t proof there are none.');
 else row('Security notices','none','No data',ev.length&&!gh.length?'Advisory lookups cover GitHub projects only.':'No saved advisory data. That is different from a clean result.');
 // Local warnings are enforced for additions (Rust). For catalog titles they
 // are advice. Download & Store asks for one extra confirmation.
 const sec=files.map(f=>f.security||{}),present=files.filter(f=>f.complete).length,when=t=>t?' · '+reviewDate(t):'';
 const clean=sec.filter(r=>r.defender==='no-alert'),local=c?'stop':'warn';
 if(files.some(f=>f.nameRisk))row('Local file checks',local,'Unusual filename','This name has two file endings or hidden characters, which can disguise the real type. Some official installers use such names. Confirm the source before opening it.');
 else if(sec.some(r=>r.defender==='attention'))row('Local file checks',local,'Alert','Microsoft Defender reported an alert or scan error. Check Windows Security before use.');
 else if(sec.some(r=>r.hold))row('Local file checks',local,'Warning','A local check flagged this file. Keep it closed and review its details.');
 else if(offline)row('Local file checks','none','Unavailable','Saved file checks can’t be confirmed while the drive is offline.');
 else if(sec.some(r=>r.stale))row('Local file checks','review','Stale','A file changed after its last check. Check it again.');
 else if(sec.some(r=>r.defender==='inconclusive'))row('Local file checks','review','Unclear','The Defender result was inconclusive. Check Windows Security.');
 else if(!present)row('Local file checks','none','Not checked yet','Scans and file-type checks need a saved file.');
 else if(clean.length)row('Local file checks',clean.length===n?'good':'info','No alerts','Defender reported no threats for '+clean.length+' of '+n+plural+when(Math.max(...clean.map(r=>r.scanned||0)))+'. A scan can miss new threats.');
 else row('Local file checks','none','Not checked yet','No scan recorded by Vault for these files.');
 row('Contents','info',code?'May run code':'Data',code?'Includes programs, scripts or archives. Nothing runs automatically. Check the publisher before opening.':
   x.files.some(f=>/\.gguf$/i.test(f.path))?'Model data. Saving never loads or runs it.':'Documents or data. Saving never opens them.');
 // Keep the headline tied to Rust even if its details are not in this view.
 if(own==='blocked'&&!rows.some(r=>r.tone==='stop')){const k=checkCopy(c);rows.unshift({check:'Download check',tone:'stop',word:k.summary,text:k.advice})}
 return rows
}
const glanceMore={store:'Open Sources & checks for the evidence.',row:'Open this item for the evidence.',approval:'Expand the files below for the evidence.',batch:'Return to the queue and open the item for the evidence.'};
function glanceVerdict(rows,{loading=false,failed=false,onDisk=false,where='',check=null}={}){
 const pick=t=>rows.filter(r=>r.tone===t),stop=pick('stop'),review=pick('review');
 const own=check?checkState(check):'',copy=check?checkCopy(check):null;
 const say=(key,text)=>({key,tone:checkStates[key][0],label:checkStates[key][2],effect:checkStates[key][3],text});
 const more=glanceMore[where]||'Open File security for the evidence.';
 const free=['approval','batch'].includes(where)?' This advice doesn’t prevent approval.':onDisk?' This doesn’t stop you from keeping the files.':' You can still continue through the normal download review.';
 if(stop.length)return say('blocked','Vault won’t approve a download because of: '+stop.map(r=>r.check+' · '+r.word).join('; ')+'. '+more);
 if(own==='drive')return say('drive','The assigned drive or folder is offline. Reconnect it and refresh Storage to continue. This is a storage problem, not a security finding.');
 if(own==='unchecked')return say('unchecked','Vault has no saved check for this item. That is not a warning or a clean result. Open the item to read its local records. Approval still needs a current check.');
 if(loading)return say('loading','Reading saved local records. Nothing is downloaded or scanned.');
 if(failed)return say('unavailable','Vault couldn’t read the saved source and file records, so it can’t summarize them. Check that the Vault drive is connected, then reopen this title.');
 if(pick('warn').length)return say('closed','A local file warning applies: '+pick('warn')[0].word+'. Don’t open the file until you have reviewed it.'+(where==='store'&&!onDisk?' You can still download it. Download & Store asks you to confirm this warning first.':free));
 if(own==='review')return say('review',copy.summary+'. '+copy.advice+free);
 if(review.length)return say('review','Check '+review.map(r=>r.check.toLowerCase()).join(', ')+'.'+free);
 if(rows.find(r=>r.check==='File integrity')?.tone==='good')return say('passed','Files matched their checksums. That can’t prove the publisher is trustworthy or the program harmless.');
 return onDisk?say('unverified','Files are on disk. Verify them to compare every byte with the published checksum.'):
   say('pending','A published checksum is on file. Vault checks the files after download. View the checks to see what is and isn’t known.')
}
const glanceSymbols={stop:'✕',warn:'!',review:'!',good:'✓',info:'i',drive:'⇄',none:'–'};
const glanceList=rows=>'<ul class="glanceRows">'+rows.map(r=>'<li class="glanceRow '+r.tone+'"><small>'+esc(r.check)+'</small><b><i aria-hidden="true">'+glanceSymbols[r.tone]+'</i>'+esc(r.word)+'</b><span>'+esc(r.text)+'</span></li>').join('')+'</ul>';
const glanceHead=v=>'<div class="glanceHead">'+checkSignal(v.key)+'<span class="glanceEffect">'+esc(v.effect)+'</span></div><p>'+esc(v.text)+'</p>';
const glanceNote='<p class="glanceNote">Saved local records only. Viewing this list doesn’t download, scan or approve anything. Download counts and likes are not security evidence.</p>';
function glanceResult(x,s,view,where){
 const rows=glanceRows(x,s,view,where);
 return {rows,v:glanceVerdict(rows,{loading:view===undefined,failed:!!view?.failed,onDisk:s?.state==='ready',where,check:view?.checks?.[x.id]})}
}
function securityGlance(x,s,view,where=''){
 const {rows,v}=glanceResult(x,s,view,where),body=glanceList(rows)+glanceNote;
 return '<section class="securityGlance tone-'+v.tone+'" data-security="'+esc(x.id)+'" aria-label="Security information" aria-busy="'+(view===undefined)+'">'+glanceHead(v)+
  (where==='row'?body:'<details class="glanceChecks"><summary>Why? View checks</summary>'+body+'</details>')+'</section>'
}
// Final approval. Describe exactly the snapshot being approved, title by title.
// The result never decides whether the Approve button appears.
function approvalItems(view,where='approval'){
 return [...new Set(view.files.map(f=>f.item))].map(id=>{
   const files=view.files.filter(f=>f.item===id),assets=files.map(f=>f.asset),saved=files.reduce((n,f)=>n+(f.saved||0),0);
   const x={id,name:files[0].name,files:assets,bytes:assets.reduce((n,f)=>n+f.size,0)};
   const c=view.checks?.[id]||(id.startsWith('extra-')?missingCheck:undefined);
   const s=c?checkStat(c,saved):{n:saved,state:files.some(f=>f.conflict)?'conflict':files.every(f=>f.complete)?'ready':saved?'partial':'missing',verified:files.every(f=>f.mark===true)};
   return {x,s,part:{files,...(c?{checks:{[id]:c}}:{})},...glanceResult(x,s,{files,...(c?{checks:{[id]:c}}:{})},where)}
 }).sort((a,b)=>checkOrder.indexOf(a.v.key)-checkOrder.indexOf(b.v.key))
}
function approvalStop(view){
 const keys=approvalItems(view).map(i=>i.v.key);
 return keys.includes('blocked')?'Vault can’t approve this selection. The security box shows what stops it.':
   keys.includes('drive')?'A storage folder is offline. Reconnect its drive, then review again. This is not a security finding.':
   keys.includes('unchecked')?'An item is not checked yet. Return to the queue and open it to read its local records.':
   'A file or source has changed. Return to the queue and review it again.'
}
function approvalGlance(view,where='approval'){
 const list=approvalItems(view,where);
 if(!list.length)return '';
 if(list.length===1)return securityGlance(list[0].x,list[0].s,list[0].part,where);
 const top=list[0].v,count=keys=>list.filter(i=>keys.includes(i.v.key)).length,stops=count(['blocked','drive','unchecked']),advice=count(['closed','review']);
 const text=stops?stops+' of '+list.length+' titles can’t be approved yet. '+(count(['blocked'])?'':'No security block is on record. ')+'See each reason below.':
   advice?'Advice applies to '+advice+' of '+list.length+' titles. It doesn’t prevent approval.':
   'No saved check stops these titles. Vault checks each file after download.';
 const totals=checkOrder.filter(k=>count([k])).map(k=>'<li>'+checkSignal(k)+'<b>'+count([k])+'</b></li>').join('');
 return '<section class="securityGlance tone-'+top.tone+'" aria-label="Security information">'+glanceHead({...top,text})+'<ul class="glanceTotals">'+totals+'</ul>'+
  '<details class="glanceChecks"><summary>Why? View checks</summary>'+list.map(i=>'<details class="glanceItem"><summary><span>'+esc(i.x.name.split(' / ').pop())+'</span>'+checkSignal(i.v.key)+'</summary><p>'+esc(i.v.text)+'</p>'+glanceList(i.rows)+'</details>').join('')+glanceNote+'</details></section>'
}
let glanceSeq=0;
async function loadSecurityGlance(id,where=''){
 const seq=++glanceSeq;let view;
 try{view=await call('fileEvidence',{ids:[id]})}catch{view={failed:true}}
 const find=()=>document.querySelector('#modal [data-security="'+CSS.escape(id)+'"]'),host=find();
 if(seq!==glanceSeq||!host||!by[id])return;
 const open=host.querySelector('details').open,focus=host.contains(document.activeElement);
 host.outerHTML=securityGlance(by[id],stat(id),view,where);
 const next=find();
 next.querySelector('details').open=open;
 if(focus)next.querySelector('summary').focus({preventScroll:true})
}
