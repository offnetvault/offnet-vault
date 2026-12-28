// Drive Local AI against a test double for the service. No machine access.
const assert=require('node:assert/strict');
const vm=require('node:vm'),fs=require('node:fs'),path=require('node:path');
const nodes=new Map(), log=[];
let click;
const document={
 addEventListener(k,f){if(k==='click')click=f},
 querySelectorAll(){return []},
 querySelector(id){
  if(!nodes.has(id))nodes.set(id,{innerHTML:'',addEventListener(){},showModal(){this.open=true},close(){this.open=false}});
  return nodes.get(id)
 }
};
const fetch=async(url,request)=>{
 assert.equal(url,'/api/action');
 const body=JSON.parse(request.body);log.push(body);
 const file={path:'Models/tiny/demo.gguf',digest:'a'.repeat(64),size:123};
 const result={
   reviewModel:{id:'tiny',name:'Test',backend:'cpu',model:file,runtime:file,token:'ticket'},
   startModel:{session:'session',name:'Test',phase:'checking',active:true,backend:'cpu',size:123,checked:22},
   stopModel:{session:'session',phase:'stopping',active:true},
   benchmarkModel:{tokens:4,elapsedMs:500,wallRate:8,example:'Test <demo>'},
   computer:{ram:64e9,available:52e9,adapters:[{name:'Test GPU',dedicated:24e9}],gpuScan:true,arch:'test',threads:8},
   localModels:{ids:['A','B']},askLocal:{answer:'Response [1]'}
 };
 assert.ok(Object.hasOwn(result,body.action));
 return {ok:true,json:async()=>result[body.action]}
};
const ctx=vm.createContext({document,assert,fetch,localStorage:{getItem(){return null}},setTimeout(){},clearTimeout(){},IntersectionObserver:class{}});
for(const file of ['session.js','vault.js','launch.js','local.js','semantic.js','study.js','app.js']){
 const src=fs.readFileSync(path.join(__dirname,'..','frontend',file),'utf8');
 vm.runInContext(file==='app.js'?src.slice(0,src.lastIndexOf('\ninit().catch')):src,ctx,{filename:file})
}
const run=src=>vm.runInContext(src,ctx);
const el=id=>document.querySelector(id);
const press=async(act,id='')=>click({target:{closest:()=>({dataset:{act,id}})}});
(async()=>{
 run(`page='localAI';catalog={key:'test',ui:{}};items=[];state={preview:true,mode:'offline'};
      mountLocal($('#panel'))`);
 await new Promise(resolve=>setImmediate(resolve));
 assert.deepEqual(log,[{action:'computer'}]);
 assert.match(el('#pcSnapshot').innerHTML,/Test GPU/);
 assert.doesNotMatch(el('#serverPanel').innerHTML,/data-act="listLocal"/);
 await press('listLocal');
 assert.equal(log.length,1);
 await press('focusPool','1');
 assert.equal(run('machine.index'),1);
 run("page='machines'");
 await press('useBudget');
 assert.equal(el('#pcGB').value,24);
 assert.equal(el('#pcType').value,'gpu');
 assert.equal(log.length,1);
 run("state.preview=false;page='localAI';mountLocal($('#panel'))");
 el('#modelServer').onchange({target:{value:'1234'}});
 await press('listLocal');
 assert.deepEqual(log[1],{action:'localModels',server:'1234',localConsent:true});
 el('#localModel').onchange({target:{value:'1'}});
 await press('chooseLocal');
 assert.equal(log.length,2);
 run(`page='study';by={wiki:{name:'Wiki'}};study.question='What?';study.found=[
   {id:'wiki',title:'Selected',path:'A/One',excerpt:'Chosen'},
   {id:'wiki',title:'Unselected',path:'A/Two',excerpt:'Private'}];study.chosen=[0]`);
 await press('reviewAsk');
 assert.equal(log.length,2);
 assert.match(el('#modal').innerHTML,/127.0.0.1:1234/);
 assert.doesNotMatch(el('#modal').innerHTML,/Private/);
 await press('askOnce');
 assert.equal(log.length,3);
 assert.equal(log[2].action,'askLocal');
 assert.equal(log[2].server,'1234');
 assert.equal(log[2].model,'B');
 assert.equal(log[2].sources.length,1);
 assert.equal(log[2].sources[0].excerpt,'Chosen');
 assert.equal(run('study.answer'),'Response [1]');
 await press('askOnce');
 assert.equal(log.length,3);
 run(`page='localAI';state.preview=true;
      const fakeWeights={path:'Models/tiny/demo.gguf',size:123,digest:'a'.repeat(64)};
      catalog.launchable=['tiny'];by.tiny={id:'tiny',name:'Test <weight>',files:[fakeWeights]};
      state.stats={tiny:{state:'ready'}};state.job={active:false};
      mountLauncher()`);
 assert.match(el('#launchPanel').innerHTML,/Review launch/);
 assert.doesNotMatch(el('#launchPanel').innerHTML,/<weight>/);
 await press('reviewLaunch');
 assert.doesNotMatch(el('#modal').innerHTML,/data-act="approveLaunch"/);
 await press('approveLaunch');
 assert.equal(log.at(-1).action,'reviewModel');
 run("state.preview=false");
 await press('reviewLaunch');
 assert.match(el('#modal').innerHTML,/Verify and start/);
 assert.match(el('#modal').innerHTML,/one-use Windows pipe/);
 assert.match(el('#modal').innerHTML,/crash can leave temporary runtime files/);
 await press('approveLaunch');
 assert.deepEqual(log.at(-1),{action:'startModel',token:'ticket',id:'tiny',backend:'cpu',consent:true});
 assert.match(el('#launchPanel').innerHTML,/Verifying the model/);
 run("state.launcher.phase='ready';state.launcher.loadMs=1500;mountLauncher()");
 await press('sampleReview','session');
 assert.match(el('#modal').innerHTML,/describe a sunrise/);
 await press('runSample','session');
 assert.deepEqual(log.at(-1),{action:'benchmarkModel',session:'session',consent:true});
 assert.match(el('#launchPanel').innerHTML,/tokens\/s/);
 assert.doesNotMatch(el('#launchPanel').innerHTML,/<demo>/);
 await press('stopVaultModel','session');
 assert.deepEqual(log.at(-1),{action:'stopModel',session:'session'});
 run(`study.terms=['tuple'];study.hits=[];
      addMatches({sources:[{title:'other'},{title:'tuple'}],scores:[1,8]});
      assert.equal(study.found[0].title,'tuple');
      assert.equal(highlightMatch('<b>Tuples</b>'),'&lt;b&gt;<mark>Tuples</mark>&lt;/b&gt;')`);
 run(`assert.equal(placementLabel({backend:'vulkan'}),'GPU use unconfirmed');
      assert.equal(placementLabel({backend:'vulkan',placement:{offloaded:0}}),'No GPU layers reported');
      const rendered=sessionInfo({backend:'vulkan',size:1234,loadMs:123,placement:{offloaded:10,total:20,devices:[{name:'Tester <gpu>',mib:72.25}]}});
      assert.match(rendered,/10 of 20 layers on GPU/);
      assert.match(rendered,/Tester &lt;gpu&gt;/);
      assert.doesNotMatch(rendered,/<gpu>/);
      Object.assign(study,{draft:'What?',question:'What?',chosen:[1,0],cites:[1,0],answer:'Example [1]',found:[
        {id:'wiki',title:'Other',path:'A/Other',excerpt:'Other text'},
        {id:'wiki',title:'Chapter <2>',path:'A/Two',excerpt:'Test <data> is here.'}
      ],references:[1],respondent:'Test <model>',evidence:[{number:1,quote:'Test <data>'}]});
      const panelText=answerPanel(study);
      assert.match(panelText,/Test &lt;data&gt;/);
      assert.doesNotMatch(panelText,/<model>|<data>|Chapter <2>/);
      assert.match(panelText,/data-act="viewSource" data-id="1"/);
      assert.equal(sourceNotes().references[0].source,2);
      assert.equal(sourceNotes().references[0].quotes[0],'Test <data>');
      assert.equal(sourceNotes().sources[1].path,'A/Two');
      study.draft='New question?';
      assert.throws(()=>confirmModel(),/edited question/);
      study.draft=study.question;
      confirmModel();study.chosen=[0,1]`);
 const before=log.length;
 await assert.rejects(run("studyAction('askOnce','')"),/Selection changed/);
 assert.equal(log.length,before);
 await run("studyAction('toggleSource','1')");
 assert.equal(run('study.evidence.length'),0);
 run(`page='study';study.found.push({id:'wiki',path:'A/Three',title:'Third',excerpt:'Quote three'});
      state.preview=true;state.temporary=true;
      cacheSetting('mock','temp');assert.equal(load('mock',''),'temp');
      state.temporary=false;assert.equal(load('mock',''),'');
      study.chosen=[1,0,2];showPair();
      assert.deepEqual(study.chosen,[1,0]);
      assert.doesNotMatch(pairPanel(study),/data-act="reviewAsk"/);
      changeSide(1,1);assert.deepEqual(study.chosen,[1,0]);
      changeSide(1,2);assert.deepEqual(study.chosen,[1,2]);
      state.preview=false;localChat.selection={model:'vault-x',server:'managed',name:'Model'};
      state.launcher={active:true,session:'vault-x',phase:'ready'};
      assert.match(pairPanel(study),/Review with AI/);
      study.comparison={relationship:'conflict',summaries:['Potential <issue>','Check me']};
      study.evidence=[{number:1,quote:'Test <data>'},{number:2,quote:'Quote three'}];
      const panelPair=pairPanel(study);
      assert.match(panelPair,/Possible conflict/);
      assert.match(panelPair,/Potential &lt;issue&gt;/);
      assert.match(panelPair,/&lt;data&gt;/);
      assert.deepEqual(sourceNotes().comparedSources,[2,3]);
      assert.equal(sourceNotes().comparison.relationship,'conflict');
      confirmModel();assert.equal(localReview.compare,true);
      assert.deepEqual(localReview.sources.map(x=>x.path),['A/Two','A/Three']);
      changeSide(1,0);assert.equal(study.comparison,null);assert.equal(localReview,null);
      kitCheck.result={files:[{name:'Demo',status:'changed'}],sample:{status:'no reference book'}};
      assert.match(readerCheckView(),/0 of 1/);assert.match(readerCheckView(),/Skipped/)`);
 await press('leavePair');
 run('assert.deepEqual(study.chosen,[1,0,2])');
 console.log('Comparison, changed evidence, temporary preferences and readiness states passed.');
 console.log('GPU evidence, escaped quotations, reordered source notes and stale reviews passed.');
 console.log('Launch review, preview blocking, stop, benchmark, result sorting and escaping passed.');
 console.log('Local AI hardware view, draft budget, preview, server selection, exact excerpts and single send passed.');
})().catch(e=>{console.error(e);process.exitCode=1});
