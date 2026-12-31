'use strict';
const assert=require('node:assert/strict'),vm=require('node:vm'),fs=require('node:fs'),path=require('node:path');
const src=fs.readFileSync(path.join(__dirname,'../frontend/community.js'),'utf8');
const state={mode:'online',preview:false,temporary:false};
const donations='https://ko-fi.com/offnetvault';
function api(page=donations){
 const line='const supportPage='+"'"+donations+"';";
 assert.equal(src.split(line).length,2);
 const code=src.replace(line,'const supportPage='+JSON.stringify(page)+';');
 return vm.runInNewContext(code+'\n;({screenReport,prepareReport,reportDraft,projectLink,supportDestination,supportAddress})',{URL,state})
}
const {screenReport,prepareReport,reportDraft,projectLink,supportDestination}=api();
assert.equal(supportDestination(),donations);assert.equal(api().supportAddress(),donations);
assert.equal(api(null).supportDestination(),'');assert.equal(api(null).supportAddress(),'');
for(const input of [
 'C:\\Users\\Example Person\\file.txt','\\\\server\\example', '/Users/Sample/card', 'file://private', '~/hidden/file',
 'https://example.invalid/page?query=value','sample@example.invalid','www.example.invalid',
 '192.168.0.1','::1','[fe80::2]','2001:db8:1234:5678:aa:bb:cc:dd',
 'access_token=example','Bearer x','"api_key": "example"','{"device_name":"sample"}',
 'Authorization: auth','my_password: test','cookie=sample','privateKey sample','hf_example',
 'github_pat_sample','sk-example','x'.repeat(32),'prompt: test','Library=Sample','User ID: Sample',
 'ab\u200bcd','demo\u202eht','ｅｘａｍｐｌｅ＠ｄｏｍａｉｎ'
]){
 const result=screenReport('Before\r\n'+input+'\nAfter');
 assert.equal(result.text,'Before\n[hidden]\nAfter',input);assert.equal(result.removed,1)
}
const key=screenReport('-----BEGIN RSA PRIVATE KEY-----\nexample\n-----END RSA PRIVATE KEY-----\nSafe');
assert.equal(key.removed,3);assert.equal(key.text,'[hidden]\n[hidden]\n[hidden]\nSafe');
for(const value of ['','  ','[hidden]\n[hidden]','a@b','-----BEGIN PRIVATE KEY-----\nexample'])
 assert.equal(screenReport(value).hasContent,false);
for(const value of ['My library froze at 12:31:04.','I have a 2070/2080 and 64 GB of RAM.','Café 🌲','Error 404 when saving','A '.repeat(2000)])
 assert.equal(screenReport(value).text,value.trim());
assert.throws(()=>screenReport('a'.repeat(4001)));assert.throws(()=>screenReport(null));
assert.throws(()=>prepareReport('__proto__','x'));assert.throws(()=>prepareReport('missing','x'));
assert.equal(prepareReport('security','Sample').text,'OffNet Vault · Security concern\n\nSample');
assert.equal(prepareReport('bug','Failed','1.2.3').text,'OffNet Vault · Report a problem\nVersion 1.2.3\n\nFailed');
assert.equal(prepareReport('idea','Example','1.2.3\nprivate').text,'OffNet Vault · Suggest a feature\n\nExample');
// The draft has the approved text and nothing else. The same pattern is a rule in
// desktop/rules.rs, which lets only such a draft leave the window.
const draftRule=/^mailto:support@offnetvault\.com\?subject=(?!.*%0.*&)[\w%.~-]+&body=[\w%.~-]+$/;
for(const text of ['Failed.','It\'s 50% done (twice) & "stops"*!\n\nA+B=C; #1 ~ C?','Café 🌲 \u6d4b\u8bd5 \u0645\u0631\u062d\u0628\u0627','Cut \ud83c emoji','a&body=b&cc=c']){
 const report=prepareReport('bug',text,'1.2.3').text,draft=reportDraft(report),link=new URL(draft.url);
 assert.match(draft.url,draftRule);assert.ok(draft.whole);
 assert.deepEqual([...link.searchParams.keys()],['subject','body']);
 assert.equal(link.pathname,'support@offnetvault.com');
 assert.equal(link.searchParams.get('subject'),'OffNet Vault · Report a problem');
 assert.equal(link.searchParams.get('body'),report.toWellFormed().replaceAll('\n','\r\n'))
}
for(const text of ['word '.repeat(790),'🌲'.repeat(300)]){
 const draft=reportDraft(prepareReport('idea',text).text);
 assert.equal(draft.whole,false);assert.match(draft.url,draftRule);
 assert.equal(new URL(draft.url).searchParams.get('body'),'Paste your report here.')
}
for(let n=1000;n<2000;n+=7)assert.ok(reportDraft(prepareReport('security','x '.repeat(n)).text).url.length<=1900);
assert.equal(projectLink('/issues'),'<a target="_blank" rel="noopener noreferrer" href="https://github.com/offnetvault/offnet-vault/issues">github.com/offnetvault/offnet-vault/issues</a>');
for(const change of [{mode:'restricted'},{mode:'offline'},{preview:true},{temporary:true}]){
 Object.assign(state,change);
 assert.equal(projectLink(),'<span class="canCopy">github.com/offnetvault/offnet-vault</span>');
 Object.assign(state,{mode:'online',preview:false,temporary:false})
}
const url='https://support.example.invalid/help';
for(const page of ['http://example.invalid/','mailto:sample@example.invalid','javascript:alert(1)','https://localhost/',
 url+'?example',url+'#test','https://user@example.invalid/','https://example.invalid:3443/'])
 {assert.equal(api(page).supportDestination(),'',page);assert.equal(api(page).supportAddress(),'',page)}
const configured=api(url);
for(const mode of ['online','restricted','offline','other']){
 state.mode=mode;
 for(const temporary of [false,true])for(const preview of [false,true]){
    Object.assign(state,{temporary,preview});
    assert.equal(configured.supportDestination(),mode==='online'&&!temporary&&!preview?url:'');
    assert.equal(configured.supportAddress(),url)
 }
}
// Exercise the actual export helper without writing a file or opening a browser.
for(const failure of ['none','click','create']){
 const error=new Error(failure),objectURL='blob:reviewed-report';
 const blobs=[],clicks=[],timers=[],revoked=[];
 const save=vm.runInNewContext(src+'\n;saveLocalReport',{
   Blob:class{constructor(parts,{type}){this.text=parts.join('');this.type=type}},
   document:{createElement(tag){
     assert.equal(tag,'a');
     return {click(){
       clicks.push([this.download,this.href]);
       if(failure==='click')throw error
     }}
   }},
   URL:{
     createObjectURL(blob){
       blobs.push([blob.text,blob.type]);
       if(failure==='create')throw error;
       return objectURL
     },
     revokeObjectURL(value){revoked.push(value)}
   },
   setTimeout(fn,delay){timers.push({fn,delay})}
 });
 const reviewed=prepareReport('bug','Café 🌲\nsample@example.invalid').text;
 const dispatch=()=>save('bug',reviewed);
 if(failure==='none')dispatch();
 else assert.throws(dispatch,reason=>reason===error);
 if(failure==='none'){
   assert.deepEqual(revoked,[]);
   assert.equal(timers.length,1);
   assert.ok(timers[0].delay>0);
   timers.shift().fn()
 }
 assert.equal(timers.length,0);
 assert.deepEqual(blobs,[['OffNet Vault · Report a problem\n\nCafé 🌲\n[hidden]','text/plain;charset=utf-8']]);
 assert.deepEqual(clicks,failure==='create'?[]:[['OffNet-Vault-bug.txt',objectURL]]);
 assert.deepEqual(revoked,failure==='create'?[]:[objectURL])
}
console.log('Report content, privacy, version opt-in, email draft, support mode and export cleanup passed');
