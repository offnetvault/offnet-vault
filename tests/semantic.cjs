// The renderer and the indexing loop use only this test double.
const fs=require('node:fs'),path=require('node:path'),vm=require('node:vm');
const assert=require('node:assert/strict');
const elements=new Map(),calls=[];
let click,progress=null;
const document={
 addEventListener(k,fn){if(k==='click')click=fn},
 querySelectorAll(){return []},
 querySelector(s){
    if(!elements.has(s))elements.set(s,{innerHTML:'',addEventListener(){},showModal(){this.open=true},close(){this.open=false}});
    return elements.get(s)
 }
};
const sig='vol1';
const fetch=async(url,req)=>{
 assert.equal(url,'/api/action');
 const args=JSON.parse(req.body);calls.push(args);
 let out;
 switch(args.action){
 case 'semanticInfo':out={id:'devdocs-6',signature:progress?.signature||sig,profiles:{intro:sig,wide:'wide1'},coverage:progress?.signature==='wide1'?'wide':'intro',vectorBytes:1024,limit:30000,total:40,saved:progress?[{...progress}]:[]};break;
 case 'semanticBatch':
    assert.equal(args.consent,true);
    assert.equal(args.signature,args.coverage==='wide'?'wide1':sig);
    assert.ok(args.end>args.pos&&args.end<=40);
    assert.equal(args.session,'session');
    assert.equal(args.pos,progress?.pos||0);
    progress={id:args.id,total:40,pos:Math.min(args.pos+4,args.end),signature:args.signature,passages:(args.coverage==='wide'?6:2)*(args.pos+4),skipped:0};
    if(args.pos===0)await run("semanticAction('pauseIndex')");
    out=progress;break;
 case 'semanticSearch':
    assert.deepEqual(args.books,['devdocs-6']);
    out={sources:[{id:'devdocs-6',path:'A/Intro',title:'First <article>',excerpt:'A <match> here.'}],scores:[0.8],locations:[{passage:9,start:2201,end:2215,sha256:'a'.repeat(64)}],books:[progress]};break;
 case 'semanticClear':
    assert.equal(args.pos,progress.pos);
    assert.equal(args.signature,progress.signature);
    assert.equal(args.consent,true);
    progress=null;out={removed:32};break;
 default:throw Error('Unexpected action '+args.action)
 }
 return {ok:true,json:async()=>out}
};
const ctx=vm.createContext({fetch,assert,document,localStorage:{getItem(){return null}},IntersectionObserver:class{},setTimeout(){},clearTimeout(){}});
const run=code=>vm.runInContext(code,ctx);
for(const file of ['session','vault','launch','local','semantic','study','app']){
 const src=fs.readFileSync(path.join(__dirname,'..','frontend',file+'.js'),'utf8');
 run(file==='app'?src.slice(0,src.lastIndexOf('\ninit().catch')):src)
}
const press=async(act,id='')=>click({target:{closest:()=>({dataset:{act,id}})}});
(async()=>{
 run(`catalog={key:'test',ui:{}};state={reader:true,preview:true,job:{},stats:{embed:{state:'ready'},'devdocs-6':{state:'ready'}}};
      items=[{id:'devdocs-6',name:'Book <one>',type:'read',files:[{path:'a.zim'}]}];
      by={'devdocs-6':items[0],embed:{id:'embed'}};page='study';`);
 await press('changeSearch','1');
 assert.equal(calls.length,0);
 assert.match(run("$('#panel').innerHTML"),/Offline preview/);
 assert.doesNotMatch(run("$('#panel').innerHTML"),/reviewEmbed/);
 run(`state.preview=false;state.launcher={id:'embed',session:'session',name:'Search',phase:'ready',active:true,backend:'cpu',size:640000000,loadMs:800}`);
 await run('loadMeaning()');
 assert.equal(calls.length,1);
 assert.match(run("$('#panel').innerHTML"),/Index next 12/);
 assert.doesNotMatch(run('activeModel(state.launcher)'),/Test speed|managedAsk/);
 await press('indexReview');
 assert.equal(calls.length,1);
 assert.match(run("$('#modal').innerHTML"),/titles 1 through 12/);
 assert.doesNotMatch(run("$('#modal').innerHTML"),/Book <one>/);
 await press('confirmIndex');
 assert.equal(progress.pos,4);
 assert.match(run('meaning.note'),/Paused/);
 await press('indexReview');
 await press('confirmIndex');
 assert.equal(progress.pos,16);
 assert.deepEqual(calls.filter(x=>x.action==='semanticBatch').map(x=>x.pos),[0,4,8,12]);
 await run("study.draft='A paraphrase';findMeaning()");
 assert.equal(run('study.found.length'),1);
 assert.match(run('passagesHTML()'),/Similarity · 0.800/);
 assert.doesNotMatch(run('passagesHTML()'),/<article>|A <match>/);
 assert.equal(run('sourceNotes().sources[0].similarity'),0.8);
 assert.equal(run('sourceNotes().sources[0].location.start'),2201);
 assert.match(run('passagesHTML()'),/Passage 9/);
 assert.match(run('indexEstimate(12)'),/based on 16 titles/);
 run("selectCoverage('wide')");
 assert.equal(run('meaning.info.signature'),sig);
 assert.throws(()=>run('confirmModel()'),/chat model/);
 run("state.launcher=null");
 await assert.rejects(run('findMeaning()'),/Launch the search model/);
 await press('clearReview');
 assert.equal(progress.pos,16);
 await press('confirmIndex');
 assert.equal(progress,null);
 assert.equal(run('activeIndexes().length'),0);
 run("state.launcher={id:'embed',session:'session',phase:'ready',active:true};selectCoverage('wide')");
 assert.equal(run('meaning.info.signature'),'wide1');
 assert.match(run('indexEstimate(12)'),/Up to 72/);
 await press('indexReview');
 assert.match(run("$('#modal').innerHTML"),/up to six passages/);
 await press('confirmIndex');
 assert.equal(progress.pos,4);
 assert.equal(progress.signature,'wide1');
 assert.equal(run('meaning.info.coverage'),'wide');
 assert.match(run("$('#panel').innerHTML"),/meaningCoverage" disabled/);
 await press('indexReview');
 await press('confirmIndex');
 assert.equal(progress.pos,16);
 assert.equal(progress.passages,96);
 console.log('Semantic preview, review, pause, resume, search, escaping, model separation and clearing passed.');
})().catch(err=>{console.error(err);process.exitCode=1});
