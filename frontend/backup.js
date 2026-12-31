'use strict';
// The server derives all paths from catalog indices and validated addition IDs.
const backup={files:[],history:[],drives:[],chosen:null,drive:'',reader:true,incremental:false,filter:'',preset:'all',pending:null,review:null};
const extraBackup=f=>typeof f.index==='string';
const isSavedFile=x=>x.state==='verified'||(!extraBackup(x)&&x.state==='present');
const availableFiles=()=>backup.files.filter(isSavedFile);
const backupSelection=()=>[...backup.chosen].filter(Number.isInteger).sort((a,b)=>a-b);
const backupSpec=()=>({drive:backup.drive,reader:backup.reader,incremental:backup.incremental,indices:backupSelection(),additions:[...backup.chosen].filter(k=>typeof k==='string').sort()});
const backupKey=s=>s.startsWith('extra-')?s:Number(s);
const copyBytes=files=>files.reduce((n,x)=>n+x.size,0);
const backupCount=files=>files.reduce((n,f)=>n+(extraBackup(f)?f.files.length:1),0);
const backupFileLabel=n=>n+(n===1?' file':' files');
const backupName=f=>extraBackup(f)?f.name.split(' / ').pop():by[f.id]?.name||f.id;
const backupPlace=f=>f.location||state.root||'Main archive';
const backupCategory=f=>extraBackup(f)?f.role==='Models'?'ai':'github':by[f.id]?.type;
function pickBackup(kind){
 const key=kind.startsWith('kit-')?Number(kind.slice(4)):-1;
 const ids=kitSets[key]?.slice(1)||[];
 const selected=availableFiles().filter(x=>{
   if(kind==='all')return true;
   if(kind==='original')return !extraBackup(x);
   if(kind==='added')return extraBackup(x);
   if(kind==='favorites')return (extraBackup(x)?shelfData.saved:favorites).has(x.id);
   if(kind==='verified')return x.state==='verified';
   if(kind==='github')return extraBackup(x)?x.role==='GitHub':by[x.id]?.files?.some(f=>f.path===x.path&&f.url.startsWith('https://github.com/'));
   if(kind==='ai')return ['ai','weights'].includes(backupCategory(x));
   return backupCategory(x)===kind||ids.includes(x.id)
 });
 backup.preset=kind;
 backup.chosen=new Set(selected.map(f=>f.index));
 backup.filter='';
}
function backupRows(){
 const q=backup.filter.toLowerCase().trim();
 const rows=availableFiles().filter(f=>!q||[backupName(f),f.name,f.path,backupPlace(f),f.role,...(f.files||[]).map(x=>x.path)].join(' ').toLowerCase().includes(q));
 const list=$('#backupFiles');
 list.innerHTML=rows.map(f=>'<label class="copyRow"><input type="checkbox" class="copyCheck" value="'+esc(f.index)+'" '+(backup.chosen.has(f.index)?'checked':'')+'><span class="grow"><b>'+esc(backupName(f))+'</b><small>'+esc(extraBackup(f)?f.role+' · '+f.files.length+(f.files.length===1?' file':' files together')+' · '+backupPlace(f):f.path)+'</small></span><span class="backupAmount">'+size(f.size)+'<small class="'+(f.state==='verified'?'positive':'')+'">'+(f.state==='verified'?'Verified':'By size')+'</small></span></label>').join('')||'<p>'+(q?'No matching saved files.':'No complete files available yet.')+'</p>';
 list.onchange=e=>{
   if(!e.target.matches('.copyCheck'))return;
   const n=backupKey(e.target.value);
   if(e.target.checked)backup.chosen.add(n);else backup.chosen.delete(n);
   backup.preset='custom';$('#backupPreset').value='custom';backupSummary()
 }
}
function backupSummary(){
 const present=availableFiles().filter(f=>backup.chosen.has(f.index)),lost=backup.chosen.size-present.length;
 const available=backupCount(availableFiles()),have=backupCount(present);
 const verified=backupCount(present.filter(x=>x.state==='verified'));
 const same=backup.drive&&present.some(f=>driveOf(backupPlace(f),backup.drives)===backup.drive);
 const el=$('#backupSummary');
 el.innerHTML='<div class="copyTotal"><strong>'+size(copyBytes(present))+'</strong><small>selected</small></div>'+bar(have,Math.max(1,available))+'<div class="row"><b>'+(available?have+' of '+backupFileLabel(available)+' selected':'No files ready to copy')+'</b></div>'+(have?'<p>'+verified+' verified here · '+(have-verified)+' awaiting a checksum</p>':'')+
 (lost?'<p class="warning">'+lost+' selected entries are unavailable. Choose a new selection.</p>':'')+
 (same?'<p class="warning">This drive holds some selected files. Pick another destination.</p>':'')+
 (backup.preset.startsWith('kit-')?kitWarning(backup.preset):'');
 $('#backupReview').disabled=!!lost||!have||!backup.drive||!!same||state.job.active||state.summary.blocked;
 $('#backupExport').disabled=!!lost||!have;
}
function backupOverview(){
 // Scope this overview only. Backup selection, history and restore depend on
 // the original 325 file indices, including catalog files never downloaded.
 const saved=availableFiles(),locations=new Map(),issues=new Map();
 const group=(label,rows)=>'<div><span>'+label+'</span><b>'+size(copyBytes(rows))+'</b><small>'+backupFileLabel(backupCount(rows))+'</small></div>';
 const reason={held:'Paused or set aside',partial:'Incomplete',unchecked:'Verify addition first',conflict:'File conflict',disconnected:'Reconnect drive',blocked:'Security warning'};
 const skipped=backup.files.filter(f=>!isSavedFile(f)&&(extraBackup(f)||f.state!=='missing'||f.previouslyVerified));
 for(const f of backup.files.filter(extraBackup)){const loc=backupPlace(f);if(!locations.has(loc))locations.set(loc,[]);locations.get(loc).push(f)}
 const details=skipped.map(f=>{
   const label=f.state==='missing'?(extraBackup(f)?'Addition not on disk':'Previously verified · now missing'):reason[f.state]||'Review';
   issues.set(label,(issues.get(label)||0)+backupCount([f]));
   return '<div class="copyEntry"><span class="grow">'+esc(backupName(f))+'<small>'+esc(extraBackup(f)?backupPlace(f)+' · '+backupFileLabel(backupCount([f]))+' in set':f.path)+'</small></span><span class="warning">'+esc(label)+'</span></div>'
 }).join('');
 return '<section class="section backupIntro"><div class="label">Your library · Local backup</div><h2>Back up to another drive</h2>'+
 '<div class="backupStats">'+group('Ready to copy',saved)+group('From the catalog',saved.filter(f=>!extraBackup(f)))+group('Outside the catalog',saved.filter(extraBackup))+'</div>'+
 (issues.size?'<div class="backupFlags">'+[...issues].map(([label,n])=>'<span>'+esc(label)+' · '+backupFileLabel(n)+'</span>').join('')+'</div>':'')+
 '<details class="backupDetails"><summary>'+(skipped.length?'Review '+backupFileLabel(backupCount(skipped))+' unavailable for backup':'What can I back up?')+'</summary>'+
 '<p>Only complete files can be copied. Catalog files marked by size must pass a checksum on the backup. Files added outside the catalog must be verified first. Split additions stay together.</p>'+
 [...locations].map(([path,rows])=>'<div class="copyEntry"><span class="grow">'+esc(path)+'</span><b>'+backupCount(rows.filter(isSavedFile))+' / '+backupCount(rows)+' addition files</b></div>').join('')+
 (details?'<h3>Unavailable for backup</h3><div class="backupSkipped">'+details+'</div>':'')+
 '<div class="actions">'+btn('page','Security & health','verify','soft','health')+btn('page','Storage','drive','soft','storage')+btn('page','Offline readiness','ok','soft','readiness')+'</div></details>'+
 '<p>These totals cover files you can copy now. Optional catalog downloads are not required. Review a destination to see previous checks. Private settings, bookmarks, credentials and queue history stay on this PC.</p></section>'
}
function kitWarning(kind){
 const missing=kitSets[Number(kind.slice(4))].slice(1).filter(k=>!ready(k));
 return missing.length?'<p class="warning">Incomplete kit. Check '+missing.map(k=>esc(by[k].name)).join(', ')+'. Only complete files can be copied.</p>':''
}
function backupCards(){
 const v=backup;
 const defaults=[['all','All files ready to copy'],['original','From the catalog only'],['added','Outside the catalog only'],['ai','AI models & original weights'],['read','Knowledge & books'],['github','GitHub releases'],['software','Software'],['verified','Verified files only'],['favorites','Favorites'],['custom','Custom selection']];
 const options=defaults.concat(kitSets.map(([name],i)=>['kit-'+i,name]));
 const history=v.history.map((h,i)=>'<div class="copyEntry"><div class="grow"><b>'+esc(h.label||driveName(h.selection.drive))+' · '+(h.content??h.selection.indices.length)+' files</b><small>'+esc(new Date(h.started*1000).toLocaleString())+' · '+esc(h.state)+(h.state==='paused'||h.state==='interrupted'?' · incomplete':'')+'</small>'+(h.message?'<small>'+esc(h.message)+'</small>':'')+'</div>'+(h.state==='running'?'':btn('restoreSelection','Load selection','list','soft',i))+'</div>').join('');
 return backupOverview()+
 '<div class="backupLayout"><section class="section pickFiles"><h3>1. Choose what to copy</h3><select aria-label="Backup selection" id="backupPreset">'+options.map(([value,label])=>'<option value="'+value+'" '+(value===v.preset?'selected':'')+'>'+esc(label)+'</option>').join('')+'</select><small class="backupHint">Presets change the checkmarks. Search filters the list.</small>'+
 '<div class="row copyActions"><label class="search">'+icon('search')+'<input id="backupFilter" type="search" placeholder="File or location" aria-label="Filter saved files" value="'+esc(v.filter)+'"></label>'+btn('pickVisible','Select shown','','soft')+btn('pickNone','Clear','','soft')+'</div><div id="backupFiles"></div></section>'+
 '<section class="section copyTarget"><div class="label">'+(state.preview?'Preview · No writes':'2. Review your selection')+'</div><div id="backupSummary"></div>'+
 '<div class="row"><label for="backupDrive"><b>Destination drive</b></label>'+ic('backupRefresh','drive','Refresh drive list')+'</div>'+
 '<select id="backupDrive"><option value="">Select a different drive</option>'+v.drives.map(d=>'<option value="'+esc(d)+'" '+(d===v.drive?'selected':'')+'>Drive '+esc(driveName(d))+'</option>').join('')+'</select>'+
 '<p>Use a separate physical disk for protection against drive failure. Two '+(onLinux?'partitions':'drive letters')+' can share one disk.</p>'+
 '<label class="readerOption"><input type="checkbox" id="includeReader" '+(v.reader?'checked':'')+'><span><b>Include '+systemName+' reader</b><small>Browse the original catalog offline. Added files are saved in Additions with a separate list in Kit/Sets.</small></span></label>'+
 '<label class="readerOption"><input type="checkbox" id="reuseChecks" '+(v.incremental?'checked':'')+'><span><b>Reuse previous checks</b><small>Faster for repeat backups. Skip rereading unchanged files on this drive. Leave off to detect hidden damage.</small></span></label>'+
 '<div class="backupButtons"><button class="primary" id="backupReview" data-act="backupReview">'+icon('list')+'Review destination</button><button id="backupExport" data-act="backupExport">'+icon('down')+'Save file list</button></div>'+
 '<small>'+(state.preview?'Preview can inspect the destination. Only the regular app can copy files.':'For recovery on a new PC, use Save file list and keep that JSON separately from the backup. It includes source links and checksums for your selection.')+'</small></section></div>'+
 (!state.preview&&!state.temporary?'<section class="section restoreHelp"><div><h3>Portable settings</h3><p>Take favorites, article bookmarks, layout and theme to another PC. Choose what to include separately from the file backup.</p></div><div class="actions"><button id="portableExport">'+icon('down',15)+'Export</button><button id="portableImport">'+icon('folder',15)+'Import</button></div></section>':'')+
 '<section class="section"><h3>Backup history</h3><p>Load a selection to resume or recheck. Choose the destination again. History alone cannot confirm what is still on a drive.</p>'+(history||'<small>No backups recorded in this app state.</small>')+'</section>'
}
function renderBackups(){
 const el=$('#panel');el.innerHTML=backupCards();
 if($('#portableExport')){
   $('#portableExport').onclick=()=>portableDialog(false);
   $('#portableImport').onclick=()=>portableDialog(true)
 }
 $('#backupPreset').onchange=e=>{
    if(e.target.value==='custom')backup.preset='custom';
    else pickBackup(e.target.value);
    $('#backupFilter').value=backup.filter;backupRows();backupSummary()
 };
 $('#backupFilter').oninput=e=>{backup.filter=e.target.value;backupRows()};
 $('#backupDrive').onchange=e=>{backup.drive=e.target.value;backupSummary()};
 $('#reuseChecks').onchange=e=>{backup.incremental=e.target.checked};
 $('#includeReader').onchange=e=>{backup.reader=e.target.checked};
 backupRows();backupSummary()
}
async function mountBackups(seq){
 const [audit,info]=await Promise.all([data('/api/audit'),call('backupInfo')]);
 if(seq!==activePanel||page!=='backup')return;
 backup.files=[...(info.additions||[]),...audit.files.map((x,index)=>({...x,index}))];
 backup.history=info.history;backup.drives=info.drives;
 if(!backup.drives.includes(backup.drive))backup.drive='';
 if(backup.pending!==null){pickBackup(backup.pending);backup.pending=null}
 else if(!backup.chosen||backup.preset!=='custom')pickBackup(backup.preset);
 renderBackups()
}
function reviewCopy(v){
 const labels={copy:'New',resume:'Resume',recheck:'Recheck',unchanged:'Use last check',conflict:'Conflict'};
 const counts=Object.fromEntries(Object.keys(labels).map(k=>[k,v.files.filter(f=>f.state===k).length]));
 const block=state.preview||state.temporary?'Preview only. Use the regular application to copy files.':state.job.active||state.summary.blocked?'Wait for the current job.':state.planner.plan?'Cancel the active schedule before starting a backup.':v.conflicts?'Resolve conflicts without overwriting existing files.':!v.enough?'There is too little space for this selection and the reserve.':'';
 const order=['conflict','resume','copy','recheck','unchanged'];
 const content=[...v.files].sort((a,b)=>order.indexOf(a.state)-order.indexOf(b.state)).map(x=>'<div class="copyEntry"><span class="grow"><small>'+esc(x.path)+'</small>'+size(x.size)+(x.checked?'<small>Last checked '+esc(new Date(x.checked*1000).toLocaleString())+'</small>':'')+'</span><span class="'+(x.state==='conflict'?'warning':x.state==='unchanged'?'positive':'')+'">'+labels[x.state]+'</span></div>').join('');
 const checked=v.files.filter(f=>f.payload&&f.checked).map(f=>f.checked);
 const history=checked.length?' · Latest check '+esc(new Date(Math.max(...checked)*1000).toLocaleString()):'';
 const coverage=v.content?'<p><b>'+v.knownContent+' of '+v.content+' selected library files match past checks on this drive</b>'+history+'</p>':'';
 show('<div class="inside review"><h2>Review backup</h2><p class="filepath"><b>'+esc(v.path)+'</b><br>'+esc(v.label||'Unnamed drive')+' · '+esc(v.format)+'</p>'+
 '<div class="copyEstimate"><span>New data<b>'+size(v.needed)+'</b></span><span>To verify<b>'+size(v.total-(v.skipped||0))+'</b></span><span>Free now<b>'+size(v.free)+'</b></span></div>'+
 coverage+'<p>Including setup files · '+counts.copy+' new · '+counts.resume+' to resume · '+counts.recheck+' to recheck · '+counts.unchanged+' unchanged · '+counts.conflict+' conflicts</p>'+
 '<div class="summary">'+content+'</div><p>Includes a catalog and selection list.'+(v.reader?' The reader goes in '+esc(v.reader)+'.':'')+' Space reserve · '+size(v.reserve)+'.</p>'+
 '<p>'+(v.skipped?size(v.skipped)+' will use earlier checks. File identity, size and date still match. Hidden damage can go undetected. ':'All destination files will be checked by checksum. ')+'Conflicts stop the copy. You can resume interrupted files later.</p>'+
 (block?'<p class="warning">'+esc(block)+'</p>':'<label class="readerOption"><input id="confirmBackup" type="checkbox"><span>Copy to '+esc(v.path)+(v.skipped?' and reuse the previous checks shown above.':' and verify every destination file.')+'</span></label>')+
 '<div class="actions spaced">'+(block?'':'<button disabled id="copyNow" class="primary" data-act="beginBackup">'+(v.skipped?'Start incremental backup':'Copy &amp; verify')+'</button>')+btn('close',block?'Close':'Cancel')+'</div></div>');
 if(!block)$('#confirmBackup').onchange=e=>$('#copyNow').disabled=!e.target.checked
}
async function backupAction(a,id,b){
 switch(a){
 case 'backupSet':backup.pending='kit-'+id;backup.drive='';navigate('backup');break;
 case 'pickVisible':for(const el of $$('.copyCheck'))backup.chosen.add(backupKey(el.value));backup.preset='custom';renderBackups();break;
 case 'pickNone':backup.chosen.clear();backup.preset='custom';renderBackups();break;
 case 'backupRefresh':backup.drive='';await panel();break;
 case 'restoreSelection':{
   const s=backup.history[Number(id)].selection;
   backup.chosen=new Set([...s.indices,...(s.additions||[])]);backup.reader=s.reader;backup.incremental=false;backup.drive='';backup.filter='';backup.preset='custom';renderBackups();window.scrollTo(0,0);toast('Selection loaded. Choose the destination again.');break
 }
 case 'backupExport':{
   const all=items.filter(x=>!x.added).flatMap(x=>x.files);
   const additions=availableFiles().filter(x=>extraBackup(x)&&backup.chosen.has(x.index)).map(({id,name,files})=>({id,name,files}));
   downloadJSON('offnet-vault-file-list',{catalog:catalog.fingerprint,reader:backup.reader,additions,files:backupSelection().map(index=>{
      const {path,size,method,digest}=all[index];return {index,path,size,method,digest}
   })});break
 }
 case 'backupReview':{
   if(!backup.drive||!backup.chosen.size)return;
   const selection=backupSpec();
   b.disabled=true;b.textContent='Checking drive…';
   try{
     const v=await call('backupReview',{selection});
     if(page!=='backup'||!b.isConnected)return;
     if(JSON.stringify(selection)!==JSON.stringify(backupSpec()))throw Error('Your selection changed. Review again.');
     backup.review={selection,token:v.token};reviewCopy(v)
   }finally{b.textContent='Review destination';if(page==='backup'&&$('#backupSummary'))backupSummary()}
   break
 }
 case 'beginBackup':
    if(state.preview||!backup.review||!$('#confirmBackup')?.checked)return;
    b.disabled=true;await call('backupStart',{...backup.review,approved:true});backup.review=null;
    $('#modal').close();await refresh();if(page==='backup')await panel();break;
 }
}

// Portable settings only move explicitly selected personal preferences.
// Keep queue exports, provider reviews and machine settings separate.
const portableLabels={saved:'Library favorites',additionStars:'Favorites from additions',articles:'Bookmarked articles',view:'Library layout',light:'Color theme'};
const portableFormat='offline-vault/portable-1';
function portableSettings(raw){
 if(!raw||raw.format!==portableFormat||raw.catalog!==catalog.fingerprint||!raw.settings||typeof raw.settings!=='object'||Array.isArray(raw.settings)||Object.keys(raw).some(k=>!['format','catalog','settings'].includes(k)))throw Error('Choose a portable settings file for this Vault catalog.');
 const fields=Object.keys(raw.settings);
 if(!fields.length||fields.some(k=>!Object.hasOwn(portableLabels,k)))throw Error('This file contains unsupported settings.');
 const parsed={},skipped=[];
 for(const k of fields){
    const value=raw.settings[k];
    if(k==='view'||k==='light'){
      if(k==='view'?!['grid','list','compact'].includes(value):typeof value!=='boolean')throw Error('Unsupported appearance setting.');
      parsed[k]=value;continue
    }
    if(!Array.isArray(value))throw Error('Expected a list of bookmarks.');
    if(k==='articles'){
      if(value.some(x=>!x||Object.keys(x).some(k=>!['id','title','path'].includes(k))))throw Error('Unsupported article fields.');
      parsed[k]=uniquePages(value);continue
    }
    const known=new Set(backup.files.filter(extraBackup).map(x=>x.id));
    parsed[k]=[...new Set(value)].filter(id=>{
       if(typeof id!=='string'||(k==='saved'?!Object.hasOwn(by,id):!/^extra-[0-9a-f]{24}$/.test(id)))throw Error('Unknown favorite in settings file.');
       if(k==='additionStars'&&!known.has(id)){skipped.push(id);return false}
       return true
    })
 }
 return {parsed,skipped}
}
function portableDialog(read){
 if(state.preview||state.temporary)return;
 const message=read?'Choose a portable settings file you saved yourself. Existing bookmarks stay in place. The theme and layout change only if selected.':'Save a private JSON file for another computer. Bookmarks can reveal what you read. Keep this file private.';
 show('<div class="inside review portableChoice"><div class="label">Offline · Personal settings</div><h2>'+(read?'Import portable settings':'Export portable settings')+'</h2><p>'+message+'</p>'+
 '<small>Excludes downloads, passwords, device paths, network settings and approvals.</small>'+
 (read?'<input id="portableInput" aria-label="Portable settings file" type="file" accept="application/json,.json">':'')+
 '<div id="portableFields"></div><p role="alert" id="portableAlert"></p><div class="actions"><button class="primary" disabled id="portableSave">'+(read?'Apply selected':'Save selected')+'</button>'+btn('close','Cancel')+'</div></div>');
 const fields=$('#portableFields'),save=$('#portableSave'),note=$('#portableAlert'),input=$('#portableInput');
 const current=()=>fields.isConnected&&$('#modal').open;
 let ticket=0;
 function offer(data){
   const {parsed,skipped}=portableSettings(data);
   const title=(k,x)=>k==='articles'?x.title+' · '+x.path:k==='saved'?by[x].name:backup.files.find(f=>f.id===x)?.name;
   fields.innerHTML=(skipped.length?'<p class="warning">'+skipped.length+' favorites skipped. Restore those additions first and import this file again.</p>':'')+
    Object.entries(parsed).map(([k,v])=>{
      const many=Array.isArray(v);
      if(many&&!v.length)return '';
      const label=many?v.length+' saved':k==='view'?v:v?'Light':'Dark';
      return '<div class="portableRow"><label><input type="checkbox" value="'+k+'"><b>'+portableLabels[k]+'</b><small>'+esc(label)+'</small></label>'+
        (many?'<details><summary>Review items</summary><div class="summary">'+v.map(x=>'<p>'+esc(title(k,x))+'</p>').join('')+'</div></details>':'')+'</div>'
    }).join('');
   if(!fields.querySelector('input'))fields.insertAdjacentHTML('beforeend','<p>No compatible settings to select.</p>');
   const selected=()=>Object.fromEntries([...fields.querySelectorAll('input:checked')].map(x=>[x.value,parsed[x.value]]));
   fields.onchange=()=>{save.disabled=!Object.keys(selected()).length};
   save.onclick=async()=>{
     if(!current()||save.disabled||state.preview||state.temporary)return;
     const settings=selected();
     if(!Object.keys(settings).length)return;
     const controls=[...fields.querySelectorAll('input'),save,...(input?[input]:[])];
     controls.forEach(f=>f.disabled=true);
     try{
       if(read){
          await persistence;
          if(!current())return;
          const merged=await call('mergePortable',{value:settings,catalog:catalog.fingerprint,approved:true});
          for(const [k,v] of Object.entries(merged))cacheSetting(k,v);
          if(merged.saved)favorites=new Set(merged.saved);
          if(merged.additionStars)shelfData.saved=new Set(merged.additionStars);
          if(merged.view)view=merged.view;
          if('light' in merged)document.body.classList.toggle('light',merged.light);
          if(current())$('#modal').close();
          nav();toast('Selected settings saved. Your queue is unchanged.')
       }else{
          const record={format:portableFormat,catalog:catalog.fingerprint,settings};
          if(new Blob([JSON.stringify(record,null,2)]).size>2097152)throw Error('Save fewer categories per file. The limit is 2 MiB.');
          downloadJSON('offnet-vault-portable-settings',record);$('#modal').close()
       }
     }catch(e){note.textContent=e.message;controls.forEach(f=>f.disabled=false)}
   }
 }
 if(read){
   input.onchange=async()=>{
     const file=input.files[0],t=++ticket;
     fields.innerHTML='';save.disabled=true;save.onclick=null;note.textContent='';
     if(!file)return;
     try{
       if(file.size>2097152)throw Error('Choose a portable file up to 2 MiB.');
       const raw=await file.text();
       if(t===ticket&&current())offer(JSON.parse(raw))
     }catch(e){if(t===ticket&&current())note.textContent=e instanceof SyntaxError?'Choose a valid JSON file.':e.message}
   }
 }else{
   try{offer({format:portableFormat,catalog:catalog.fingerprint,settings:{saved:[...favorites],additionStars:[...shelfData.saved],articles:load('articles',[]),view,light:document.body.classList.contains('light')}})}
   catch(e){note.textContent=e.message}
 }
}
