'use strict';
// Exercise the actual event handlers with an in-memory export and a stub service.
const fs=require('node:fs'),path=require('node:path'),vm=require('node:vm'),assert=require('node:assert/strict');
const source=name=>fs.readFileSync(path.join(__dirname,'../frontend',name+'.js'),'utf8');
const elements=new Map(),memoryStore=new Map(),calls=[];
const options=new Map();
const document={
 addEventListener(){},
 body:{classList:{toggle(_,light){memoryStore.set('theme',light)}}},
 querySelectorAll:s=>options.get(s)||[],
 querySelector(s){
   if(!elements.has(s))elements.set(s,{innerHTML:'',addEventListener(){},showModal(){this.open=true},close(){this.open=false}});
   return elements.get(s)
 }
};
const ctx=vm.createContext({assert,document,options,calls,memoryStore,IntersectionObserver:class{},clearTimeout(){},setTimeout(){},
 localStorage:{getItem:k=>memoryStore.get(k)??null,setItem:(k,v)=>memoryStore.set(k,v)},
 fetch:async (url,opts)=>{
   assert.equal(url,'/api/action');
   const req=JSON.parse(opts.body);calls.push(req);
   return {ok:true,json:async()=>req.value||{ok:true}}
 }});
for(const file of ['session','vault','planner','generations','discovery','newer','downloads','trust','app']){
 const raw=source(file);
 vm.runInContext(file==='app'?raw.slice(0,raw.lastIndexOf('\ninit().catch')):raw,ctx,{filename:file+'.js'})
}
vm.runInContext(`
(async()=>{
  // A legacy browser may have older local data. The desktop, independent
  // libraries and temporary reader must not touch that storage.
  catalog={fingerprint:'original',key:'fixture'};
  state={};
  cacheSetting('saved',['books']);
  assert.equal(JSON.parse(memoryStore.get('saved'))[0],'books');
  for(const mode of ['desktop','independent','temporary']){
    transientUI.clear();
    catalog.desktop=mode==='desktop';catalog.independent=mode==='independent';
    state.temporary=mode==='temporary';
    assert.equal(load('saved',[]).length,0);
    cacheSetting('saved',['wiki']);
    assert.equal(load('saved',[])[0],'wiki');
    assert.equal(JSON.parse(memoryStore.get('saved'))[0],'books');
  }
  transientUI.clear();
  catalog={fingerprint:'original',key:'fixture'};
  state={};
  assert.equal(load('saved',[])[0],'books');
  memoryStore.clear();
  by={books:{id:'books',type:'read',name:'Books'},q38:{id:'q38',type:'ai',name:'Qwen'},wiki:{id:'wiki',type:'read',name:'Wikipedia'}};
  items=Object.values(by);
  state={stats:{books:{state:'missing'},q38:{state:'ready'},wiki:{state:'missing'}},mode:'offline',preview:false};
  navigate=x=>{page=x};
  importDialog();
  const value={format:'offline-vault/3',saved:['q38'],articles:[{id:'books',path:'A/old',title:'Story'}],pick:['wiki'],lastQueue:['q38','books'],light:false,view:'list'};
  const selectFile=text=>$('#prefsFile').onchange({target:{files:[{size:112,text}]}});
  let resolve;
  const first=selectFile(()=>new Promise(r=>{resolve=r}));
  await selectFile(async()=>JSON.stringify(value));
  resolve(JSON.stringify({...value,saved:[]}));await first;
  assert.equal(incoming.saved.length,1);
  assert.equal(calls.length,0);
  options.set('input[name="importPart"]:checked',['saved','articles','lastQueue','light','view'].map(value=>({value})));
  updateImport();
  assert.equal($('#importCount').textContent,'5 selected');
  await mergeSelected({});
  assert.equal(calls.length,1);assert.equal(calls[0].action,'mergePrefs');
  assert.equal(Object.keys(calls[0].value).sort().join(','),'articles,light,pick,saved,view');
  assert.equal([...picked].join(','),'books');
  assert.equal(view,'list');assert.equal(memoryStore.get('theme'),false);
  assert.equal(favorites.size,1);assert.equal(savedList().length,1);
  importDialog();
  await selectFile(async()=>JSON.stringify({...value,pick:['unknown']}));
  assert.equal(incoming,null);
  await mergeSelected({});
  assert.equal(calls.length,1);
  feed={generations:[{name:'Qwen',publisher:'Qwen',entries:[{id:'q38',rank:1,version:'3.8'}]}],searches:[]};
  page='home';reviewPublishers();assert.equal(desk.publishers,undefined);
  state.mode='online';reviewPublishers();
  options.set('input[name="publisherCheck"]:checked',[{value:'Qwen'},{value:'unknown'}]);
  state.mode='offline';await startPublisherChecks();assert.equal(calls.length,1);
  state.mode='online';await startPublisherChecks();
  assert.equal(calls.length,2);assert.equal(calls[1].action,'refresh');assert.equal(calls[1].approved,true);
  assert.equal(calls[1].source,'models');assert.equal(calls[1].term,'Qwen');
  assert.equal(desk.busy,false);assert.equal(desk.toCheck,null);
  await startPublisherChecks();assert.equal(calls.length,2)
})()
`,ctx).then(()=>console.log('Settings selection, stale files, missing books and manual publisher checks passed.')).catch(e=>{console.error(e);process.exitCode=1});
