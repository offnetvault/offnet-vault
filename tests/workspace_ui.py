"""Integrated library UI, using the local release and only synthetic profile data."""
from pathlib import Path
import base64,json,os,re,shutil,subprocess,sys,tempfile,tomllib,urllib.request
from html import escape
p=Path(__file__).resolve().parents[1]
sys.path.insert(0, str(Path(__file__).resolve().parent))
from desktop_session import begin, local_client
chrome=Path(os.environ['ProgramFiles'])/'Google/Chrome/Application/chrome.exe'
def fixture(temp):
    root=temp/'root'
    (root/'Kit').mkdir(parents=True)
    shutil.copyfile(p/'assets/catalog.json',root/'Kit/catalog.json')
    exe=p/'target/release/offnet-vault.exe'
    child=subprocess.Popen([exe,'--desktop-host','--root',root,'--state',temp/'settings'],
        stdin=subprocess.PIPE,stdout=subprocess.PIPE,text=True,cwd=temp,creationflags=subprocess.CREATE_NO_WINDOW)
    try:
        access=begin(child)
        ready=child.stdout.readline().split()
        version=tomllib.loads((p/'Cargo.toml').read_text())['package']['version']
        assert ready[:2]==['VAULT_READY',version] and ready[2].startswith('http://127.0.0.1:'),ready[:2]
        client=local_client(ready[2], access)
        def get(path):
            with client.open(ready[2]+path,timeout=10) as resp:
                return json.load(resp) if path.startswith('/api/') else resp.read().decode()
        content=get('/')
        styles='\n'.join(get('/'+name) for name in re.findall('href="/([a-z]+\\.css)"',content))
        scripts=[get('/'+name) for name in re.findall(r'<script src="/([a-z]+\.js)" defer></script>',content)]
        logo='data:image/svg+xml;base64,'+base64.b64encode(get('/mark.svg').encode()).decode()
        records={k:get('/api/'+k) for k in ['catalog','status','library','discover','audit']}
    finally:
        child.stdin.close()
        assert child.wait(timeout=20)==0
    assert not records['status']['job']['active'] and records['status']['mode']=='offline'
    assert not records['library']['rows']
    records['catalog'].update(key='sample',settingsFile='Sample',ui={})
    content=re.sub(r'<script.*?</script>|<link[^>]*>','',content).replace('/mark.svg',logo)
    content=content.replace('<head>',"""<head><meta http-equiv="Content-Security-Policy" content="default-src 'none'; img-src data:; style-src 'unsafe-inline'; script-src 'unsafe-inline'; connect-src 'none'; base-uri 'none'; form-action 'none'">""")
    content=content.replace('</head>','<style>'+styles+'</style></head>')
    pre='const mock='+json.dumps(records).replace('<','\\u003c')+';\n'+mock_script
    assert all('</script>' not in v for v in scripts)
    return content.replace('</body>',''.join('<script>'+s+'</script>' for s in [pre,*scripts])+'<!--action--></body>')

mock_script=r"""
const sampleCalls=[],cat=mock.catalog,st=mock.status;
// Each viewport starts with the same clean profile, including after an import.
Object.assign(cat.ui,{saved:[],articles:[],additionStars:[],firstTour:'skipped'});
Object.assign(st,{total:4e12,free:2.63e12,root:'X:\\OfflineVault',mode:'restricted',temporary:false});
Object.assign(st.summary,{library:{verified:324,unchecked:0,bytes:st.size-91170762,partial:1},present:324,verified:324,missing:0,partial:1,saved:st.size-91170762});
for(const x of cat.items){
 const done=x.id!=='kobold';
 Object.assign(st.stats[x.id],{state:done?'ready':'partial',n:done?x.bytes:0,done:done?x.files.length:0,verified:done})
}
function add(name,repo,bytes,code=false,verified=true){
 const id='extra-'+String(mock.library.rows.length).padStart(24,'0'),role=code?'GitHub':'Models';
 const link='https://'+(code?'github.com':'huggingface.co')+'/'+repo;
 const files=[{path:name,size:bytes,method:'sha256',digest:'b'.repeat(64),url:link+'/resolve/abc/'+name}];
 const item={id,name:repo+' / '+name,role,bytes,files,link};
 const check={status:verified?'verified':'queued',level:code||!verified?'caution':'passed',reason:code?'software':verified?'matched':'pending',
   source:'matched',ready:!code&&!verified,community:{downloads:6204,stars:108},inspected:1783000000};
 mock.library.rows.push({item,check,updated:10000,stored:verified?bytes:0});
 mock.discover.extras.push(item);mock.discover.checks[id]=check;mock.discover.status[id]=check.status;
 mock.discover.stored[id]=verified?bytes:0
}
add('Hermes-4.3-36B-Q4_K_M.gguf','NousResearch/Hermes-4.3-36B-GGUF',21.76e9);
add('noca_0.0.2_linux_amd64.tar.gz','NVIDIA/NOCA',13926148,true);
mock.discover.extras[1].files[0].url='https://github.com/NVIDIA/NOCA/releases/download/v0.0.2/noca_0.0.2_linux_amd64.tar.gz';
add('Qwen-Example-Q4_K_M.gguf','ExampleAI/Qwen-GGUF',12e9);
add('mmproj-Qwen-Example-F16.gguf','ExampleAI/Qwen-GGUF',8e8);
add('LFM3-1.7B-Q4_K_M.gguf','ExampleAI/LFM3-GGUF',1.1e9,false,false);
mock.library.issues=mock.discover.issues={kobold:{seq:12,state:'unavailable'}};
mock.discover.searches=[{kind:'models',at:1783000000,items:[{repo:'Demo/SavedExample'}]}];
const sampleStorage={drives:['H','T','V'],defaults:{Models:'models'},revision:1,spare:5e9,
 places:[{key:'archive',path:st.root,free:st.free,connected:true},{key:'models',path:'H:\\Local models',free:342e9,assigned:2,connected:true},{key:'old',path:'V:\\Travel drive',connected:false,assigned:1}]};
sampleStorage.copyItems=mock.library.rows.slice(0,4).map(({item},i)=>({id:item.id,name:item.name,role:item.role,files:1,bytes:item.bytes,
 from:'archive',eligible:true,copies:i>1?[]:[{key:'models',retained:i===1}]}));
const seedBackup=()=>{for(const f of mock.audit.files)f.state=f.id==='kobold'?'partial':'verified';};
const backupData={drives:['H','V'],history:[],additions:mock.library.rows.map(({item,check},index)=>({
 index:item.id,...item,path:item.files[0].path,state:check.status==='verified'?'verified':'missing',
 location:index===1?sampleStorage.places[1].path:st.root,size:item.bytes
}))};
const backupSample={path:'V:\\OfflineVault-Backup',label:'Travel disk',format:'NTFS',needed:13e6,free:3e12,
 total:21.773e9,skipped:21.76e9,reserve:268435456,enough:true,content:2,knownContent:1,conflicts:0,token:'review',
 files:[{state:'unchanged',path:'Models/Hermes-4.3.gguf',payload:true,size:21.76e9,checked:1783000000},
 {state:'resume',path:'GitHub/NOCA.tar.gz',payload:true,size:13926148},{state:'copy',path:'Kit/catalog.json',size:42000}]};
const restoreSample={id:'a'.repeat(64),time:1783000000,files:5,bytes:22.2e9,originals:2,additions:2,
 path:'V:\\OfflineVault-Backup',needed:400e6,space:[{folders:[st.root],needed:400e6,reserve:5e9,free:st.free,enough:true}],
 groups:[['Python reference','Original','candidate','missing','present',400e6],['Qwen complete model','Models','incomplete','missing','partial',10e9],
 ['NOCA.tar.gz','GitHub','unknown','unknown','present',13e6],['Offline guides','Original','present','checked','present',1.787e9]].map(([name,kind,state,to,from,bytes])=>({
   additionId:kind==='GitHub'?'extra-'+('a'.repeat(24)):null,repository:kind==='GitHub'?'https://github.com/NVIDIA/NOCA':null,
   name,kind,state,target:state==='unknown'?null:st.root,needed:state==='candidate'?bytes:0,incomplete:from==='partial',
   files:Array.from({length:kind==='Models'?2:1},(_,i)=>({from:i?'present':from,to,bytes,path:'Library/'+name+'-'+i,method:'sha256',digest:'b'.repeat(64)}))
 }))};
let copiesStarted=0,enoughSpace=true;
let target='archive';
window.fetch=async (endpoint,params)=>{
 const k=endpoint.replace('/api/','');let v=k==='progress'?{job:st.job,mode:st.mode}:mock[k];
 if(params?.method==='POST'){
    const input=JSON.parse(params.body);sampleCalls.push(input.action);
    if(input.action==='release'&&input.approved&&input.source==='github'&&input.tag==='release/v2+cpu'&&input.repo==='DemoProject/Example'){
       const link='https://github.com/'+input.repo,tag=input.tag;
       const file={url:link+'/releases/download/'+encodeURIComponent(tag)+'/tool-win-x64.zip',size:2123,path:'tool-win-x64.zip',method:'sha256',digest:'5'.repeat(64)};
       const option={id:'extra-demo',link,name:input.repo+' / tool-win-x64.zip',bytes:2123,role:'GitHub',files:[file],note:'Check publisher.'};
       v={kind:'github',repo:input.repo,requestedTag:tag,tag,token:'exact',at:1783000000,info:{},advisories:[],continuity:{stage:'first',version:1},observation:{available:true,inspection:'exact',versions:[{tag}]},options:[option]};
       mock.discover.tagReviews=[v]
    }
    else if(input.action==='addRelease'&&input.key==='extra-demo'&&input.review==='exact'&&input.tag==='release/v2+cpu'&&input.repo==='DemoProject/Example'&&input.digest==='5'.repeat(64))v={ok:true};
    else if(input.action==='restoreDrives')v={drives:['V','H']};
    else if(input.action==='restoreSets')v={path:restoreSample.path,serial:100,label:'Travel disk',sets:input.drive==='H'?[]:[restoreSample],skipped:0};
    else if(input.action==='restorePreview'&&input.drive==='V'&&input.serial===100&&input.id===restoreSample.id)v=restoreSample;
    else if(input.action==='storeInfo')v={reserve:5e9,layout:{hidden:[],paused:[],later:['books']},issues:{kobold:{reason:'missing'}},history:[{indices:cat.items.flatMap(x=>x.files).map((_,i)=>i),drive:'E',finished:1700000000}]};
    else if(input.action==='computer')v={ram:64e9,adapters:[{name:'Example graphics',dedicated:4e9}]};
    else if(input.action==='reviewDownload'&&input.storeOnly){
        const files=input.ids.flatMap(id=>cat.items.find(x=>x.id===id).files.map(asset=>({item:id,asset,name:by[id].name,role:by[id].role,saved:0,destination:st.root+'\\'+asset.path,partial:'sample.part',nameRisk:/\.7z\.exe$/.test(asset.path),conflict:window.sampleConflict===true})));
        v={...input,root:st.root,mode:st.mode,token:'local-review',checks:{},files}
    }
    else if(input.action==='fetch'&&input.storeOnly&&input.approved&&input.token==='local-review'){window.sampleFetch=input;v={ok:true}}
    else if(input.action==='backupInfo')v=backupData;
    else if(input.action==='mergePortable'&&input.approved&&input.catalog===catalog.fingerprint)v=input.value;
    else if(input.action==='planRestore'&&input.selection.groups.join(',')==='2'&&input.selection.link.destination==='models'){
      const ref=input.selection.link.reference;
      v={source:restoreSample.path,count:ref?1:0,bytes:13e6,needed:ref?13e6:0,saved:0,enough:true,token:'demo-link',
       link:{repository:restoreSample.groups[2].repository,new:!!ref,destination:sampleStorage.places[1].path,previous:ref?null:sampleStorage.places[2].path,
       check:{source:'unknown'},files:[{url:'https://github.com/NVIDIA/NOCA/releases/download/v1/test.tar.gz',digest:'b'.repeat(64)}]},
       files:[{path:'test.tar.gz',to:'H:\\Local models\\test.tar.gz',size:13e6,existing:ref?null:{}}]}
    }
    else if(input.action==='planRestore'&&input.selection.groups.join(',')==='0'&&input.selection.drive==='V'){
      v={source:restoreSample.path,count:1,bytes:400e6,needed:350e6,saved:50e6,enough:true,token:'restore-demo',files:[{
       path:'Library/python.zim',to:st.root+'\\Library\\python.zim',prefix:50e6,size:400e6}]}
    }
    else if(input.action==='applyRestore'&&input.approved===true&&input.token==='restore-demo'&&input.selection.groups.join(',')==='0')v={started:true};
    else if(input.action==='backupReview')v=backupSample;
    else if(input.action==='locations')v=sampleStorage;
    else if(input.action==='reviewLocation'&&input.op==='copy'){
       const item=sampleStorage.copyItems.find(t=>t.id===input.id);
       const retained=item.copies[0]?.retained;
       const needed=retained?0:input.fresh?item.bytes:item.bytes-200000000;
       v={...input,token:'copy-test',name:item.name,bytes:item.bytes,role:item.role,source:st.root,path:'H:\\Local models',
         needed,enough:enoughSpace,files:[{file:item.name.split(' / ').pop(),sha256:'a'.repeat(64),bytes:item.bytes,target:{action:retained?'check':'resume'}}]}
    }
    else if(input.action==='saveLocation'&&input.approved&&input.op==='copy'&&input.token==='copy-test'){
       copiesStarted++;v={started:true}
    }
    else if(input.action==='reviewLocation')v={...input,token:'folder-review',path:input.path||sampleStorage.places.find(p=>p.key===input.key).path,bytes:1.1e9};
    else if(input.action==='saveLocation'&&input.token==='folder-review'&&input.approved){
       if(input.op==='assign')target=input.key;
       else if(input.op==='default')sampleStorage.defaults[input.role]=input.key;
       else throw Error('Unexpected location change');
       v=sampleStorage
    }else if(input.action==='reviewDownload'){
       const id=input.ids[0],item=mock.discover.extras.find(x=>x.id===id);
       v={...input,root:st.root,mode:st.mode,token:'review-'+target,checks:mock.discover.checks,
        storage:{...sampleStorage,movable:[id],enough:true,needed:{[target]:item.bytes},roles:{[target]:[item.role]}},
        files:item.files.map(asset=>({asset,item:id,saved:0,destination:asset.path}))}
    }else if(input.action==='fileEvidence'){
      const id=input.ids[0],item=mock.discover.extras.find(x=>x.id===id)||cat.items.find(x=>x.id===id);
      const c=mock.discover.checks[id];
      v={checks:c?{[id]:c}:{},defenderAvailable:true,files:item.files.map((asset,i)=>({
        asset,item:id,name:item.name,role:item.role,saved:asset.size,complete:[asset.size,1],...window.sampleSaved?.[id]?.[i],
        destination:'X:\\OfflineVault\\'+asset.path,partial:'Sample partial',mark:true,security:c?.security?.[i]
      }))}
    }else if(input.action==='cancelDownload'){
      const {id}=input,kept=window.sampleSaved?.[id]||[],bytes=kept.reduce((n,f)=>n+f.saved,0),l=mock.discover.layout;
      if(window.sampleRefusal)return {ok:false,json:async()=>({error:window.sampleRefusal})};
      if(!input.approved||input.bytes!==bytes||input.finished!==kept.filter(f=>f.complete).length)throw Error('Wrong amounts');
      window.sampleCancel=input;delete window.sampleSaved[id];
      if(st.stats[id])Object.assign(st.stats[id],{state:'missing',n:0,done:0});else{mock.discover.stored[id]=0;l.hidden.push(id)}
      l.paused=(l.paused||[]).filter(k=>k!==id);l.revision=(l.revision||0)+1;
      if(st.last?.ids?.includes(id)){st.last.ids=st.last.ids.filter(k=>k!==id);if(!st.last.ids.length)Object.assign(st.last,{ids:[id],state:'cancelled'})}
      v={layout:l,bytes}
    }else if(input.action==='checkHeader'){
      const c=mock.discover.checks[input.id];c.security=[{format:'match',checked:1783000000}];v=c.security[0]
    }else if(input.action==='reviewDefender'){
      v={token:'sample',file:input.path,destination:'Sample location',size:100}
    }else if(input.action==='runDefender'&&input.approved&&input.token==='sample'){
      const c=mock.discover.checks[input.id];v=Object.assign(c.security[0],{defender:'inconclusive',scanned:1783000000})
    }
    else if(input.action==='reviewLookup')v={term:input.term,token:'lookup-test',limit:6000000,url:'https://example.invalid/search?q='+input.term};
    else if(input.action==='lookup'&&input.approved&&input.token==='lookup-test')v={source:input.source,items:input.source==='books'?[{name:'Demo book',book:'/works/OL123W',text:'Author'}]:[{name:'Demo/DeepSeek',count:421,text:'<img onerror=alert(1)>'}]};
    else if(input.action==='reviewGithubPlan'){
       const base='https://api.github.com/repos/'+input.plan.repo;
       v={token:'plan-sample',limit:6000000,requests:[base,base+'/git/commits/'+input.plan.commit,base+'/git/trees/'+input.plan.commit+'?recursive=1',base+'/git/ref/tags/'+input.plan.tag,base+'/git/tags/{annotated-tag-id}',base+'/releases/tags/'+encodeURIComponent(input.plan.tag),base+'/security-advisories?state=published&per_page=20']}
    }
    else if(input.action==='checkGithubPlan'&&input.approved&&input.token==='plan-sample'){
       const p=input.plan;
       const check={commit:p.commit,at:1783000000,sourceId:'992/201',tree:'c'.repeat(40),tagCommit:p.commit,
         docs:p.docs.map(name=>({name,status:'listed',bytes:1300,blob:'e'.repeat(40)})),received:11018,hints:['submodule','container']};
       v={check,release:mock.discover.tagReviews?.find(r=>r.tag===p.tag)}
    }
    else if(input.action==='githubLocal'&&input.op==='reviewPlan'){
       const plan=input.plan;
       const files=[...plan.docs,...(plan.source?['Source ZIP']:[])].map(name=>{
          const zip=name==='Source ZIP',present=plan.repo==='NVIDIA/NOCA'&&plan.commit==='a'.repeat(40)&&zip;
          return {name,status:present?'present':'unknown',bytes:present?53e6:null,limit:zip?536870912:262144,
            destination:'V:\\Vault\\Additions\\GitHub\\Snapshots\\'+plan.repo.replace('/','\\')+'\\'+plan.commit+'\\'+(zip?'source.zip':'docs\\'+name),
            url:'https://'+(zip?'codeload.github.com/':'raw.githubusercontent.com/')+plan.repo+(zip?'/zip/':'/')+plan.commit+(zip?'':'/'+name)}
       });
       v={plan,files,githubRoot:'V:\\Vault',known:0,
          unknown:files.filter(f=>!f.bytes).length,maximum:files.reduce((n,f)=>n+(f.bytes?0:f.limit),0)}
    }
    else if(input.action==='githubLocal'&&input.op==='savePlan'&&input.approved)v=mock.discover.githubPlans=[input.plan];
    else if(input.action==='githubLocal'&&input.op==='forgetPlan'&&input.approved)v=mock.discover.githubPlans=[];
    else if(input.action==='githubLocal'&&input.id===mock.discover.extras[1].id){
       v={available:true,commit:'a'.repeat(40),guide:{status:'present',leaf:'Quickstart.original.mdx',size:18,sha256:'b'.repeat(64),text:input.op==='guide'?'<img src="test"> saved text':null},source:{status:'present',leaf:'NOCA-main-aaaaaaaaaaaa.zip',size:53e6}}
    }
    else if(input.action==='alerts'&&input.op==='save')v={...input.value,until:alertPrefs().until};
    else if(input.action==='alerts'&&input.op==='snooze')v={...alertPrefs(),until:input.minutes?Math.floor(Date.now()/1000)+input.minutes*60:0};
    else if(input.action==='save')v={ok:true};
    else if(input.action==='appSignatures')v={version:cat.version,launcher:{status:'no-signature'},service:{status:'unconfirmed',name:'<img src=x>',fingerprint:'f'.repeat(64),timeOk:true}};
    else if(input.action==='appFiles')v={version:cat.version,files:Array.from({length:7},(_,i)=>({name:'Library-'+i+'.dll',status:i===3?'changed':'match',digest:'1'.repeat(64)}))};
    else if(input.action==='driveInfo')v={message:'Sample drive'};
    else throw Error('Action disabled')
 }
 if(!v)throw Error('Unknown test route '+k);
 return {ok:true,json:async()=>structuredClone(v)}
};
window.onerror=(msg,_,line)=>{document.title='Error '+msg+' '+line};
// Words on the page don't turn blue when people click or drag. Folder names,
// addresses and codes still can be copied. Note anything on the wrong side.
const wrong=new Map();
window.wrongText=()=>[...wrong].map(([where,text])=>' | '+text+' ('+where+')').join('');
window.checkText=()=>{
 for(const part of document.body.children){
    if(part.tagName==='SCRIPT')continue;
    const walk=document.createTreeWalker(part,NodeFilter.SHOW_TEXT);
    for(let n;n=walk.nextNode();){
       const box=n.parentElement;
       if(!n.data.trim()||box.tagName==='TEXTAREA'||!box.checkVisibility())continue;
       const plain=getComputedStyle(box).userSelect==='none',where=box.closest('dialog')?.id||'page';
       const control=box.closest('button,summary,label,option'),name=box.closest('.filepath');
       const code=/[A-Z]:\\\S|https?:\/\/\S|\b[0-9a-f]{32,}\b/i.test(n.data);
       const why=control||box.closest('h1,h2,h3,h4,nav,.label')&&!name?plain?'':'turns blue':code&&plain?'can’t copy':'';
       if(why)wrong.set(why+' '+where+': '+[box,box.parentElement].map(el=>el.tagName+'.'+el.className).join(' in '),n.data.trim().slice(0,40))
    }
 }
};
setInterval(checkText,150);
"""
tests=r"""
window.addEventListener('load',async()=>{
 try{
  const wait=()=>new Promise(r=>setTimeout(r,50));
  const ok=(test,why)=>{if(!test)throw Error(why)};
  const click=q=>{ok($(q),q);$(q).click()};
  const go=async id=>{click('#nav [data-id="'+id+'"]');await wait()};
  const fit=what=>{
    checkText();
    ok(document.documentElement.scrollWidth<=innerWidth+1,'overflow '+what+' '+document.documentElement.scrollWidth);
    ok(!$('#modal').open||$('#modal').scrollWidth<=$('#modal').clientWidth+2,'modal '+what)
  };
  await wait();
  ok(window.innerWidth===WIDTH,'width');
  ok(filter==='ready'&&$$('#shelf .card').length===93&&!$('[data-card="kobold"]'),'saved only by default');
  ok($('#hero.savedHero')?.innerText.includes('93 saved titles'),'saved banner');
  fit('saved home');
  // My library: the landscape, one line of tabs and tools, and no second drive bar.
  ok(document.body.classList.contains('scene')&&$('#heading').innerText==='My library'&&$('.sceneTitle').innerText==='My library','landscape title');
  ok(!$('#vaultPulse')&&$('#viewSummary').hidden&&$$('#capacity .bar').length===1&&$('#capacity').textContent.includes('% used'),'drive shown once');
  ok($$('#nav .nav').map(b=>b.dataset.id).join()==='home,store,fav,down,dashboard,ai,read,github,software,backup,health,storage','menu order '+$$('#nav .nav').map(b=>b.dataset.id));
  ok($('.viewPanel [data-act="saveView"]')&&!$('.viewMenu').open,'tools stay in the view menu');
  click('.viewMenu summary');await wait();ok($('.viewMenu').open,'view menu opens');fit('view menu');
  {const r=$('.viewPanel').getBoundingClientRect();ok(r.width>200&&r.left>=0&&r.right<=innerWidth+1,'view menu on screen '+r.left+' '+r.right)}
  document.dispatchEvent(new KeyboardEvent('keydown',{key:'Escape',bubbles:true}));ok(!$('.viewMenu').open,'Escape closes it');
  click('.viewMenu summary');$('#heading').click();ok(!$('.viewMenu').open,'a click elsewhere closes it');
  click('#capacity button');await wait();ok(page==='storage'&&$('#heading').innerText==='Settings'&&!document.body.classList.contains('scene'),'drive opens Settings');
  click('#nav [data-id="home"]');await wait();
  $('#filter').value='all';$('#filter').dispatchEvent(new Event('change'));
  ok($$('#shelf .card').length===94,'library '+$$('#shelf .card').length+' '+$('#shelf').innerText.slice(0,65));
  fit('home');
  ok($('#notifications span').innerText==='1','one current alert');
  click('#notifications');fit('bell');
  ok($('#alertState').textContent.includes('In-app alerts only')&&$$('.alertQuick button').length===3,'default alert settings');
  click('[data-act="alertOptions"]');fit('settings');
  ok($('#quietRange').hidden&&!$('#alert-banner').checked&&!$('#alert-flash').checked&&!$('#alert-sound').checked,'native opt-in');
  click('#alert-quiet');fit('quiet schedule');
  ok($('#quietHint').textContent.includes('Overnight'),'overnight hint');
  const changeTime=t=>{$('#alert-end').value=t;$('#alert-end').dispatchEvent(new Event('input'))};
  changeTime('22:00');ok($('#saveAlerts').disabled,'equal times rejected');
  changeTime('');ok($('#saveAlerts').disabled,'blank time rejected');
  changeTime('07:30');click('#alert-banner');click('#alert-sound');click('#alert-finished');
  click('#saveAlerts');await wait();
  ok(alertPrefs().end===450&&alertPrefs().quiet&&alertPrefs().sound&&alertPrefs().banner&&!alertPrefs().finished,'persist notifications');
  click('[data-act="snooze"][data-id="60"]');await wait();fit('snooze');
  ok($('#alertState').innerText.includes('Snoozed')&&$('#notifications span').innerText==='1','snooze keeps unread');
  click('[data-act="alertOptions"]');ok($('#alertHint').innerText.includes('snooze'),'snooze preserved');
  click('.alertEditor [data-act="inbox"]');click('[data-act="snooze"][data-id="0"]');await wait();
  ok(!alertPrefs().until&&alertPrefs().quiet,'resume respects quiet hours');
  click('[data-act="alertOptions"]');click('#alert-quiet');click('#alert-finished');click('#alert-banner');click('#alert-sound');click('#saveAlerts');await wait();
  ok(!alertPrefs().quiet&&alertPrefs().finished&&!alertPrefs().sound&&!alertPrefs().banner,'switch back');
  ok($('.inboxRow').textContent.includes('KoboldCpp'),'unavailable in notifications');
  click('[data-act="readNotices"]');ok(!$('#notifications span'),'unread cleared');
  click('#modal .exit');
  const remembered=structuredClone(st.job);
  state.job={...state.job,error:true,seq:15,message:'Connection timed out. INTERNAL PATH'};
  drawActivity();ok(!$('#transfer').innerText.includes('INTERNAL PATH'),'no global transfer alarm');
  state.job=remembered;drawActivity();
  ok($('#nav [data-id="down"] small').innerText==='1','pending count');
  click('#workspace [data-id="added"]');ok($$('#shelf .card').length===3,'saved only');
  ok(!$('#shelf').textContent.includes('LFM3'),'no queued entry in shelf');
  const idAt=i=>mock.library.rows[i].item.id;
  const activeCard=$('#shelf .card');
  click('#toolbar [data-act=compact]');fit('compact');
  ok(getComputedStyle($('#shelf .item')).flexDirection==='row'&&$('#shelf .item').offsetHeight<90,'compact rows');
  ok($('#shelf.compact .card')===activeCard&&$$('#shelf.compact .card').length===3,'card reuse');
  click('#shelf .item[data-id="'+idAt(0)+'"]');await wait();
  click('#modal [data-act=addToGroup]');click('#modal [data-act=newGroup]');fit('added seed');
  ok($('.groupMember:checked').value===idAt(0)&&$$('.groupMember').length===94,'all cards except queued and paired');
  $('#organizeName').value='Mixed <test>';
  const memberSearch=q=>{$('#memberQuery').value=q;$('#memberQuery').dispatchEvent(new Event('input'))};
  memberSearch('nvidia');click('[data-act=groupMark]');ok($('.groupMember[value="'+idAt(1)+'"]').checked,'owner search');
  memberSearch('');click('.groupMember[value="books"]');click('#modal [data-act=saveGroup]');await wait();
  ok($('#viewSummary b').innerText==='Mixed <test>'&&$('#shelf').innerText.includes('Hermes')&&$('#shelf').innerText.includes('NOCA')&&library.shown.includes('books'),'mixed group');
  const loaded=readLibrary(catalog.ui.libraryViews);
  ok(loaded.groups[0].ids.includes(idAt(0))&&!localStorage.getItem('libraryViews'),'round trip additions');
  const beforeGroup=loaded.groups[0].ids.length;
  mock.library.rows[0].check.status='disconnected';await refreshShelf();
  ok($('#viewSummary').textContent.includes('1 unavailable'),'disconnected item');
  click('#viewSummary [data-act=editGroup]');fit('offline member');
  memberSearch('NOT_A_TITLE');ok(!$('#noMembers').hidden,'empty results');
  click('#modal [data-act=saveGroup]');await wait();
  ok(library.groups[0].ids.length===beforeGroup,'preserve unavailable');
  mock.library.rows[0].check.status='verified';await refreshShelf();
  ok(library.shown.includes(idAt(0)),'reconnected item');
  click('#toolbar [data-act=recentHub]');ok($('#modal').innerText.includes('Hermes'),'added history');
  click('#modal [data-act=recentOpen]');await wait();
  click('#modal [data-act=addToGroup]');click('#modal .memberList input');click('#modal [data-act=assignGroup]');await wait();
  ok(!library.shown.includes(idAt(0)),'unassigned');
  ok(!readRecent({rows:[{id:'books',at:1,article:{title:'test',position:0,path:'../bad'}}]}).rows.length,'invalid history');
  ok(!localStorage.getItem('libraryRecent'),'profile-only history');
  click('#toolbar [data-act=grid]');await go('home');
  click('[data-act="additionStar"][data-id="extra-000000000000000000000000"]');
  click('#workspace [data-id="wiki"]');ok($$('#shelf .card').length===30,'reading');
  click('#workspace [data-id="github"]');ok($('#shelf').textContent.includes('NOCA'),'github');
  click('#workspace [data-id="ai"]');ok($$('#shelf .card').length===42,'all ai');
  click('#shelf [data-id="extra-000000000000000000000002"]');await wait();ok($('#modal .visionLink'),'vision link');
  click('#modal .visionLink button');await wait();ok($('#modal').textContent.includes('Vision adapter'),'adapter review');
  click('#modal [data-act="inspectLocal"]');await wait();
  ok($('#modal .fileInspect')&&!$('#modal [data-act="security-review"]'),'restricted mode');
  click('#modal [data-act="security-type"]');await wait();
  ok($('#modal .fileInspect').innerText.includes('Header matches'),'header');
  state.mode=st.mode='online';
  await reviewDownload(['extra-000000000000000000000003'],null,true);
  click('#modal [data-act="security-review"]');await wait();
  ok($('#modal .scanReview').textContent.includes('quarantine'),'scan disclosure');
  click('#modal [data-act="security-back"]');await wait();
  ok(!sampleCalls.includes('runDefender'),'cancelled scan');
  click('#modal [data-act="security-review"]');await wait();
  click('#modal [data-act="security-run"]');await wait();
  ok(sampleCalls.filter(x=>x==='runDefender').length===1&&$('#modal .fileInspect').innerText.includes('Result unclear'),'ambiguous scan');
  ok($('#modal .fileInspect').scrollWidth<=$('#modal .fileInspect').clientWidth+1,'fit security');
  state.mode=st.mode='restricted';
  click('#modal .exit');
  await go('fav');ok($$('#shelf .card').length===1,'stars');
  await go('ai');fit('ai');
  ok($$('#workspace .hubBar button').length===7&&$('#workspace .pickLink')&&$$('#shelf .card').length===35,'hub');
  click('#workspace [data-id="compareAI"]');await wait();fit('compare');
  ok($$('.compareCard').length===3&&$('#compareVariants'),'compare tab');
  const changePick=(sel,value)=>{const b=$(sel);b.value=value;b.dispatchEvent(new Event('change'))};
  changePick('.comparePick',idAt(2));
  ok($('.compareCard').innerText.includes('Added by you')&&$('.compareCard strong').innerText===size(12e9),'compare durable addition');
  click('#includeVision');fit('vision');
  ok($('.compareCard strong').innerText===size(12.8e9),'vision included once');
  changePick('#comparePC','1');ok($('.compareCard strong').innerText===size(12.8e9),'memory profile');
  changePick('#compareVariants','0');
  ok($('.comparePick').value===variantSets[0][0]&&$('.modelBoard').textContent.includes('Original weights'),'variant preset');
  showInbox();click('#modal .exit');
  click('.modelBoard [data-act=matchModels]');await wait();
  // The previous close event must not clear the current picker.
  $('#modal').dispatchEvent(new Event('close'));fit('model check');
  ok($('#modal').open&&$('#modelFiles'),'picker still present after stale close');
  ok(!$('#modelFiles').disabled&&$('#startCheck').disabled,'local match requires selection');
  click('#modal .exit');await go('ai');
  ok($('#familyPicker').value==='','default family');
  $('#aiPurpose').value='Coding';$('#aiPurpose').dispatchEvent(new Event('change'));
  ok($('#shelf').textContent.includes('Coder')&&!$('#shelf').textContent.includes('Hermes'),'coding filter');
  ok(pcTable(computerList()).includes('Hermes'),'added memory');
  const search=t=>{$('#query').value=t;$('#query').dispatchEvent(new Event('input'))};
  search('Hermes');await wait();
  ok($('#finder').textContent.includes('outside the current view')&&$('#finder .findState.disk'),'hidden by filter');
  ok(findDuplicate(mock.discover.extras[0]).includes('already verified'),'checksum match');
  ok(!findDuplicate({...mock.discover.extras[0],files:[{digest:'a'.repeat(64),size:25}]}),'variant is distinct');
  search('LFM3');click('#finder [data-id="queue"]');
  ok($('#finder').innerText.includes('Queued'),'queued result');fit('queue search');
  search('SavedExample');ok($('#finder .findState.cached'),'saved listing');
  search('deepseek');await wait();
  ok($('#finder').innerText.includes('No matches')&&!sampleCalls.includes('lookup'),'local only');
  click('#finder [data-act="find-online"]');
  ok($('#modal').textContent.includes('Restricted')&&!$('#modal [data-act="find-review"]'),'restricted lookup');fit('offline picker');
  click('#modal .exit');
  state.mode=st.mode='online';click('#search [data-act="find-online"]');
  ok($('#findTerm').value==='deepseek','retained query');
  click('#modal [data-act="find-review"]');await wait();fit('lookup review');
  ok(!sampleCalls.includes('lookup')&&$('#modal').textContent.includes('deepseek'),'review only');
  click('#modal .exit');
  click('#finder [data-act="find-online"]');
  click('#modal [data-act="find-review"]');await wait();
  click('#modal [data-act="find-go"]');await wait();
  ok(sampleCalls.filter(k=>k==='lookup').length===1&&$('#finder').textContent.includes('Demo/DeepSeek'),'approved once');
  ok(!$('#finder img')&&$('#finder').textContent.includes('<img'),'escaped search results');fit('provider results');
  const listed=sampleCalls.filter(k=>k==='release').length;
  click('#finder [data-act="find-open"]');await wait();
  ok($('#modal [data-act="mf-load"]')&&$('#modal').textContent.includes('IP address')&&!$('#modal [data-act="approveTransfer"]')&&sampleCalls.filter(k=>k==='release').length===listed,'handoff for separate review');
  click('#modal .exit');
  click('#search [data-act="find-online"]');click('#modal [data-id="books"]');
  $('#findTerm').value='Demo';click('#modal [data-act="find-review"]');await wait();
  click('#modal [data-act="find-go"]');await wait();
  click('#finder [data-act="find-open"]');ok($('#modal').textContent.includes('Demo book'),'book detail');click('#modal .exit');
  state.mode=st.mode='restricted';
  search('Wikipedia');ok($('#finder .findState.disk'),'book search');fit('book search');
  search('KoboldCpp');ok($('#finder .findState.watch'),'isolated issue');
  search('');ok($('#finder').hidden&&$('#aiPurpose').value==='Coding','scope restored');
  await go('github');fit('github home');
  const previousGH=sampleCalls.length;
  const pasteProject=async t=>{$('#ghInput').value=t;click('#ghForm button');await wait()};
  await pasteProject('https://github.com.evil.example/NVIDIA/NOCA');
  ok(!$('#modal').open&&$('#ghTip').classList.contains('warning'),'lookalike domain blocked');
  const ghSample='https://github.com/NVIDIA/NOCA/blob/main/hosted_docs/docs/quickstart/index.mdx?language=wsl2&utm_source=ignored#windows-wsl2-setup';
  await pasteProject(ghSample);fit('github paste');
  ok($('#ghTarget').value==='wsl2'&&$('#modal .ghProject').innerText.includes('NVIDIA/NOCA')&&$('#ghReleases').innerText.includes('Linux')&&!$('#modal').innerText.includes('ignored'),'project and target');
  ok($('#ghMaterials').innerText.includes('Source snapshot')&&$('#ghMaterials').innerText.includes('Setup guide')&&!$('#modal [data-act=gh-choice]'),'companions separate');
  click('[data-act=gh-plan]');fit('plan editor');
  ok(!$('#ghCommit').value&&$('#ghReviewPlan').disabled&&!$$('.ghOption input:checked').length,'branch stays unpinned, no preselection');
  click('#ghDoc0');click('#ghZip');
  ok($('#ghReviewPlan').disabled,'require full ID');
  click('#ghUseLocal');click('#ghReviewPlan');await wait();fit('review pinned files');
  ok(!$('#ghReviewRequests'),'no online checks in restricted mode');
  ok($('.ghPlan').innerText.includes('Already in Vault')&&$('.ghPlan').innerText.includes('Size unknown')&&!$('.ghPlan a')&&!$('.ghPlan [data-act=gh-choice]'),'local evidence and inert endpoints');
  ok($('.ghPlan').innerText.includes('hosted_docs/docs/quickstart/index.mdx')&&!$('.ghPlan').innerText.includes('utm_source'),'keep path only');
  click('#ghEditPlan');ok($('#ghDoc0').checked&&$('#ghZip').checked,'retain selection');
  click('[data-act=gh-back]');await wait();
  ok(!$('#ghSavedPlans .ghAsset'),'cancel leaves plans empty');
  click('[data-act=gh-guide]');await wait();fit('read saved guide');
  ok($('.ghText').textContent.includes('<img')&&!$('.ghText img'),'guide always text');
  click('[data-act=gh-back]');await wait();
  $('#ghTarget').value='windows';$('#ghTarget').dispatchEvent(new Event('change'));
  ok($('#ghReleases .ghOther')&&!$('#ghReleases .ghOther').open,'other systems folded');
  click('#modal .exit');
  await pasteProject('https://github.com/DemoProject/Example/commit/'+'b'.repeat(40));
  click('[data-act=gh-plan]');ok($('#ghCommit').readOnly&&$('#ghCommit').value==='b'.repeat(40),'paste locks commit');
  click('#ghDoc0');click('#ghZip');$('.ghCustom').open=true;
  $('#ghDocPaths').value='docs/setup.md';$('#ghDocPaths').dispatchEvent(new Event('input',{bubbles:true}));
  click('#ghReviewPlan');await wait();fit('review multiple files');
  ok($$('.ghPlanFile').length===3&&$('.ghPlan').innerText.includes('docs/setup.md')&&$('.ghPlan').innerText.includes('Git LFS'),'requirements and custom guides');
  click('#ghSavePlan');await wait();fit('saved plans');
  ok(!$('#modal').open&&$('#ghSavedPlans .ghAsset'),'saved locally');
  click('[data-act=gh-reopen-plan]');fit('open saved plan');
  ok($('#ghCommit').value==='b'.repeat(40)&&$('#ghDocPaths').value==='docs/setup.md','saved pin and path');
  click('#ghReviewPlan');await wait();ok(!$('#ghSavePlan'),'no duplicate');
  click('#ghEditPlan');click('#ghForget');await wait();ok(!$('#ghSavedPlans .ghAsset'),'clear selection only');
  await pasteProject('https://github.com/NVIDIA/NOCA/releases/tag/v99');
  ok(!$('#ghReleases .ghAsset')&&!$('#modal [data-act=gh-choice]'),'never silently switch release');
  click('#modal .exit');
  await pasteProject('DemoProject/Example');
  ok(!$('#modal [data-act=inspectSource]')&&$('#modal [data-act=network]'),'restricted review');
  click('#modal .exit');
  state.mode=st.mode='online';
  await pasteProject('https://github.com/DemoProject/Example/releases/tag/v2?utm_source=ignored');
  ok($('#ghTag').value==='v2'&&!$('#ghTagForm').hidden&&!$('#modal [data-act=gh-latest]'),'paste picks exact only');
  click('#ghStable');
  click('#modal [data-act=gh-latest]');$('#modal .techDetails').open=true;fit('metadata approval');
  ok($('#modal').innerText.includes('releases/latest')&&!$('#modal').innerText.includes('ignored')&&$('#modal [data-act=approveListing]')&&!pendingListing.project.tag,'latest requires approval');
  click('#modal .exit');
  await pasteProject('DemoProject/Example');
  click('#ghSpecific');
  const typeTag=t=>{$('#ghTag').value=t;$('#ghTag').dispatchEvent(new Event('input'))};
  typeTag('../test');ok(!$('#modal [data-act=gh-tag]')&&!$('#modal [data-act=gh-latest]'),'invalid tag blocked');
  typeTag('release/v2+cpu');click('#modal [data-act=gh-tag]');$('#modal .techDetails').open=true;fit('tag metadata review');
  ok($('#modal').innerText.includes('releases/tags/release%2Fv2%2Bcpu')&&!$('#modal').innerText.includes('releases/latest')&&pendingListing.project.tag==='release/v2+cpu','only requested tag');
  ok(sampleCalls.slice(previousGH).every(v=>v==='githubLocal'),'paste offline only');
  click('#modal [data-act=approveListing]');await wait();fit('saved exact review');
  ok($('#ghReleases').innerText.includes('tool-win-x64.zip')&&$('#modal [data-act=gh-choice]'),'approved release selectable');
  click('[data-act=gh-plan]');
  ok($('#ghPlanTag').value==='release/v2+cpu','tag follows into file plan');
  $('#ghCommit').value='b'.repeat(40);click('#ghDoc0');click('#ghZip');
  click('#ghReviewPlan');await wait();
  click('#ghReviewRequests');await wait();fit('review metadata destinations');
  ok($('#ghCheckNow')&&$('.ghPlan').innerText.includes('release%2Fv2%2Bcpu')&&!$('.ghPlan a')&&!sampleCalls.includes('checkGithubPlan'),'inert metadata preview');
  click('#ghGoBack');ok(!sampleCalls.includes('checkGithubPlan'),'cancel metadata');
  click('#ghReviewRequests');await wait();click('#ghCheckNow');await wait();fit('metadata results');
  ok(!$('.ghPlan').innerText.includes('Â·'),'UTF-8 plan labels');
  ok($('#ghPlanEvidence')&&$('#ghAssetPick').value===''&&$('.ghPlan').innerText.includes('Submodules')&&$('.ghPlan').innerText.includes('regular file'),'check exact plan');
  const budget=$('#ghCombinedBudget').innerText;
  $('#ghAssetPick').value='0';$('#ghAssetPick').onchange();fit('joint selection');
  ok($('#ghCombinedBudget').innerText!==budget&&$('#ghAssetSummary').innerText.includes('5'.repeat(64))&&!sampleCalls.includes('addRelease'),'selection and checksum');
  click('#ghReleaseOnly');fit('separate release only');
  ok($('#modal [data-act=confirmQueueRelease]')&&!$('#modal').innerText.includes('README.md')&&!sampleCalls.includes('addRelease'),'no project file in release queue');
  click('#modal .exit');
  await pasteProject('https://github.com/DemoProject/Example/releases/tag/release%2Fv2%2Bcpu');
  click('#ghStable');ok(!$('#modal [data-act=gh-choice]'),'tag not offered for latest');
  $('#ghRecent').value='release/v2+cpu';$('#ghRecent').dispatchEvent(new Event('change'));
  click('#modal [data-act=gh-choice]');fit('exact tag addition');
  ok($('#modal').innerText.includes('5'.repeat(64))&&!sampleCalls.includes('addRelease'),'show digest first');
  click('#modal [data-act=confirmQueueRelease]');await wait();
  ok(!$('#modal').open&&page==='down'&&sampleCalls.filter(x=>x==='release').length===1&&sampleCalls.filter(x=>x==='addRelease').length===1,'one approved tag addition');
  state.mode=st.mode='restricted';await go('github');
  await pasteProject('DemoProject/Example');
  $('#ghRecent').value='release/v2+cpu';$('#ghRecent').dispatchEvent(new Event('change'));
  ok(!$('#modal [data-act=gh-choice]')&&$('#ghReleases').innerText.includes('tool-win-x64.zip'),'offline records survive re-open');
  click('#modal .exit');
  $('#ghFilter').value='noca';$('#ghFilter').dispatchEvent(new Event('input'));
  ok($$('.ghRow').length===1,'project name filter');
  $('#ghFilter').value='';$('#ghFilter').dispatchEvent(new Event('input'));
  search('NOCA');await wait();
  ok(page==='github'&&$('#findCategory').value==='github'&&$('#finder').textContent.includes('NVIDIA/NOCA'),'github stays in place');
  search('https://github.com/NVIDIA/NOCA/blob/main/README.md?utm_source=test');
  click('#finder [data-act="gh-paste"]');await wait();ok($('.ghOrigin').innerText.includes('README.md'),'global link preview');click('#modal .exit');
  click('#finder [data-act="find-online"]');ok($('#findTerm').value==='NVIDIA/NOCA'&&$('#modal [data-id="github"]').getAttribute('aria-pressed')==='true','strip tracking and path');
  click('#modal .exit');search('');await go('ai');
  click('#workspace [data-id="weights"]');ok($$('#shelf .card').length===7,'original weights');
  document.dispatchEvent(new KeyboardEvent('keydown',{key:'k',ctrlKey:true}));
  $('#query').value='NOCA';$('#query').dispatchEvent(new Event('input'));
  ok($$('#shelf .card').length===1,'global search');
  await go('dashboard');fit('dashboard');
  ok($('.vaultRing').textContent.includes('34.3%')&&$('.dashHero').textContent.includes('2.63 TB'),'drive');
  ok($('.dashSpace').textContent.includes('328 verified files')&&$('.dashSpace').textContent.includes('1 partial file')&&!$('.dashSpace').textContent.includes('unfinished'),'saved files across both sources');
  click('[data-act="downloadTab"][data-id="attention"]');await wait();
  ok($$('.dlItem').length===1&&$('.dlItem').dataset.dlId==='kobold','attention link');
  click('.dlTab.queue');ok($$('.dlItem').length===1,'pending');
  fit('queue');
  click('#extraQueue [data-act="dl-compare"]');await wait();fit('source comparison');
  ok($('#sourceChoice1')&&$('#compareFacts').innerText.includes('GitHub')&&$('#compareFacts').innerText.includes('Hugging Face'),'compare additions');
  click('#modal .exit');
  mock.discover.issues['extra-000000000000000000000004']={reason:'timeout',seq:20,retries:5,state:'stopped'};
  await loadDownloads();click('#notifications');
  ok($('#notifications span').innerText==='1','unread timeout only');
  const failed=$$('.inboxRow').find(r=>r.innerText.includes('5 retries'));ok(failed,'timeout explanation');failed.click();await wait();
  ok(deck.tab==='attention'&&$('#extraQueue .dlReason').textContent.includes('timed out'),'jump to issue');
  click('#notifications');
  const snoozeButton=$('.alertQuick button');snoozeButton.focus();
  ok($('.inboxList').innerText.includes('5 retries'),'current issue shown');
  mock.discover.checks['extra-000000000000000000000004'].status='verified';await loadDownloads();
  ok(!$('.inboxList').innerText.includes('5 retries')&&snoozeButton===document.activeElement,'open bell updates in place');
  click('#modal .exit');
  ok(!inboxEntries().some(r=>r.id==='extra-000000000000000000000004'),'resolved alert gone despite history');
  mock.discover.checks['extra-000000000000000000000004'].status='queued';delete mock.discover.issues['extra-000000000000000000000004'];await loadDownloads();
  await reviewBatch(['extra-000000000000000000000004']);fit('batch location');
  ok($('.locSummary').innerText.includes(st.root),'archive destination');
  click('[data-act="loc-assign"]');$('#locChoice').value='models';click('[data-act="loc-choose"]');await wait();
  ok($('#modal').innerText.includes('H:\\Local models'),'new destination preview');
  click('[data-act="loc-save"]');await wait();
  ok($('.locSummary').innerText.includes('H:\\Local models')&&pendingDownload.token==='review-models','approval refreshed');
  click('#modal .exit');
  await go('storage');fit('storage');
  {
   const box=()=>$('#savedTopics'),words=()=>box().innerText,saved=[...items.filter(x=>ready(x.id)),...shelfData.cards];
   ok(saved.length>1&&shelfData.cards.length,'sample has catalog and added items');
   ok(!$('#futureSize')&&!$('#panel').innerText.includes('Original collection'),'no personal collection');
   ok(box().querySelectorAll('.groupRow').length===savedTopicRows(saved).length&&words().includes(saved.length+' items')&&words().includes('you added'),'saved topics '+words());
   ok(!/\/ [\d.]+ [KMGT]B/.test(words()),'no "of so much" for things nobody asked for');
   const kept=state,shelf={...shelfData};
   const nobody={...state,stats:Object.fromEntries(items.map(x=>[x.id,{state:'missing',n:0,done:0}])),summary:{...state.summary,library:{bytes:0,verified:0,unchecked:0,partial:0,conflicts:0,offline:0,missing:0}}};
   state=nobody;Object.assign(shelfData,{cards:[],entries:[],loaded:true,error:false});box().outerHTML=savedTopics();fit('nothing saved');
   ok(words().includes('Nothing saved yet')&&!box().querySelector('.groupRow')&&box().querySelector('[data-act="page"][data-id="store"]'),'new user '+words());
   shelfData.loaded=false;box().outerHTML=savedTopics();ok(words().includes('Reading')&&!words().includes('Nothing saved'),'still reading');
   state={...nobody,summary:{...nobody.summary,library:{...nobody.summary.library,offline:3}}};shelfData.loaded=true;box().outerHTML=savedTopics();
   ok(words().includes('isn’t connected')&&!words().includes('Nothing saved'),'unplugged drive');
   state=kept;Object.assign(shelfData,shelf);box().outerHTML=savedTopics();
  }
  ok($$('#locations > .locEntry').length===3&&$('.locEntry .locOffline'),'offline drive');
  click('[data-act="loc-link"]');fit('reconnect');ok($('#locPath').value==='Travel drive','reconnect path');click('#modal .exit');
  click('[data-act="loc-add"]');fit('new folder');
  $('#locPath').value='H:\\Samples\\Local';click('[data-act="loc-preview"]');await wait();
  ok($('.locPath').innerText.includes('H:\\Samples\\Local'),'pasted folder');click('#modal .exit');
  ok(sampleCalls.filter(a=>a==='saveLocation').length===1,'cancel leaves folder unchanged');
  click('[data-act="loc-default"][data-id="GitHub"]');$('#locChoice').value='models';click('[data-act="loc-choose"]');await wait();
  click('[data-act="loc-save"]');await wait();
  ok($$('.locDefault')[1].innerText.includes('H:\\Local models'),'GitHub default');fit('storage update');
  click('[data-act="loc-browse"]');fit('copy picker');
  $('#copyQuery').value='Hermes';$('#copyQuery').dispatchEvent(new Event('input'));
  ok($$('#copyResults button').length===1,'copy filter');click('#copyResults button');
  ok($('#copyTarget').value==='models'&&$('#copyFresh'),'only other location and resume');
  click('[data-act="loc-check-copy"]');await wait();fit('resume');
  ok($('.copySize').textContent.includes('21.56 GB')&&$('.copyRoute').innerText.includes(st.root),'resume credit and source');
  click('.copyParts summary');fit('paths');click('#modal .exit');
  click('[data-act="loc-continue"]');$('#copyFresh').checked=true;enoughSpace=false;
  click('[data-act="loc-check-copy"]');await wait();
  ok(!$('#modal [data-act="loc-save"]')&&$('#modal').innerText.includes('More space needed'),'low space');click('#modal .exit');
  enoughSpace=true;
  click('[data-act="loc-continue"][data-id="extra-000000000000000000000001,models"]');click('[data-act="loc-check-copy"]');await wait();
  ok($('#modal').innerText.includes('Verify & switch')&&copiesStarted===0,'recheck approval');
  click('#modal [data-act="loc-save"]');await wait();
  ok(!$('#modal').open&&copiesStarted===1,'approved once');
  const before=state.job;
  state.job={local_copy:true,copy_id:'demo',active:true,verify:true,checked:255,limit:400,index:1,count:2,phase:'Verifying copy',ids:['extra-000000000000000000000000']};
  drawActivity();ok($('#transfer [data-act="pause"]')&&$('#transfer').innerText.includes('Copy & switch'),'pause');
  state.job={...state.job,active:false,message:'Copy paused. Review saved bytes in Storage.'};
  drawActivity();showInbox();ok($('#modal').innerText.includes('Local copy paused'),'copy notification');
  state.job=before;click('#modal .exit');drawActivity();
  await go('health');ok($$('.evidenceLine').length===5,'security');click('.securityView summary');fit('security');
  const row=archiveReport.files.findIndex((f,i,arr)=>i>0&&arr[i-1].id===f.id);
  archiveReport.files[row].state='verified';inventory();
  click('#inventory [data-act="inspectOriginal"]');await wait();
  ok($('#modal details[open] summary').textContent.includes(archiveReport.files[row].path.split('/').pop()),'correct original file');
  click('#modal .exit');
  seedBackup();await go('backup');fit('backup');
  ok(backupSpec().additions.length===4&&backupSpec().indices.length===324,'whole library');
  click('.backupDetails summary');fit('exclusions');
  ok($('.backupDetails').innerText.includes('KoboldCpp'),'partial shown');
  const sendJSON=downloadJSON;
  const exports=[];
  downloadJSON=(name,value)=>exports.push([name,JSON.parse(JSON.stringify(value))]);
  click('#backupExport');await wait();
  const exported=exports[0][1];
  ok(exported.additions.length===4&&exported.files.length===324,'whole file list');
  const match=restoreReference(exported,backupData.additions[0].id);
  ok(match.files[0].url===backupData.additions[0].files[0].url&&match.files[0].digest===backupData.additions[0].files[0].digest,'separate reference roundtrip');
  const preset=k=>{$('#backupPreset').value=k;$('#backupPreset').onchange({target:$('#backupPreset')})};
  preset('added');ok(!backupSpec().indices.length&&backupSpec().additions.length===4,'additions only');
  $('#backupDrive').value='H';$('#backupDrive').onchange({target:$('#backupDrive')});
  ok($('#backupReview').disabled,'addition source drive blocked');
  $('#backupDrive').value='V';$('#backupDrive').onchange({target:$('#backupDrive')});
  click('#reuseChecks');ok(backupSpec().incremental,'incremental');
  click('#backupReview');await wait();fit('review backup');
  ok($('#modal').innerText.includes('Use last check')&&$('#modal').innerText.includes('Resume'),'incremental states');
  ok(!$('#copyNow')||$('#copyNow').disabled,'confirmation');click('#modal .exit');
  preset('original');ok(backupSpec().indices.length===324&&!backupSpec().additions.length,'original only');
  click('[data-act="pickNone"]');click('.copyCheck');
  ok(backupSpec().additions.length===1,'select a single addition');
  const putJSON=async (id,value)=>{
    document.title='Reading '+id;
    const file=new File([JSON.stringify(value)],'list.json',{type:'application/json'});
    const dt=new DataTransfer();dt.items.add(file);const input=$(id);input.files=dt.files;await input.onchange()
  };
  click('#portableExport');fit('portable export');
  ok($('#portableSave').disabled&&$('.portableRow')&&!$('#portableFields [value="pick"]'),'no queue in portable settings '+$('#portableAlert').textContent);
  click('#portableFields [value="view"]');ok(!$('#portableSave').disabled,'category selected');click('#portableSave');await wait();
  ok(exports.length===2&&Object.keys(portableSettings(exports[1][1]).parsed).join(',')==='view','only selected layout exported');
  downloadJSON=sendJSON;
  click('#portableImport');const prefs={format:'offline-vault/portable-1',catalog:catalog.fingerprint,settings:{saved:['books'],view:'list'}};
  await putJSON('#portableInput',{...prefs,settings:{mode:'online'}});ok($('#portableSave').disabled&&$('#portableAlert').textContent,'unsafe import');
  await putJSON('#portableInput',prefs);fit('portable import');
  ok($('#portableSave').disabled&&!sampleCalls.includes('mergePortable'),'review before portable import');
  click('#portableFields [value="saved"]');click('#portableSave');await wait();
  ok(sampleCalls.filter(x=>x==='mergePortable').length===1&&favorites.has('books'),'portable favorites');
  click('#workspace [data-id="restore"]');await wait();fit('restore');
  ok($('#findSets').disabled&&!sampleCalls.includes('restoreSets'),'no automatic backup scan');
  const selectDrive=async letter=>{$('#restoreDrive').value=letter;$('#restoreDrive').onchange();click('#findSets');await wait()};
  await selectDrive('H');ok($('#restoreSets').innerText.includes('No usable backup'),'no backup here');
  await selectDrive('V');ok($('#compareSet')&&!sampleCalls.includes('restorePreview'),'compare on request');
  click('#compareSet');await wait();fit('restore report');
  ok($$('.restoreEntry').length===4&&$('#restoreOutput').innerText.includes('New to this PC'),'restore groups');
  click('.restoreMetrics [data-view="attention"]');ok($$('.restoreEntry').length===2,'needs review');
  click('.restoreEntry summary');fit('restore details');ok($$('.restoreEntry[open] .restoreFile').length===2,'all parts');
  $('#restoreQuery').value='NOCA';$('#restoreQuery').oninput();ok($$('.restoreEntry').length===1,'restore search');
  click('.restoreEntry summary');click('.restoreRelink');await wait();fit('new addition');
  ok(!$('#restoreTarget').value&&$('#checkRestoreLink').disabled&&$('#restoreTarget').options.length===3,'explicit target');
  const reference={catalog:catalog.fingerprint,files:[],reader:true,additions:[{id:restoreSample.groups[2].additionId,files:[{path:'test.tar.gz'}]}]};
  await putJSON('#referenceFile',{...reference,reader:'Reader-123'});
  ok($('#checkRestoreLink').disabled&&$('#linkMessage').textContent.includes('separately'),'internal manifest refused');
  await putJSON('#referenceFile',reference);click('#referenceSource');
  $('#restoreTarget').value='models';$('#restoreTarget').onchange();click('#checkRestoreLink');await wait();fit('new source review');
  ok($('#restoreNowFromSet').disabled&&$('.restoreEvidence').innerText.includes('Separate file list matched')&&!sampleCalls.includes('applyRestore'),'new review only');click('#modal .exit');
  const alt=structuredClone(restoreSample);alt.groups[2].state='disconnected';
  restoreReport($('#restoreOutput'),alt,{drive:'V',serial:100,id:alt.id});
  click('.restoreRelink');await wait();ok(!$('#referenceFile')&&$('#checkRestoreLink').disabled,'disconnected needs new location');
  $('#restoreTarget').value='models';$('#restoreTarget').onchange();click('#checkRestoreLink');await wait();fit('use existing');
  ok($('#restoreNowFromSet').textContent.includes('Verify & use')&&$('.restoreEvidence').innerText.includes('Previous folder'),'relink only');click('#modal .exit');
  click('#compareSet');await wait();
  click('[data-act="restore-again"]');await wait();ok($$('.restoreEntry').length===4,'compare again');
  ok($$('.restoreSelect').length===1&&$('#restoreReview').disabled,'only missing eligible');
  click('.restoreSelect');ok(!$('#restoreReview').disabled,'selection starts empty');
  click('#restoreReview');await wait();fit('restore consent');
  ok($('#restoreNowFromSet').disabled&&$('#modal').innerText.includes('Resume from')&&!sampleCalls.includes('applyRestore'),'consent first');
  click('#modal .exit');ok(!sampleCalls.includes('applyRestore'),'cancelled');
  click('#restoreReview');await wait();click('#restoreConsent');click('#restoreNowFromSet');await wait();
  ok(sampleCalls.filter(x=>x==='applyRestore').length===1,'one simulated restore after approval');
  const idleJob=state.job;
  state.job={active:true,restore_set:true,recovery:true,verify:true,index:1,count:2,checked:10,limit:100,ids:[],phase:'Checking restored file'};
  drawActivity();ok($('#transfer [data-act="pause"]')&&$('#transfer').innerText.includes('Restoring files'),'pause visible');
  state.job=idleJob;drawActivity();
  const previousPreview=state.preview;state.preview=true;restoreReport($('#restoreOutput'),restoreSample,{drive:'V',serial:100,id:restoreSample.id});
  ok(!$('#restoreReview')&&!$('.restoreSelect')&&!$('.restoreRelink'),'preview avoids writes');state.preview=previousPreview;
  const largeView={...restoreSample,groups:Array.from({length:345},(_,i)=>({...restoreSample.groups[0],name:'Item '+i}))};
  restoreReport($('#restoreOutput'),largeView);
  ok($$('.restoreEntry').length===50,'bounded restore list');click('.restoreMoreRows');ok($$('.restoreEntry').length===100,'load more');
  $('#restoreQuery').value='Item 344';$('#restoreQuery').oninput();ok($$('.restoreEntry').length===1,'find beyond first page');
  $('#restoreDrive').value='';$('#restoreDrive').onchange();ok(!$('.restoreEntry')&&!$('#compareSet'),'discard on change');
  document.body.classList.add('light');await go('home');fit('light');
  ok(sampleCalls.every(a=>['release','addRelease','githubLocal','reviewGithubPlan','checkGithubPlan','alerts','save','fileEvidence','driveInfo','checkHeader','reviewDefender','runDefender','reviewLookup','lookup','locations','reviewLocation','saveLocation','reviewDownload','backupInfo','backupReview','restoreDrives','restoreSets','restorePreview','planRestore','applyRestore','mergePortable'].includes(a)),'unexpected command '+sampleCalls.join(','));
  await refresh(false);ok($('#offline').hidden,'fixture progress');
  document.title='Library checks passed'
 }catch(e){document.title='Failed '+e.message+' '+String(e.stack).split('\n').slice(1,3).map(s=>s.split('/').pop()).join(' ')+' '+$('#modal').innerText.slice(0,45)}
});
"""
with tempfile.TemporaryDirectory(prefix='vault-workspace-',ignore_cleanup_errors=True) as tmp:
    temp=Path(tmp)
    content=fixture(temp)
    def browser(width,action,save=None,scale=1,reduced=False):
        body=content.replace('<!--action-->','<script>'+action+'</script>')
        frame=temp/'sample.html'
        frame.write_text('<!doctype html><title>pending</title><style>body{margin:0;background:#101115}iframe{border:0;display:block}</style>'
          +f'<iframe width="{width}" height="920" srcdoc="{escape(body,quote=True)}"></iframe>'
          +'<script>setTimeout(()=>{const page=document.querySelector("iframe").contentWindow;'
          +'document.title=page.document.title+page.wrongText()},11500)</script>',encoding='utf8')
        option='--dump-dom' if save is None else '--screenshot='+str(save)
        args=[chrome,'--headless=new','--user-data-dir='+str(temp/'profile'),'--disable-background-networking',
            '--disable-extensions','--disable-sync','--disable-component-update','--disable-default-apps',
            '--no-first-run','--no-default-browser-check','--no-proxy-server','--host-resolver-rules=MAP * ~NOTFOUND',
            '--disable-gpu','--force-device-scale-factor='+str(scale),'--window-size='+str(width)+',920','--virtual-time-budget=12000',option,frame.as_uri()]
        if reduced:args.insert(1,'--force-prefers-reduced-motion')
        result=subprocess.run(args,timeout=40,stdout=subprocess.PIPE,stderr=subprocess.PIPE,creationflags=subprocess.CREATE_NO_WINDOW,check=True)
        if save is None:
            title=result.stdout.split(b'<title>',1)[-1].split(b'</title>')[0][:30000]
            assert title==b'Library checks passed',(width,title,result.stderr[-90:])
            print(width,title.decode(),flush=True)
    if '--models' in sys.argv:
        action=(p/'tests/models-ui.js').read_text(encoding='utf8')
        for width in [] if '--models-preview' in sys.argv else [1380,820,390,320]:
            browser(width,"const captureStep='';"+action)
        if '--models-preview' in sys.argv:
            for step in ['find','choose','review','checks','helper']:
                for width in [1360,390]:
                    browser(width,f"const captureStep='{step}';"+action,p/'local'/f'Find-model-{step}-{width}.png')
        sys.exit(0)
    if '--newer' in sys.argv:
        action=(p/'tests/newer-ui.js').read_text(encoding='utf8')
        for width in [] if '--newer-preview' in sys.argv else [1380,820,390,320]:
            browser(width,"const captureStep='';"+action)
        if '--newer-preview' in sys.argv:
            for step in ['start','question','running','result','light','review','store','details','current']:
                for width in [1360,390]:
                    browser(width,f"const captureStep='{step}';"+action,p/'local'/f'Newer-{step}-{width}.png')
        sys.exit(0)
    if '--aisles' in sys.argv:
        action=(p/'tests/aisles-ui.js').read_text(encoding='utf8')
        for width in [] if '--aisles-preview' in sys.argv else [1380,1024,820,390,320]:
            browser(width,"const captureStep='';"+action)
        if '--aisles-preview' in sys.argv:
            jobs=[(step,width) for step in ['suggested','models','family','elsewhere','books','software'] for width in [1380,390]]
            for step,width in jobs:
                browser(width,f"const captureStep='{step}';"+action,p/'local'/f'Aisles-{step}-{width}.png')
        sys.exit(0)
    if '--queue' in sys.argv:
        action=(p/'tests/queue-ui.js').read_text(encoding='utf8')
        for width in [1336,820,390,320]:
            browser(width,'const captureQueue=false;'+action)
        if '--queue-preview' in sys.argv:
            for name,step in [('list','true'),('cancel',"'question'"),('finished',"'finished'")]:
                for width in (1336,390):
                    browser(width,f'const captureQueue={step};'+action,p/'local'/f'Queue-{name}-{width}.png')
        sys.exit(0)
    if '--personal' in sys.argv:
        action=(p/'tests/personal-ui.js').read_text(encoding='utf8')
        for width in [1336,820,390,320]:
            browser(width,'const captureView=null;'+action)
        if '--personal-preview' in sys.argv:
            for page in ('home','health','dashboard'):
                browser(1336,'const captureView="'+page+'";'+action,p/'local'/f'Personal-{page}-04618.png')
        sys.exit(0)
    for width in [1380,820,390]:
        browser(width,tests.replace('WIDTH',str(width)))

    if '--session' in sys.argv:
        normal=content
        setup=r"""
window.addEventListener('load',async()=>{
 const ok=(value,note)=>{if(!value)throw Error(note)};
 const tick=()=>new Promise(r=>setTimeout(r,60));
 const click=q=>{ok($(q),q);$(q).click()};
 const fit=()=>{for(const el of [document.documentElement,$('#sessionStrip'),$('#sessionStop')])
   ok(el.scrollWidth<=el.clientWidth+1,'session overflow '+el.id)};
 try{
   await tick();
   const strip=$('#sessionStrip'),dlg=$('#sessionStop');
   ok(strip?.innerText.includes('leaves Vault running')&&strip.innerText.includes(MODE),'browser notice');
   click('#sessionStrip button');fit();
   ok(dlg.open&&document.activeElement===$('#sessionKeep'),'default keep running');
   ok(dlg.innerText.includes('browser profile')&&dlg.innerText.includes('every tab'),'impact');
   if(state.temporary)ok(dlg.innerText.includes('discarded'),'temporary');
   click('#sessionKeep');ok(!dlg.open&&quitCount===0,'cancel');
   document.body.classList.add('light');
   click('#helpBtn');click('[data-act="quit"]');fit();
   ok(dlg.open,'guide confirmation');
   state.job.active=true;click('#sessionConfirm');
   ok(quitCount===0&&$('#sessionNote').innerText.includes('Pause'),'active work');state.job.active=false;
   pendingSettings++;click('#sessionConfirm');
   ok(quitCount===0&&$('#sessionConfirm').innerText==='Stop anyway','in flight');
   pendingSettings--;click('#sessionKeep');click('[data-act="quit"]');
   failedSettings.add('saved');click('#sessionConfirm');
   ok(quitCount===0&&$('#sessionNote').innerText.includes('could not'),'unsaved');
   failedSettings.clear();click('#sessionKeep');click('[data-act="quit"]');
   click('#sessionConfirm');await tick();
   ok(quitCount===1&&dlg.open&&!$('#sessionKeep').disabled&&$('#sessionNote').innerText.includes('Pause first'),'service refusal');
   if(state.temporary){
      incoming='b'.repeat(32);
      try{await data('/api/status')}catch{}
      ok(browserSession.ended&&$('#sessionEnd').innerText.includes('changed'),'stale tab')
   }else if(state.preview){
      ok(channelStub.name==='offnet-vault-'+incoming,'session channel');
      channelStub.onmessage({data:'other'});ok(!browserSession.ended,'ignore unknown');
      channelStub.onmessage({data:'stopped'});
      ok(browserSession.ended&&quitCount===1&&channelStub.closed,'stop from another tab')
   }else{
      click('#sessionConfirm');click('#sessionConfirm');await tick();
      ok(browserSession.ended&&quitCount===2&&$('#sessionEnd').innerText.includes('Stop requested'),'one stop');
      ok(channelStub.closed&&channelStub.message==='stopped','stop notice')
   }
   ok(!$('main').getClientRects().length&&!dlg.open,'view hidden');
   const before=requestCount;
   try{await data('/api/catalog')}catch{}
   ok(before===requestCount,'polling ended');
   document.title='Library checks passed'
 }catch(e){document.title='Failed '+e.message+' '+String(e.stack).split('\n')[1]?.slice(-60)}
});"""
        for width,label in [(1380,'Browser session'),(820,'Browser preview'),(390,'Temporary reader'),(320,'Browser session')]:
            pre=r"""
cat.desktop=false;
st.preview=PREVIEW;
st.temporary=TEMP;
if(st.preview)st.mode='offline';
let channelStub,quitCount=0,requestCount=0,incoming='a'.repeat(32);
window.BroadcastChannel=class{
 constructor(name){channelStub=this;this.name=name}
 postMessage(data){this.message=data}
 close(){this.closed=true}
};
window.fetch=async (endpoint,params)=>{
 requestCount++;
 const body=params?.body&&JSON.parse(params.body);
 if(body?.action==='quit'){
    if(params.headers['X-Vault-Session']!=='a'.repeat(32)||params.headers['X-Vault']!=='sample')throw Error('wrong headers');
    quitCount++;
    return {headers:new Headers({'X-Vault-Session':incoming}),ok:quitCount>1,json:async()=>quitCount>1?{ok:true}:{error:'Pause first'}}
 }
 const response=await sampleFetch(endpoint,params);
 response.headers=new Headers({'X-Vault-Session':incoming});
 return response
};
const sampleFetch=async"""
            content=normal.replace('window.fetch=async',pre.replace('PREVIEW',json.dumps(label!='Browser session')).replace('TEMP',json.dumps(label=='Temporary reader')))
            browser(width,setup.replace('MODE',json.dumps(label)))
            if '--session-preview' in sys.argv and width in (1380,390):
                browser(width,'',p/'local'/f'Browser-session-{width}.png')
                browser(width,"window.addEventListener('load',()=>setTimeout(()=>document.querySelector('#sessionStrip button').click(),120))",p/'local'/f'Browser-stop-{width}.png')
        content=normal
    if '--privacy' in sys.argv:
        setup=r"""
window.addEventListener('load',async()=>{
 const ok=(v,s)=>{if(!v)throw Error(s)};
 const click=q=>{ok($(q),q);$(q).click()};
 const open=()=>{
    click('[data-act="privacyGuide"]');
    ok(document.activeElement===$('.privacyGuide h2'),'focus');
    ok(!$('.privacyGuide a')&&!$('.privacyGuide input')&&!$('.privacyGuide').innerText.includes(st.root),'private details')
 };
 const fit=()=>{for(const el of [document.documentElement,$('#modal'),$('.privacyGuide')])
    ok(el.scrollWidth<=el.clientWidth+1,'wide '+el.className)};
 try{
   await new Promise(r=>setTimeout(r,60));click('#helpBtn');open();fit();
   ok($('.communityInfo').innerText.includes('Restricted'),'mode');
   click('.privacyGuide summary');
"""
        checks=r"""
   for(const summary of $$('.privacyGuide details:not([open]) summary'))summary.click();
   fit();ok($$('.privacyGuide details[open]').length===9,'all sections');
   for(const value of ['settings','paths','server','bookmarks','plain text','encrypt','WebView2 InPrivate','settings database','Older browser data','Forget last Vault location','Shift','Clear history','Start here','one-use Windows pipe','temporary runtime files','window key'])
       ok($('.privacyGuide').innerText.includes(value),value);
   click('.privacyGuide [data-act="recentHub"]');ok($('#modal [data-act="recentPause"]'),'recent shortcut');
   click('#helpBtn');open();
   click('.privacyGuide [data-act="store-start"]');ok($('#storeRemember'),'start shortcut');
   click('#helpBtn');open();
   for(const mode of ['online','offline']){
      click('.privacyGuide [data-act="help"]');
      state.mode=mode;document.body.classList.add('light');open();fit();
      for(const summary of $$('.privacyGuide summary'))summary.click();
      fit();
      ok($('.privacyGuide b').innerText.toLowerCase().startsWith(mode),'mode '+mode)
   }
   click('.privacyGuide [data-act="help"]');state.mode='online';state.temporary=true;open();
   click('.privacyGuide summary');ok($('.privacyGuide b').innerText.startsWith('Offline')&&$('.privacyGuide').innerText.includes('temporary profile'),'temporary');
   ok(!$('.privacyGuide details button'),'temporary shortcuts');
   click('.privacyGuide [data-act="close"]');
   ok(!$('#modal').open&&!sampleCalls.length,'commands '+sampleCalls);
   let file;
   URL.createObjectURL=b=>{file=b;return 'blob:null/mock'};
   HTMLAnchorElement.prototype.click=function(){};
   catalog.key='sample-session-key';state.temporary=false;catalog.settingsFile='private-profile-file';
   prefExport();
   const data=await file.text(),record=JSON.parse(data);
   ok(Object.keys(record).sort().join()==='articles,catalog,format,lastQueue,light,pick,saved,view','export fields');
   ok(!data.includes(catalog.key)&&!data.includes(catalog.settingsFile)&&!data.includes('OfflineVault')&&!sampleCalls.length,'unexpected details')
"""
        end=r"""
   document.title='Library checks passed'
 }catch(e){document.title='Failed '+e.message+' '+String(e.stack).split('\n')[1]?.slice(-65)}
});"""
        for width in [1380,820,390,320]:
            if width in [1380,390]:
                browser(width,setup+end,p/'local'/f'Privacy-{width}.png')
            browser(width,setup+checks+end)
    if '--community' in sys.argv:
        setup=r"""
window.addEventListener('load',async()=>{
 const ok=(v,s)=>{if(!v)throw Error(s)};
 const click=q=>{ok($(q),'missing '+q);$(q).click()};
 const act=k=>click('[data-community="'+k+'"]');
 const open=q=>{if(innerWidth<=940)click('#menu');click(q);ok(!document.body.classList.contains('menu'),'menu closes')};
 const escape=()=>$('#community').dispatchEvent(new Event('cancel',{cancelable:true}));
 const says=s=>$('#communityMessage').innerText.includes(s);
 const settle=async()=>{for(let i=0;i<4;i++)await 0};
 const fit=where=>{
   for(const el of [document.documentElement,$('header'),$('#community'),$('.communityBody'),$('#communityPreview')].filter(Boolean))
      ok(el.scrollWidth<=el.clientWidth+1,'overflow '+where+' '+el.tagName+' '+el.className);
   for(const el of $$('#helpBtn,#heading,#policy,#search,#mode,#notifications')){
      const r=el.getBoundingClientRect();
      ok(r.width>0&&r.left>=0&&r.right<=innerWidth+1,'header '+el.id)
   }
   const side=$('#sideHelp').getBoundingClientRect(),[a,b]=$$('#sideHelp button').map(x=>x.getBoundingClientRect());
   ok(a.left>=side.left&&a.right<=b.left+1&&b.right<=side.right+1&&Math.abs(a.top-b.top)<2&&side.right<=$('#side').getBoundingClientRect().right&&side.bottom<=$('#capacity').getBoundingClientRect().top+1,'side links '+where)
 };
 const type=s=>{const el=$('#communityText');el.value=s;el.oninput();return el};
 let blob,filename='',opens=[],copied=[],refuseCopy=false;
 Object.defineProperty(navigator,'clipboard',{configurable:true,value:{writeText:async s=>{if(refuseCopy)throw Error('test clipboard');copied.push(s)}}});
 URL.createObjectURL=b=>{blob=b;return 'blob:null/mock'};
 HTMLAnchorElement.prototype.click=function(){if(this.download)filename=this.download;else opens.push([this.href,this.target,this.rel])};
 // The Linux window ignores this one, so every address needs a link.
 window.open=()=>{throw Error('window.open')};
 try{
   await new Promise(r=>setTimeout(r,80));
   ok($('#reportBtn').innerText.trim()==='Report a problem'&&$('#supportBtn').innerText.trim()==='Donate','names');
   const heart=getComputedStyle($('#supportBtn svg'));
   ok(heart.display!=='none'&&heart.fill==='rgb(243, 178, 109)','gold heart');
"""
        donate=r"""
   open('#supportBtn');fit('support');
   ok(!$('.communityKinds')&&!$('[data-community="choose"]'),'only donations here');
   ok(!$('[data-community="openPage"]')&&!$('#community a')&&$('#community .canCopy').innerText===supportPage,'restricted shows the address only');
"""
        choose=r"""
   open('#reportBtn');fit('choices');
   ok($$('.communityKinds button').map(b=>b.dataset.community).join()==='bug,idea,feedback,security','four choices every time');
   ok($('.communityFoot').innerText.includes('Reports go to support@offnetvault.com'),'where reports go');
"""
        assertions=r"""
   act('bug');fit('bug');
   ok(document.activeElement===$('#communityText')&&$('[data-community="preview"]').disabled&&!$('#communityVersion').checked,'empty and opt-in');
   act('back');ok($$('.communityKinds button').length===4&&!$('[data-community="discard"]'),'back to the choices');act('bug');
   const field=type('Button failed for Sample\nC:\\Samples\\personal file\naccess_token: sensitive\n<img src=x>');
   field.setSelectionRange(18,24);field.onselect();act('hide');
   ok(field.value.startsWith('Button failed for [hidden]'),'manual hide');
   click('#communityVersion');act('preview');fit('preview');
   const text=$('#communityPreview').textContent;
   ok(text==='OffNet Vault · Report a problem\nVersion '+catalog.version+'\n\nButton failed for [hidden]\n[hidden]\n[hidden]\n<img src=x>'&&!$('#community img'),'exact preview '+text);
   act('save');act('copy');act('mail');ok(!blob&&!copied.length&&!opens.length,'unconfirmed');
   ok(says('We will see your email address')&&$('#community').innerText.includes(projectPage+'/issues')&&!$('#community a'),'where it goes');
   click('#communityConfirm');act('edit');
   ok($('#communityText').value===field.value&&$('#communityVersion').checked,'edit draft');
   act('preview');ok(!$('#communityConfirm').checked&&['save','copy','mail'].every(k=>$('[data-community="'+k+'"]').disabled),'renew consent');
   // The email app gets the reviewed text. Nothing else opens.
   click('#communityConfirm');act('mail');fit('after email');
   const draft=new URL(opens[0][0]);
   ok(opens.length===1&&opens[0].slice(1).join('|')==='_blank|noopener noreferrer'&&draft.protocol==='mailto:'&&draft.pathname===reportMail,'one draft');
   ok([...draft.searchParams.keys()].join()==='subject,body'&&draft.searchParams.get('subject')==='OffNet Vault · Report a problem'&&draft.searchParams.get('body').replaceAll('\r\n','\n')===text,'exact draft');
   ok(says('Your email app should open')&&says('choose Copy'),'what to do next');
   // The same approved text can also be copied or saved.
   act('copy');await settle();
   ok(copied.join('|')===text&&!blob&&says('Paste it into an email to '+reportMail),'copy');
   act('save');ok(filename==='OffNet-Vault-bug.txt'&&blob.type.startsWith('text/plain')&&await blob.text()===text&&says('Save requested'),'export');
   refuseCopy=true;act('copy');await settle();refuseCopy=false;
   ok(copied.length===1&&says('could not be copied'),'copy failed');
   blob=null;click('#communityConfirm');act('save');act('copy');act('mail');
   ok(!blob&&copied.length===1&&opens.length===1,'no longer approved');
   escape();ok(!!$('[data-community="discard"]'),'protect draft');escape();
   ok($('#communityText').value===field.value,'restore on Escape');
   act('back');act('discard');act('idea');
   ok(!$('#communityText').value&&!$('#communityVersion').checked,'discard');
   type('sample@example.invalid');act('preview');
   ok(!$('#communityConfirm')&&$('[data-community="mail"]').disabled&&$('.communityWarn'),'all hidden');
   // A long text has to be pasted. A normal browser gets no empty tab.
   act('edit');type('A long idea. '.repeat(300));act('preview');fit('long');click('#communityConfirm');
   catalog.desktop=false;act('mail');catalog.desktop=true;
   ok(opens.length===2&&opens[1][1]===''&&new URL(opens[1][0]).searchParams.get('body')==='Paste your report here.'&&says('too long to fill in'),'long report');
   act('close');act('discard');ok(!$('#community').open&&!$('#community').innerHTML,'clear');
   document.body.classList.add('light');
   click('#helpBtn');click('#modal [data-act="reportProblem"]');ok(!$('#modal').open&&$$('.communityKinds button').length===4,'same window from the guide');
   act('security');fit('security');
   ok($('.communityCaution').innerText.includes('never as a public post')&&$('.communityCaution').innerText.includes('not encrypted'),'private warning');
   const concern='Sample concern\nC:\\Samples\\private.txt\nperson@example.invalid';
   const reviewed='OffNet Vault · Security concern\n\nSample concern\n[hidden]\n[hidden]';
   type(concern);act('preview');fit('security preview');
   ok($('#communityPreview').textContent===reviewed&&$('.communityCaution')&&!$('#community').innerText.includes(projectPage),'private preview without version or public page');
   blob=null;filename='';
   act('save');ok(!blob&&!filename,'new report requires new consent');
   // Simulate a failed local export. Nothing should be sent or saved automatically.
   const makeURL=URL.createObjectURL;
   URL.createObjectURL=()=>{throw Error('test export unavailable')};
   try{click('#communityConfirm');act('save')}finally{URL.createObjectURL=makeURL}
   ok(!blob&&!filename&&says('could not be saved'),'local save failed');
   ok($('#communityPreview').textContent===reviewed,'fallback keeps only reviewed text visible');
   act('save');
   ok(filename==='OffNet-Vault-security.txt'&&blob.type.startsWith('text/plain')&&await blob.text()===reviewed,'retry from the same preview');
   act('edit');ok($('#communityText').value===concern,'recover local draft');
   act('preview');ok(!$('#communityConfirm').checked,'renew consent after edit');
   act('close');act('discard');
   open('#reportBtn');act('feedback');blob=null;
   type('Nice');act('preview');click('#communityConfirm');$('#communityPreview').textContent='changed';act('save');
   ok($('#communityText').value==='Nice'&&!blob,'review changed');
   act('close');act('discard');
   // A browser can reject the download after the object URL has been allocated.
   open('#reportBtn');act('security');
   type(concern);click('#communityVersion');act('preview');
   const versioned=reviewed.replace('\n\n','\nVersion '+catalog.version+'\n\n');
   ok($('#communityPreview').textContent===versioned,'versioned review before blocked download');
   const blockedURL='blob:null/blocked',revoke=URL.revokeObjectURL,anchorClick=HTMLAnchorElement.prototype.click;
   let allocated=0,attempts=0,revoked=0,blockedFile;
   URL.createObjectURL=file=>{allocated++;blockedFile=file;return blockedURL};
   URL.revokeObjectURL=url=>{if(url===blockedURL)revoked++};
   HTMLAnchorElement.prototype.click=function(){attempts+=this.href===blockedURL&&!revoked;throw Error('test download blocked')};
   try{
      click('#communityConfirm');act('save');
      ok(attempts===1&&allocated===1&&revoked===1&&says('could not be saved'),'blocked download is cleaned up');
      ok($('#communityPreview').textContent===versioned&&await blockedFile.text()===versioned,'keep exact redacted preview');
      act('edit');
      ok($('#communityText').value===concern&&$('#communityVersion').checked,'keep draft and version after blocked download');
      act('close');act('discard');
      ok(!$('#community').open&&!$('#community').innerHTML,'discard failed export');
   }finally{
      URL.createObjectURL=makeURL;URL.revokeObjectURL=revoke;HTMLAnchorElement.prototype.click=anchorClick
   }
   // Donations: only the address, unless Vault is Online. A changed mode counts at once.
   copied=[];opens=[];
   click('#helpBtn');click('#modal [data-act="supportVault"]');fit('light support');
   act('copyPage');await settle();ok(copied.join()===supportPage&&says('Paste it into your browser'),'copy the address');
   act('close');state.mode='online';open('#supportBtn');
   ok(!opens.length&&$('#community').innerText.includes(supportPage),'review');
   state.mode='offline';act('openPage');
   ok(!opens.length&&!$('[data-community="openPage"]'),'changed mode');
   act('close');state.mode='online';open('#supportBtn');act('openPage');
   ok(opens.length===1&&opens[0].join('|')===supportPage+'|_blank|noopener noreferrer'&&!$('#community').open,'explicit click only');
   open('#reportBtn');act('bug');type('Sample');act('preview');fit('online preview');
   ok($('#community a').href==='https://'+projectPage+'/issues'&&$('#community a').rel==='noopener noreferrer','link in Online mode');
   act('close');act('discard');
   ok(opens.length===1&&!sampleCalls.length&&!pendingDownload&&!state.job.active,'unexpected '+sampleCalls);
"""
        end=r"""
   document.title='Library checks passed'
 }catch(e){document.title='Failed '+e.message+' '+String(e.stack).split('\n')[1]?.slice(-65)}
});"""
        for width in [1380,1024,940,820,721,390,320]:
            if width in [1380,390]:
                browser(width,setup+donate+end,p/'local'/f'Donate-{width}.png')
                browser(width,setup+choose+end,p/'local'/f'Community-{width}.png')
            browser(width,setup+donate+"   act('close');\n"+choose+assertions+end)
    if '--releases' in sys.argv:
        setup=r"""
window.addEventListener('load',async()=>{
 const wait=()=>new Promise(r=>setTimeout(r,70));
 const ok=(v,s)=>{if(!v)throw Error(s)};
 const click=q=>{ok($(q),'missing '+q);$(q).click()};
 const fit=place=>{
    ok(document.documentElement.scrollWidth<=innerWidth+1,'overflow '+place);
    for(const el of $$('.relPage,.relBox,.relFiles,.relResult,.relComponent,.relHero'))
       ok(el.scrollWidth<=el.clientWidth+1,'overflow '+el.className+' '+place)
 };
 const select=files=>{
    const dt=new DataTransfer();
    for(const file of files)dt.items.add(file);
    const input=$('#relInput');input.files=dt.files;input.dispatchEvent(new Event('change'))
 };
 try{
   await wait();st.mode=state.mode='offline';await refresh();
   click('#nav [data-id="storage"]');await wait();
   ok($('#heading').innerText==='Settings'&&$$('#workspace .hubBar button').map(b=>b.dataset.id||b.dataset.act).join()==='storage,machines,network,releases,updates','settings tabs');
   sampleCalls.length=0;click('#workspace [data-id="releases"]');await wait();
   ok($('#nav [aria-current]').dataset.id==='storage'&&$('#relMode')?.innerText.includes('Offline mode')&&$('.relHero').innerText.includes(catalog.version),'installed');
   fit('main');
"""
        assertions=r"""
   ok(!sampleCalls.length&&$('[data-act="release-verify"]').disabled,'no automatic work');
   click('[data-act="release-check"]');
   ok(!$('#relNotice').hidden&&$('#relNotice').innerText.includes('Nothing was looked up online')&&!sampleCalls.length,'manual offline');
   ok($('#relNotice').innerText.includes('Newer versions are on '+projectPage)&&$('.relFiles').parentElement.innerText.includes('Newer versions are on '+projectPage),'where newer versions are');
   ok(!$('.relPage a')&&!$('.relPage [data-act="approveTransfer"]'),'external actions');
   const verify=async()=>{
      click('[data-act="release-verify"]');
      for(let i=0;i<55&&$('[data-act="release-verify"]').disabled;i++)await wait()
   };
   const file='OffNet-Vault-1.0.0-Windows-x64.zip';
   const bytes=new Uint8Array([80,75,3,4,0,23,34,56,44]);
   const zip=new File([bytes],file);
   const sum=new File(['HASH  '+file+'\r\n'],file+'.sha256');
   select([zip]);ok($('[data-act="release-verify"]').disabled,'missing record');
   select([zip,sum]);await verify();
   const result=$('#relOutcome').innerText;
   ok(result.includes('Publisher unverified')&&result.includes('Newer version')&&result.includes('9 bytes'),'local '+result.slice(0,100));
   fit('checksum');
   select([new File(['<img>'],file),sum]);await verify();
   ok($('#relOutcome').innerText.includes('mismatch')&&!$('#relOutcome img'),'mismatch '+$('#relOutcome').innerText);
   select([zip,new File(['demo'],file+'.ovrelease')]);await verify();
   ok($('#relOutcome').innerText.includes('No trusted release key'),'no pin');
   select([new File(['x'],'<img src=x onerror=alert(1)>.zip'),sum]);
   ok(!$('#relSelection img')&&$('#relSelection').innerText.includes('<img'),'escaped filename');
   click('[data-act="release-clear"]');
   ok(!$('#relOutcome').innerText&&!$('#relInput').files.length&&!sampleCalls.length,'clear');
   click('[data-act="release-installed"]');await wait();
   ok($('#relInstalled').innerText.includes('6 of 7')&&sampleCalls.join()==='appFiles','installed local only');
   click('#relInstalled summary');fit('details');
   click('.relPc summary');fit('pc');ok($('.relPc').innerText.includes('START HERE'),'setup instructions');
   state.job={...state.job,active:true,ids:['q4b'],phase:'Downloading'};transfer();
   ok($('[data-act="release-installed"]').disabled&&$('[data-act="release-signatures"]').disabled&&$('#relBusy').innerText.includes('when your download finishes'),'checks wait for a download');
   state.job={...state.job,verify:true};transfer();ok($('#relBusy').innerText.includes('current task'),'checks wait for a task');
   fit('busy');
   state.job=st.job;transfer();
   ok(!$('[data-act="release-installed"]').disabled&&!$('[data-act="release-signatures"]').disabled&&$('#relBusy').hidden,'checks unlock');
   click('[data-act="release-signatures"]');await wait();
   ok(sampleCalls.join()==='appFiles,appSignatures'&&$$('.relSigner').length===2,'signature request');
   click('#relSignatures summary');fit('signatures');
   const text=$('#relSignatures').innerText;
   ok(text.includes('No signature found')&&text.includes('Publisher unconfirmed')&&!$('#relSignatures img')&&text.includes('<img src=x>'),'publisher result');
   click('.relFoot button');await wait();
   ok(page==='updates'&&!$('#relInput'),'separate page for newer versions');
   const rows=scope=>{const x=newerList(scope,'');return x.titles.length+x.projects.length},mine=rows('mine'),every=rows('all');
   ok(mine&&every>mine&&every>=60&&$$('#monitorRows .srcRow').length===mine&&$('#repoScope').value==='mine','own titles first '+mine+' of '+every);
   click('[data-act="showSources"]');ok($$('#monitorRows .srcRow').length===every&&$('#repoScope').value==='all','all titles');
   ok($('#monitorRows').innerText.includes('Not checked yet')&&!$('#panel').innerText.includes('Unchecked')&&!/[0-9a-f]{10}/.test($('#monitorRows').innerText),'plain rows');fit('sources');
   click('[data-act="showSources"]');ok($$('#monitorRows .srcRow').length===mine,'own titles again');
   const flux=localSources().find(x=>x.local.includes('flux')&&x.kind==='models');
   st.mode=state.mode='online';openSource(flux.key);click('#modal [data-act="inspectSource"]');
   const shown=$('#modal').innerText,hidden=$('#modal .techDetails');
   ok(shown.includes('huggingface.co')&&shown.includes(flux.repo)&&shown.includes('6 MB')&&!hidden.open&&!shown.includes('blobs=true')&&hidden.textContent.includes('blobs=true')&&hidden.textContent.includes('Save to'),'request notice');
   $('#modal').close();st.mode=state.mode='offline';
   const empty={kind:'models',repo:flux.repo,tag:'a'.repeat(40),info:{text:'text-to-image'},options:[],excluded:[],continuity:{version:1,stage:'empty',issues:[],fileCount:0,pinned:0}};
   $('#modal').innerHTML='<div class="inside review">'+evidence(empty)+releaseFiles(empty)+'</div>';$('#modal').showModal();
   ok($('#modal').innerText.includes('only add GGUF files')&&!$('#modal').innerText.includes('a'.repeat(40)),'explained empty list');
   click('#modal [data-act="store-find"][data-id="flux"]');await wait();
   ok(page==='store'&&!$('#modal').open&&$('#query').value===by.flux.name&&$('#storeResults [data-id="flux"]'),'listed copy');
   click('#helpBtn');click('#modal [data-id="releases"]');await wait();
   ok(page==='releases'&&!$('#relInput').files.length&&$('#relNotice').hidden,'help and reset');
   document.body.classList.add('light');
   for(const mode of ['restricted','online']){
      state.mode=st.mode=mode;await refresh();
      click('[data-act="release-check"]');fit(mode);
      ok($('#relMode').innerText.includes(mode==='restricted'?'Restricted':'already have'),'mode '+mode)
   }
   // AI models read this PC's memory once, here on this PC. Nothing else may be asked.
   ok(sampleCalls.filter(a=>a!=='storeInfo').join()==='appFiles,appSignatures,computer'&&!pendingDownload&&!state.job.active,'unexpected '+sampleCalls);
   document.title='Library checks passed'
 }catch(e){document.title='Failed '+e.message+' '+String(e.stack).split('\n')[1]?.slice(-65)}
});"""
        import hashlib
        assertions=assertions.replace('HASH',hashlib.sha256(bytes([80,75,3,4,0,23,34,56,44])).hexdigest())
        for width in [1380,1024,820,390,320]:
            if width in [1380,390]:
                browser(width,setup+"}catch(e){document.title=e.message}});",p/'local'/f'Releases-{width}.png')
            browser(width,setup+assertions)
        for width in [1024,390]:
            browser(width,setup+"st.mode=state.mode='online';await refresh();click('.relFoot button');await wait();scrollTo(0,0)}catch(e){document.title=e.message}});",p/'local'/f'Updates-{width}.png')
    if '--guide' in sys.argv:
        normal=content
        content=normal.replace('window.fetch=async',r"""
cat.independent=true;
mock.library.rows=[];
st.mode='offline';st.root='D:\\My Vault';st.free=187e9;
Object.assign(st.summary,{library:{},present:0,verified:0,missing:325,partial:0,saved:0});
for(const x of cat.items)Object.assign(st.stats[x.id],{state:'missing',n:0,done:0,verified:false});
window.fetch=async""")
        setup=r"""
window.addEventListener('load',async()=>{
 const wait=()=>new Promise(r=>setTimeout(r,85));
 const ok=(v,s)=>{if(!v)throw Error(s)};
 const click=q=>{ok($(q),'missing '+q);$(q).click()};
 const select=(q,v)=>{$(q).value=v;$(q).dispatchEvent(new Event('change'))};
 const task=v=>select('#guideTask',v),budget=v=>select('#guideBudget',String(v));
 const suggested=()=>$('#guideAnswer .storeItem')?.dataset.id;
 const space=n=>{state.free=st.free=n;updateStoreSpace()};
 const fit=where=>{
   for(const el of [document.documentElement,...$$('#hero,.guideFilters,.guideCard,.guideSpace,.guideActions,.guideEmpty,.guideCard .storeItem,#modal[open]')])
      if(el.clientWidth)ok(el.scrollWidth<=el.clientWidth+2,'overflow '+where+' '+el.className)
 };
 try{
   await wait();
   ok(page==='home'&&catalog.independent&&!$('#hero').hidden,'fresh library');
   fit('home');
   click('#hero [data-act="store-guide"]');await wait();
   ok(page==='store'&&suggested()==='q9b'&&!storeView.chosen.size,'first answer');
   ok(sampleCalls.join()==='storeInfo'&&!storeView.pc&&!pendingDownload,'no automatic work '+sampleCalls);
   fit('guide');
"""
        assertions=r"""
   click('[data-act="store-next"]');ok(suggested()==='q4b','next');
   budget(2);ok(suggested()==='tiny'&&!$('[data-act="store-next"]'),'small');
   task('code');ok(!suggested()&&$('.guideEmpty').innerText.includes('size limit'),'task limit');fit('empty');
   budget(25);ok(suggested()==='coder','code task');fit('long name');
   budget(0);
   for(const [key,,choices] of guideGoals){
      task(key);ok(suggested()===choices[0],'task '+key+' '+suggested());fit(key)
   }
   task('chat');
   $('#query').value='Gemma';findInput();ok(suggested()==='gem12','task search');
   $('#query').value='unmatched';findInput();click('[data-act="store-reset-search"]');
   ok(suggested()==='q9b'&&document.activeElement===$('#storeSearch')&&!$('#storeSearch').value,'reset search');
   space(null);ok(!suggested()&&$('.guideEmpty').innerText.includes('unknown'),'unknown space');
   space(5e9);ok(!suggested()&&$('.guideEmpty').innerText.includes('more space'),'disk reserve');
   space(5e9+by.tiny.bytes);ok(suggested()==='tiny','exact fit');
   space(5e9+by.q4b.bytes-2e8);ok(suggested()==='tiny','short');
   Object.assign(state.stats.q4b,{n:2e8,state:'partial'});updateStoreSpace();
   ok(suggested()==='q4b'&&$('.guideSpace').innerText.includes('saved'),'partial credit');
   Object.assign(state.stats.q4b,{n:0,state:'missing'});space(187e9);
   storeView.info.layout.later.push('q9b');drawStoreItems();
   ok(suggested()==='q4b','skip later');
   storeView.info.layout.later.pop();
   budget(2);
   Object.assign(state.stats.tiny,{state:'ready',n:by.tiny.bytes});drawStoreItems();
   ok(!suggested()&&$('.guideEmpty [data-act="store-info"]'),'already saved');
   Object.assign(state.stats.tiny,{state:'conflict',n:0});drawStoreItems();
   ok(!suggested()&&$('.guideEmpty [data-id="down"]'),'conflict');
   Object.assign(state.stats.tiny,{state:'missing'});budget(5);
   click('.guideCard [data-act="store-info"]');
   ok($('.pickDetails')&&$('#storeHardware')&&!storeView.pc,'source and optional memory');fit('details');
   click('#modal [data-act="store-add"]');
   ok(storeSelection().join()==='q4b'&&!pendingDownload&&!picked.size&&document.activeElement.dataset.act==='store-jump','draft only');
   fit('selected');
   space(5e9+by.q4b.bytes);ok(suggested()==='q4b','no double count');
   budget(2);ok(!suggested()&&$('.guideEmpty').innerText.includes('selection'),'other title needs space');
   space(5e9+by.q4b.bytes+by.tiny.bytes);
   click('.guideCard [data-act="store-add"]');
   ok(storeSelection().join()==='q4b,tiny'&&$('.guideCard p').innerText.includes('2 items'),'preserve selection');
   click('.guideCard [data-act="store-remove"]');budget(5);click('[data-act="store-jump"]');
   ok(document.activeElement===$('#storePlan')&&storeSelection().join()==='q4b','go to plan');
   click('[data-act="store-review"]');await wait();
   ok($('#modal .storeReview').innerText.includes(by.q4b.name)&&!pendingDownload&&!$('[data-act="approveTransfer"]'),'offline review');
   click('#modal .exit');state.mode=st.mode='restricted';
   click('[data-act="store-review"]');await wait();
   ok(pendingDownload?.fields.storeOnly&&pendingDownload.fields.ids.join()==='q4b'&&$('[data-act="approveTransfer"]'),'specific approval '+state.mode+' '+$('#modal').open+' '+$('#modal h2')?.innerText+' '+!!pendingDownload);
   click('#modal .exit');await wait();
   document.body.classList.add('light');fit('light');
   ok(!pendingDownload,'cancelled approval');
   click('[data-act="store-review"]');await wait();
   ok(pendingDownload?.fields.storeOnly,'fresh review');
   const modal=$('#modal');
   if(modal.dispatchEvent(new Event('cancel',{cancelable:true})))modal.close();
   ok(!pendingDownload&&!modal.open,'dismiss review by keyboard');
   click('.storeHead [data-act="store-start"]');click('#modal [data-act="store-guide"]');await wait();
   ok(!$('#modal').open&&storeSelection().join()==='q4b'&&!catalog.ui.startPage,'start here');
   space(187e9);budget(0);
   for(const goal of ['repair','travel','audio']){
      task(goal);click('.guideCard [data-act="store-add"]')
   }
   const expected=['q4b','repair-0','travel','base-en'];
   ok(storeSelection().join()===expected.join(),'combined titles');
   click('[data-act="store-review"]');await wait();
   ok(pendingDownload?.fields.ids.join()===expected.join()&&$('.storeTitles summary').textContent.includes('4 selected titles'),'four title review');
   click('.storeTitles summary');fit('expanded selection');
   ok(expected.every(id=>$('.storeTitles').innerText.includes(by[id].name)),'all names visible');
   click('#modal .exit');space(null);
   click('[data-act="store-review"]');await wait();
   ok(!pendingDownload&&!$('[data-act="approveTransfer"]')&&$('.storeReview').innerText.includes('Unknown'),'unknown disk blocks approval');
   click('#modal .exit');space(187e9);
   ok(sampleCalls.every(a=>['storeInfo','reviewDownload','fileEvidence'].includes(a)),'side effects '+sampleCalls);
   // An unusual file name is advice with its own tick box. Conflicts still stop.
   storeView.chosen.clear();storeView.chosen.add('git');refreshStoreSelection();
   window.sampleConflict=true;click('[data-act="store-review"]');await wait();
   ok(!pendingDownload&&!$('[data-act="approveTransfer"]')&&!$('#storeWarned')&&$('.storeReview').innerText.includes('does not approve'),'conflict stays blocked');
   click('#modal .exit');window.sampleConflict=false;
   click('[data-act="store-review"]');await wait();
   const approve=()=>$('#modal [data-act="approveTransfer"]'),tick=()=>$('#storeWarned');
   ok($('.storeWarned').innerText.includes('PortableGit')&&$('.storeWarned').innerText.includes('Unusual file name'),'warning names the file');
   ok(!tick().checked&&approve().disabled&&!/Download blocked/.test($('#modal').innerText),'advice needs a tick');fit('file warning');
   let refused='';await approveTransfer(approve()).catch(e=>refused=e.message);
   ok(refused.includes('tick')&&!window.sampleFetch&&pendingDownload,'no download without the tick');
   tick().click();ok(!approve().disabled,'tick allows approval');
   tick().click();ok(approve().disabled,'untick closes it again');
   tick().click();approve().click();await wait();
   ok(window.sampleFetch?.warned===true&&sampleFetch.ids.join()==='git'&&!$('#modal').open,'approved with the warning');
   document.title='Library checks passed'
 }catch(e){document.title='Failed '+e.message+' '+String(e.stack).split('\n')[1]?.slice(-55)}
});
"""
        for width in [1380,1024,820,390,320]:
            if width in [1380,390]:
                browser(width,setup+"}catch(e){document.title=e.message}});",p/'local'/f'Choose-{width}.png')
            browser(width,setup+assertions)
        content=normal
    if '--picks' in sys.argv:
        setup=r"""
window.addEventListener('load',async()=>{
 const wait=()=>new Promise(r=>setTimeout(r,65));
 const ok=(v,s)=>{if(!v)throw Error(s)};
 const click=q=>{ok($(q),'missing '+q);$(q).click()};
 const text=() => $('#storeResults').innerText;
 const fit=place=>{
   ok(document.documentElement.scrollWidth<=innerWidth+1,'layout '+place);
   for(const e of $$('.pickRow,.pickHead,.storeItem,.pickButtons,#modal[open],.pickDetails')){
     if(e.clientWidth)ok(e.scrollWidth<=e.clientWidth+2,'overflow '+place+' '+e.className)
   }
 };
 const search=q=>{$('#query').value=q;findInput()};
 const choose=group=>{$('#pickGroup').value=group;$('#pickGroup').dispatchEvent(new Event('change'))};
 try{
   await wait();
   for(const s of [state,st]){
     s.mode='offline';s.root='D:\\My Vault';s.free=180e9;
     for(const x of items)Object.assign(s.stats[x.id],{state:'missing',done:0,n:0,verified:false});
     Object.assign(s.stats.wiki,{state:'ready',done:1,n:by.wiki.bytes,verified:true})
   }
   picked.add('tiny');
   click('#toolbar [data-act="store-picks"]');await wait();
   ok(page==='store'&&storeView.tab==='picks'&&$$('.pickRow').length===7,'starter list '+$('#panel').innerText.slice(0,60));
   ok(!pendingDownload&&sampleCalls.join()==='storeInfo'&&storeView.chosen.size===0,'automatic commands '+sampleCalls);
   ok($('#storeHelp').innerText.includes('26 Dec 2026')&&$('#storeHelp').innerText.includes('Edition 1'),'edition');
   fit('first');
"""
        assertions=r"""
   ok(pickIndex.size===24&&pickRows.length===24,'membership');
   for(const r of pickRows){
     const x=by[r.id];
     ok(x&&x.bytes===x.files.reduce((sum,f)=>sum+f.size,0)&&r.reason,'catalog '+r.id);
     ok(!storeProblem(r.id),'blocked '+r.id);
     const terms=pickLicense(x);
     ok(isModel(x)?terms.includes('pinned'):terms.includes('Not recorded'),'license '+r.id+' '+terms);
     ok(pickDetails(x).includes(x.files[0].path.split('/').pop()),'file '+r.id)
   }
   const changed=structuredClone(by.q9b);changed.files.at(-1).digest='changed';
   ok(pickLicense(changed).includes('Not recorded'),'stale metadata');
   click('[data-act="store-collection"][data-id="chat"]');
   ok($$('.pickRow').length===3&&$('#pickGroup').value==='chat','alternatives');
   click('.pickRow [data-id="q9b"]');fit('details');
   ok($('.pickDetails').innerText.includes('apache-2.0')&&$('.pickDetails').innerText.includes('unsloth/Qwen')&&$('.pickDetails').innerText.includes('projector'),'source and companions');
   click('#modal .exit');
   choose('create');
   click('.pickRow [data-id="flux"]');fit('multi-source details');
   ok($('.pickDetails').innerText.includes('3 pinned READMEs')&&$('.pickDetails').innerText.includes('Comfy-Org')&&!$('#storeHardware [data-act="store-computer"]'),'mixed model');
   click('#modal .exit');
   choose('large');
   click('[data-act="store-add"][data-id="q38"]');
   ok(storeSelection().join()==='q38'&&[...picked].join()==='tiny'&&!pendingDownload,'single variant');
   click('[data-act="store-review"]');await wait();
   ok($('.storeReview')&&$('.trustFile').innerText!==''&&!pendingDownload&&!$('[data-act="approveTransfer"]'),'offline review');
   ok($('#modal').textContent.includes(by.q38.files[0].url)&&!$('#modal').textContent.includes(by['q38-8bit'].files[0].url),'only chosen files');
   click('#modal .exit');
   const original=window.fetch;
   let fixture=null;
   window.fetch=(url,opts)=>{
     if(opts?.body&&JSON.parse(opts.body).action==='computer'){
       sampleCalls.push('computer');
       if(!fixture)throw Error('no hardware');
       return {ok:true,json:async()=>structuredClone(fixture)}
     }
     return original(url,opts)
   };
   const estimate=async()=>{click('[data-act="store-estimate"]');await wait()};
   const pc=(name,dedicated)=>({ram:64e9,adapters:[{name,dedicated,shared:32e9}]});
   for(const [info,yes,no] of [
       [pc('NVIDIA RTX 2080',8e9),'Should fit, but slower','Too big'],
       [pc('AMD Radeon',24e9),'Should fit','slower'],
       [pc('Integrated',0),'Should fit','slower'],
       [{ram:16e9,adapters:[]},'Memory','Should fit'],
       [{ram:18e9,adapters:[]},'Tight fit','Should fit'],
       [{ram:8e9,adapters:[]},'Too big for this PC','Should fit'],
       [{ram:null,adapters:[]},'Memory details unavailable','Should fit'],
       [null,'Memory details unavailable','Should fit']]){
     fixture=info;await estimate();fit('estimate');
     const report=yes.startsWith('Memory')?$('.pickHead').innerText+$('.pickRow [data-id="q38"]').innerText:$('.pickRow [data-id="q38"]').innerText;
     ok((yes==='Memory'||report.includes(yes))&&!report.includes(no),'hardware '+yes+' '+report.slice(-85));
     ok(storeSelection().join()==='q38'&&$('[data-act="store-add"][data-id="oss120"]'),'fit does not block');
     if(info)await estimate()
   }
   window.fetch=original;
   ok(!storeView.pc&&!$('.fitText'),'cleared');
   choose('all');fit('all');
   ok($$('.pickRow').length===24&&$('.pickRow [data-act="folder"][data-id="wiki"]'),'all and saved');
   click('[data-act="store-add"][data-id="zip"]');fit('subset');
   ok(storeSelection().join()==='q38,zip','independent choices');
   search('top AI models');ok($$('.pickRow').length===14,'AI short list');
   search('small LLM');ok($('.pickRow [data-id="tiny"]')&&$('.pickRow [data-id="q4b"]')&&!$('.pickRow [data-id="sdxl"]'),'small models');
   search('python');ok($$('.pickRow').length===1&&$('.pickRow [data-id="devdocs-6"]'),'search across picks');
   ok($('.storeGroup [data-id="python"]')&&$('.storeGroup [data-act="store-add"][data-id="uv"]'),'then every other title');
   search('no matches here');ok($('.storeEmpty'),'empty');click('.storeEmpty [data-act="store-reset-search"]');
   ok($$('.pickRow').length===24&&$('#pickGroup').value==='all','back to the list');
   document.body.classList.add('light');
   search('lightweight');ok($('.pickRow [data-id="tiny"]'),'search by topic');fit('light');
   click('#nav [data-id="ai"]');await wait();ok($('#workspace .pickLink'),'hub');
   search('coding');await wait();fit('finder');click('#finder .pickLink');await wait();
   ok($('#query').value==='coding'&&$('.pickRow [data-id="coder"]')&&storeSelection().join()==='q38,zip','global search');
   ok(sampleCalls.every(name=>['storeInfo','reviewDownload','computer','fileEvidence'].includes(name))&&state.mode==='offline'&&!state.job.active,'unrequested command '+sampleCalls);
   document.title='Library checks passed'
 }catch(e){document.title='Failed '+e.message+' '+String(e.stack).split('\n')[1]?.slice(-68)}
});"""
        for width in [1380,1024,820,390,320]:
            if width in [1380,390]:
                browser(width,setup+"}catch(e){document.title=e.message}});",p/'local'/f'Picks-{width}.png')
            browser(width,setup+assertions)
    if '--tour' in sys.argv:
        normal=content
        content=normal.replace('window.fetch=async',r"""
delete cat.ui.firstTour;
cat.independent=true;
st.mode='offline';st.root='D:\\My Vault';st.free=187e9;
for(const x of cat.items)Object.assign(st.stats[x.id],{state:'missing',n:0,done:0,verified:false});
window.fetch=async""")
        tour=r"""
window.addEventListener('load',async()=>{
 const wait=()=>new Promise(r=>setTimeout(r,60));
 const ok=(v,s)=>{if(!v)throw Error(s)};
 const click=s=>{ok($(s),s);$(s).click()};
 const key=(key,shiftKey=false)=>document.activeElement.dispatchEvent(new KeyboardEvent('keydown',{key,shiftKey,bubbles:true,cancelable:true}));
 const dialog=$('#tour'),next='#tour [data-tour="next"]';
 const check=(title,selector)=>{
    const a=$('#tourCard').getBoundingClientRect(),b=$('#tourFrame').getBoundingClientRect();
    ok(dialog.open&&$('#tourTitle').textContent===title,'title '+$('#tourTitle').textContent);
    ok(a.left>=0&&a.right<=innerWidth+1&&a.top>=0&&a.bottom<=innerHeight+1,'card '+title);
    ok($('#tourCard').scrollWidth<=$('#tourCard').clientWidth+1,'horizontal '+title);
    ok(document.activeElement===$(next),'focus '+title);
    if(!selector)return;
    const t=$(selector)?.getBoundingClientRect();
    ok(t&&Math.abs(t.top-b.top)<2&&Math.abs(t.left-b.left)<2&&b.width>20&&b.height>15,'target '+title);
    ok(b.left>=-1&&b.top>=-1&&b.right<=innerWidth+1&&b.bottom<=innerHeight+1,'visible '+title);
    ok(a.left>=b.right||a.top>=b.bottom||a.right<=b.left||a.bottom<=b.top,'overlap '+title)
 };
 try{
    await wait();
    check('Take a quick tour?');
    ok(!sampleCalls.length&&!storeView.chosen.size&&!state.job.active,'automatic work '+sampleCalls);
    key('Tab');ok(document.activeElement===dialog.querySelector('button'),'focus wrap');
    key('Tab',true);key('/');ok(document.activeElement===$(next),'stay inside tour');
    click(next);await wait();
    check('Download & Store','#nav [data-id="store"]');
    key('ArrowRight');check('Find a file','#storeBar .storeSearch');key('ArrowLeft');
    check('Download & Store','#nav [data-id="store"]');
    click(next);click(next);
    check('Choose an AI model','.storeTabs [data-id="ai"]');
    click(next);check('Add to your selection','#storeResults [data-act="store-add"]');
"""
        verify=r"""
    click('#tour [data-tour="back"]');click(next);click(next);await wait();
    check('Review before downloading','#storePlan [data-act="store-review"]');
    click(next);check('Pause and resume','#nav [data-id="down"]');
    click(next);check('Find your saved files','#nav [data-id="home"]');
    click(next);check('Check your files','#nav [data-id="health"]');
    click(next);await persistence;
    ok(!dialog.open&&page==='home'&&catalog.ui.firstTour==='completed'&&!tourEligible(),'completed');
    ok(!pendingDownload&&!storeView.chosen.size&&!picked.size&&state.mode==='offline'&&!state.job.active,'no changes');
    ok(sampleCalls.join(',')==='storeInfo,save','unexpected commands '+sampleCalls);
    ok(!localStorage.getItem('firstTour')&&!transientUI.has('firstTour'),'db only');
    const replay=()=>{click('#helpBtn');click('[data-act="replayTour"]')};
    click('#nav [data-id="store"]');await wait();
    click('[data-act="store-add"][data-id="q38"]');
    $('#query').value='Qwen';$('#query').oninput();await wait();
    catalog.ui.startPage='store';
    document.body.classList.add('light');
    if(innerWidth<=940)document.body.classList.add('menu');
    $('#side').scrollTop=1000;
    const menu=document.body.classList.contains('menu');
    replay();check('Download & Store','#nav [data-id="store"]');
    key('ArrowRight');key('ArrowRight');
    frameElement.width=innerWidth>620?390:770;
    frameElement.height=480;await wait();window.dispatchEvent(new Event('resize'));
    check('Choose an AI model','.storeTabs [data-id="ai"]');
    key('Escape');await persistence;
    ok(!dialog.open&&catalog.ui.firstTour==='completed'&&catalog.ui.startPage==='store','escape replay');
    ok(menu===document.body.classList.contains('menu'),'restore menu');
    ok(page==='store'&&$('#query').value==='Qwen'&&storeView.chosen.has('q38')&&!pendingDownload,'preserve draft');
    ok(sampleCalls.join(',')==='storeInfo,save,storeInfo','unexpected replay work '+sampleCalls);
    delete catalog.ui.firstTour;
    for(const [name,value] of Object.entries({preview:true,temporary:true,diagnosing:true,launcher:{active:true},last:{state:'interrupted'},planner:{plan:{}},job:{active:true}})){
       const previous=state[name];state[name]=value;ok(!tourEligible(),name);state[name]=previous
    }
    for(const field of ['preview','temporary']){
       state[field]=true;replay();click('#tour [data-tour="skip"]');await persistence;
       ok(!catalog.ui.firstTour&&sampleCalls.at(-1)==='storeInfo',field+' replay');
       state[field]=false
    }
    ok(tourEligible(),'eligible');openTour(true);click('.tourActions [data-tour="skip"]');await persistence;
    ok(catalog.ui.firstTour==='skipped'&&!tourEligible()&&!dialog.open,'skip invitation');
    delete catalog.ui.firstTour;openTour(true);key('Escape');await persistence;
    ok(catalog.ui.firstTour==='skipped'&&!dialog.open,'escape invitation');
    replay();for(let i=0;i<8;i++)click(next);await persistence;
    ok(catalog.ui.firstTour==='completed'&&storeView.chosen.has('q38'),'complete on replay');
    $('#query').value='nothing-matches-here';$('#query').oninput();await wait();
    replay();click(next);click(next);click(next);
    check('Your selection','#storePlan h3');key('Escape');
    // Closed groups have Add buttons that nobody can see yet.
    click('.storeTabs [data-id="read"]');replay();click(next);click(next);click(next);
    check('Your selection','#storePlan h3');key('Escape');
    click('[data-aisle="read:manuals"]>summary');await wait();replay();click(next);click(next);click(next);
    check('Add to your selection','[data-aisle="read:manuals"] [data-act="store-add"]');key('Escape');
    click('#nav [data-id="home"]');$('#query').value='Python';$('#query').oninput();
    replay();click(next);check('Find a file','#search');click(next);check('Choose an AI model','#nav [data-id="ai"]');
    key('Escape');await persistence;
    ok(page==='home'&&$('#query').value==='Python'&&storeView.chosen.has('q38'),'preserve home search');
    delete catalog.ui.firstTour;
    const originalFetch=window.fetch;
    window.fetch=async(path,opts)=>{
       if(opts?.body&&JSON.parse(opts.body).key==='firstTour')throw Error('sample write failed');
       return originalFetch(path,opts)
    };
    replay();key('Escape');await persistence;
    ok(!dialog.open&&!catalog.ui.firstTour&&$('#toast').innerText.includes('tour choice'),'failed write');
    window.fetch=originalFetch;
    document.title='Library checks passed'
 }catch(e){document.title='Failed '+e.message+' '+String(e.stack).split('\n')[1]?.slice(-65)}
});"""
        for width in [1380,1024,820,390,320]:
            browser(width,tour+verify,scale=1.5 if width==820 else 1,reduced=width==390)
            if width in [1380,390]:
                browser(width,tour+"}catch(e){document.title=e.message}});",p/'local'/f'Tour-{width}.png')
        # Upgrade an existing, almost full library. The draft and unfinished
        # partial file record in this example exist before the user ever sees the tour.
        content=normal.replace('window.fetch=async',"""
delete cat.ui.firstTour;
cat.ui.pick=['kobold'];
window.fetch=async""")
        browser(1280,r"""
window.addEventListener('load',async()=>{
 const wait=()=>new Promise(r=>setTimeout(r,80));
 const next=()=>$('#tour [data-tour="next"]').click();
 try{
   await wait();
   if(!$('#tour').open||catalog.independent||!picked.has('kobold'))throw Error('upgrade invitation');
   next();await wait();next();next();next();
   if($('#tourTitle').textContent!=='Your selection')throw Error('unavailable Add');
   $('#tour [data-tour="skip"]').click();await persistence;
   if(page!=='home'||catalog.ui.firstTour!=='skipped'||state.mode!=='restricted'||[...picked].join(',')!=='kobold'||pendingDownload||sampleCalls.join(',')!=='storeInfo,save')throw Error('changed draft '+sampleCalls);
   document.title='Library checks passed'
 }catch(e){document.title='Failed '+e.message}
});""")
        content=normal
    if '--store' in sys.argv:
        setup=r'''
window.addEventListener('load',async()=>{
 const wait=()=>new Promise(r=>setTimeout(r,80));
 const click=s=>{if(!$(s))throw Error(s+' missing');$(s).click()};
 const ok=(v,s)=>{if(!v)throw Error(s)};
 const fits=s=>ok(document.documentElement.scrollWidth<=innerWidth+1&&(!$('#modal').open||$('#modal').scrollWidth<=$('#modal').clientWidth+2),'overflow '+s);
 try{
   await wait();
   for(const x of items){
     const saved=x.id==='wiki';
     const patch={state:saved?'ready':'missing',n:saved?x.bytes:0,verified:saved,done:saved?x.files.length:0};
     Object.assign(st.stats[x.id],patch);Object.assign(state.stats[x.id],patch)
   }
   for(const src of [st,state]){
     src.root='D:\\My Vault';src.free=187e9;src.last=null;
     Object.assign(src.stats.q4b,{state:'partial',n:500000000});
   }
   click('#toolbar [data-act="store-start"]');fits('choices');
   $('#storeRemember').checked=true;click('[data-act="store-route"][data-id="store"]');await wait();
   ok(catalog.ui.startPage==='store','start page');
   ok(page==='store'&&$('#storePlan'),'store');
   if(innerWidth>900){
     const tops=$$('.storeTabs button').map(b=>Math.round(b.getBoundingClientRect().top));
     ok(new Set(tops).size===1,'tabs on one line '+tops);
     ok($('#heading').getBoundingClientRect().height<45&&$('#heading').scrollWidth<=$('#heading').clientWidth+1,'title on one line');
   }
   fits('catalog');
   click('[data-act="store-add"][data-id="q38"]');
   ok(storeView.chosen.size===1&&!picked.has('q38')&&!pendingDownload,'draft');
   fits('selected');
'''
        assertions=r'''
   click('[data-act="store-info"][data-id="q38"]');click('[data-act="store-computer"]');await wait();
   ok($('#storeHardware').textContent.includes('Over capacity')&&$('#storeHardware').textContent.includes('Within budget'),'memory estimate');
   const tint=q=>getComputedStyle($('#storeHardware '+q)).color.match(/\d+/g).map(Number);
   ok(tint('.positive')[1]>tint('.positive')[0]&&tint('.over')[0]>tint('.over')[1],'fit colors '+tint('.positive')+' '+tint('.over'));
   ok(getComputedStyle($('#modal button')).userSelect==='none','button text');
   fits('hardware');click('#modal .exit');
   click('[data-act="store-review"]');await wait();
   ok(pendingDownload?.fields.storeOnly&&$('.trustFile').textContent.includes(by.q38.files[0].url)&&$('[data-act="approveTransfer"]'),'source approval');
   fits('review');click('#modal .exit');
   state.mode=st.mode='offline';
   click('[data-act="store-review"]');await wait();
   ok(!pendingDownload&&!$('[data-act="approveTransfer"]')&&$('#modal [data-act="network"]'),'offline');
   click('#modal .exit');state.mode=st.mode='restricted';
   state.free=st.free=5e9;
   click('[data-act="store-review"]');await wait();
   ok(!pendingDownload&&!$('[data-act="approveTransfer"]')&&$('#modal').textContent.includes('more space needed'),'low disk');
   click('#modal .exit');state.free=st.free=187e9;
   click('[data-act="store-tab"][data-id="sets"]');
   click('[data-act="store-set"][data-id="0"]');click('[data-act="store-set"][data-id="1"]');
   ok(storeView.chosen.size===3&&storeSpace(storeSelection()).saved===500000000,'shared items and partial');
   ok(!$('[data-act="store-add"][data-id="books"]')&&!$('[data-act="store-add"][data-id="wiki"]'),'skip later and saved');
   fits('collections');
   click('[data-act="store-tab"][data-id="read"]');
   ok($('[data-aisle="read:encyclopedias"]').innerText.includes('1 saved')&&!$('.storeTabs [data-id="saved"]'),'saved titles stay in their group');
   click('[data-aisle="read:encyclopedias"]>summary');await wait();fits('open group');
   ok($('.aisleRow [data-act="folder"][data-id="wiki"]')&&$('.aisleRow [data-id="wiki"]').innerText.includes('Verified'),'saved row');
   click('[data-act="store-info"][data-id="wiki"]');
   ok($('#modal').textContent.includes('Backup recorded on E:')&&$('#modal [data-act="folder"]'),'backup record');click('#modal .exit');
   click('[data-act="store-tab"][data-id="software"]');$('#query').value='Kobold';findInput();
   ok($('.aisle[open] [data-act="store-info"][data-id="kobold"]').innerText.includes('Needs attention'),'problem shown in the list');
   click('[data-act="store-info"][data-id="kobold"]');ok($('#modal').textContent.includes('source is unavailable'),'failed source');click('#modal .exit');
   click('[data-act="store-clear"]');ok(!storeView.chosen.size,'clear');
   click('[data-act="store-tab"][data-id="picks"]');
   state.last={kind:'fetch',state:'done',ids:['wiki']};
   ok(storeLast().includes('data-act="page" data-id="home"')&&!storeLast().includes('store-tab'),'saved titles are in My library');
   state.last={kind:'fetch',state:'paused',ids:['q4b','books','wiki']};
   await panel();click('[data-act="store-resume"]');
   ok(storeSelection().join(',')==='q4b'&&$('#storePlan').textContent.includes('Already saved'),'resume eligible only');
   state.job={...state.job,active:true,ids:['q4b'],phase:'Downloading',current:'q4b',checked:5e8,limit:by.q4b.bytes};
   drawActivity();ok($('#transfer [data-act="pause"]'),'direct pause');
   // Headless pages may not draw frames, so give the line its own timer.
   const nextFrame=window.requestAnimationFrame,stopFrame=window.cancelAnimationFrame;
   window.requestAnimationFrame=f=>setTimeout(()=>f(1),16);window.cancelAnimationFrame=clearTimeout;
   const idle=st.job;st.job=state.job;page='down';state.job.speed=5e6;
   // An old peak is about to leave on the left. Nothing may jump, however busy
   // this computer is, so each step is compared with the time it took.
   const began=Date.now();
   rates=Array.from({length:49},(_,i)=>[began-(48-i)*1300,i<2?90e6:5e6+i%3*1e6]);
   rateKey=state.job.file+state.job.phase;rateClock=began-900;ratePeak=90e6;rateDrawn=began;
   drawActivity();
   const line=()=>$('#speedLine').getAttribute('d').slice(1).split('C').map(p=>p.trim().split(' ').slice(-2).map(Number));
   const first=line();let before=first,at=Date.now(),side=0,height=0,moves=0,looks=0;
   while(Date.now()-began<3400){
      await new Promise(r=>setTimeout(r,16));
      const now=line(),took=Date.now()-at+40;at+=took-40;looks++;
      for(const [x,y] of now){
         const old=before.find(p=>Math.abs(p[0]-x)<6);
         if(!old)continue;
         side=Math.max(side,Math.abs(old[0]-x)/(took/100));
         height=Math.max(height,Math.abs(old[1]-y)/(43*(1-Math.exp(-took/400))+.5))
      }
      moves+=now.at(-3)[0]!==before.at(-3)[0];before=now
   }
   ok(first.length===49&&before.length>=47,'speed readings '+before.length);
   ok(Math.min(...first.map(p=>p[1]))<4&&first.slice(3).every(p=>p[1]>40)&&before.slice(3).some(p=>p[1]<12),'new scale after the peak');
   ok(side<1.3&&height<1&&moves>looks*.8,'speed line glides '+[side,height,moves,looks]);
   window.requestAnimationFrame=nextFrame;window.cancelAnimationFrame=stopFrame;
   page='store';st.job=idle;
   state.job=st.job;drawActivity();
   storeOffline(Error('Drive unavailable'));
   ok($('[data-act="store-retry"]')&&!$('#storePlan')&&!pendingDownload,'disconnect');
   click('[data-act="store-retry"]');await wait();
   ok(storeSelection().join(',')==='q4b'&&$('#storePlan'),'reconnect preserved selection');
   document.body.classList.add('light');fits('light');
   ok(!sampleCalls.some(a=>['fetch','schedule','queueEdit','settings'].includes(a)),'unexpected write');
   document.title='Library checks passed'
 }catch(e){document.title='Failed '+e.message+' '+String(e.stack).split('\n')[1]?.slice(-50)+' '+$('#panel').innerText.slice(0,35)}
});'''
        for width in [1380,1024,820,390,320]:
            browser(width,setup+assertions)
            if width in [1380,390]:
                browser(width,setup+"}catch(e){document.title=e.message}});",p/'local'/f'Store-{width}.png')
    if '--plans' in sys.argv:
        dest=p/'local'
        dest.mkdir(exist_ok=True)
        for width in [1380,390]:
            setup="window.addEventListener('load',()=>setTimeout(async()=>{navigate('github');await new Promise(r=>setTimeout(r,200));await ghOpen(githubLink('https://github.com/DemoProject/Example/blob/abcdef1234567890abcdef1234567890abcdef12/docs/quickstart.md'));$('[data-act=gh-plan]').click();$('#ghDoc0').click();$('#ghZip').click();"
            browser(width,setup+"},160))",dest/f'Plan-{width}.png')
            browser(width,setup+"$('#ghReviewPlan').click()},160))",dest/f'Plan-review-{width}.png')
            online=setup+"state.mode=st.mode='online';$('#ghPlanTag').value='v1.4.2';$('#ghReviewPlan').click();await new Promise(r=>setTimeout(r,100));$('#ghReviewRequests').click();"
            browser(width,online+"},160))",dest/f'Plan-approval-{width}.png')
            browser(width,online+"await new Promise(r=>setTimeout(r,100));$('#ghCheckNow').click()},160))",dest/f'Plan-result-{width}.png')
    if '--library' in sys.argv or '--preview' in sys.argv:
        dest=p/'local'
        assert dest.resolve()==dest
        dest.mkdir(exist_ok=True)
        for width in [1380,390]:
            demo="window.addEventListener('load',()=>setTimeout(()=>{state.reader=true;view='compact';navigate('home',true,{facet:'added'});rememberItem(mock.library.rows[0].item.id);rememberItem('books',{path:'A/Example',title:'A practical guide to astronomy',position:4250});"
            browser(width,"window.addEventListener('load',()=>setTimeout(()=>navigate('github'),110))",dest/f'Github-{width}.png')
            browser(width,"window.addEventListener('load',()=>setTimeout(()=>{navigate('github');setTimeout(()=>ghOpen(githubLink('https://github.com/NVIDIA/NOCA/blob/main/hosted_docs/docs/quickstart/index.mdx?language=wsl2#windows-wsl2-setup')),100)},110))",dest/f'Project-{width}.png')
            browser(width,"window.addEventListener('load',()=>setTimeout(()=>{navigate('github');setTimeout(()=>{state.mode=st.mode='online';ghOpen(githubLink('https://github.com/DemoProject/Example/releases/tag/v2.3.1'))},100)},110))",dest/f'Tag-{width}.png')
            browser(width,"window.addEventListener('load',()=>setTimeout(()=>showInbox(),110))",dest/f'Bell-{width}.png')
            browser(width,"window.addEventListener('load',()=>setTimeout(()=>{alertOptions();$('#alert-quiet').click()},110))",dest/f'Alerts-{width}.png')
            browser(width,"window.addEventListener('load',()=>setTimeout(()=>navigate('compareAI'),110))",dest/f'Models-{width}.png')
            browser(width,demo+"},110))",dest/f'Compact-{width}.png')
            browser(width,demo+"navigate('read');},110))",dest/f'Continue-{width}.png')
            browser(width,demo+"showRecent()},110))",dest/f'Recent-{width}.png')
    if '--preview' in sys.argv:
        dest=p/'local'
        assert dest.resolve()==dest
        dest.mkdir(exist_ok=True)
        for width in [1380,390]:
            browser(width,"window.addEventListener('load',()=>setTimeout(()=>{navigate('restore');setTimeout(async()=>{const d=$('#restoreDrive');d.value='V';d.onchange();await $('#findSets').onclick();await $('#compareSet').onclick();$('#restoreOutput').scrollIntoView({block:'start'})},120)},100))",dest/f'Restore-{width}.png')
            browser(width,"window.addEventListener('load',()=>setTimeout(()=>{navigate('restore');setTimeout(async()=>{const d=$('#restoreDrive');d.value='V';d.onchange();await $('#findSets').onclick();await $('#compareSet').onclick();$('.restoreSelect').click();await $('#restoreReview').onclick()},120)},100))",dest/f'Restore-approval-{width}.png')
            browser(width,"window.addEventListener('load',()=>setTimeout(()=>{navigate('restore');setTimeout(async()=>{const d=$('#restoreDrive');d.value='V';d.onchange();await $('#findSets').onclick();await $('#compareSet').onclick();$('.restoreRelink').click()},120)},100))",dest/f'Restore-link-{width}.png')
            browser(width,"window.addEventListener('load',()=>setTimeout(()=>{seedBackup();navigate('backup');setTimeout(()=>portableDialog(false),120)},100))",dest/f'Portable-settings-{width}.png')
            browser(width,"window.addEventListener('load',()=>setTimeout(()=>navigate('restore'),120))",dest/f'Restore-start-{width}.png')
            browser(width,"window.addEventListener('load',()=>setTimeout(()=>{seedBackup();navigate('backup')},100))",dest/f'Backup-{width}.png')
            browser(width,"window.addEventListener('load',()=>setTimeout(()=>{navigate('backup');setTimeout(()=>reviewCopy(backupSample),110)},100))",dest/f'Backup-check-{width}.png')
            browser(width,"window.addEventListener('load',()=>setTimeout(()=>navigate('storage'),100))",dest/f'Locations-{width}.png')
            browser(width,"window.addEventListener('load',()=>setTimeout(()=>{navigate('down');setTimeout(()=>reviewBatch(['extra-000000000000000000000004']),100)},100))",dest/f'Destination-{width}.png')
            browser(width,"window.addEventListener('load',()=>setTimeout(()=>{navigate('storage');setTimeout(()=>{copyChoice(storageInfo,'extra-000000000000000000000000');reviewLocalCopy('extra-000000000000000000000000')},120)},100))",dest/f'Copy-review-{width}.png')
            for sample,query in [('matches','Qwen'),('empty','deepseek')]:
                browser(width,"window.addEventListener('load',()=>setTimeout(()=>{navigate('ai');$('#query').value='"+query+"';findInput()},110))",dest/f'Find-{sample}-{width}.png')
            browser(width,"window.addEventListener('load',()=>setTimeout(()=>{navigate('ai');lookupPicker('models','deepseek')},100))",dest/f'Find-online-{width}.png')
            browser(width,"window.addEventListener('load',()=>setTimeout(()=>reviewDownload(['extra-000000000000000000000000'],null,true),100))",dest/f'File-security-{width}.png')
            browser(width,"window.addEventListener('load',()=>setTimeout(()=>{navigate('down');setTimeout(showInbox,90)},100))",dest/f'Notifications-{width}.png')
        for width,page in [(1380,'dashboard'),(1380,'home'),(1380,'ai'),(390,'dashboard')]:
            browser(width,"window.addEventListener('load',()=>navigate('"+page+"'))",dest/f'Workspace-{page}-{width}.png')
