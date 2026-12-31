"""Sample-only download review. No service, network, profile data or real transfers."""
from pathlib import Path
import os,re,subprocess,sys,tempfile
from html import escape
project=Path(__file__).resolve().parents[1]
front=project/'frontend'
def read(name):
    return (front/name).read_text(encoding='utf8')
def section(name,start,stop):
    s=read(name+'.js')
    return s[s.index(start):s.index(stop,s.index(start))]
styles='\n'.join(read(f) for f in re.findall(r'href="/([a-z]+\.css)"',read('index.html')))
scripts='\n'.join([
    section('session','const onLinux=','// Only the browser fallback'),
    section('app','const $=', 'const transientUI'),
    section('app','function show(content)', 'function detail('),
    section('vault','function blockReason(', 'function drawActivity('),
    section('discovery','const canDiscover=', 'function sourceRef('),
    section('trust','const trustRow=', 'async function reviewDownload('),
    read('checks.js'),read('downloads.js'),section('forecast','function projectFinish','function estimateScope'),
])
assert '</script' not in scripts and 'fetch(' not in scripts
html="""<!doctype html><html lang="en"><meta charset="utf-8">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'; script-src 'unsafe-inline'; connect-src 'none'; base-uri 'none'; form-action 'none'">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>OffNet Vault · Download manager preview</title>
<style>"""+styles+"""
.demoWrap{width:min(1150px,95%);margin:28px auto 42px}
.demoHead{display:flex;gap:16px;align-items:center;justify-content:space-between}
.demoHead h1{font-size:24px;margin-bottom:3px}
.demoHead b{color:var(--accent)}
.demoHead button{flex-shrink:0}
@media(max-width:510px){.demoWrap{margin-top:12px}.demoHead h1{font-size:20px}.demoHead button{padding:0 7px}}
</style>
<div class="demoWrap"><div class="demoHead"><div><h1>OffNet Vault <b>· Preview</b></h1><small>Sample queue only. Try selecting models or setting them aside. No transfers.</small></div>
<button data-act="theme">Theme</button></div>
<input id="query" style="margin:16px 0;border-radius:10px;border:1px solid var(--line);background:var(--soft);padding:8px 14px;width:min(98%,400px)" placeholder="Search downloads…" aria-label="Search downloads">
<div id="downloads"><div id="extraQueue" class="dlBoard"></div></div></div>
<div id="toast" hidden></div><dialog id="modal"></dialog><script>"""+scripts+r"""
const feed={extras:[],checks:{},stored:{},status:{},issues:{kobold:{state:'unavailable',seq:4}},layout:{order:[],later:[],hidden:[],revision:0}};
let page='down',pendingDownload=null;
const items=[{id:'kobold',name:'KoboldCpp',bytes:91200000,files:[{path:'Apps/koboldcpp.exe',size:91200000,url:'https://github.com/Example/Kobold/releases/download/v1/koboldcpp.exe',method:'sha256',digest:'d'.repeat(64)}]}], by={kobold:items[0]};
const state={mode:'restricted',root:'X:\\OfflineVault',free:2.64e12,job:{active:false},planner:{used:0},summary:{},last:{},observed:{rate:43000000,files:12}};
const ready=()=>false,stat=()=>({state:'partial',n:0});
const downloads=renderDeck;
let timer;
const toast=text=>{const el=$('#toast');el.textContent=text;el.hidden=false;clearTimeout(timer);timer=setTimeout(()=>el.hidden=true,2600)};
function sample(repo,file,bytes,count,level,status,reason,source='matched',code=false){
 const id='extra-'+feed.extras.length;
 const link='https://'+(code?'github.com':'huggingface.co')+'/'+repo;
 const files=Array.from({length:count},(_,i)=>({
  path:count>1?file.replace('.gguf','-0000'+(i+1)+'-of-0000'+count+'.gguf'):file,
  size:bytes/count,url:link+'/resolve/abc/'+(i+1),method:'sha256',digest:String(i+1).repeat(64)
 }));
 feed.extras.push({name:repo+' / '+file,id,role:code?'GitHub':'Models',files,link,bytes});
 feed.checks[id]={level,status,source,reason,identity:false,reports:code?2:null,
   ready:!code&&source==='matched'&&reason==='pending'&&status!=='on disk',
   community:{downloads:6204,stars:107},inspected:1783000000};
}

function model(repo,name,gb,count=1){sample(repo,name+'.gguf',gb*1e9,count,'caution','queued','pending')}
model('NousResearch/Hermes-4.3-36B-GGUF','Hermes-4.3-36B-Q4_K_M',21.76);
model('lmstudio-community/Qwen3.8-27B-GGUF','Qwen3.8-27B-Q4_K_M',16.81);
model('lmstudio-community/Qwen3.8-27B-GGUF','mmproj-Qwen3.8-27B-BF16',.931);
model('lmstudio-community/gemma-4-31B-it-QAT-GGUF','Gemma-4-31B-it-QAT-Q4_0',17.65);
model('lmstudio-community/granite-4.2-8b-GGUF','Granite-4.2-8B-Q4_K_M',5.35);
model('lmstudio-community/LFM3-1.7B-GGUF','LFM3-1.7B-Q4_K_M',1.1);
model('lmstudio-community/Qwen3.8-Flash-Next-GGUF','Qwen3.8-Flash-Next-Q4_K_M',119.15,3);
sample('SampleTools/Utility','utility_0.0.2_linux_amd64.tar.gz',13900000,1,'passed','verified','matched','matched',true);
Object.assign(feed.checks['extra-0'],{revision:'c'.repeat(40),comparison:{state:'first',matched:1,total:1,recordId:'demo',latest:'c'.repeat(40),reviewTag:'c'.repeat(40),reviewAt:1783000000,available:true}});
Object.assign(feed.checks['extra-7'],{level:'caution',reason:'advisories',identity:true,reports:1,signatures:1,revision:'v0.0.2',comparison:{state:'match',recordId:'11/23',priorId:'11/23',matched:1,total:1,latest:'v0.0.2',reviewTag:'v0.0.2',reviewAt:1783000000,available:true,advisories:[{id:'Example',severity:'demo',title:'<unsafe>'}]}});
let evidenceCalls=0;
const call=async (action,o)=>{
 if(action==='fileEvidence')evidenceCalls++;
 if(action==='queueEdit'){
  const l=feed.layout,k=o.id;
  for(const key of ['later','hidden'])l[key]=l[key].filter(id=>id!==k);
  if(o.op==='move'){
   l.order=deckRows().filter(x=>!x.original&&x.id!==k).map(x=>x.id);
   l.order.splice(o.before?l.order.indexOf(o.before):l.order.length,0,k)
  }
  if(o.op==='hide')l.hidden.push(k);
  if(o.op==='later')l.later.push(k);
  l.revision++;return l
 }
 if(!['reviewDownload','fileEvidence'].includes(action))throw Error('Preview only');
 const files=o.ids.flatMap(id=>{
   const x=feed.extras.find(x=>x.id===id)||by[id];
   return x.files.map(asset=>({name:x.name,item:x.id,asset,role:x.role,saved:0,destination:'Sample only',partial:'Sample only'}))
 });
 return {...o,files,root:state.root,token:'sample',checks:feed.checks,mode:state.mode}
};
const detail=()=>toast('Sample archive only.'),confirmQueue=detail;
document.addEventListener('click',async e=>{
 const b=e.target.closest('[data-act]');if(!b)return;
 const a=b.dataset.act,id=b.dataset.id||'';
 try{
  if(a.startsWith('dl-'))return await downloadAction(a.slice(3),id,b);
  if(a==='theme'){document.body.classList.toggle('light');return}
  $('#modal').close();
  if(a!=='close')toast('Sample only. No files downloaded or changed.')
 }catch(err){document.title='Error '+err.message;toast(err.message)}
});
$('#query').oninput=renderDeck;
deckEvents();renderDeck();
if(location.hash==='#review')reviewBatch(['extra-1','extra-2'],{id:'extra-1',on:true});
"""
tests="""
try{
 const check=(ok,name)=>{if(!ok)throw Error(name)};
 const fit=name=>{
  check(document.documentElement.scrollWidth<=FRAME_WIDTH,'body '+name);
  for(const el of $$('.dlBoard,.dlItem,.dlControls,.dlIdentity,.dlTools,dialog[open],.dlReview,.sourcePair,.sourceVerdict,.sourcePick')){
   check(el.scrollWidth<=el.clientWidth+2,'overflow '+el.className+' '+name)
  }
  for(const row of $$('.dlItem')){
   const a=row.querySelector('.dlStatus').getBoundingClientRect(),b=row.querySelector('.dlControls').getBoundingClientRect();
   check(a.bottom<=b.top||a.right<=b.left,'status collision '+name)
  }
 };
 const pick=id=>document.querySelector('[data-act="dl-pick"][data-id="'+id+'"]').click();
 check(window.innerWidth===FRAME_WIDTH,'width');
 fit('queue');
 // Row boxes: full width, keyboard reachable, view only.
 {
  const same=JSON.stringify(feed),why=()=>$('[data-act="dl-checks"][data-id="extra-0"]');
  check($$('.dlItem').length===$$('.dlItem [data-act="dl-checks"]').length,'a box for each row');
  why().focus();why().click();
  check(why().getAttribute('aria-expanded')==='true'&&document.activeElement===why()&&$('#'+why().getAttribute('aria-controls')),'row disclosure focus');
  const box=$('.dlItem .securityGlance');
  check(box.textContent.includes('File check pending')&&!box.querySelector('[data-act]')&&box.scrollWidth<=box.clientWidth+1,'row box');fit('row box');
  renderDeck();check($('.dlItem .securityGlance'),'row box survives refresh');
  check(!pendingDownload&&!deck.chosen.size&&same===JSON.stringify(feed)&&!evidenceCalls,'row viewing is inert');
  why().click();check(!$('.dlItem .securityGlance'),'row box closes');
  // A catalog title reads one snapshot after opening, never while rendering.
  await downloadAction('tab','attention');
  const cat=()=>$('[data-act="dl-checks"][data-id="kobold"]');
  check(!evidenceCalls&&$('.dlCheck,.dlIssue'),'no read while rendering');
  cat().click();check($('.dlItem .securityGlance').textContent.includes('Checking records'),'catalog loading');
  await new Promise(r=>setTimeout(r));renderDeck();
  check(evidenceCalls===1&&$('.dlItem .securityGlance').textContent.includes('File check pending'),'one catalog read');fit('catalog row box');
  cat().click();
  // Missing check, offline drive and real conflict are three different states.
  const keep=feed.checks['extra-0'];
  for(const [value,label] of [[undefined,'Not checked yet'],[{...keep,level:'warning',reason:'disconnected',status:'disconnected'},'Drive offline'],[{...keep,level:'warning',reason:'source',source:'changed'},'Download blocked']]){
   if(value)feed.checks['extra-0']=value;else delete feed.checks['extra-0'];
   renderDeck();why().click();
   const row=why().closest('.dlItem');
   check(row.querySelector('.dlCheck').textContent.includes(label)&&row.querySelector('.securityGlance').textContent.includes(label),'row state '+label);
   check(!row.querySelector('.dlDownload'),'gate kept '+label);
   if(label!=='Download blocked')check(!/blocked/i.test(row.innerText),'not a block '+label);
   let refused=false;try{deckPlan(deckRows(),['extra-0'])}catch{refused=true}check(refused,'plan gate '+label);
   fit(label);why().click()
  }
  feed.checks['extra-0']=keep;await downloadAction('tab','queue')
 }
 check($$('.dlItem').length===7&&$$('.dlCompanion').length===1,'grouping');
 check(!$('.dlDownload').disabled,'restricted access');
 check($('.dlCheck').textContent.includes('File check pending'),'no generic caution for queued models');
 check($('.dlPopularity').textContent.includes('6,204'),'activity');
 check(checkTone({...feed.checks['extra-0'],source:'changed'})!=='ready','changed source');
 check(checkTone({...feed.checks['extra-0'],level:'warning'})==='warning','blocks take priority');
 const before=JSON.stringify(feed);
 $('[data-act="dl-compare"]').click();fit('compare');
 check($$('.sourceVerdict').every(el=>el.clientWidth>=Math.min(132,FRAME_WIDTH*.30))&&$('.sourcePair').getBoundingClientRect().top>=$('.compareTop').getBoundingClientRect().bottom,'comparison columns');
 const facts=$('#compareFacts'), first=$('#sourceChoice0'), second=$('#sourceChoice1');
 check(first&&second&&['Hugging Face','GitHub','Listed · unverified','Outside this model check','First inspection','Review first'].every(s=>facts.innerText.includes(s)),'comparison facts');
 second.value=first.value;second.onchange();check(facts.innerText.includes('Choose two different'),'same comparison');
 $('#modal').close();
 check(!pendingDownload&&before===JSON.stringify(feed)&&!deck.chosen.size,'comparison read only');
 const record=feed.checks['extra-7'],meta=additionInfo(feed.extras[7]);
 const conflict={...record,comparison:{...record.comparison,state:'blocked',differences:[{name:'<img src=x>',field:'checksum'}]}};
 check(checkTone(conflict)==='warning'&&sourceSignals(meta,conflict).stage==='stop','conflict first');
 const probe=document.createElement('div');probe.innerHTML=sourceChanges(meta,conflict);
 check(!probe.querySelector('unsafe,img')&&probe.textContent.includes('SHA-256 changed')&&probe.textContent.includes('<unsafe>'),'escaped notices');
 check(sourceSignals(meta,{...record,source:'outdated'}).signature==='No current record','expired signatures');
 compareSources(deckRows(),new Set(['extra-1','extra-2']));
 check($('#compareFacts').textContent.includes('Vision adapter')&&$('#compareFacts').textContent.includes('Q4_K_M'),'compare selected variants');
 $('#modal').close();
 const orig=feed.extras[2].files[0];orig.url=orig.url.replace('abc','diff');
 check(!adapterMap(deckRows()).size,'wrong revision linked');
 orig.url=orig.url.replace('diff','abc');
 pick('extra-1');check(deck.chosen.size===2,'pick with vision');
 pick('extra-2');check(deck.chosen.size===1,'unpick vision');
 await downloadAction('all','',{checked:true});
 check(deck.chosen.size===7&&!deck.chosen.has('kobold')&&!deck.chosen.has('extra-7'),'only queued');
 fit('selection');
 await downloadAction('selected');
 check(pendingDownload.fields.ids.length===7&&pendingDownload.fields.onlySelected,'review scope');fit('review');
 $('#modal').close();
 await downloadAction('download','extra-1');
 check(pendingDownload.fields.ids.length===2,'direct review');
 check($$('#modal .dlEvidence').length===2,'individual security dropdowns');
 check($('#modal .securityGlance').textContent.includes('No saved check stops these titles')&&$$('#modal .glanceItem').length===2&&$('#modal [data-act=approveTransfer]'),'approval box');
 $('#modal .dlEvidence summary').click();fit('activity');
 check($('#modal .dlEvidence').open&&$('#modal .dlEvidence section').offsetHeight>100,'security expands');
 check($('#modal').textContent.includes('No scan recorded by Vault'),'queued scan');
 $('#modal .dlEvidence').open=false;
 await downloadAction('adapter','extra-1');
 check(pendingDownload.fields.ids.length===1,'adapter control');
 $('#modal').close();
 await downloadAction('later','kobold');await downloadAction('tab','later');fit('later');
 check($$('.dlItem').length===1,'held');
 await downloadAction('restore','kobold');check(deck.tab==='attention','restore failed original');
 await downloadAction('tab','queue');await downloadAction('hide','extra-0');
 check($$('.dlItem').length===6,'remove');await downloadAction('restore','extra-0');
 await downloadAction('first','extra-4');check($('.dlItem').dataset.dlId==='extra-4','priority');
 feed.layout.paused=['extra-1','extra-0'];feed.stored['extra-1']=1050000000;
 await downloadAction('tab','paused');fit('paused');
 check($$('.dlItem').length===2&&$('.dlPauseBar').innerText.includes('1.05 GB'),'paused progress');
 await downloadAction('resume',$('.dlPauseBar button').dataset.id);
 check(pendingDownload.fields.ids.join(',')==='extra-1,extra-0'&&feed.layout.paused.length===2,'order and cancellation');
 $('#modal').close();
 state.mode='offline';renderDeck();check($('.dlPauseBar button').disabled,'offline resumes blocked');
 feed.layout.paused=[];feed.stored['extra-1']=0;await downloadAction('tab','queue');
 state.mode='offline';renderDeck();check($('.dlDownload').disabled,'offline');fit('offline');
 state.mode='restricted';state.job={active:true,current:'extra-1',ids:['extra-1','extra-0'],checked:10,file:feed.extras[1].files[0].path};
 renderDeck();fit('running');check(activeBytesLeft(state.job)===38570000000-10,'remaining');
 state.job={active:false};$('#query').value='Granite';renderDeck();
 check($$('.dlItem').length===1,'search');$('#query').value='';
 await downloadAction('tab','done');document.body.classList.toggle('light');fit('done');
 check(!$('.dlDownload'),'never redownload completed items');
 document.title='Manager checks passed'
}catch(e){document.title='Failed '+e.message}
"""
with tempfile.TemporaryDirectory(prefix='vault-manager-',ignore_cleanup_errors=True) as path:
    temp=Path(path)
    chrome=Path(os.environ['ProgramFiles'])/'Google/Chrome/Application/chrome.exe'
    def browser(width,uri,option):
        args=[chrome,'--headless=new','--user-data-dir='+str(temp/'profile'),'--disable-background-networking',
            '--disable-extensions','--disable-sync','--disable-component-update','--disable-default-apps',
            '--no-first-run','--no-default-browser-check','--no-proxy-server','--host-resolver-rules=MAP * ~NOTFOUND',
            '--disable-gpu','--force-device-scale-factor=1','--window-size='+str(width)+',884',option,uri]
        return subprocess.run(args,timeout=35,stdout=subprocess.PIPE,stderr=subprocess.PIPE,
            creationflags=subprocess.CREATE_NO_WINDOW,check=True)
    test=temp/'test.html'
    # Chrome's outer window can be clamped to 500 px. Exercise an exact inner width.
    def frame(width,code):
        content=html+code+'</script></html>'
        test.write_text('<!doctype html><title>pending</title><style>body{margin:0}iframe{border:0;display:block}</style>'
            +f'<iframe width="{width}" height="884" srcdoc="{escape(content,quote=True)}"></iframe>'
            +'<script>window.onload=()=>document.title=document.querySelector("iframe").contentDocument.title</script>',encoding='utf8')
        return test.as_uri()
    for width in [1220,820,390]:
        uri=frame(width,'(async()=>{'+tests.replace('FRAME_WIDTH',str(width))+'})();')
        result=browser(width,uri,'--dump-dom')
        title=result.stdout.split(b'<title>',1)[-1].split(b'</title>')[0][:180]
        assert title==b'Manager checks passed',(title,result.stderr[-200:])
        print(title.decode(),width,flush=True)
    if '--preview' in sys.argv:
        dest=project/'local'
        assert dest.resolve()==dest
        dest.mkdir(exist_ok=True)
        demo=dest/'Download-manager-preview.html'
        demo.write_text(html+'</script></html>',encoding='utf8')
        for width in [1220,390]:
            uri=frame(width,"compareSources(deckRows(),deck.chosen)")
            browser(width,uri,'--screenshot='+str(dest/f'Source-compare-{width}.png'))
        for width,view in [(1220,''),(1220,'review'),(390,'mobile')]:
            image=dest/('Download-manager-'+(view or 'queue')+'.png')
            uri=frame(width,'renderDeck()') if width==390 else demo.as_uri()+'#'+view
            browser(width,uri,'--screenshot='+str(image))
            print(image,flush=True)
