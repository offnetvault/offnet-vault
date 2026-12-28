'use strict';
// Keep drive tuning independent from permission to contact a provider.
const transferPresets=[
 {name:'HDD',subtitle:'One file at a time',connections:3,checks:4,readers:1},
 {name:'SSD',subtitle:'Parallel file reads',connections:5,checks:6,readers:3},
 {name:'Quiet',subtitle:'Less background work',connections:1,checks:1,readers:1}
];
const tuningFields=[
 ['connections','Download connections',6,'Fetch sections of one large file at the same time. The app writes them in order.'],
 ['checks','Block workers',8,'Check independent Kiwix blocks in parallel, including saved blocks on resume.'],
 ['readers','Files checked at once',3,'For Archive health. Keep this at 1 on a hard drive to reduce seeking.']
];
function tuningName(p){
 return transferPresets.find(x=>tuningFields.every(([k])=>x[k]===p[k]))?.name||'Custom'
}
function effectiveConnections(p,cap){
 return Math.min(p.connections,cap>0&&cap<=2e6?1:cap>0&&cap<=6e6?2:6)
}
function transferSettings(){
 const p=state.performance||transferPresets[0];
 const n=effectiveConnections(p,state.cap);
 return '<section class="section performance"><div class="row"><div><div class="label">Transfer settings</div><h2>'+tuningName(p)+' profile</h2></div><div class="actions">'+btn('speedDialog','Speed test','verify','soft')+btn('tuning','Tune performance','drive','soft')+'</div></div>'+
 '<div class="tuningStats">'+[['Connections',n+(n!==p.connections?' of '+p.connections:'')],['Block workers',p.checks],['File readers',p.readers],['Speed limit',state.cap?size(state.cap)+'/s':'Unlimited']].map(([key,value])=>'<div><small>'+key+'</small><strong>'+value+'</strong></div>').join('')+'</div>'+
 (state.preview?'<small>Preview settings are separate. Downloads stay disabled.</small>':n!==p.connections?'<small>The current speed limit reduces parallel requests.</small>':'')+'</section>'
}
function tuneDialog(p=state.performance||transferPresets[0]){
 const mode=tuningName(p);
 const disabled=state.job.active;
 const choices=transferPresets.map((x,i)=>'<button type="button" data-act="useTuning" data-id="'+i+'" aria-pressed="'+(x.name===mode)+'"><b>'+x.name+'</b><small>'+x.subtitle+'</small></button>').join('');
 const fields=tuningFields.map(([key,label,max,explain])=>'<label class="tuneField"><span><b>'+label+'</b><small>'+explain+'</small></span><select id="tune-'+key+'" aria-label="'+label+'">'+Array.from({length:max},(_,i)=>'<option value="'+(i+1)+'"'+(p[key]===i+1?' selected':'')+'>'+(i+1)+'</option>').join('')+'</select></label>').join('');
 show('<div class="inside review performance"><div class="label">Downloads &amp; verification</div><h2>Tune performance</h2><p>Choose a preset for the drive holding your archive. You can adjust each setting below.</p><div class="tuneChoices">'+choices+'</div>'+fields+
    '<div class="tuneSummary" role="status" id="tuneEstimate"></div><p>Small files and servers without range support use one connection. Each file still needs a full checksum.</p>'+
    (disabled?'<p class="warning">Finish or pause the current job to save changes.</p>':state.preview?'<p>Changes here apply only to this offline preview. The regular app has its own settings.</p>':'<p>Saving leaves network permissions and the queue unchanged.</p>')+
    '<div class="actions">'+(disabled?'':btn('saveTuning',state.preview?'Save in preview':'Save settings','ok','primary'))+btn('close','Close')+'</div></div>');
 updateTuning();
 for(const [key] of tuningFields)$('#tune-'+key).onchange=updateTuning
}
function readTuning(){
 return Object.fromEntries(tuningFields.map(([key,,max])=>{
    const value=Number($('#tune-'+key).value);
    if(!Number.isInteger(value)||value<1||value>max)throw Error('Select a valid worker count.');
    return [key,value]
 }))
}
function updateTuning(){
 const p=readTuning(),n=effectiveConnections(p,state.cap),mode=tuningName(p);
 for(const b of $$('.tuneChoices button'))b.setAttribute('aria-pressed',String(transferPresets[Number(b.dataset.id)]?.name===mode));
 $('#tuneEstimate').innerHTML='<b>'+mode+' · Up to '+n+' connection'+(n===1?'':'s')+'</b><small>'+(n<p.connections?'Limited by your '+size(state.cap)+'/s cap. ':'')+(p.readers>1?'Multiple readers can slow down mechanical drives.':'Sequential reading is suitable for hard drives.')+'</small>'
}
async function tuningAction(a,id,b){
 if(a==='tuning')return tuneDialog();
 if(a==='useTuning'){
    const p=transferPresets[Number(id)];
    for(const [key] of tuningFields)$('#tune-'+key).value=String(p[key]);
    updateTuning();return
 }
 if(a==='saveTuning'){
    const profile=readTuning();
    b.disabled=true;
    try{
       await call('performance',{profile});
       $('#modal').close();await refresh();
       toast(tuningName(profile)+' settings saved'+(state.preview?' in preview':''))
    }finally{b.disabled=false}
 }
}
function savedCheck(j){
 if(!j.resumed||j.resumed>=j.limit)return '';
 const n=Math.min(j.hashed,j.resumed),left=j.resumed-n;
 const wait=left&&j.hash_rate?esc(eta(left/j.hash_rate))+' of saved data left':'';
 return '<div class="activeRead"><div class="row"><b>Saved bytes checked</b><small>'+size(n)+' / '+size(j.resumed)+'</small></div>'+
    bar(n,j.resumed)+'<div class="scanSplit"><span>Saved portion <b>'+(left?(100*n/j.resumed).toFixed(1)+'%':'read')+'</b></span>'+
    '<span>New data written <b>'+size(Math.max(0,j.checked-j.resumed))+'</b></span>'+
    (wait?'<span>About '+wait+'</span>':'')+'</div><small>The final checksum covers the entire file.</small></div>'
}
function workerActivity(j){
 if(!j.active||j.backup)return '';
 if(j.verify){
    const active=(j.readers||[]).filter(r=>r.file);
    if(!active.length&&!j.reused)return '';
    return '<section class="section performance"><div class="row"><b>'+(j.smart?'Check changes':'File verification')+'</b><small>'+j.index+' of '+j.count+' finished</small></div>'+
      active.map(r=>'<div class="activeRead"><div class="row"><span class="filepath">'+esc(r.file.split('/').pop())+'</span><small>'+size(r.done)+' / '+size(r.size)+(r.rate?' · '+size(r.rate)+'/s · '+esc(eta(Math.max(0,r.size-r.done)/r.rate))+' left':'')+(r.offset?' · resumed at '+size(r.offset):'')+'</small></div>'+bar(r.done,r.size)+'</div>').join('')+
      (j.saved_reads?'<small>'+size(j.saved_reads)+' of disk reads saved · '+j.reused+' complete files reused</small>':'')+'</section>'
 }
 if(!j.file)return '';
 const hashing=j.phase==='Verifying';
 const rate=j.hash_rate?size(j.hash_rate)+'/s':'Measuring…';
 const detail=[j.resumed?'Resumed at '+size(j.resumed):'',j.flushed?'Checkpoint at '+size(j.flushed):'',j.lanes?'Up to '+j.lanes+' connection'+(j.lanes===1?'':'s'):''].filter(Boolean).join(' · ');
 return '<section class="section performance"><div class="row"><b>'+(hashing?'Final checksum':'Background checksum')+'</b><small>'+rate+'</small></div>'+bar(j.hashed,j.limit)+
 '<div class="row"><small>Read from disk</small><small>'+size(j.hashed)+' / '+size(j.limit)+'</small></div>'+
 (hashing?'':savedCheck(j))+(detail?'<div class="activeRead"><small>'+esc(detail)+'</small></div>':'')+'</section>'
}
