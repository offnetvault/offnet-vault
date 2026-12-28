'use strict';
// 0.46.20 security at a glance. Synthetic records only. No service, profile,
// network or files. Guards against misleading positive labels and against a
// "Blocked" label where the existing review does not refuse the action.
const fs=require('node:fs'),vm=require('node:vm'),assert=require('node:assert/strict'),path=require('node:path');
const read=name=>fs.readFileSync(path.join(__dirname,'..',name),'utf8');
const trust=read('frontend/trust.js');
const ctx={
 esc:s=>String(s).replace(/[&<>"']/g,c=>'&#'+c.charCodeAt(0)+';'),
 size:n=>(n/1e9).toFixed(2)+' GB',
 stampText:t=>String(t),btn:()=>'',icon:()=>'',state:{},
 CSS:{escape:s=>s},document:{querySelector:()=>null}
};
vm.createContext(ctx);
vm.runInContext(trust.slice(trust.indexOf('const trustRow='),trust.indexOf('function fileSecurityBox('))+read('frontend/checks.js')+
 '\n;Object.assign(globalThis,{glanceResult,securityGlance,checkState,checkStates,checkTone,checkSignal,checkStat,checkView,missingCheck,approvalGlance,approvalItems,approvalStop,sourceSignals,additionInfo,additions,additionActions})',ctx);
const {glanceResult,securityGlance,checkState,checkStates,checkTone,checkSignal,checkStat,checkView,missingCheck,approvalGlance,approvalItems,approvalStop}=ctx;
const file=(name,size=4e9)=>({path:'models/'+name,size,url:'https://huggingface.co/Example/Repo/resolve/abc/'+name,method:'sha256',digest:'a'.repeat(64)});
const item=(files,id='qwen')=>({id,name:'Example model',files,bytes:files.reduce((n,f)=>n+f.size,0)});
const one=item([file('Example-Q4_K_M.gguf')]);
const shards=item([1,2,3].map(i=>file('Big-0000'+i+'-of-00003.gguf',2e9)),'big');
const tool=item([{...file('tool-setup.exe',5e7),url:'https://github.com/Example/Tool/releases/download/v2/tool-setup.exe'}],'tool');
const fileView=(x,extra={},evidence=null)=>({files:x.files.map(asset=>({item:x.id,asset,security:{},nameRisk:false,complete:null,part:null,mark:null,conflict:false,saved:0,evidence,...extra}))});
const gh={repo:'Example/Tool',kind:'github',tag:'v2',at:1783000000,current:true,stage:'match',companions:[],reports:0};
const verdict=(x,s,view,where='')=>{
 return {...glanceResult(x,s,view,where),html:securityGlance(x,s,view,where)};
};
const word=(rows,check)=>rows.find(r=>r.check===check)?.word;
const never=html=>{
 assert(!/>\s*Safe\b|\bSafe to |\d+\s*%/.test(html)&&!/safety score/i.test(html),'no blanket safety claim or percentage');
 assert(!/data-act="(approveTransfer|store-add|pick|review|start)"/.test(html),'the glance carries no action that selects or approves');
};

// 1. Catalog entry with a published digest and no file yet.
let r=verdict(one,{state:'missing',n:0},fileView(one));
assert.equal(r.v.label,'File check pending');
assert.equal(word(r.rows,'File integrity'),'Pending');
assert.match(r.rows.find(x=>x.check==='File integrity').text,/Published SHA-256 on file.*after download/);
assert.equal(word(r.rows,'Source & version'),'Catalog pin');
assert.equal(word(r.rows,'Security notices'),'No data');
assert.match(r.html,/different from a clean result/);
assert.equal(word(r.rows,'Local file checks'),'Not checked yet');
never(r.html);

// 2. Completed digest match. Integrity only, with its limits.
r=verdict(one,{state:'ready',n:4e9,verified:true},fileView(one,{complete:[4e9,0],mark:true}));
assert.equal(r.v.label,'Integrity passed');
assert.match(r.v.text,/can’t prove the publisher/);
assert.match(r.rows.find(x=>x.check==='File integrity').text,/The file matched its SHA-256 checksum.*can’t prove/);
never(r.html);

// 3. Zero saved bytes and one missing shard. Never a complete check.
r=verdict(one,{state:'partial',n:0},fileView(one));
assert.match(r.rows.find(x=>x.check==='File integrity').text,/Not started · 0 B saved/);
assert.notEqual(r.v.tone,'passed');
const partial=glanceResult(shards,{state:'partial',n:4e9},{files:shards.files.map((asset,i)=>({item:'big',asset,security:{},complete:i<2?[2e9,0]:null}))}).rows;
assert.match(partial.find(x=>x.check==='File integrity').text,/1 of 3 files incomplete/);
assert.equal(partial.find(x=>x.check==='File integrity').word,'Partial');

// 4. Drive offline or records unreadable. No green verdict can hide an unknown.
r=verdict(one,{state:'ready',n:4e9,verified:true},{failed:true});
assert.equal(r.v.label,'Records unavailable');
assert.notEqual(r.v.tone,'passed');
r=verdict(one,{state:'ready',n:4e9,verified:true},undefined);
assert.equal(r.v.label,'Checking records');

// 5. A source conflict outranks a passed checksum. Blocked only where the review refuses.
r=verdict(tool,{state:'ready',n:5e7,verified:true},fileView(tool,{complete:[5e7,0],mark:true},{...gh,stage:'blocked',current:false}));
assert.equal(r.v.label,'Download blocked');
assert.match(r.v.text,/Source & version · Conflict/);
assert.equal(word(r.rows,'File integrity'),'Passed');
r=verdict(one,{state:'conflict',n:1},fileView(one,{conflict:true}));
assert.equal(r.v.label,'Download blocked');

// 6. Advisory-only concerns keep the normal review path and never say Blocked.
r=verdict(tool,{state:'missing',n:0},fileView(tool,{},{...gh,reports:3}));
assert.equal(r.v.label,'Review first');
assert.match(r.v.text,/You can still continue through the normal download review/);
assert.match(r.html,/hasn’t confirmed whether this version is affected/);
assert(!/Blocked/i.test(r.html),'advisory is not a block');
r=verdict(tool,{state:'missing',n:0},fileView(tool,{},{...gh,current:false}));
assert.equal(word(r.rows,'Source & version'),'Out of date');
assert.equal(r.v.label,'Review first');
r=verdict(tool,{state:'missing',n:0},fileView(tool,{},gh));
assert.equal(word(r.rows,'Security notices'),'None returned');
assert.match(r.html,/isn’t proof there are none/);
assert.equal(word(r.rows,'Contents'),'May run code');
assert.equal(r.v.label,'File check pending','a matching review is not a pass');

// 7. Unverified signature listing stays neutral.
r=verdict(tool,{state:'missing',n:0},fileView(tool,{},{...gh,companions:['tool-setup.exe.asc']}));
assert.equal(word(r.rows,'Publisher signature'),'Listed only');
assert.match(r.html,/not verified by Vault/);
assert.equal(r.v.label,'File check pending');

// 8. Local warnings are advice for catalog titles. Download & Store adds a tick box.
const onDisk={state:'ready',n:4e9,verified:true},risky=fileView(one,{complete:[4e9,0],nameRisk:true});
r=verdict(one,{state:'missing',n:0},fileView(one,{nameRisk:true}),'store');
assert.equal(r.v.label,'Keep closed');assert.equal(r.v.tone,'caution');
assert.match(r.html,/Unusual filename.*Some official installers use such names/);
assert.match(r.v.text,/You can still download it\. Download & Store asks you to confirm this warning first/);
assert(!/blocked|won’t approve/i.test(r.html),'advice is not a block in Download & Store');
r=verdict(one,{state:'conflict',n:1},fileView(one,{conflict:true,nameRisk:true}),'store');
assert.equal(r.v.label,'Download blocked','a conflict still stops Download & Store');
r=verdict(tool,{state:'missing',n:0},fileView(tool,{nameRisk:true},{...gh,stage:'blocked',current:false}),'store');
assert.equal(r.v.label,'Download blocked','a source mismatch still stops Download & Store');
for(const view of [risky,fileView(one,{complete:[4e9,0],security:{defender:'attention',hold:true}}),fileView(one,{complete:[4e9,0],security:{hold:true}})]){
 r=verdict(one,onDisk,view);
 assert.equal(r.v.label,'Keep closed');assert.equal(r.v.tone,'caution');assert.match(r.v.effect,/your choice/);
 r=verdict(one,onDisk,view,'approval');
 assert.match(r.v.text,/doesn’t prevent approval/);
}
r=verdict(one,onDisk,fileView(one,{complete:[4e9,0],security:{defender:'inconclusive'}}));
assert.equal(r.v.label,'Review first');
r=verdict(one,onDisk,fileView(one,{complete:[4e9,0],security:{defender:'no-alert',scanned:1783000000}}));
assert.equal(r.v.label,'Integrity passed');
assert.match(r.html,/A scan can miss new threats/);

// 9. Match src/addition_checks.rs. Warning reasons are refused at approval and
// start. Every other reason is permitted, so it may never be called a block.
const rust=read('src/addition_checks.rs'),block=rust.slice(rust.indexOf('let level = match reason'),rust.indexOf('// Keep evidence for display'));
const refused=[...block.slice(0,block.indexOf('=>')).matchAll(/"([a-z]+)"/g)].map(m=>m[1]).sort();
assert.deepEqual(refused,['conflict','disconnected','filename','incomplete','local','source'],'review labels if the Rust policy changes');
const extra={...item([file('Extra-Q4_K_M.gguf')],'extra-9'),name:'Example/Repo / Extra-Q4_K_M.gguf',role:'Models',link:'https://huggingface.co/Example/Repo'};
const c=(level,reason,more={})=>({level,reason,status:'queued',source:'matched',inspected:1783000000,revision:'abc',...more});
const addition=(check,where='row')=>verdict(extra,checkStat(check),checkView(extra,check),where);
for(const reason of refused){
 const check=c('warning',reason,{source:reason==='source'?'changed':'matched',status:reason==='conflict'?'conflict':reason==='disconnected'?'disconnected':'queued',nameRisk:reason==='filename'});
 r=addition(check);
 assert.equal(checkTone(check),'warning','approval gate stays closed '+reason);
 assert.equal(r.v.key,reason==='disconnected'?'drive':'blocked',reason);
 assert.equal(r.v.key,checkState(check),'row and box agree '+reason);
}
for(const reason of ['limited','advisories','stale','unclear','software','pending']){
 const check=c('caution',reason,{source:reason==='limited'?'unknown':'matched'});
 r=addition(check);
 assert(!/blocked|won’t approve/i.test(r.html)&&!r.rows.some(t=>t.tone==='stop'),'advice is not a block '+reason);
 assert.equal(r.v.key,reason==='pending'?'pending':'review');
 assert.equal(r.v.key,checkState(check),'row and box agree '+reason);
}
assert.equal(addition(c('passed','matched',{status:'verified'})).v.key,'passed');

// 10. A missing check is neutral wording. It keeps the same closed gate.
r=addition(missingCheck);
assert.equal(r.v.label,'Not checked yet');assert.match(r.html,/not a warning or a clean result/);
assert(!/blocked/i.test(r.html)&&r.v.tone==='unchecked');
assert.equal(checkTone(missingCheck),'warning');assert.equal(checkState(undefined),'unchecked');
Object.assign(ctx,{feed:{extras:[extra],checks:{}},blockReason:()=>'',canDiscover:()=>true,topicKey:()=>'',btn:(act,label)=>'<button data-act="'+act+'">'+label+'</button>'});
assert.match(ctx.additions(),/Not checked yet/);assert.doesNotMatch(ctx.additions(),/Blocked/i);
assert.doesNotMatch(ctx.additionActions(extra,missingCheck,ctx.additionInfo(extra)),/extraStart|dl-download/,'missing check adds no download action');
assert.match(ctx.additionActions(extra,c('caution','pending'),ctx.additionInfo(extra)),/extraStart/,'advice keeps the download action');

// 11. Drive problems are separate, but never hide a recorded conflict.
const offline=c('warning','disconnected',{status:'disconnected'});
r=addition(offline);
assert.equal(r.v.label,'Drive offline');assert.match(r.v.text,/storage problem, not a security finding/);
assert.notEqual(r.v.tone,'warning');assert.equal(word(r.rows,'File integrity'),'Unavailable');
assert.equal(ctx.sourceSignals(ctx.additionInfo(extra),offline).stage,'review');
for(const more of [{source:'blocked'},{source:'changed'},{comparison:{state:'blocked'}},{nameRisk:true}])
 assert.equal(addition({...offline,...more}).v.key,'blocked','conflict behind an offline drive '+JSON.stringify(more));

// 12. Final approval covers every title and puts the most serious one first.
const snapshot=(...parts)=>({files:parts.flatMap(([x,view])=>view.files.map(f=>({...f,name:x.name}))),checks:Object.assign({},...parts.map(([x,view,check])=>check?{[x.id]:check}:{}))});
const many=snapshot([one,fileView(one)],[tool,fileView(tool,{},{...gh,reports:2})]);
let html=approvalGlance(many);
assert.match(html,/Advice applies to 1 of 2 titles\. It doesn’t prevent approval/);
assert.equal(approvalItems(many)[0].v.key,'review');never(html);
const mixed=snapshot([one,fileView(one)],[tool,fileView(tool,{},{...gh,stage:'blocked',current:false})],[extra,fileView(extra),offline]);
assert.deepEqual([...approvalItems(mixed)].map(i=>i.v.key),['blocked','drive','pending']);
assert.match(approvalGlance(mixed),/2 of 3 titles can’t be approved yet/);
assert.match(approvalStop(snapshot([extra,fileView(extra),offline])),/not a security finding/);
assert.match(approvalStop(snapshot([extra,fileView(extra)])),/not checked yet/);
assert.match(approvalGlance(snapshot([one,fileView(one,{nameRisk:true})])),/Keep closed.*doesn’t prevent approval/);
assert.match(approvalGlance(snapshot([one,fileView(one,{nameRisk:true})]),'store'),/Keep closed.*asks you to confirm/);
assert.match(approvalGlance(snapshot([one,fileView(one,{nameRisk:true,conflict:true})]),'store'),/Download blocked/);

// 13. Every status has its own words, a symbol and an effect. Red is enforced only.
const states=Object.entries(checkStates);
assert.equal(new Set(states.map(([,v])=>v[2])).size,states.length);
for(const [key,[tone,mark,label,effect]] of states){
 assert(mark&&label&&effect,key);assert.equal(tone==='warning',key==='blocked','red means an enforced stop '+key);
 assert.match(checkSignal(key),/aria-hidden="true"/);
}

// 14. External text is escaped.
r=verdict(tool,{state:'missing',n:0},fileView(tool,{},{...gh,repo:'<img src=x onerror=bad>'}));
assert(!r.html.includes('<img'),'escape repository');
assert(!approvalGlance({files:[one,tool].flatMap(x=>fileView(x).files.map(f=>({...f,name:'<img src=x>'})))}).includes('<img'),'escape titles');
console.log('Security glance checks passed · 14 groups');
