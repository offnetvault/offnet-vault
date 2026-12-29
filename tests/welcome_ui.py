"""Check the bundled first-run screens in a disposable offline browser."""
import base64
from html import escape
import os
from pathlib import Path
import subprocess
import sys
import tempfile

root=Path(__file__).resolve().parents[1]
ui=root/'frontend'
chrome=Path(os.environ['ProgramFiles'])/'Google/Chrome/Application/chrome.exe'
read=lambda name:(ui/name).read_text(encoding="utf8")
logo='data:image/svg+xml;base64,'+base64.b64encode((ui/'mark.svg').read_bytes()).decode()
page=read('welcome.html').replace('/mark.svg',logo).replace('<link rel="stylesheet" href="/welcome.css">','<style>'+read('welcome.css')+'</style>')
page=page.replace('<head>',"""<head><meta http-equiv="Content-Security-Policy" content="default-src 'none'; img-src data:; style-src 'unsafe-inline'; script-src 'unsafe-inline'; connect-src 'none'">""")
page=page.replace('<script defer src="/welcome.js"></script>','').replace('<script src="/session.js" defer></script>','')
page=page.replace('<link rel="stylesheet" href="/session.css">','<style>'+read('session.css')+'</style>')
mock=r"""
const saved='D:\\'+'Saved '.repeat(26)+'My folder';
let unavailable=false,confirmed=false,canceled=0,fail=false,already=false,known=false,asked='';
window.fetch=async (url,opts)=>{
 const body=opts&&JSON.parse(opts.body);
 if(body?.action==='confirmForget'){
  if(fail)return {ok:false,json:async()=>({error:'Changed record'})};
  confirmed=body.approved&&body.token==='test'&&!body.path
 }
 if(body?.action==='cancel'&&body.token==='test')canceled++;
 const value=!body?{key:'sample',version:'0.46.30',drives:['C','D'],standalone:true,last:saved,canForget:true,unavailable}:
 body.action==='reviewForget'?{token:'test',path:saved,automatic:true}:
 body.action==='browse'?{folders:['Photos','Example <b> & files','Documents'],parent:null}:
 body.action==='review'?(asked=body.choice.op,{path:body.choice.path,op:already?'open':asked,existing:already||asked==='open',known,free:91000000000,token:'ok'}):{};
 return {ok:true,json:async()=>value}
};
"""
tests=r"""
const tick=()=>new Promise(resolve=>setTimeout(resolve,20));
function check(v,m){if(!v)throw Error(m)}
function fits(){check(document.documentElement.scrollWidth<=innerWidth,'overflow '+document.documentElement.scrollWidth)}
(async()=>{
 await tick();fits();
 // Words here don't turn blue when clicked. Folder names and messages can be copied.
 const canCopy=q=>getComputedStyle(document.querySelector(q)).userSelect==='text';
 check(!['h1','h2','.choices b','.choices span','#remember','#review','footer'].some(canCopy),'highlighted words');
 check(['#path','#notice','#savedPath','#chosen','#error'].every(canCopy),'text to copy');
 for(const opName of ['open','create','restore']){
  document.querySelector('[data-op="'+opName+'"]').click();
  check(!$('select').hidden,'select');fits();
  const field=$('path'),original=field.value;
  field.value='C:\\'+'文'.repeat(177);field.oninput();
  check(!$('review').disabled&&$('pathHint').textContent.includes('180 / 180'),'boundary');
  field.value+='x';field.oninput();
  check(!field.hasAttribute('maxlength')&&field.value.endsWith('x')&&field.value.length===181,'preserve paste');
  check($('review').disabled&&field.getAttribute('aria-invalid')==='true'&&$('pathHint').textContent.includes('too long'),'length warning');fits();
  field.dispatchEvent(new KeyboardEvent('keydown',{key:'Enter'}));await tick();
  check($('summary').hidden,'Enter cannot skip the length check');
  field.value=original;field.oninput();
  check(!$('review').disabled&&field.getAttribute('aria-invalid')==='false'&&!$('pathHint').textContent,'corrected path');
  $('browse').click();await tick();
  check(!$('tree').hidden&&!$('folders').querySelector('b'),'plain folder labels');fits();
  $('folders').firstChild.click();await tick();
  $('use').click();$('review').click();await tick();
  check($('chosen').textContent.endsWith('Photos')&&!$('summary').hidden,'summary');fits();
  check($('localNote').innerText.includes('even if automatic opening is off'),'privacy note');
  check($('finish').textContent==={open:'Open Vault',create:'Create Vault',restore:'Continue to Restore files'}[opName],'button '+opName);
  check($('added').hidden===(opName!=='open')&&!$('explain').textContent.includes('already'),'added items '+opName);
  $('edit').click();$('home').click()
 }
 // Create on a folder that already is a Vault offers to open it.
 document.querySelector('[data-op="create"]').click();
 check($('instructions').textContent.includes('Already have a Vault?'),'create hint');
 already=true;$('review').click();await tick();fits();
 check(asked==='create'&&$('heading').textContent==='Open this Vault?'&&$('finish').textContent==='Open Vault','offer to open');
 check($('explain').textContent.startsWith('This folder already is a Vault. Nothing has to be deleted.'),'nothing deleted');
 check(!$('added').hidden&&$('added').textContent.includes('copy your old settings')&&$('space').textContent.startsWith('Existing folder'),'added items');
 $('edit').click();
 check(!$('select').hidden&&$('operation').textContent==='Create a Vault','back to create');
 known=true;$('review').click();await tick();
 check($('added').hidden&&$('finish').textContent==='Open Vault','known settings');
 $('edit').click();already=known=false;$('review').click();await tick();
 check($('heading').textContent==='Create your Vault here?'&&$('finish').textContent==='Create Vault'&&$('added').hidden&&!$('explain').textContent.includes('already'),'a new folder after that');
 $('edit').click();$('home').click();
 check(!$('forget').hidden&&!$('resume').hidden,'recent controls');
 $('resume').click();await tick();
 check($('chosen').textContent===saved,'recent path');
 $('auto').checked=true;$('edit').click();$('home').click();
 $('forget').click();await tick();fits();
 check(document.activeElement===$('privacyTitle')&&$('savedPath').textContent===saved,'review focus and path');
 check($('opening').textContent.includes('Automatic opening will stop')&&!confirmed,'scope');
 const notice=$('privacy').innerText;
 for(const label of ['history','downloads in progress','verification records','backups','stay in place','Other records can still contain the path'])
   check(notice.includes(label),'forget scope '+label);
 document.dispatchEvent(new KeyboardEvent('keydown',{key:'Escape'}));await tick();
 check(canceled===1&&document.activeElement===$('forget')&&!confirmed,'Escape');
 $('forget').click();await tick();$('cancelForget').click();await tick();
 check(canceled===2&&!confirmed&&$('savedPath').textContent==='','cancel');
 unavailable=true;fail=true;
 $('forget').click();await tick();$('confirmForget').click();await tick();
 check(!confirmed&&$('error').textContent==='Changed record'&&$('privacy').hidden,'stale');
 check($('resume').hidden&&!$('forget').hidden,'unavailable controls');fits();
 fail=false;$('forget').click();await tick();$('confirmForget').click();await tick();
 check(confirmed&&$('recent').hidden&&!$('forgotten').hidden,'forget');fits();
 check(!document.body.textContent.includes(saved)&&!$('path').value&&!$('auto').checked,'cleared drafts');
 document.querySelector('[data-op="open"]').click();
 check($('path').value==='C:\\'&&$('forgotten').hidden,'fresh open');
 document.title='passed'
})().catch(e=>document.title=e.message)
"""

with tempfile.TemporaryDirectory(prefix='ov-layout-',ignore_cleanup_errors=True) as td:
    temp=Path(td)
    def render(width,action,save=False,name='Welcome'):
        body=page.replace('</body>','<script>'+mock+read('session.js')+read('welcome.js')+action+'</script></body>')
        frame=temp/'page.html'
        frame.write_text('<!doctype html><title>pending</title><style>body{margin:0;background:#101115}iframe{border:0;display:block}</style>'
          +f'<iframe width="{width}" height="824" srcdoc="{escape(body,quote=True)}"></iframe>'
          +'<script>setTimeout(()=>document.title=document.querySelector("iframe").contentDocument.title,2000)</script>',encoding='utf8')
        option='--dump-dom' if not save else '--screenshot='+str(root/'local'/f'{name}-{width}.png')
        args=[chrome,'--headless=new','--user-data-dir='+str(temp/'profile'),'--disable-background-networking',
            '--disable-extensions','--disable-sync','--disable-component-update','--disable-default-apps',
            '--no-first-run','--no-default-browser-check','--no-proxy-server','--host-resolver-rules=MAP * ~NOTFOUND',
            '--disable-gpu','--force-device-scale-factor=1','--window-size='+str(width)+',824','--virtual-time-budget=2800',option,frame.as_uri()]
        proc=subprocess.run(args,capture_output=True,timeout=40,check=True,creationflags=subprocess.CREATE_NO_WINDOW)
        if not save:
            title=proc.stdout.split(b'<title>',1)[-1].split(b'</title>')[0][:140]
            assert title==b'passed',(width,title)
            print(width,'welcome, browse, review, cancel, stale and forget passed',flush=True)
    for width in [1280,820,390,320]:
        render(width,tests)
        if '--preview' in sys.argv and width in (390,1280):
            render(width,'',True)
            render(width,"already=true;setTimeout(()=>{document.querySelector('[data-op=\"create\"]').click();$('review').click()},100)",True,'Existing')

    mock+=r"""
const before=window.fetch;
let stops=0;
window.fetch=async(url,opts)=>{
 const response=await before(url,opts);
 response.headers=new Headers({'X-Vault-Session':'a'.repeat(32)});
 if(opts?.method==='POST'&&JSON.parse(opts.body).action==='quit'){
    if(opts.headers['X-Vault-Session']!=='a'.repeat(32)||opts.headers['X-Vault']!=='sample')throw Error('wrong setup headers');
    stops++;response.json=async()=>({ok:true})
 }
 return response
};
"""
    for width in [1280,320]:
        render(width,r"""
setTimeout(async()=>{
 try{
   const must=(v,m)=>{if(!v)throw Error(m)};
   must($('sessionStrip').innerText.includes('Browser setup'),'setup notice');
   $('sessionStrip').querySelector('button').click();
   must($('sessionStop').open&&document.activeElement===$('sessionKeep'),'setup confirm');
   must(document.documentElement.scrollWidth<=innerWidth&&$('sessionStop').scrollWidth<=$('sessionStop').clientWidth+1,'width');
   $('sessionKeep').click();must(!stops&&!$('sessionStop').open,'cancel');
   $('sessionStrip').querySelector('button').click();
   $('sessionConfirm').click();await new Promise(r=>setTimeout(r,100));
   must(stops===1&&browserSession.ended&&$('sessionEnd').innerText.includes('Stop requested'),'setup stopped');
   document.title='passed'
 }catch(e){document.title='Failed '+e.message}
},100)
""")
    print('Browser setup notice, confirmation, cancellation and stop passed')
