'use strict';
// Execute the exact offline validator in isolation with disposable Web Crypto
// keys. The private key lives only in this test process. Never patch the app.
const {webcrypto,createHash}=require('node:crypto');
const vm=require('node:vm'),fs=require('node:fs'),path=require('node:path');
const assert=require('node:assert/strict');
const root=path.resolve(__dirname,'..');
const source=fs.readFileSync(path.join(root,'frontend/releases.js'),'utf8');
const installed=fs.readFileSync(path.join(root,'Cargo.toml'),'utf8').match(/^version = "([^"]+)"/m)[1];
const encode=b=>Buffer.from(b).toString('base64');
const sha=b=>createHash('sha256').update(b).digest('hex');
const directory='https://releases.example.invalid/windows/';
const {helpers,root:page}=require('./page_system.cjs');
function setup(spki,system='windows'){
 const context={crypto:webcrypto,atob,btoa,TextDecoder,document:{documentElement:page(system)}};
 const js=spki?source.replace('spki:null,directory:null','spki:'+JSON.stringify(spki)+',directory:'+JSON.stringify(directory)):source;
 return vm.runInNewContext(helpers+js+'\n;({inspectRelease,releaseName,releasePolicy,releaseOrder,releaseHistory})',context)
}
(async()=>{
 const actual=setup();
 assert.equal(actual.releasePolicy.spki,null);
 assert.equal(actual.releasePolicy.directory,null);
 assert.equal(actual.releaseHistory[0][0],installed);
 const alg={name:'ECDSA',namedCurve:'P-256'};
 const keys=await webcrypto.subtle.generateKey(alg,true,['sign','verify']);
 const other=await webcrypto.subtle.generateKey(alg,false,['sign','verify']);
 const review=setup(encode(await webcrypto.subtle.exportKey('spki',keys.publicKey)));
 const version='1.10.3',name=review.releaseName(version),payload=Buffer.from('PK\x03\x04synthetic only');
 const now=Math.floor(Date.now()/1000);
 const base={product:'OffNet Vault',version,platform:'Windows-x64',channel:'private',issued:now-5,expires:now+600,
    bytes:payload.length,sha256:sha(payload),source:directory+name,notes:'This test never extracts or runs the sample.'};
 const sign=async(m,key=keys.privateKey)=>{
    const text=typeof m==='string'?m:JSON.stringify(m);
    const signature=await webcrypto.subtle.sign({name:'ECDSA',hash:'SHA-256'},key,Buffer.from(text));
    return new File(['OV1 '+encode(signature)+'\n'+text],name+'.ovrelease')
 };
 const zip=new File([payload],name);
 const checksum=(file=name,digest=base.sha256)=>new File([digest+'  '+file+'\r\n'],name+'.sha256');
 const inspect=(pair,version=installed)=>review.inspectRelease(pair,version);
 const record=await sign(base);
 const report=await inspect([zip,record]);
 assert.equal(report.signed.notes,base.notes);
 assert.equal(report.digest,sha(payload));
 assert.equal(report.order,1);
 assert.equal(review.releaseOrder('0.9.9','0.10.0'),-1);
 assert.throws(()=>review.releaseOrder('0.010.1',installed));
 assert.throws(()=>review.releaseOrder('1.2.3+beta',installed));
 await assert.rejects(actual.inspectRelease([zip,record],installed),/trusted release key/);
 await assert.rejects(inspect([zip,await sign(base,other.privateKey)]),/signature did not match/);
 const changed=(await record.text()).replace('synthetic','wrong').replace('never','might');
 await assert.rejects(inspect([zip,new File([changed],record.name)]),/signature did not match/);
 await assert.rejects(inspect([zip,record],version),/same version/);
 await assert.rejects(inspect([zip,record],'1.11.0'),/older/);
 for(const bad of [{version:'1.10.4'},{platform:'Windows-arm64'},{channel:'stable'},{product:'Other'},
    {issued:now+500},{expires:now-1},{expires:now+86400*32},{source:'https://other.invalid/'+name},
    {source:base.source+'?next=elsewhere'},{notes:'\u202e'}, {bytes:15.5},{bytes:1},{bytes:base.bytes+1},
    {bytes:2**32},{sha256:'0'.repeat(64)},{spki:'file-supplied'},{install:true}]){
    await assert.rejects(inspect([zip,await sign({...base,...bad})]))
 }
 await assert.rejects(inspect([zip,await sign(JSON.stringify(base).replace('{','{"version":"2.0.0",'))]),/expected format/);
 await assert.rejects(inspect([new File([payload,'x'],name),record]),/size/);
 const corrupt=Buffer.from(payload);corrupt[5]++;
 await assert.rejects(inspect([new File([corrupt],name),record]),/mismatch/);
 const local=await actual.inspectRelease([checksum(),zip],installed);
 assert.equal(local.signed,null);
 assert.equal((await inspect([zip,checksum()],version)).order,0);
 assert.equal((await inspect([zip,checksum()],'2.0.0')).order,-1);
 await assert.rejects(inspect([zip,checksum('../'+name)]),/exactly/);
 await assert.rejects(inspect([zip,checksum(name,'0'.repeat(64))]),/mismatch/);
 await assert.rejects(inspect([zip,checksum(),record]),/together/);
 await assert.rejects(inspect([zip,new File(['bad'],name+'.ovrelease')]),/signed release/);
 await assert.rejects(inspect([zip,new File(['x'.repeat(16385)],name+'.sha256')]),/oversized/);
 await assert.rejects(inspect([{name,size:2**30},checksum()]),/oversized/);
 await assert.rejects(inspect([new File([payload],name.replace('Windows','Linux')),checksum()]),/Windows x64/);
 const wrong=Buffer.from('not a zip');
 await assert.rejects(inspect([new File([wrong],name),checksum(name,sha(wrong))]),/ZIP header/);
 // Linux has two kinds of downloads. A file for the other system is refused.
 const linux=setup(encode(await webcrypto.subtle.exportKey('spki',keys.publicKey)),'linux');
 for(const [end,start] of [['.tar.gz',[31,139,8]],['.deb',[...Buffer.from('!<arch>\n')]]]){
    const own=linux.releaseName(version,end),data=Buffer.from([...start,...Buffer.from(' synthetic only')]);
    assert.equal(own,'OffNet-Vault-1.10.3-Linux-x64'+end);
    const file=new File([data],own),sum=new File([sha(data)+'  '+own+'\n'],own+'.sha256');
    const found=await linux.inspectRelease([sum,file],installed);
    assert.equal(found.name,own);assert.equal(found.digest,sha(data));assert.equal(found.signed,null);
    const row={...base,platform:'Linux-x64',bytes:data.length,sha256:sha(data),source:directory+own};
    const signedBy=async m=>new File([await sign(m)],own+'.ovrelease');
    assert.equal((await linux.inspectRelease([file,await signedBy(row)],installed)).signed.version,version);
    const twin=end==='.deb'?'.tar.gz':'.deb';
    await assert.rejects(linux.inspectRelease([file,await signedBy({...row,source:directory+linux.releaseName(version,twin)})],installed),/differs/);
    await assert.rejects(linux.inspectRelease([file,await signedBy({...row,platform:'Windows-x64'})],installed),/platform/);
    await assert.rejects(inspect([file,sum]),/Windows x64 ZIP/);
    const wrong=Buffer.from('synthetic only'),plain=new File([wrong],own);
    await assert.rejects(linux.inspectRelease([plain,new File([sha(wrong)+'  '+own],own+'.sha256')],installed),/header/)
 }
 await assert.rejects(linux.inspectRelease([zip,checksum()],installed),/for Linux x64/);
 if(process.argv.includes('--kit')){
    const filename=actual.releaseName(installed);
    const files=['','.sha256'].map(s=>new File([fs.readFileSync(path.join(root,'dist',filename+s))],filename+s));
    const kit=await actual.inspectRelease(files,installed);
    assert.equal(kit.order,0);assert.equal(kit.signed,null);
    console.log('Private kit pair passed. Publisher unverified.',kit.bytes,kit.digest)
 }
 console.log('Offline records, signature checks, platform, version, expiry, size, source and changed-file checks passed.')
})().catch(e=>{console.error(e);process.exitCode=1});
