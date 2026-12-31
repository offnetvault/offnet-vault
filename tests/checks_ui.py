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
    section('downloads','function deviceOffline(', 'function issueSummary('),
    section('vault','function blockReason(', 'function drawActivity('),
    section('discovery','const canDiscover=', 'function sourceRef('),
    section('trust','const trustRow=', 'async function reviewDownload('),
    read('checks.js'),
])
assert '</script' not in scripts and 'fetch(' not in scripts
html="""<!doctype html><html lang="en"><meta charset="utf-8">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'; script-src 'unsafe-inline'; connect-src 'none'; base-uri 'none'; form-action 'none'">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>OffNet Vault · Download checks preview</title>
<style>"""+styles+"""
.demoWrap{width:min(1150px,95%);margin:28px auto 42px}
.demoHead{display:flex;gap:16px;align-items:center;justify-content:space-between}
.demoHead h1{font-size:24px;margin-bottom:3px}
.demoHead b{color:var(--accent)}
.demoHead button{flex-shrink:0}
@media(max-width:510px){.demoWrap{margin-top:12px}.demoHead h1{font-size:20px}.demoHead button{padding:0 7px}}
</style>
<div class="demoWrap"><div class="demoHead"><div><h1>OffNet Vault <b>· Preview</b></h1><small>Sample files only. Try the filters and Review buttons. No downloads or disk checks.</small></div>
<button data-act="theme">Theme</button></div><div id="checks"></div></div>
<dialog id="modal"></dialog><script>"""+scripts+"""
const feed={extras:[],checks:{}},state={mode:'online',summary:{},job:{},planner:{},last:{}};
function sample(repo,file,bytes,count,level,status,reason,source='matched',code=false){
 const id='extra-'+feed.extras.length;
 const link='https://'+(code?'github.com':'huggingface.co')+'/'+repo;
 const files=Array.from({length:count},(_,i)=>({
  path:count>1?file.replace('.gguf','-0000'+(i+1)+'-of-0000'+count+'.gguf'):file,
  size:bytes/count,url:link+'/sample/'+(i+1),method:'sha256',digest:String(i+1).repeat(64)
 }));
 feed.extras.push({name:repo+' / '+file,id,role:code?'GitHub':'Models',files,link,bytes});
 feed.checks[id]={level,status,source,reason,identity:false,reports:code?2:null,
   ready:!code&&source==='matched'&&reason==='pending'&&status!=='on disk',
   community:{downloads:6204,stars:107},inspected:1783000000};
}
sample('ExampleAI/Atlas-8B','Atlas-8B-Q4_K_M.gguf',5350000000,1,'passed','verified','matched');
sample('Community/Summit-27B','Summit-27B-Q4_K_M.gguf',16810000000,1,'caution','queued','pending');
sample('DemoTools/Utility','utility-win64.zip',24000000,1,'warning','queued','source','changed',true);
sample('Community/Summit-27B','mmproj-Summit-27B-BF16.gguf',931000000,1,'caution','queued','pending');
sample('ExampleAI/Flash-Next','Flash-Next-Q4_K_M.gguf',119150000001,3,'caution','partial','pending');
sample('ExampleAI/Studio-4B','Studio-4B-Q8_0.gguf',3410000000,1,'caution','on disk','pending');
sample('DemoTools/Helper','helper-x64.exe',58000000,1,'caution','verified','advisories','matched',true);
sample('ExampleAI/Away-7B','Away-7B-Q4_K_M.gguf',4000000000,1,'warning','disconnected','disconnected');
sample('ExampleAI/New-3B','New-3B-Q4_K_M.gguf',2000000000,1,'caution','queued','pending');
const laterCheck=feed.checks['extra-8'];delete feed.checks['extra-8'];
const evidence=x=>({root:'Sample drive',checks:{[x.id]:feed.checks[x.id]||laterCheck},cap:0,files:x.files.map(asset=>({
 name:x.name,item:x.id,asset,role:x.role,saved:0,destination:'Preview only',partial:'Preview only'
}))});
const calls=[];
async function call(a,p){
 if(a!=='fileEvidence')throw Error('Only sample records are available.');
 calls.push(a);return evidence(feed.extras.find(x=>x.id===p.ids[0]))
}
const pinnedControls=()=>'',signerControls=()=>'';
$('#checks').innerHTML=additions();
document.addEventListener('click',async e=>{
 const b=e.target.closest('[data-act]');if(!b)return;
 const a=b.dataset.act,id=b.dataset.id,x=feed.extras.find(r=>r.id===id);
 if(a==='theme')return document.body.classList.toggle('light');
 if(a==='close')return $('#modal').close();
 if(a==='checkFilter')return filterAdditions(b,id);
 if(a==='extraRun')return reviewAddition(x);
 if(a==='checkExtra')return confirmExtraCheck(id);
 if(a==='inspectLocal'||a==='extraStart')return show(trustView(evidence(x),a==='inspectLocal'));
 show('<div class="inside review"><h2>Preview only</h2><p>This sample cannot download, check, or open any files. Your live queue is unchanged.</p>'+btn('close','Close')+'</div>')
});
if(location.hash==='#review')reviewAddition(feed.extras[1]);
if(location.hash==='#warning')reviewAddition(feed.extras[2]);
"""
tests="""
try{
 const ok=(cond,msg)=>{if(!cond)throw Error(msg)};
 ok(innerWidth===FRAME_WIDTH,'viewport '+innerWidth);
 const fits=()=>ok(document.documentElement.scrollWidth<=innerWidth&&(!$('#modal').open||$('#modal').scrollWidth<=$('#modal').clientWidth+1),'overflow '+[document.documentElement.scrollWidth,innerWidth,$('#modal').scrollWidth,$('#modal').clientWidth,$('#modal h2')?.textContent?.slice(0,14),Array.from(document.querySelectorAll('body *')).filter(el=>el.getBoundingClientRect().right>innerWidth).map(el=>el.className).slice(0,4)]);
 const tap=q=>$(q).click();
 fits();ok($$('.checkEntry').length===9,'sample set');
 // A missing record reads as Not checked yet and keeps its original gate.
 const unknown=$('.checkEntry[data-level=unchecked]');
 ok(unknown.textContent.includes('Not checked yet')&&!/blocked/i.test(unknown.textContent),'missing check label');
 ok(checkTone(missingCheck)==='warning'&&!additionActions(feed.extras[8],missingCheck,additionInfo(feed.extras[8])).includes('extraStart'),'missing check gate');
 ok($('.checkEntry[data-level=drive]').textContent.includes('Drive offline'),'drive label');
 for(const [key,count] of Object.entries({blocked:1,drive:1,unchecked:1,review:1,pending:3,unverified:1,passed:1,all:9})){
    tap('[data-act="checkFilter"][data-id="'+key+'"]');
    ok($$('.checkEntry').length===count,'filter '+key);
    ok($('[aria-pressed=true]').dataset.id===key,'filter focus');fits()
 }
 for(const x of feed.extras.slice(0,7)){
    const c=feed.checks[x.id];
    tap('[data-act="extraRun"][data-id="'+x.id+'"]');await Promise.resolve();await Promise.resolve();
    ok($('#modal .checkPanel.'+checkStates[checkState(c)][0]),'result '+x.id);fits();
    ok($('#modal').textContent.includes('No scan recorded by Vault'),'no fabricated scan');
    if(c.ready)ok($('#modal').textContent.includes('6,204 downloads')&&$('#modal').textContent.includes('File check pending'),'activity');
    if(c.level==='warning')ok(!$('#modal').textContent.includes('6,204 downloads'),'stale popularity');
    ok(!$('#modal [data-act=approveTransfer]'),'review never starts a transfer');
    tap('#modal .decisionHelp summary');fits();
    ok($('#modal .decisionHelp').textContent.includes('does not scan for malware'),'explain limits');
    const view=trustView(evidence(x),false);
    if(x.id==='extra-1'){
       tap('#modal [data-act=extraStart]');fits();
       ok($('#modal [data-act=approveTransfer]'),'manual approval');
       tap('#modal [data-act=approveTransfer]');ok($('#modal').textContent.includes('Preview only'),'inert preview');
    }
    ok(view.includes('approveTransfer')===(c.level!=='warning'),'approval '+x.id);
    ok(view.includes('securityGlance')&&view.includes(checkStates[checkState(c)][2]),'approval box '+x.id);
    if(c.level==='warning')ok(!$('#modal [data-act=extraStart]'),'block action');
    if(c.status==='on disk'){
       tap('[data-act=checkExtra]');ok($('#modal [data-act=verifyExtra]'),'verify confirmation')
    }
    tap('#modal [data-act=close]')
 }
 ok(calls.length===7&&calls.every(a=>a==='fileEvidence'),'unexpected action');
 tap('[data-act="extraRun"][data-id="extra-7"]');
 ok($('#modal .checkPanel.drive')&&$('#modal').textContent.includes('not a security finding')&&$('#modal [data-act=page]'),'drive details');fits();tap('#modal [data-act=close]');
 state.mode='restricted';
 const off=additionDetails(feed.extras[1],feed.checks['extra-1']);
 ok(off.includes('Network settings')&&!off.includes('extraStart'),'restricted mode');
 const long={...feed.extras[1],name:'Example/Repo / '+('wide'.repeat(34))+'-Q4_K_M.gguf',link:'https://huggingface.co/Example/'+('q'.repeat(150))};
 document.body.classList.add('light');$('.checkRows').innerHTML=additionListRow(long,feed.checks['extra-1']);fits();
 show(additionDetails(long,feed.checks['extra-1']));fits();
 ok(!additionListRow({...long,name:'<img onerror=bad>'},feed.checks['extra-1']).includes('<img'),'escape filename');
 // 0.46.20 security at a glance in a catalog details window. Both themes.
 const cat={id:'cat-1',name:'Sample catalog model',bytes:5e9,files:[{path:'m/'+'Sample-'.repeat(9)+'Q4_K_M.gguf',size:5e9,
   url:'https://huggingface.co/Example/Sample/resolve/main/Sample-Q4_K_M.gguf',method:'sha256',digest:'b'.repeat(64)}]};
 const catView=(e,extra={})=>({files:cat.files.map(asset=>({item:'cat-1',asset,security:{},complete:null,evidence:e,...extra}))});
 const blockedSource={repo:'Example/'+'Sample'.repeat(12),kind:'models',tag:'abc',at:1783000000,current:false,stage:'blocked'};
 for(const [s,v,label] of [[{state:'missing',n:0},catView(null),'File check pending'],
    [{state:'ready',n:5e9,verified:true},catView(blockedSource,{complete:[5e9,0]}),'Download blocked'],
    [{state:'partial',n:0},undefined,'Checking records']]){
   document.body.classList.toggle('light');
   show('<div class="inside review storeDetails"><h2>Sample</h2>'+securityGlance(cat,s,v,'store')+'</div>');
   ok($('#modal .securityGlance .checkSignal').textContent.includes(label),'glance '+label);
   const sum=$('#modal .glanceChecks summary');sum.focus();ok(document.activeElement===sum,'glance keyboard focus');
   sum.click();ok($('#modal .glanceChecks').open,'glance disclosure');fits();
   ok(!$('#modal .securityGlance [data-act]'),'glance grants nothing');
   $('#modal').close()
 }
 ok(calls.length===7,'glance made no service call');
 document.title='Review checks passed'
}catch(e){document.title='Failed '+e.message}
"""
with tempfile.TemporaryDirectory(prefix='vault-additions-',ignore_cleanup_errors=True) as path:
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
        assert title==b'Review checks passed',(title,result.stderr[-200:])
        print(title.decode(),width,flush=True)
    if '--preview' in sys.argv:
        dest=project/'local'
        assert dest.resolve()==dest
        dest.mkdir(exist_ok=True)
        demo=dest/'Download-checks-preview.html'
        demo.write_text(html+'</script></html>',encoding='utf8')
        for width,view in [(1220,''),(1220,'review'),(390,'warning')]:
            image=dest/('Download-checks-'+(view or 'queue')+'.png')
            uri=frame(width,'reviewAddition(feed.extras[2])') if width==390 else demo.as_uri()+'#'+view
            browser(width,uri,'--screenshot='+str(image))
            print(image,flush=True)
