'use strict';
// Estimate in local calendar time. Split overnight windows at midnight because
// the app's usage counter resets there, even during an active download.
function projectFinish(bytes,rate,plan=null,used=0,now=new Date()){
 const start=now.getTime();
 if(!Number.isFinite(start)||!Number.isFinite(bytes)||bytes<0||!Number.isFinite(rate)||rate<=0)return null;
 const active=bytes/rate;
 if(!plan||!bytes)return {first:start,finish:start+active*1000,active,days:bytes?1:0};
 const {from,until,daily}=plan;
 if(![from,until].every(m=>Number.isInteger(m)&&m>=0&&m<1440)||from===until||!Number.isFinite(daily)||daily<0||!Number.isFinite(used)||used<0)return null;
 const slots=from<until?[[from,until]]:[[0,until],[from,1440]];
 let left=bytes,first=null,days=0;
 for(let d=0;d<3660;d++){
   let allowance=daily?Math.max(0,daily-(d?0:used)):Infinity;
   if(!allowance)continue;
   const local=m=>new Date(now.getFullYear(),now.getMonth(),now.getDate()+d,0,m).getTime();
   let counted=false;
   for(const [a,b] of slots){
      const begin=Math.max(start,local(a)),end=local(b);
      const n=Math.min(allowance,Math.max(0,end-begin)*rate/1000);
      if(n<=0)continue;
      first??=begin;if(!counted){counted=true;days++}
      if(n>=left)return {first,finish:begin+left/rate*1000,active,days};
      left-=n;allowance-=n
   }
 }
 return {first,finish:null,active,days}
}
function observedRate(){
 const j=state.job,h=state.observed;
 if(j.active&&!j.verify&&j.phase==='Downloading'&&(by[j.current]||j.current?.startsWith("extra-"))&&j.speed>0&&j.checked-j.resumed>=Math.max(8*1024*1024,5*j.speed))return {rate:j.speed,source:'Current file rate'};
 if(h?.rate>0&&h.files)return {rate:h.rate,source:'Recent average from '+h.files+' verified '+(h.files===1?'transfer':'transfers')};
 return null
}
function hoursText(seconds){
 if(seconds<=0)return '0 min';
 if(seconds<60)return 'Under a minute';
 const m=Math.ceil(seconds/60),h=Math.floor(m/60);
 return h?h+' h'+(m%60?' '+m%60+' min':''):m+' min'
}
function finishText(when){
 return when===null?'Over 10 years':new Date(when).toLocaleString(undefined,{weekday:'short',month:'short',day:'numeric',year:'numeric',hour:'numeric',minute:'2-digit'})
}
function forecastLine(bytes,plan=null){
 const current=observedRate();
 if(!current||!bytes)return '';
 const speed=Math.min(current.rate,state.cap||Infinity),out=projectFinish(bytes,speed,plan,state.planner.used);
 if(!out)return '';
 return '<small class="estimateText">'+(plan?.paused?'If resumed now':'Estimated transfer finish')+' · '+esc(finishText(out.finish))+' · '+size(speed)+'/s · '+esc(current.source)+'</small>'
}
function estimateScope(){
 const all=items.map(x=>x.id);
 const scopes=[{key:'all',label:'Original collection',ids:all}];
 const p=state.planner.plan;
 if(p)scopes.push({key:'plan',label:'Scheduled selection',ids:p.ids,plan:p});
 if(state.job.active&&!state.job.verify&&state.job.ids?.length&&state.job.ids.every(k=>by[k]))scopes.push({key:'active',label:'Current queue',ids:state.job.ids,plan:state.planner.scheduled?p:null});
 const draft=selection([...picked]);
 if(draft.length)scopes.push({key:'draft',label:'My queue',ids:draft});
 return scopes
}
function planningControls(speed){
 const initial=speed?Number((speed.rate/1e6).toFixed(3))||0.001:10;
 return '<div class="paceInput"><label>Expected download speed<input id="pace" min="0.001" max="100000" step="any" type="number" value="'+initial+'"></label><select id="paceUnit" aria-label="Speed units"><option value="1">MB/s</option><option value="8">Mbps</option></select></div><small id="paceNote">'+esc(speed?.source||'10 MB/s is an example. Enter the rate you expect.')+'</small>'
}
function estimateOutput(bytes,rate,plan,used,now=new Date()){
 if(bytes===0)return '<p>No remaining payload in this selection.</p>';
 const effective=Math.min(rate,state.cap||Infinity);
 const result=projectFinish(bytes,effective,plan,used,now);
 if(!result||rate>100000*1e6||rate<1)return '<p class="warning">Enter a positive speed and valid hours. Start and end must differ.</p>';
 const cap=effective<rate?' · speed limit applied':'';
 return '<div class="finishTime"><div class="label">Estimated transfer finish</div><strong>'+esc(finishText(result.finish))+'</strong><div>'+size(bytes)+' left · '+size(effective)+'/s'+cap+'</div></div>'+
 '<div class="paceFacts"><div><small>Active download time</small><b>'+hoursText(result.active)+'</b></div><div><small>First available start</small><b>'+esc(finishText(result.first))+'</b></div></div>'+
 (plan?'<small>Today’s recorded usage · '+size(used)+(plan.daily?' of '+size(plan.daily)+' daily target':' · no daily target')+(result.finish?' · '+result.days+' download day'+(result.days===1?'':'s'):'')+'</small>':'')
}
function readWindow(){
 const from=parseClock($('#fromClock').value||''),until=parseClock($('#toClock').value||''),daily=Math.round(Number($('#dayTarget').value)*1e9);
 return {from,until,daily:daily===0||daily>=1e8&&daily<=1e13?daily:NaN}
}
function bindEstimate(bytes,enabled){
 const update=()=>{
    const rate=Number($('#pace').value)*1e6/Number($('#paceUnit').value);
    const plan=enabled()?readWindow():null;
    $('#timeResult').innerHTML=estimateOutput(bytes(),rate,plan,state.planner.used)
 };
 $('#pace').oninput=()=>{$('#paceNote').textContent='Your scenario · no speed limit changes';update()};
 let unit=1;
 $('#paceUnit').onchange=e=>{
    const next=Number(e.target.value);
    $('#pace').value=Number((Number($('#pace').value)*next/unit).toFixed(5));unit=next;update()
 };
 for(const k of ['fromClock','toClock','dayTarget'])$('#'+k).oninput=update;
 return update
}
function estimateDialog(prefer){
 const scopes=estimateScope();
 const def=scopes.find(x=>x.key===prefer)||scopes[0];
 const choices=scopes.map(x=>'<option value="'+x.key+'"'+(x===def?' selected':'')+'>'+esc(x.label)+'</option>').join('');
 show('<div class="inside review planForm timing"><div class="label">Plan offline</div><h2>Completion estimate</h2><p>Try a speed or a daily schedule. This calculator never starts downloads or changes a schedule.</p><label>Selection<select id="timeScope">'+choices+'</select></label>'+planningControls(observedRate())+
 '<label class="paceToggle"><input type="checkbox" id="useWindow"> Limit downloads to daily hours</label><div id="hoursFields" hidden><div class="pair"><label>Start time<input id="fromClock" type="time"></label><label>End time<input id="toClock" type="time"></label></div><label>Daily data target in GB<input id="dayTarget" type="number" min="0" max="10000" step="0.1"></label><small>0 means unlimited. The target resets at local midnight.</small></div>'+
 '<div id="timeResult" aria-live="polite"></div><p>Assumes the app can run from now at a steady rate. Verification, retries, interruptions and file conflicts can delay completion.</p>'+btn('close','Done','ok','soft')+'</div>');
 let choice=def;
 const win=$('#useWindow');
 const update=bindEstimate(()=>remain(choice.ids),()=>win.checked);
 const toggle=()=>{$('#hoursFields').hidden=!win.checked;update()};
 const preset=()=>{
    const p=choice.plan;
    win.checked=!!p;
    $('#fromClock').value=clockText(p?.from??1380);$('#toClock').value=clockText(p?.until??420);$('#dayTarget').value=(p?.daily||0)/1e9;
    toggle()
 };
 win.onchange=toggle;
 $('#timeScope').onchange=e=>{choice=scopes.find(x=>x.key===e.target.value)||def;preset()};
 preset()
}
