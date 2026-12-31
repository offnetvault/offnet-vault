'use strict';
// Keep the review sheet consistent with the offline UI. Use bundled inputs
// only. No state database, downloaded files, provider or hardware access.
const fs=require('node:fs'),vm=require('node:vm'),assert=require('node:assert/strict'),path=require('node:path');
const base=path.join(__dirname,'..');
const read=name=>fs.readFileSync(path.join(base,name),'utf8');
const {items}=JSON.parse(read('assets/catalog.json'));
const {readers}=JSON.parse(read('assets/display.json'));
const {helpers,root}=require('./page_system.cjs');
const load=(system,file,names)=>vm.runInNewContext(helpers+read('frontend/'+file+'.js')+'\n;({'+names+'})',{document:{documentElement:root(system)}});
const data=load('windows','picks','pickGroups,pickEdition,pickLicenses,pickLicense,guideGoals');
const {originalsLine,savedTopicRows}=load('windows','aisles','originalsLine,savedTopicRows');
const ids=new Set(),groups=new Set(),cards=new Set();
const fmt=n=>n>=1e9?(n/1e9).toFixed(2)+' GB':(n/1e6).toFixed(1)+' MB';
const sheet=['# Suggestions · '+data.pickEdition,'',
 'These titles appear under **Suggested** in Download & Store. The first title in each topic is in **A few to start with**. Choose **All suggestions** to see the full list or select a topic to compare options. Each title is a separate choice.','',
 'Size includes the whole catalog entry before any credit for existing files. Open a title in Download & Store for its source, components and any separate runtime needed. The license column shows labels from pinned model cards. A dash means the catalog lacks a matching label. Check the original terms before sharing files.',''];
for(const [key,title,hint,rows] of data.pickGroups){
 assert(!groups.has(key)&&rows.length>=2);
 groups.add(key);
 sheet.push('## '+title,'',hint,'','| Title | Full size | Files | License label | Why include it |','|---|---:|---:|---|---|');
 for(const [id,reason] of rows){
   assert(!ids.has(id)&&reason.trim().length);
   ids.add(id);
   const x=items.find(it=>it.id===id);
   const part=readers[id]&&!x?id.match(/^([a-z]+)-(\d+)$/):null;
   const files=part?[items.find(it=>it.id===part[1]).files[Number(part[2])]]:x.files;
   const name=readers[id]?.name||x.name;
   assert(files.length&&files.every(f=>f.size>0&&f.url.startsWith('https://')));
   const n=files.reduce((total,f)=>total+f.size,0);
   if(x)assert.equal(n,x.bytes);
   const meta=files.filter(f=>f.path.endsWith('/README.md'));
   for(const f of meta){
     assert.equal(f.method,'git-blob-sha1');
     assert(data.pickLicenses.has(f.digest),id+' needs a label review');
     cards.add(f.digest);
   }
   const label=meta.length?data.pickLicense({files}).split(' · ')[0]:'—';
   const titleCell=id===rows[0][0]?'**'+name+'**':name;
   sheet.push('| '+[titleCell,fmt(n),files.length,label,reason].join(' | ')+' |');
 }
 sheet.push('');
}
const tasks=new Set();
for(const [task,label,choices] of data.guideGoals){
 assert(label.trim().length&&!tasks.has(task)&&choices.length);
 assert.equal(new Set(choices).size,choices.length);
 for(const id of choices)assert(ids.has(id),'Unreviewed title in chooser '+id);
 tasks.add(task);
}
assert.equal(groups.size,7);
assert.equal(ids.size,24);
assert.equal(cards.size,data.pickLicenses.size);
assert.equal(cards.size,15);
// AI models, Books & guides and Software must list every catalog title exactly
// once, in the matching list and with one plain sentence or two about it.
// The types follow the same rules as src/catalog.rs.
const every=items.flatMap(x=>{
 const first=x.files[0].path;
 if(first.endsWith('.zim'))return x.files.map((_,i)=>({id:x.files.length>1?x.id+'-'+i:x.id,type:'read'}));
 return [{id:x.id,type:x.group==='originals'?'weights':first.startsWith('Software/')&&x.id!=='kokoro'?'software':'ai'}]
});
assert.equal(every.length,91);
// Only these programs run on Linux. The others have to say that they don't.
const forLinux=['ubuntu','rescue'];
for(const system of ['windows','linux']){
 const {aisles,aisleIndex}=load(system,'aisles','aisles,aisleIndex'),placed=[];
 for(const [tab,groups] of Object.entries(aisles))for(const {key,name,about,titles,cover,originals=[]} of groups){
  assert(key&&name&&/\.$/.test(about)&&titles.length&&(!cover||aisleIndex.has(cover)),name);
  for(const [id,line] of titles)assert(line.length<=90&&/^[A-Z].*\.$/.test(line)&&!/current desktop|this computer|Radeon/i.test(line),id+' '+line);
  for(const id of [...titles.map(([id])=>id),...originals])placed.push([tab,id,originals.includes(id)]);
  if(system==='linux'&&tab==='software')assert.equal(titles.every(([id])=>forLinux.includes(id)),['run','backup'].includes(key),name);
 }
 assert.deepEqual(placed.map(([,id])=>id).sort(),every.map(x=>x.id).sort(),'Each title needs exactly one place');
 for(const [tab,id,original] of placed){
  const type=every.find(x=>x.id===id).type;
  assert.equal(type==='weights',original,id+' is marked wrongly as original files');
  assert.equal(type==='weights'?'ai':type,tab,id+' is in the wrong list');
  assert.equal(aisleIndex.get(id).tab,tab);
 }
 assert.equal(aisleIndex.get('src9').line,originalsLine);
}
// Suggestions and ready-made sets on Linux name no program that needs Windows.
{
 const linux=load('linux','picks','pickGroups,pickRows,guideGoals').pickRows.map(r=>r.id);
 const sets=load('linux','vault','kitSets').kitSets.flatMap(([,...ids])=>ids);
 for(const id of [...linux,...sets]){
  const x=every.find(x=>x.id===id);
  assert(x&&(x.type!=='software'||forLinux.includes(id)),id+' needs Windows');
 }
 assert.equal(new Set(linux).size,linux.length);
 for(const [,label,choices] of data.guideGoals)for(const id of choices)assert(linux.includes(id),label+' '+id);
}
// Storage sorts what is saved with the same words. Nothing saved means no rows.
const topics=rows=>JSON.parse(JSON.stringify(savedTopicRows(rows)));
assert.deepEqual(topics([]),[]);
assert.deepEqual(topics([{id:'q9b',bytes:5},{id:'oss20',bytes:9},{id:'src9',bytes:40},{id:'flux',bytes:3},{id:'wiki',bytes:100},{id:'zip',bytes:1},{id:'python',bytes:1},
 {id:'extra-1',added:true,type:'ai',bytes:6,vision:{bytes:2}},{id:'extra-2',added:true,type:'software',bytes:2}]),
 [['Encyclopedias',1,100],['Original model files',1,40],['Chat models',2,14],['AI models you added',1,8],['Speech, pictures and more',1,3],['Programs',2,2],['Programs you added',1,2]].
  map(([name,count,bytes])=>({name,count,bytes})));
// The whole list has a place, and no name is there twice.
const full=topics(every.map(x=>({id:x.id,bytes:1})));
assert.equal(full.reduce((n,r)=>n+r.count,0),91);
assert.equal(full.length,10);
const doc='SUGGESTIONS.md';
if(process.argv.includes('--write'))fs.writeFileSync(path.join(base,doc),sheet.join('\n'));
assert.equal(read(doc),sheet.join('\n'),'Review the changes and regenerate with node tests/picks.cjs --write');
console.log('Suggestions and store lists checked against the bundled catalog and review sheet.',ids.size,'titles,',cards.size,'distinct model cards.');
