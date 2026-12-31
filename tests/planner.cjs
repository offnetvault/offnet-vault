// Pure component tests. Uses only in-memory fixtures, with no browser or network.
const fs=require('node:fs');
const vm=require('node:vm');
const path=require('node:path');
const assert=require('node:assert/strict');
const source=file=>fs.readFileSync(path.join(__dirname,'../frontend',file),'utf8');
// All page scripts share one scope. A repeated function name silently replaces the first.
const named=new Map(),scripts=[...source('index.html').matchAll(/<script src="\/([\w-]+\.js)"/g)].map(m=>m[1]);
assert(scripts.length>20);
// One word used to name the menu, personal groups and ready-made sets.
for(const file of scripts.filter(f=>f!=='releases.js'))assert(!/[>'"](?:(?:New|Edit|Save|Remove|All) c|C)ollections?\??[<'"]/.test(source(file)),'Say group, set or browse in '+file);
// The suggestions had a second name. History keeps it, the app doesn't.
for(const file of scripts.filter(f=>f!=='releases.js'))assert(!/vault pick/i.test(source(file)),'Say suggested or suggestions in '+file);
for(const file of scripts)for(const [,name] of source(file).matchAll(/^(?:async )?function (\w+)/gm)){
 assert(!named.has(name),name+' is in both '+named.get(name)+' and '+file);named.set(name,file)
}
// The service marks these exact words on Linux.
for(const page of ['index.html','welcome.html'])assert.equal(source(page).split('<html lang="en">').length,2,page);
// Firefox kept the start picture for 12 seconds while its animation was still waiting.
assert.match(source('scene.css'),/body\.ready::after\{[^}]*animation:none/);
const elements=new Map();
const document={
  addEventListener(){},
  querySelectorAll(){return []},
  querySelector(id){
    if(!elements.has(id))elements.set(id,{innerHTML:'',dataset:{},addEventListener(){},showModal(){this.open=true},close(){this.open=false}});
    return elements.get(id)
  }
};
const rawItems=JSON.parse(fs.readFileSync(path.join(__dirname,'../assets/catalog.json'),'utf8')).items;
const ctx=vm.createContext({document,assert,rawItems,IntersectionObserver:class{},localStorage:{getItem(){return null},setItem(){}}});
ctx.manualExtras=require('../assets/manual.json');
ctx.coverFamilies=require('../planning/families.json');
ctx.pictureFiles=[];
ctx.illustration=require('../planning/illustration.cjs');
for(const f of ['session.js','library.js','covers.js','vault.js','planner.js','launch.js','local.js','semantic.js','study.js','backup.js','generations.js','discovery.js','models.js','newer.js','performance.js','monitor.js','forecast.js','dashboard.js','checks.js','downloads.js','trust.js','workspace.js','github.js','snapshots.js','finder.js','app.js']){
 const js=source(f);
 vm.runInContext(f==='app.js'?js.slice(0,js.lastIndexOf('\ninit().catch')):js,ctx,{filename:f});
}
vm.runInContext(`
catalog={fingerprint:'v',groups:[],presets:{}};
items=['books','wiki','rg'].map((id,i)=>({id,name:id,type:i===2?'software':'read',files:[{},{}],bytes:600}));
by=Object.fromEntries(items.map(x=>[x.id,x]));
state={planner:{plan:null,used:0},stats:{books:{state:'missing',done:0,n:0},wiki:{state:'partial',done:1,n:300},rg:{state:'ready',done:2,n:600}},job:{active:false},summary:{saved:900},size:1800,mode:'offline',free:9e10};
{
 const pref={...defaultAlerts,quiet:true};
 const at=(h,m)=>new Date(2026,11,26,h,m);
 for(const [hour,min,muted] of [[21,59,false],[22,0,true],[0,0,true],[7,59,true],[8,0,false]]){
   assert.equal(alertMode(pref,at(hour,min)).muted,muted)
 }
 const until=at(13,0).getTime()/1000;
 assert.equal(alertMode({...pref,until},at(12,59)).muted,true);
 assert.equal(alertMode({...pref,until},at(13,0)).muted,false);
 assert.equal(alertMode({...pref,until},at(22,5)).muted,true);
 assert.equal(alertMode({...pref,start:600,end:720},at(11,59)).muted,true);
 assert.equal(alertMode({...pref,start:600,end:720},at(12,0)).muted,false)
}
picked=new Set(['books','wiki','rg']);
queueExtras=()=>{};
downloads();
assert.match($('#downloads').innerHTML,/Job history/);
const paused={state:'paused',kind:'verify',ids:['books','wiki'],seq:15,scan:{files:1,bytes:3330000000}};
assert.match(lastJobNotice(paused),/Review paused scan/);
assert.match(lastJobNotice(paused),/3.33 GB/);
reviewPausedScan(paused);
assert.equal(pausedReview.seq,15);
assert.match($('#modal').innerHTML,/Resume scan/);
assert.match($('#modal').innerHTML,/Review fresh scan/);
assert.doesNotMatch($('#modal').innerHTML,/Review sources/);
state.preview=true;
reviewPausedScan(paused);
assert.doesNotMatch($('#modal').innerHTML,/data-act="resumeScan"/);
state.preview=false;
$('#modal').close();
assert.equal(lastJobNotice({...paused,state:'complete'}),'');
assert.match(savedCheck({resumed:200,limit:500,hashed:50,checked:300,hash_rate:2}),/25.0%/);
assert.match(savedCheck({resumed:200,limit:500,hashed:210,checked:300}),/New data written/);
assert.equal(savedCheck({resumed:0}),'');
assert.match($('#downloads').innerHTML,/HDD profile/);
assert.match($('#downloads').innerHTML,/Speed test/);
assert.match($('#downloads').innerHTML,/All files/);
const reportSample={kind:'fetch',seq:7,created:1,state:'error',files:[
 {id:'books',path:'Library/novel.bin',size:600,state:'unavailable',note:'<mock> 404',retries:2},
 {id:'books',path:'Library/novel-2.bin',size:600,state:'unavailable'},
 {id:'wiki',path:'Library/wiki.bin',size:600,state:'paused'},
 {id:'rg',path:'Tools/rg.zip',size:600,state:'existing'}
]};
assert.equal(tallyFiles(reportSample).issue,2);
assert.equal(tallyFiles(reportSample).retries,2);
assert.equal(retryItems(reportSample).join(','),'books');
const split=splitStoppedJob(reportSample);
assert.equal(split.ids.join(','),'wiki');
assert.equal(split.held.join(','),'books');
assert.match(remainingButton(reportSample),/Review other items/);
assert.equal(remainingButton({...reportSample,kind:'verify'}),'');
assert.equal(remainingButton({...reportSample,state:'running'}),'');
assert.equal(remainingButton({...reportSample,files:[...reportSample.files,{id:'extra',state:'queued'}]}),'');
assert.equal(splitStoppedJob({...reportSample,files:[...reportSample.files,{id:'books',state:'queued'}]}).ids.join(','),'wiki');
assert.equal(splitStoppedJob({...reportSample,files:[...reportSample.files,{id:'wiki',state:'unavailable'}]}).ids.length,0);
assert.doesNotMatch(pinResult({repo:'<x>',file:'<a>',tag:'<tag>',bytes:123,status:'release-404'},'books'),/<x>|<a>|<tag>|approveTransfer/);
assert.match(pinResult({repo:'abc',file:'file',tag:'1',bytes:123,status:'wrong-digest'},'books'),/Checksum mismatch/);
assert.match(fileProof({asset:{path:'a.gguf',url:'https://example.invalid',size:44},part:[44,1],saved:44},0,false,false),/All bytes saved/);
showReport(reportSample);
assert.match($('#reportBody').innerHTML,/&lt;mock&gt;/);
assert.doesNotMatch($('#reportBody').innerHTML,/<mock>/);
assert.match($('#reportActions').innerHTML,/Review retry/);
$('#reportScope').onchange({target:{value:'issue'}});
assert.doesNotMatch($('#reportBody').innerHTML,/wiki.bin/);
$('#fileQuery').oninput({target:{value:'404'}});
assert.equal(reportMatches(reportSample).length,1);
assert.match(reportStrip(reportSample),/Needs attention · 2/);
state.job.active=true;assert.doesNotMatch(reportActions(reportSample),/retryReport/);state.job.active=false;
assert.match(speedAdvice({active:true,phase:'Verifying'},0),/final checksum/);
// The speed line goes through every reading. Its curves stay between the two
// readings around them, and time only moves it sideways.
const speeds=[[0,2],[1300,8],[2600,4],[3900,4],[5200,6]];
const curve=clock=>speedPath(speeds,clock,8).slice(1).split('C').map(part=>part.trim().split(' ').map(Number));
const shown=curve(5200),heights=speeds.map(([,v])=>46-43*v/8);
assert.deepEqual(shown.map(part=>part.at(-2)),[548,561,574,587,600]);
shown.forEach((part,i)=>{
 assert(Math.abs(part.at(-1)-heights[i])<.01,'reading '+i);
 if(i)for(const y of [part[1],part[3]])assert(y>=Math.min(heights[i-1],heights[i])-.01&&y<=Math.max(heights[i-1],heights[i])+.01,'curve '+i)
});
curve(5300).forEach((part,i)=>part.forEach((n,j)=>assert(Math.abs(shown[i][j]-n-(j%2?0:1))<.02,'steady move')));
const checkSample={profile:{checks:3},one:1e8,parallel:2e8,full:3e8,read:{file:'<sample>',rate:4e8}};
assert.match(testResults(checkSample),/2.00×/);
assert.doesNotMatch(testResults(checkSample),/<sample>/);
const driveSample={...checkSample,read:{file:'<sample>',direct:true,passes:[43.9e6,42.9e6,43.397e6],bytes:268435456,rate:43.397e6},connection:{limited:true,link:'<USB>'}};
assert.ok(testResults(driveSample).includes('43.4 MB/s'));
assert.ok(testResults(driveSample).includes('43.9 / 42.9 / 43.4 MB/s'));
assert.match(testResults(driveSample),/faster USB/);
assert.doesNotMatch(testResults(driveSample),/<USB>|<sample>/);
assert.match(testResults({...checkSample,read:null,requested:true}),/No complete file/);
assert.doesNotMatch(testResults({...checkSample,read:null,requested:false}),/No complete file/);
speedDialog();
assert.match($('#modal').innerHTML,/Run local test/);
assert.doesNotMatch($('#modal').innerHTML,/type="checkbox"[^>]*checked/);
$('#modal').close();
assert.equal(tuningName({connections:4,checks:2,readers:2}),'Custom');
assert.equal(effectiveConnections(transferPresets[1],2e6),1);
assert.equal(effectiveConnections(transferPresets[1],6e6),2);
assert.equal(effectiveConnections(transferPresets[1],0),5);
for(const [k] of tuningFields)$('#tune-'+k).value=String(transferPresets[0][k]);
state.preview=true;tuneDialog();
assert.match($('#modal').innerHTML,/Save in preview/);
assert.match($('#tuneEstimate').innerHTML,/HDD · Up to 3 connections/);
tuningAction('useTuning','1');
assert.equal(readTuning().readers,3);
assert.match($('#tuneEstimate').innerHTML,/SSD · Up to 5 connections/);
state.job.active=true;tuneDialog();
assert.doesNotMatch($('#modal').innerHTML,/data-act="saveTuning"/);
state.job.active=false;state.preview=false;$('#modal').close();
assert.match(workerActivity({active:true,verify:true,readers:[{file:'a/test.bin',done:1,size:2}],index:1,count:2,reused:1}),/test.bin/);
assert.match(workerActivity({active:true,file:'a',hashed:7,limit:12,resumed:3,lanes:2,flushed:5}),/Checkpoint at/);
assert.match($('#downloads').innerHTML,/firstInQueue/);
assert.equal(selection([...picked]).join(','),'books,wiki');
confirmQueue([...picked]);
assert.ok(!$('#modal').innerHTML.includes('data-act="schedule"'));
state.mode='restricted';
confirmQueue([...picked]);
assert.match($('#modal').innerHTML,/data-act="schedule"/);
assert.equal(review.join(','),'books,wiki');
showSchedule();
assert.match($('#modal').innerHTML,/3 files/);
assert.equal(parseClock('23:45'),1425);
assert.equal(clockText(65),'01:05');
state.planner.plan={ids:review,from:1380,until:360,daily:1e9,paused:true};
assert.match(planned(),/Schedule paused/);
confirmQueue([...picked]);
assert.ok(!$('#modal').innerHTML.includes('data-act="start"'));
assert.match($('#modal').innerHTML,/Cancel the existing schedule/);
// Local clock rules include two independent segments on overnight plans.
const moment=(day,h,m=0)=>new Date(2026,0,day,h,m,0,0);
const mainWindow={from:9*60,until:10*60,daily:0},nightWindow={from:23*60,until:7*60,daily:0};
assert.equal(projectFinish(7200,1,null,0,moment(4,19)).finish,+moment(4,21));
assert.equal(projectFinish(3600,1,mainWindow,0,moment(4,9,30)).finish,+moment(5,9,30));
assert.equal(projectFinish(3600,1,mainWindow,0,moment(4,8)).finish,+moment(4,10));
assert.equal(projectFinish(60,1,mainWindow,0,moment(4,10)).first,+moment(5,9));
assert.equal(projectFinish(3600,1,nightWindow,0,moment(4,6,30)).finish,+moment(4,23,30));
assert.equal(projectFinish(5400,1,nightWindow,0,moment(4,23)).finish,+moment(5,0,30));
assert.equal(projectFinish(1800,1,{...nightWindow,daily:3600},3000,moment(4,23)).finish,+moment(5,0,20));
assert.equal(projectFinish(3600,1,{...nightWindow,daily:3600},3600,moment(4,20)).first,+moment(5,0));
assert.equal(projectFinish(5400,1,{...nightWindow,daily:3600},0,moment(4,6,30)).finish,+moment(5,0,30));
assert.equal(projectFinish(0,1,null,0,moment(4,2)).active,0);
assert.equal(projectFinish(5,0),null);
assert.equal(projectFinish(5,1,{from:80,until:80,daily:1e9}),null);
assert.equal(projectFinish(1e12,1,{...nightWindow,daily:1},0,moment(4,20)).finish,null);
state.cap=1e6;
assert.match(estimateOutput(3600e6,2e6,null,0,moment(4,3)),/1 h/);
assert.match(estimateOutput(3600e6,2e6,null,0,moment(4,3)),/speed limit applied/);
state.cap=0;
assert.equal(observedRate(),null);
state.observed={files:4,rate:4e6};
assert.equal(observedRate().rate,4e6);
state.observed=null;
const recoverySample={index:1,original:{id:'wiki',size:200,saved:0,state:'missing',path:'Library/example.zim'},path:'Repairs/Library/example.zim',staged:null,repair:'verified',bytes:200};
assert.match(recoveryCard(recoverySample),/Review restore/);
assert.doesNotMatch(recoveryCard({...recoverySample,original:{...recoverySample.original,state:'partial'}}),/Review restore/);
assert.doesNotMatch(recoveryCard({...recoverySample,repair:'present'}),/Review restore/);
assert.doesNotMatch(recoveryCard({...recoverySample,blocked:true}),/Review restore/);
assert.match(recoveryCard({...recoverySample,staged:5}),/Resume restore/);
const emptyRecovery=recoveryView({summary:{partial:0,present:65,verified:0,missing:260,conflict:0},rows:[]});
assert.doesNotMatch(emptyRecovery,/260 missing/);
assert.match(emptyRecovery,/Archive health/);
state.root='T:';
state.total=4e12;
state.summary={saved:900,present:2,verified:1,missing:3,partial:1,conflict:0};
assert.match(dashboard(),/Library coverage/);
assert.ok(dashboard().includes(percentOf(state.total-state.free,state.total)+' used')||dashboard().includes('<strong>'+percentOf(state.total-state.free,state.total)+'</strong><small>drive used</small>'));
assert.doesNotMatch(dashboard(),/by size|Remaining payload/);
assert.doesNotMatch(dashboard(),/of 325 files verified|files unfinished/);
assert.match(dashboard(),/1 verified file/);
assert.match(dashboard(),/data-id="recovery"/);
assert.match(dashboard(),/1 file awaiting verification/);
$('#pace').value='10';$('#paceUnit').value='1';
estimateDialog('plan');
assert.match($('#timeResult').innerHTML,/Estimated transfer finish/);
$('#paceUnit').value='8';$('#paceUnit').onchange({target:{value:'8'}});
assert.equal(Number($('#pace').value),80);
$('#fromClock').value='07:00';$('#toClock').value='07:00';$('#fromClock').oninput();
assert.match($('#timeResult').innerHTML,/must differ/);
$('#useWindow').checked=false;$('#useWindow').onchange();
assert.match($('#timeResult').innerHTML,/Estimated transfer finish/);
$('#modal').close();
assert.equal(estimateScope().find(s=>s.key==='plan').ids.join(','),'books,wiki');
assert.equal(percentOf(999999,1e6),'>99.9%');
const sampleExport={format:'offline-vault/1',saved:['books'],pick:['wiki'],articles:[{id:'books',path:'A/Book',title:'Story'}]};
assert.equal(parsePrefs(sampleExport).articles[0].title,'Story');
const import3=parsePrefs({...sampleExport,format:'offline-vault/3',light:false,view:'list',lastQueue:['rg','wiki','books'],saved:['books','books'],articles:[...sampleExport.articles,{...sampleExport.articles[0],title:'Another name'}]});
assert.equal(import3.articles[0].title,'Story');
assert.equal(import3.articles.length,1);
assert.equal(import3.saved.length,1);
assert.equal(parsePrefs({...sampleExport,format:'offline-vault/2',catalog:'v'}).lastQueue.length,0);
assert.throws(()=>parsePrefs({...import3,format:'offline-vault/3',view:'new'}));
assert.throws(()=>parsePrefs({...import3,format:'offline-vault/3',light:1}));
assert.throws(()=>parsePrefs({...import3,format:'offline-vault/3',lastQueue:['other']}));
assert.throws(()=>parsePrefs({...import3,format:'offline-vault/3',articles:[{id:'books',path:'bad'+String.fromCharCode(0),title:'Book'}]}));
const originalDraft=picked;
picked=new Set();
const defaults=importPlan(import3,new Set(['saved','articles']));
assert.equal(defaults.combined.pick.length,0);
assert.equal(Object.hasOwn(defaults.combined,'light'),false);
const allSettings=importPlan(import3,new Set(Object.keys(prefLabels)));
assert.deepEqual(allSettings.combined.pick,['wiki','books']);
assert.equal(allSettings.combined.view,'list');
assert.equal(allSettings.combined.light,false);
assert.equal(allSettings.additions.lastQueue.length,1);
assert.equal(Object.hasOwn(allSettings.combined,'lastQueue'),false);
assert.equal(picked.size,0);
const onlyLast=importPlan(import3,new Set(['lastQueue']));
assert.equal(onlyLast.additions.lastQueue.length,2);
assert.match(importOptions(import3),/Last recorded queue/);
assert.doesNotMatch(importOptions(import3),/value="lastQueue" checked/);
assert.doesNotMatch(importOptions({...import3,articles:[{id:'books',title:'<test>',path:'a'}]}),/<test>/);
picked=originalDraft;
assert.throws(()=>parsePrefs({...sampleExport,catalog:'wrong catalog'}));
assert.throws(()=>parsePrefs({...sampleExport,saved:['unknown']}));
assert.throws(()=>parsePrefs({...sampleExport,articles:[{id:'books',path:'../bad',title:'bad'}]}));
assert.throws(()=>parsePrefs({...sampleExport,articles:[{id:'rg',path:'A/Book',title:'bad'}]}));

items=[{id:'wiki',name:'My book',type:'read',files:[{path:'book.zim'}]}, {id:'small',type:'ai',name:'Small model',bytes:19e9},{id:'large',type:'weights',name:'Large model',bytes:88e9}];
state.reader=true;state.stats={wiki:{state:'ready'},small:{state:'ready'},large:{state:'missing'}};
by=Object.fromEntries(items.map(x=>[x.id,x]));
assert.match(libraryScreen(),/1 of 1 books selected/);
assert.deepEqual([...defaultPassages([{id:'wiki'},{id:'wiki'},{id:'docs'}])].join(','),'0,2,1');
study.question='Question';study.found=[{id:'wiki',title:'<b>Example',excerpt:'<img onerror=alert(1)>'}];study.chosen=[0];
study.answer='A claim [1] <script>';study.cites=[0];
assert.doesNotMatch(passagesHTML(),/<img |<script>/);
assert.match(passagesHTML(),/data-act="viewSource" data-id="0"/);
state.preview=true;
assert.doesNotMatch(passagesHTML(),/data-act="reviewAsk"/);
state.preview=false;confirmModel();
assert.match($('#modal').innerHTML,/127\.0\.0\.1:8080/);
assert.match($('#modal').innerHTML,/Send once to local model/);
assert.equal(computerList().length,3);
assert.equal(memoryBand(18e9,computerList()[0])[1],'positive');
assert.equal(memoryBand(19e9,computerList()[0])[1],'warning');
assert.equal(memoryBand(25e9,computerList()[0])[1],'over');
assert.equal(memoryBand(88e9,computerList()[2])[1],'positive');
assert.ok(!validComputer({name:'x',pool:'gpu',gb:8,reserve:8}));
assert.match(machines(),/Large model/);
modelFilter='ready';assert.doesNotMatch(machines(),/Large model/);
catalog.ui={computerProfiles:[{name:'<test>',pool:'gpu',gb:12,reserve:2}]};
assert.match(machines(),/&lt;test&gt;/);
assert.equal(computerList()[0].gb,12);

items[1].files=[{path:'base.gguf',size:13e9},{path:'mmproj.gguf',size:2e9}];
items[2].files=[{path:'part1.gguf',size:20e9},{path:'part2.gguf',size:20e9}];
{
 // Windows lists shared memory separately. Only dedicated bytes fund the GPU estimate.
 const gib=2**30;
 const card={name:'Discrete GPU',dedicated:8*gib,shared:Math.round(31.9*gib)};
 machine.info={ram:64*gib,gpuScan:true,adapters:[card]};
 const [system,gpu]=detectedProfiles(machine.info);
 assert.equal(system.bytes,64*gib);
 assert.equal(gpu.bytes,8*gib);
 assert.equal(gpu.gb-gpu.reserve,6);
 assert.equal(gpu.reserve,2);
 assert.equal(memoryBand(6e9,gpu)[1],'positive');
 assert.equal(memoryBand(7e9,gpu)[1],'warning');
 assert.equal(memoryBand(13e9,gpu)[1],'over');
 assert.equal(fitCandidates(gpu,true).length,0);
 assert.match(hardwareBlock(),/Discrete GPU · 8[.]0 GiB dedicated/);
 assert.deepEqual(detectedProfiles({ram:64*gib,adapters:[{...card,shared:0}]}),[system,gpu]);
}
machine.info={arch:'x86_64',threads:12,ram:64e9,available:46e9,gpuScan:true,adapters:[{name:'Example <GPU>',dedicated:18e9},{name:'Integrated',dedicated:0}]};
assert.equal(detectedProfiles(machine.info).length,2);
assert.equal(detectedProfiles(machine.info)[1].gb,18);
assert.equal(detectedProfiles(machine.info)[1].reserve,4);
assert.equal(fitCandidates(detectedProfiles(machine.info)[1],true).length,1);
assert.equal(fitCandidates(detectedProfiles(machine.info)[1],true)[0].bytes,13e9);
assert.equal(fitCandidates(detectedProfiles(machine.info)[0],true)[0].it.id,'small');
assert.equal(fitCandidates(detectedProfiles(machine.info)[0],true)[1].bytes,40e9);
assert.match(hardwareBlock(),/Example &lt;GPU&gt;/);
assert.match(hardwareBlock(),/Small model/);
assert.doesNotMatch(hardwareBlock(),/Large model/);
assert.match(hardwareBlock(),/Less RAM/);
machine.showAll=true;
assert.match(hardwareBlock(),/Large model/);
machine.index=1;assert.doesNotMatch(hardwareBlock(),/Large model/);
state.stats.small.state='conflict';
assert.equal(fitCandidates(detectedProfiles(machine.info)[1],true).length,0);
state.stats.small.state='ready';
state.preview=true;
assert.doesNotMatch(serverPanel(),/data-act="listLocal"/);
state.preview=false;
assert.match(serverPanel(),/Check server/);
localChat.selection={model:'sample <tag>',server:'1234'};
confirmModel();
assert.equal(localReview.target.model,'sample <tag>');
assert.match($('#modal').innerHTML,/127\\.0\\.0\\.1:1234/);
assert.match($('#modal').innerHTML,/sample &lt;tag&gt;/);
assert.doesNotMatch($('#modal').innerHTML,/<tag>/);
localChat.selection=null;machine.info=null;
// In-memory coverage for the backup planner. No file copies or connected browser.
items=[{id:'wiki',name:'Wikipedia'},{id:'q38',name:'Model'},{id:'llama-win',name:'Runtime'}];
by=Object.fromEntries(items.map(x=>[x.id,x]));
favorites=new Set(['wiki']);
backup.files=[{index:0,id:'wiki',state:'present',path:'Library/wiki.zim',size:400},{index:1,id:'q38',state:'verified',path:'Models/one',size:600},{index:2,id:'q38',state:'partial',path:'Models/two',size:900},{index:3,id:'llama-win',state:'conflict',path:'Runtime/bad',size:300}];
pickBackup('all');assert.equal(backupSelection().join(','),'0,1');
assert.equal(copyBytes(availableFiles()),1000);
pickBackup('favorites');assert.equal(backupSelection().join(','),'0');
pickBackup('kit-0');assert.equal(backupSelection().join(','),'1');
state.stats={wiki:{state:'ready'},q38:{state:'partial'},'llama-win':{state:'conflict'}};
state.planner.plan=null;state.preview=true;
backup.drive='H';backup.drives=['H'];
assert.match(backupCards(),/Preview · No writes/);
backupSummary();assert.match($('#backupSummary').innerHTML,/Incomplete kit/);
backup.chosen.add(3);backupSummary();assert.equal($('#backupReview').disabled,true);
const dry={path:'V:/OfflineVault-Backup',label:'<script>',format:'NTFS',reader:'Reader',total:400,needed:0,free:1e8,conflicts:0,reserve:1e7,enough:true,files:[{path:'safe',state:'recheck',size:400}]};
reviewCopy(dry);
assert.doesNotMatch($('#modal').innerHTML,/<script>|beginBackup/);
state.preview=false;reviewCopy({...dry,conflicts:1});assert.doesNotMatch($('#modal').innerHTML,/beginBackup/);
reviewCopy({...dry,enough:false});assert.doesNotMatch($('#modal').innerHTML,/beginBackup/);
reviewCopy(dry);assert.match($('#modal').innerHTML,/disabled id="copyNow"/);
assert.match($('#modal').innerHTML,/confirmBackup/);

// Verify the offline catalog view and injected provider examples without a browser.
items=rawItems.map(it=>({...it,type:it.group==='originals'?'weights':it.files[0].path.startsWith('Software/')?'software':'ai'}));
by=Object.fromEntries(items.map(x=>[x.id,x]));
state.stats=Object.fromEntries(items.map(x=>[x.id,{state:'missing'}]));
state.mode='offline';state.preview=true;catalog.ui={};feed={reviews:[],observations:[],searches:[],extras:[],status:{}};
const sourceMap=sources();
assert.ok(sourceMap.has('github:BurntSushi/ripgrep'));
assert.ok(sourceMap.has('models:unsloth/Qwen3.8-27B-GGUF'));
assert.equal(manualExtras.length,30);
assert.equal(new Set(manualExtras.map(row=>row.name)).size,30);
assert.ok(manualExtras.every(row=>row.folder&&row.check&&row.example>0&&row.related.every(id=>by[id]||['devdocs-6','repair-0'].includes(id))));
assert.ok(manualExtras.every(row=>!row.source||row.source.startsWith('https://')));
assert.equal(manualExtras.reduce((total,row)=>total+row.example,0),208);
const localComparison=compareDesk();
assert.match(localComparison,/familyScene scene0/);assert.match(localComparison,/familyScene scene1/);assert.match(localComparison,/familyScene scene2/);
assert.match(localComparison,/Qwen3.8 27B/);assert.match(localComparison,/Gemma 4/);
assert.ok(modelOptions().find(x=>x.id==='q38').bytes<by.q38.bytes);
{
 const options=modelOptions(),pick=id=>options.find(x=>x.id===id);
 assert.equal(options.filter(x=>x.original).length,7);
 for(const ids of variantSets){
   assert.ok(ids.every(id=>pick(id)?.pins),ids.join(','));
   assert.equal(modelDifference(pick(ids[0]),pick(ids.at(-1))),'Original and converted weights');
   if(ids.length===3)assert.equal(modelDifference(pick(ids[0]),pick(ids[1])),'Different quantizations')
 }
 const a=pick('qwen4'),b=pick('qwen4-8bit'),other={...a,id:'other'};
 assert.equal(a.parts,3);assert.equal(pick('src35').parts,33);
 const targets=matchTargets([a]),parts=a.pins.split('|');
 assert.equal(matchedParts(targets,[parts[0],parts[0]])[0].found,1);
 assert.equal(matchedParts(targets,[parts[0],parts[0]])[0].complete,false);
 assert.equal(matchedParts(targets,parts.slice().reverse())[0].complete,true);
 assert.equal(matchedParts(targets,['wrong']).length,0);
 assert.equal(matchTargets([{...a,adapters:[],weights:[{path:'a.gguf',size:1}]}]).length,0);
 assert.equal(matchTargets([pick('src35')])[0].pins.length,33);
 for(const id of ['tiny','q4b','embed']){
   assert.match(runtimeFacts(pick(id)).test,/Past Vault test/);
   assert.equal(runtimeFacts({...pick(id),pins:'changed'}).test,'No recorded test')
 }
 assert.equal(modelDifference(a,a),'Same selection');
 assert.equal(modelDifference(a,other),'Identical weight pins');
 const files=a.pins.split('|').map(p=>({method:'sha256',digest:p.split('-')[1].toUpperCase(),size:Number(p.split('-')[0])})).reverse();
 assert.equal(weightPins(files),a.pins);
 assert.equal(weightPins([...files,{size:12,method:'sha256',digest:'partial'}]),'');
 assert.equal(modelDifference(a,{...other,pins:weightPins(files.slice(1))}),'Some shared weight files');
 assert.equal(modelDifference(a,{...other,pins:b.pins,tag:'other-tag'}),'Different repository revisions');
 assert.equal(modelDifference(a,{...other,pins:b.pins}),'Different weight records');
 assert.doesNotMatch(compareRelations([{...a,pins:''},{...other,pins:''}]),/Identical/);
 runner.samples.unshift({id:a.id,backend:'cpu',wallRate:23.47,example:'<img src=x>'});
 assert.match(modelEvidence(a,0),/23.5 tokens/);assert.doesNotMatch(modelEvidence(a,0),/<img/);
 assert.match(modelEvidence(b,1),/No speed sample/);
 runner.samples.shift()
}
assert.equal(quant('Qwen-UD-Q4_K_M.gguf'),'Q4_K_M');
assert.equal(quant('model-MXFP4.gguf'),'MXFP4');
assert.doesNotMatch(updateMonitor(),/data-act="runChecks"/);
feed.generations=[{name:'Qwen',publisher:'Qwen',entries:[
 {repo:'Qwen/Qwen5.6-27B',version:'5.6',rank:560,at:2,conversion:false},
 {repo:'unsloth/Qwen5.6-27B-GGUF',version:'5.6',rank:560,at:2,conversion:true},
 {id:'qwen4',version:'4',rank:400,repo:'ggml-org/Qwen4-35B-A3B-GGUF'},
 {id:'q38',version:'3.8',rank:380,repo:'unsloth/Qwen3.8-27B-GGUF'}
]}];
assert.equal(generationRows()[0].base.id,'qwen4');
state.stats.q38.state='ready';
assert.equal(generationRows()[0].base.id,'q38');
assert.equal(generationRows()[0].higher.length,3);
assert.match(generationDesk(),/Publisher name match/);
assert.match(generationDesk(),/Third-party listing/);
assert.match(generationDesk(),/Original catalog/);
assert.doesNotMatch(generationDesk(),/data-act="reviewPublishers"/);
assert.match(updateMonitor(),/New generations · 1/);
generations.base.set('Qwen','qwen4');
assert.equal(generationRows()[0].higher.length,2);
generations.base.clear();
state.mode='online';state.preview=false;
assert.match(generationDesk(),/data-act="reviewPublishers"/);
reviewPublishers();
assert.match($('#modal').innerHTML,/value="Qwen" checked/);
assert.doesNotMatch($('#modal').innerHTML,/value="unsloth" checked/);
state.mode='offline';state.preview=true;state.stats.q38.state='missing';feed.generations=[];
$('#modal').close();
{
 const host='https://github.com/',link=githubLink(host+'NVIDIA/NOCA/blob/main/hosted_docs/docs/quickstart/index.mdx?utm_source=ignored&language=wsl2#windows-wsl2-setup');
 assert.equal(link.target,'wsl2');assert.equal(link.path,'hosted_docs/docs/quickstart/index.mdx');
 assert.equal(link.section,'windows-wsl2-setup');assert.equal(link.repo,'NVIDIA/NOCA');assert.equal(link.ref,'main');
 assert.ok(!JSON.stringify(link).includes('ignored'));
 assert.equal(githubLink('someone/app.git').repo,'someone/app');
 assert.equal(githubLink(host+'someone/app/releases/tag/v1.2.3').tag,'v1.2.3');
 assert.equal(githubLink(host+'someone/app/releases/download/v2/project.exe').file,'project.exe');
 assert.equal(githubLink(host+'someone/app/releases/download/v2%2Frelease%2Bx/project.exe').tag,'v2/release+x');
 for(const v of ['','a//b','../b','a%2fb','a\\\\b','a..b','a?b','a\\nb','x'.repeat(160),'..'])assert.equal(ghValidTag(v),false,v);
 for(const v of ['v2','v2-rc.1','release/v2+foo','v1_3'])assert.ok(ghValidTag(v));
 assert.equal(githubLink(host+'someone/app/commit/'+'a'.repeat(40)).kind,'Source commit');
 assert.equal(githubLink(host+'owner/repo/tree/main/docs').kind,'Source folder');
 assert.equal(githubLink(host+'owner/repo/blob/main/Quick%20Start.md').path,'Quick Start.md');
 for(const bad of ['http://github.com/a/b','https://github.com.evil.example/a/b','https://github.com@evil.example/a/b','https://user@github.com/a/b','https://github.com:1234/a/b','github.com/a/b',host+'login/oauth',host+'owner/repo/blob/main/../x',host+'owner/repo/blob/ref/%2e%2e',host+'owner/repo/blob/ref/a%2Fb',host+'a/b/releases/download/v1/asset/other',host+'a/b/blob/ref/a%5Cb',host+'a/b/blob/ref/abc%00',host+'a/b/blob/ref/%3Cscript%3E',host+'a/b/blob/ref/%E2%80%AE',host+'a/b/issues/23',host+'a/b?language=wsl&os=linux']){
   assert.equal(githubMatch(bad),null,bad)
 }
 assert.equal(ghPlatform('noca_linux_amd64.tar.gz','windows').fit,'other');
 assert.equal(ghPlatform('noca_linux_amd64.tar.gz','wsl2').fit,'likely');
 const plan={repo:'owner/project',commit:'a'.repeat(40),reference:'main',tag:'v1',docs:['README.md'],source:true};
 const check={at:1234,sourceId:'991/201',tree:'c'.repeat(40),received:1800,
   branchCommit:'b'.repeat(40),tagCommit:'d'.repeat(40),docs:[{name:'README.md',status:'listed',bytes:500}]};
 const previous=ghCheckSummary(plan,check,false);
 assert.ok(previous.includes('Previous check')&&previous.includes('Branch points to a different commit')&&previous.includes('Release tag points to a different commit'));
 const result={plan,check,files:[{name:'README.md',status:'unknown',limit:262144},{name:'Source ZIP',status:'present',limit:536870912}]};
 assert.ok(ghPlanBudget(result,{bytes:200}).includes('700 known bytes'));
 assert.equal(ghPlanRelease(result,{options:[]}), '');
 const untrusted=ghPlanFile({name:'<img>',destination:'<script>',url:'https://example.invalid/<img>',limit:1000,status:'missing'}, {status:'unsupported'});
 assert.ok(untrusted.includes('&lt;img&gt;')&&!untrusted.includes('<img')&&!untrusted.includes('<script>')&&untrusted.includes('Unsupported entry'));
 assert.equal(ghPlatform('mytool-win-arm64.zip','windows').fit,'other');
 assert.equal(ghPlatform('mytool-x86_64-pc-windows-msvc.zip','windows').fit,'likely');
 assert.equal(ghPlatform('app-darwin-arm64.zip','windows').fit,'other');
 assert.equal(ghPlatform('tool.zip','windows').fit,'unknown');
}
const rg=sourceMap.get('github:BurntSushi/ripgrep');
{
 // The exact files decide. A changed tag or page alone is never a new version.
 const state0=state,row=(more={})=>({id:'rg',added:[],sources:[rg.key],state:'same',at:1783000000,failed:null,have:null,newest:{id:'rg',tag:'v1'},later:null,trial:null,files:[],gone:[],...more});
 const next={source:rg.key,name:'rg-2.zip',size:5e6,url:'https://github.com/x',tag:'v2',published:'2026-12-24T10:00:00Z',add:true};
 const label=()=>updateState(sources().get(rg.key))[0],view=x=>newerRow(x,newerKey(x,sources()));
 feed.observations=[{kind:'github',repo:rg.repo,available:true,checked:2,versions:[{at:1,tag:'changed'}]}];
 feed.newer=[row()];state={...state,mode:'online',preview:false,stats:{...state.stats,rg:{state:'ready',done:2,n:600}}};
 assert.equal(label(),'Up to date');
 assert.match(view(row()),/Up to date/);assert.match(view(row()),/You have v1/);assert.ok(view(row()).includes(glyphs.thumb)&&!view(row()).includes('newer-get'));
 assert.match(newerResult(),/Everything is up to date/);
 const fresh=row({state:'newer',newest:null,have:{id:'rg',tag:'v1'},files:[next]});
 feed.newer=[fresh];assert.equal(label(),'Newer version');
 assert.match(view(fresh),/You have v1 · New: v2 from .*2026 · 5.0 MB/);assert.match(view(fresh),/data-act="newer-get" data-id="rg"/);
 assert.match(newerResult(),/1 newer version</);syncNewer(feed.newer);
 assert.match(vaultNavigation(),/Settings<small class="navNew"[^>]*>1</);assert.match(newerShelf(),/newer-get/);assert.match(newerNote('rg'),/Newer version/);assert.equal(newerNote('wiki'),'');
 // A part that can't be added is named next to the ones that can.
 assert.match(view({...fresh,files:[next,{...next,name:'b.zip',add:false}]}),/Vault can add 1 of these 2 files\. The project lists no checksum/);
 // A title from a changed source is never announced as current.
 feed.reviews=[{kind:'github',repo:rg.repo,held:true}];feed.newer=[row()];
 assert.match(view(row()),/Source conflict/);assert.doesNotMatch(newerResult(),/up to date/i);assert.match(newerResult(),/1 title needs a closer look/);
 feed.reviews=[];feed.newer=[fresh];
 // Files without a checksum are named, never offered.
 const bare={...fresh,files:[{...next,add:false}]};
 assert.match(view(bare),/no checksum/);assert.doesNotMatch(view(bare),/newer-get/);
 syncNewer([bare]);assert.equal(newerShelf(),'');
 // A test version is named under a thumbs up. It never counts as newer.
 const tried=row({trial:'b2'});feed.newer=[tried];syncNewer(feed.newer);
 assert.match(view(tried),/>Up to date/);assert.match(view(tried),/A test version, b2, is out\. Vault doesn’t offer test versions/);
 assert.match(newerResult(),/Everything is up to date/);assert.doesNotMatch(vaultNavigation(),/navNew/);assert.equal(newerShelf(),'');
 const between=row({state:'unsure',newest:null,later:'v3',trial:'b2'});feed.newer=[between];
 assert.match(view(between),/Version v3 is out, but only test versions such as b2 have a file like yours/);
 assert.doesNotMatch(view(between)+newerResult(),/up to date/i);assert.match(newerResult(),/1 title needs a closer look/);
 assert.ok(!view(row({trial:'<img src=x>'})).includes('<img')&&!view({...between,later:'<img src=x>'}).includes('<img'));
 feed.newer=[fresh];
 // A failed check never leaves a title marked as up to date.
 const limited=row({failed:'limit'});
 assert.match(view(limited),/Couldn’t check/);assert.match(view(limited),/Try again in an hour/);assert.doesNotMatch(view(limited),/>Up to date/);
 assert.match(view({...fresh,failed:'connection'}),/newer-get/);assert.match(view({...fresh,failed:'connection'}),/last check didn’t work/);
 feed.newer=[limited];assert.match(newerResult(),/No newer version found/);assert.match(newerResult(),/1 title needs a check/);
 // Copies in Downloads, removed files, later versions and unsaved titles.
 feed.checks={'extra-new':{status:'queued'}};
 assert.match(view(row({added:['extra-new'],newest:{id:'extra-new',tag:'v2'}})),/data-act="viewDownload" data-id="extra-new"/);
 feed.checks['extra-new'].status='verified';assert.match(view(row({newest:{id:'extra-new',tag:'v2'}})),/You have v2/);
 assert.match(view(row({state:'gone',newest:null,gone:['a.zip']})),/Keep your copy/);
 assert.match(view(row({later:'v9'})),/Version v9 is out, but it has no file like this one/);
 state.stats.rg.state='missing';assert.match(view(fresh),/On Vault’s list: v1/);assert.equal(newerMine(fresh),false);
 const sample=row({state:'unchecked',at:null,newest:null}),odd={...sample,id:'extra-odd',item:{id:'extra-odd',name:'a/b / <img src=x>.zip',role:'GitHub',link:'https://github.com/a/b'}};
 feed.newer=[sample];assert.match(newerResult(),/Nothing to check yet/);
 state.stats.rg.state='ready';assert.match(newerResult(),/Nothing checked yet/);
 assert.ok(!view(odd).includes('<img')&&view(odd).includes('b · &lt;img src=x&gt;.zip'));
 assert.ok(!view({...odd,state:'newer',files:[{...next,tag:'<img src=x>'}],have:{id:'extra-odd',tag:'<img src=x>'}}).includes('<img'));
 // A model page has no version names, so say what happened instead.
 assert.match(newerText({...fresh,sources:['models:a/b'],have:{id:'rg',tag:null},files:[{...next,tag:null}]},'newer')[0],/^The publisher replaced this file. Page last changed .*2026/);
 feed.newer=[fresh];feed.observations[0].available=false;assert.equal(label(),'Couldn’t check');
 state.mode='restricted';assert.match(updateMonitor(),/Restricted mode. Checking needs Online mode/);assert.doesNotMatch(updateMonitor(),/data-act="reviewChecks"/);
 state.mode='online';assert.match(updateMonitor(),/data-act="reviewChecks"/);
 syncNewer([]);feed.newer=[];delete feed.checks;state=state0
}
assert.match(sourceList([rg]),/ripgrep/);
{
 const pinned={...rg,sourceHold:false,observation:{available:true,inspection:'example',versions:[{tag:'v2'}]},
   review:{tag:'v2',token:'example',continuity:{version:1,stage:'match'},options:[{id:'extra-test',bytes:99,files:[{path:'app-win-x64.zip',method:'sha256',size:99,digest:'3'.repeat(64)}]}]}};
 const oldMode=state.mode,oldPreview=state.preview;
 state.mode='online';state.preview=false;
 const first=githubLink('https://github.com/BurntSushi/ripgrep/releases/tag/v1');
 const latest={...first,tag:''};
 const selected={...first,tag:'v2'};
 assert.doesNotMatch(ghReleases(pinned,[],selected),/gh-choice/);
 const exact={...pinned,review:{...pinned.review,requestedTag:'v2'}};
 assert.match(ghReleases(exact,[],selected),/gh-choice/);
 assert.doesNotMatch(ghReleases({...exact,review:{...exact.review,held:true}},[],selected),/gh-choice/);
 assert.doesNotMatch(ghReleases(pinned,[],first),/gh-choice|app-win-x64/);
 assert.match(ghReleases(pinned,[],latest),/gh-choice/);
 const row={id:'another',status:'Verified',extra:true,tag:'v2',f:pinned.review.options[0].files[0]};
 assert.doesNotMatch(ghReleases(pinned,[row],latest),/gh-choice/);
 assert.doesNotMatch(ghReleases({...pinned,sourceHold:true},[],latest),/gh-choice/);
 assert.doesNotMatch(ghReleases({...pinned,observation:{available:false}},[],latest),/gh-choice/);
 state.mode=oldMode;state.preview=oldPreview
}
const fixtureReview={kind:'github',repo:rg.repo,info:{fork:true},tag:'sample',advisories:null,options:[],excluded:[{file:'<unsafe>',reason:'Missing digest'}],signatureFiles:['example.sig']};
feed.reviews=[fixtureReview];openSource(rg.key);
assert.match($('#modal').innerHTML,/Advisories unavailable/);
assert.match($('#modal').innerHTML,/listing unconfirmed/);
fixtureReview.signatureListing=1;
assert.match(evidence(fixtureReview),/example.sig · unverified/);
assert.doesNotMatch($('#modal').innerHTML,/<unsafe>|data-act="inspectSource"|data-act="reviewQueue"/);
fixtureReview.advisories=[];
assert.match(evidence(fixtureReview),/No published advisories/);
const fake={kind:'models',repo:'example/author',tag:'f'.repeat(40),info:{},options:[{id:'extra-test',name:'example/author / sample',bytes:12,files:[{path:'a.gguf',digest:'a'.repeat(64),size:6},{path:'b.gguf',digest:'b'.repeat(64),size:6}]}]};
fake.continuity={stage:'first',version:1,issues:[],fileCount:2,pinned:0};
fake.token='fresh';feed.reviews.push(fake);state.preview=false;state.mode='online';
assert.doesNotMatch(releaseFiles(fake),/data-act="reviewQueue"/);
const observation={kind:fake.kind,repo:fake.repo,versions:[{tag:fake.tag}],available:true,inspection:null};
feed.observations.push(observation);
assert.doesNotMatch(releaseFiles(fake),/data-act="reviewQueue"/);
observation.inspection=fake.token;
assert.match(releaseFiles(fake),/Review all parts/);assert.match(releaseFiles(fake),/2 parts/);
assert.match(modelOptions().find(x=>x.id==='extra-test').title,/sample/);
assert.match(evidence(fake),/First observation/);
fake.continuity.stage='blocked';fake.continuity.issues=['Unexpected <change>'];
assert.match(evidence(fake),/Additions blocked/);
assert.doesNotMatch(evidence(fake),/<change>/);
assert.doesNotMatch(releaseFiles(fake),/data-act="reviewQueue"/);
delete fake.continuity;
assert.doesNotMatch(releaseFiles(fake),/data-act="reviewQueue"/);
state.mode='offline';
assert.doesNotMatch(releaseFiles(fake),/data-act="reviewQueue"/);

`,ctx);
console.log('Planner, review gates, schedules, imports, citations, hardware, backups, discovery, split sets, performance controls, forecasts, recovery and dashboard passed.');
const expected={format:'offline-vault/3',saved:['books'],pick:['wiki'],lastQueue:['rg'],light:false,view:'list',articles:[{id:'books',path:'A/Book',title:'Title'}]};
const fields=[],button={},status={};
let output='';
const fixture={
 document:{querySelector:id=>id==='#total'?status:button,createElement:()=>({click(){}})},
 localStorage:{getItem(k){fields.push(k);return JSON.stringify(expected[k])}},
 Blob:class{constructor(parts){output=parts[0]}},
 URL:{createObjectURL(){return 'blob:test'}},
 setTimeout(){}
};
vm.runInNewContext(source('export.js'),fixture);
assert.equal(output,'');
assert.deepEqual(fields,['saved','articles','pick','lastQueue','light','view']);
assert.equal(button.disabled,false);
button.onclick();
assert.deepEqual(JSON.parse(output),expected);
console.log('Legacy export read only the six supported fields and required a click before creating data.');
