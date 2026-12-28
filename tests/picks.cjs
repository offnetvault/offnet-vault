'use strict';
// Keep the review sheet consistent with the offline UI. Use bundled inputs
// only. No state database, downloaded files, provider or hardware access.
const fs=require('node:fs'),vm=require('node:vm'),assert=require('node:assert/strict'),path=require('node:path');
const base=path.join(__dirname,'..');
const read=name=>fs.readFileSync(path.join(base,name),'utf8');
const {items}=JSON.parse(read('assets/catalog.json'));
const {readers}=JSON.parse(read('assets/display.json'));
const data=vm.runInNewContext(read('frontend/picks.js')+'\n;({pickGroups,pickEdition,pickLicenses,pickLicense,guideGoals})');
const ids=new Set(),groups=new Set(),cards=new Set();
const fmt=n=>n>=1e9?(n/1e9).toFixed(2)+' GB':(n/1e6).toFixed(1)+' MB';
const sheet=['# Vault picks · '+data.pickEdition,'',
 'These are proposed Offline Vault recommendations for review. The first title in each topic appears under **Starter picks**. Choose **All picks** to see the full list or select a topic to compare options. Each title is a separate choice.','',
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
const doc='VAULT_PICKS.md';
if(process.argv.includes('--write'))fs.writeFileSync(path.join(base,doc),sheet.join('\n'));
assert.equal(read(doc),sheet.join('\n'),'Review the changes and regenerate with node tests/picks.cjs --write');
console.log('Vault picks checked against the bundled catalog and review sheet.',ids.size,'titles,',cards.size,'distinct model cards.');
