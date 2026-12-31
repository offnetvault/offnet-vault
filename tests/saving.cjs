'use strict';
// Exercise the real queue, direct writes, tour and reading position logic.
const fs=require('node:fs'),path=require('node:path'),vm=require('node:vm');
const assert=require('node:assert/strict');
const source=name=>fs.readFileSync(path.join(__dirname,'../frontend',name+'.js'),'utf8');
const {helpers,root}=require('./page_system.cjs');
const library=source('library');
const reading=library.slice(library.indexOf('let recentShelf='),library.indexOf('function recentSubtitle('));
const calls=[];
let fail=false;
const context=vm.createContext({
 assert,TextEncoder,calls,libraryItem:()=>true,by:{wiki:{type:'read'}},reading:'wiki',renderContinue(){},
 catalog:{key:'sample',desktop:true,ui:{}},state:{},toast(){},clearTimeout(){},setTimeout(){},
 data:async(url,opts)=>{
    assert.equal(url,'/api/action');
    const row=JSON.parse(opts.body);calls.push(row);
    if(fail)throw Error('Fixture write failed');
    return {ok:true}
 },
 rejectWrites(value){fail=value},document:{documentElement:root('windows')}
});
vm.runInContext(helpers,context);
for(const name of ['vault','tour'])vm.runInContext(source(name),context);
vm.runInContext(reading,context);
vm.runInContext(`
(async()=>{
 assert.equal(vaultCloseStatus(),'ready');
 let resume;
 persistence=new Promise(resolve=>resume=resolve);
 persist('saved',['wiki']);
 rememberTour('skipped');
 assert.equal(vaultCloseStatus(),'waiting');
 assert.equal(calls.length,0);
 resume();await persistence;
 assert.equal(catalog.ui.firstTour,'skipped');
 assert.equal(vaultCloseStatus(),'ready');
 rejectWrites(true);
 persist('saved',['books']);await persistence;
 rejectWrites(false);
 persist('light',false);await persistence;
 assert.equal(vaultCloseStatus(),'failed','unrelated success must not hide a failure');
 persist('saved',['books']);await persistence;
 assert.equal(vaultCloseStatus(),'ready');
 for(const action of ['save','alerts','mergePrefs','mergePortable']){
    const write=call(action,{key:'startPage',value:'home'});
    assert.equal(vaultCloseStatus(),'waiting');
    await write;
    assert.equal(vaultCloseStatus(),'ready');
 }
 const scroller={scrollHeight:1100,clientHeight:100,scrollTop:0};
 const doc={scrollingElement:scroller,title:'Test',contentType:'text/html',
    addEventListener(_,fn){this.scroll=fn},removeEventListener(){this.scroll=null}};
 trackReading('wiki',{document:doc,location:{pathname:'/book/wiki/A/article'}});
 await persistence;
 for(const top of [300,700]){
    scroller.scrollTop=top;doc.scroll();
    assert.equal(vaultCloseStatus(),'waiting','flush the pending reader timer');
    await persistence;
    assert.equal(calls.at(-1).key,'libraryRecent');
    assert.equal(calls.at(-1).value.rows[0].article.position,top*10);
    assert.equal(vaultCloseStatus(),'ready');
    assert.equal(typeof doc.scroll,'function','cancel keeps tracking alive');
 }
 finishReading();
 assert.equal(doc.scroll,null);
})()
`,context).then(()=>console.log('Save queue, delayed tour, failed writes, retry, direct preferences and reader close passed.')).catch(e=>{console.error(e);process.exitCode=1});
