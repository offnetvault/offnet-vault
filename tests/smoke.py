"""Isolated integration checks. No POST is sent to an existing Vault.
Run with --live to use public discovery endpoints and one small open archive.
The temporary root intentionally contains only a fixture and a catalog.
"""
import hashlib, json, sqlite3, pathlib, shutil, socket, subprocess, sys, tempfile, time, urllib.error, urllib.request
sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
from browser_access import browser_client

project = pathlib.Path(__file__).resolve().parents[1]
binpath = project / "target" / ("debug" if "--debug" in sys.argv else "release") / "offline-vault.exe"
live = "--live" in sys.argv
with tempfile.TemporaryDirectory(prefix="offline-vault-smoke-") as folder:
    tmp = pathlib.Path(folder)
    root = tmp / "test"; kit = root / "Kit"
    kit.mkdir(parents=True)
    shutil.copyfile(project/"assets/catalog.json",kit/"catalog.json")
    with socket.socket() as sock:
        sock.bind(("127.0.0.1",0)); port=sock.getsockname()[1]
    base=f"http://127.0.0.1:{port}"
    # All test harness traffic is directed to the child on 127.0.0.1.
    # Avoid system proxy discovery delaying the interrupted-job timing test.
    client=None
    def request(path,body=None,origin=base):
        req=urllib.request.Request(base+path)
        if body is not None:
            req.data=json.dumps(body).encode()
            req.add_header("Origin",origin)
            req.add_header("X-Vault",cat["key"])
            req.add_header("Content-Type","application/json")
        with client.open(req,timeout=75) as rep:
            if 'application/json' in rep.headers.get('Content-Type',''):return json.load(rep)
            return rep.read()
    def post(action,**fields):return request("/api/action",{"action":action,**fields})
    def approved(action,**fields):
        token=post('reviewDownload',**fields)['token']
        return post(action,**fields,approved=True,token=token)
    def start(preview=False):
        global proc,cat,client
        proc=subprocess.Popen([binpath,"--state",tmp/"db","--root",root,"--port",str(port)]+(["--preview"] if preview else []),stdout=subprocess.PIPE,creationflags=getattr(subprocess,'CREATE_NO_WINDOW',0))
        client=browser_client(proc,base)
        for _ in range(100):
            assert proc.poll() is None
            try:
                cat=request("/api/catalog");break
            except urllib.error.URLError: time.sleep(.05)
        else:raise AssertionError("Server did not start")
        assert pathlib.Path(request("/api/status")["root"]).resolve()==root
    def wait():
        for _ in range(500):
            job=request("/api/status")["job"]
            if not job['active']:return job
            time.sleep(.2)
        raise AssertionError('Job timeout')
    def blocked(fn,code):
        try:fn()
        except urllib.error.HTTPError as ex:assert ex.code==code,(ex.code,ex.read())
        else:raise AssertionError('Request was not rejected')
    start()
    try:
        assert len(cat["items"])==91
        # Synthetic data only. No model directories are inspected.
        def local_match(body, token=cat['key'], origin=base, approval='sha256'):
            req=urllib.request.Request(base+'/api/model-hash',data=body,headers={'Origin':origin,
                'X-Vault':token,'X-Vault-File-Check':approval,'Content-Type':'application/octet-stream'})
            with client.open(req,timeout=15) as response:return json.load(response)
        sample=bytes(range(256))*32768
        assert local_match(sample)=={'size':len(sample),'sha256':hashlib.sha256(sample).hexdigest()}
        blocked(lambda:local_match(b'x',token='wrong'),403)
        blocked(lambda:local_match(b'x',origin='http://example.invalid'),403)
        blocked(lambda:local_match(b'x',approval='no'),400)
        blocked(lambda:local_match(b''),400)
        assert request('/api/catalog')['ui']==cat['ui']
        print('Local file hashing and origin, session and explicit action checks passed',flush=True)
        # Cover endpoints operate only on this isolated settings database.
        pic=bytes.fromhex("89504e470d0a1a0a0000000d4948445200000001000000010804000000b51c0c020000000b4944415478da6364f80f00010501012718e3660000000049454e44ae426082")
        def cover_request(buf,rev=0,choice='upload',key=None):
            path='/api/covers?id=q38&scope=item&choice='+choice+'&x=61&y=23&replace=false&revision='+str(rev)
            req=urllib.request.Request(base+path,data=buf,headers={'X-Vault':cat['key'] if key is None else key,'Origin':base,'Content-Type':'application/octet-stream'})
            with client.open(req,timeout=10) as r:return json.load(r)
        blocked(lambda:cover_request(pic,key='wrong'),403)
        blocked(lambda:cover_request(b'<svg></svg>'),400)
        covers=cover_request(pic)
        image_path='/api/covers/'+hashlib.sha256(pic).hexdigest()
        assert request(image_path)==pic and covers['revision']==1 and covers['bytes']==len(pic)
        assert covers['choices']['q38']['x']==61 and cat['covers']['choices']=={}
        blocked(lambda:cover_request(b'',choice='reset'),400)
        blocked(lambda:cover_request(pic,1,'reset'),400)
        assert request('/api/catalog')['covers']==covers
        assert cat['ui'].get('covers') is None
        views=dict(groups=[dict(name='Study',ids=['q38','devdocs-6','extra-'+'b'*24])],
                   views=[dict(name='Qwen variants',page='ai',family='Qwen',filter='missing',sort='small',query='q8')])
        recent=dict(paused=False,rows=[dict(id="books",at=123,article=dict(title="Sample",path="A/Example",position=6000)),dict(id="extra-"+"a"*24,at=122)])
        post('save',key='libraryRecent',value=recent)
        for bad in [dict(id="books",at=123,article=dict(title='x',path='../other',position=2)),
                    dict(id='q38',at=1,article=recent['rows'][0]['article']),dict(id='extra-short',at=123),
                    dict(id='books',at=222,article=dict(title='y',path='A/Page',position=11000))]:
            blocked(lambda:post('save',key='libraryRecent',value=dict(paused=False,rows=[bad])),400)
        blocked(lambda:post('save',key='libraryRecent',value=dict(paused=False,rows=recent['rows']*2)),400)
        post('save',key='libraryViews',value=views)
        blocked(lambda:post('save',key='libraryViews',value='x'*120000),400)
        assert request('/api/library')['rows']==[]
        assert len(request("/api/audit")["files"])==325
        assert request("/api/status")["mode"]=="offline"
        assert pathlib.Path(cat['settingsFile']).resolve()==(tmp/'db/vault.sqlite').resolve()
        for asset in ['trust.js','checks.js','checks.css','downloads.js','downloads.css','workspace.js','workspace.css']:
            assert request('/'+asset)==(project/'frontend'/asset).read_bytes()
        assert len(request('/components.json')['crates'])>150
        all_ids=[x['id'] for x in cat['items']]
        preview=post("reviewDownload",ids=all_ids)
        pins=[row for row in preview['files'] if row.get('githubPin')]
        assert len(pins)==26
        original=next(row for row in pins if row['item']=='kobold')
        target=original['githubPin']
        assert target['tag']=='v1.127' and target['endpoints'][1]=='https://api.github.com/repos/LostRuins/koboldcpp/releases/tags/v1.127'
        blocked(lambda:post('checkPinnedRelease',approved=True,id='kobold',source=original['asset']['url'],path=original['asset']['path'],digest=original['asset']['digest'],endpoints=target['endpoints']),400)
        assert len(preview['files'])==325 and sum(f['asset']['size'] for f in preview['files'])==1_360_806_523_973
        assert all(f['asset']['url'].startswith('https://') for f in preview['files'])
        exe=next(f for f in preview['files'] if f['asset']['path'].endswith('.exe'))
        assert exe['authenticode'] and not exe['complete']
        source=exe['asset']
        entry=next(x for x in cat['items'] if x['id']==exe['item'])
        index=entry['files'].index(source)
        args=dict(id=exe['item'],index=index,path=source['path'],source=source['url'],digest=source['digest'])
        dest=root/source['path']
        dest.parent.mkdir(parents=True,exist_ok=True)
        with dest.open('xb') as fp:fp.write(b'synthetic check')
        try:
            blocked(lambda:post('verifySigner',**dict(args,source=source['url']+'changed')),400)
            blocked(lambda:post('verifySigner',**dict(args,digest='0'*64)),400)
            blocked(lambda:post('verifySigner',**dict(args,path='other.exe')),400)
            assert post('verifySigner',**args)['status']=='wrong-file'
            assert not request('/api/status')['diagnosing']
            assert not request('/api/jobs')
        finally:dest.unlink()
        print("All 325 original source records and local signature guardrails passed",flush=True)
        assert request('/monitor.js')==(project/'frontend'/'monitor.js').read_bytes()
        assert request('/performance.js')==(project/'frontend'/'performance.js').read_bytes()
        assert request("/api/status")["performance"]==dict(connections=3,checks=4,readers=1)
        tuning=dict(connections=5,checks=3,readers=1)
        post("performance",profile=tuning)
        for bad in (dict(connections=0),dict(checks=9),dict(readers=4),dict(readers=1.5),dict(extra=True)):
            blocked(lambda:post("performance",profile={**tuning,**bad}),400)
        assert request("/api/status")["performance"]==tuning
        blocked(lambda:request("/api/action",{"action":"quit"},"https://example.org"),403)
        blocked(lambda:post('githubLocal',id='unlisted',op='guide',path='../other'),400)
        assert request('/snapshots.js')==(project/'frontend'/'snapshots.js').read_bytes()
        plan=dict(repo='Sample/Demo',commit='a'*40,reference='main',tag='v1',docs=['LICENSE','docs/Start here.md'],source=True)
        def plan_action(op='reviewPlan',value=plan,approved=False):
            return post('githubLocal',op=op,plan=value,approved=approved)
        review=plan_action()
        assert review['plan']==plan and review['unknown']==3
        assert review['metadataLimit']==6_000_000 and len(review['requests'])==8
        assert all(u.startswith('https://api.github.com/repos/Sample/Demo') for u in review['requests'])
        assert not any('docs/' in u or 'LICENSE' in u for u in review['requests'])
        blocked(lambda:post('reviewGithubPlan',plan=plan),400)
        blocked(lambda:post('checkGithubPlan',plan=plan,approved=True,token='wrong'),400)
        assert review['maximum']==512*1024**2+2*262144 and review['known']==0
        assert review['files'][1]['url']=='https://raw.githubusercontent.com/Sample/Demo/'+'a'*40+'/docs/Start%20here.md'
        assert pathlib.Path(review['files'][2]['destination'])==root/'Additions/GitHub/Snapshots/Sample/Demo'/('a'*40)/'source.zip'
        assert not (root/'Additions').exists()
        for invalid in [dict(commit='main'),dict(docs=['../evil.md']),dict(docs=['a.md','A.md']),
                        dict(url='https://other.invalid'),dict(repo='C:/path'),dict(reference='b'*40)]:
            blocked(lambda:plan_action(value=dict(plan,**invalid)),400)
            blocked(lambda:plan_action('savePlan',dict(plan,**invalid),True),400)
        blocked(lambda:plan_action('savePlan'),400)
        blocked(lambda:plan_action('downloadPlan',approved=True),400)
        assert request('/api/discover')['githubPlans']==[]
        assert plan_action('savePlan',approved=True)==[plan]
        assert plan_action('savePlan',approved=True)==[plan]
        revised=dict(plan,commit='b'*40)
        assert plan_action('savePlan',revised,True)==[revised,plan]
        blocked(lambda:plan_action('forgetPlan',revised),400)
        assert plan_action('forgetPlan',revised,True)==[plan]
        assert not request('/api/jobs') and not request('/api/discover')['extras']
        print('Offline GitHub plans validated commits, paths, limits and separate consent',flush=True)
        blocked(lambda:post('refresh',source='github'),400)
        blocked(lambda:post("fetch",ids=['books']),400)
        blocked(lambda:post("verify",ids=["../outside"]),400)
        blocked(lambda:post("verifySmart",ids=["../outside"]),400)
        blocked(lambda:post("dailyLimit",bytes=1),400)
        post("dailyLimit",bytes=120_000_000)
        assert request("/api/status")["planner"]["ceiling"]==120_000_000
        if "--fixture-drive" in sys.argv:
            assert root.drive.upper() in ("C:", "H:")
            report=post("driveInfo")
            assert set(report)=={"bus","model","health","link","limited"} and report["bus"],set(report)
            print("Read-only Windows fixture volume report excludes device IDs and hub paths",flush=True)
        assert b"function libraryScreen" in request("/study.js")
        assert request('/launch.js')==(project/'frontend'/'launch.js').read_bytes()
        assert 'tiny' in cat['launchable'] and 'embed' not in cat['launchable']
        assert request('/local.js')==(project/'frontend'/'local.js').read_bytes()
        assert b'/local.js' in request('/')
        blocked(lambda:post('reviewModel',id='tiny',backend='cpu'),400)
        blocked(lambda:post('reviewModel',id='wiki',backend='cpu'),400)
        blocked(lambda:post('reviewModel',id='tiny',backend='custom'),400)
        blocked(lambda:post('startModel',id='tiny',backend='cpu',token='wrong',consent=True),400)
        blocked(lambda:post('stopModel',session='unknown'),400)
        blocked(lambda:post('benchmarkModel',session='unknown',consent=True),400)
        before_pc=request('/api/status')
        pc=post("computer")
        assert set(pc)=={"threads","arch","ram","available","adapters","gpuScan"}
        assert 0<=pc['available']<=pc['ram'] and pc['ram']>0
        assert all(set(a)=={'dedicated','name'} for a in pc['adapters'])
        assert request('/api/status')['last']==before_pc['last']
        assert request('/api/status')['planner']['used']==0
        blocked(lambda:post('localModels',server='8080'),400)
        blocked(lambda:post('localModels',server='192.0.2.1',localConsent=True),400)
        blocked(lambda:post('localModels',server='4000',localConsent=True),400)
        print('Local hardware snapshot and model connection guards passed',flush=True)
        blocked(lambda:post("research",id="rg",question="tuples"),400)
        blocked(lambda:post("research",id="books",question="   "),400)
        blocked(lambda:post("askLocal",question="question",sources=[]),400)
        profiles=[dict(name="Test machine",pool="gpu",gb=24,reserve=6)]
        post("save",key="computerProfiles",value=profiles)
        if "--books" in sys.argv:
            # Read only two small, pinned books. All work happens in this temporary library.
            local_books=[]
            for book in ("devdocs-6","devdocs-7"):
                asset=next(it for it in cat["items"] if it['id']==book)["files"][0]
                assert asset["size"]<7_000_000 and asset["path"].endswith(".zim")
                dest=root/asset["path"]
                dest.parent.mkdir(parents=True,exist_ok=True)
                shutil.copyfile(pathlib.Path("X:/OfflineVault")/asset["path"],dest)
                assert hashlib.sha256(dest.read_bytes()).hexdigest()==asset["digest"]
                result=post("research",id=book,question="tuple",deep=True)
                assert result["scores"]==sorted(result["scores"],reverse=True)
                assert result['terms']==['tuple'] and len(result['sources'])<=6
                assert result["sources"],(book,result)
                source=result["sources"][0]
                assert source["id"]==book and "tuple" in source["excerpt"].lower()
                from urllib.parse import quote
                assert len(request("/book/"+book+"/"+quote(source["path"])))>100
                print("Opened an actual source from the copied",book,"book:",source["title"][:60],flush=True)
                # A changed extract must fail before any attempt to reach a model.
                try:
                    post("askLocal",question="tuple",localConsent=True,server="managed",
                         model="unavailable",sources=[dict(source,excerpt="changed passage")])
                    raise AssertionError("A changed passage should fail")
                except urllib.error.HTTPError as e:
                    assert e.code==400 and b"passage changed" in e.read()
                blocked(lambda:post("askLocal",question="tuple",localConsent=True,server="managed",compare=True,
                                    model="unused",sources=[source]),400)
                info=post("semanticInfo",id=book)
                assert info['total']>0 and not info['saved']
                blocked(lambda:post("semanticBatch",id=book,signature=info['signature'],pos=0,session="stale",consent=True),400)
                blocked(lambda:post("semanticClear",id=book,pos=0,signature=info['signature']),400)
                blocked(lambda:post("semanticSearch",books=[book],question="tuple",consent=True,session="stale"),400)
                local_books.append(dest)
            check=post('readerCheck')
            assert check['sample']['status']=='opened' and check['sample']['id']=='devdocs-6'
            assert all(row['status']=='match' for row in check['files'][1:])
            assert not check['temporary'] and not check['preview']
            # The native reader caches the last opened archive until the service exits.
            post("quit");proc.wait(timeout=8)
            for fixture in local_books:fixture.unlink()
            start()
        post("save",key="saved",value=["books"])
        x=next(x for x in cat["items"] if x['id']=='devdocs-6')
        f=x["files"][0]
        file=root/f["path"]
        part=file.with_name(file.name+"."+f['digest'][:12]+".part")
        file.parent.mkdir(parents=True,exist_ok=True)
        file.write_bytes(b'wrong')
        post('verify',ids=['devdocs-6'])
        assert wait()['error']
        assert file.read_bytes()==b'wrong'
        # Delete only this test's 5-byte known fixture under the random temp directory.
        file.unlink()
        post('quit');proc.wait(timeout=5);start()
        assert request("/api/status")["planner"]["ceiling"]==120_000_000
        post("dailyLimit",bytes=0)
        assert cat["ui"]["libraryViews"]==views and cat['ui']['libraryRecent']==recent
        assert request('/api/discover')['githubPlans']==[plan]
        assert cat['covers']==covers and request(image_path)==pic
        assert cover_request(b'',1,'reset')['bytes']==0
        blocked(lambda:request(image_path),404)
        assert cat["ui"]["computerProfiles"]==profiles
        assert request("/api/status")["performance"]==tuning
        assert cat['ui']['saved']==["books"] and request('/api/status')['last']['ids']==['devdocs-6']
        print('Offline, host protection, durable queue, conflict handling and restart passed',flush=True)
        assert b"function showSchedule" in request("/planner.js")
        page={"id":"books","path":"A/Example","title":"Example"}
        incoming={"saved":["devdocs-6"],"pick":["books","rg"],"articles":[page]}
        merged=post('mergePrefs',value=incoming)
        assert merged['saved']==['books','devdocs-6'] and merged['articles']==[page]
        assert post("mergePrefs",value=incoming)==merged
        blocked(lambda:post('mergePrefs',value=dict(incoming,saved=["rg"],articles=[dict(page,path="../unsafe")])),400)
        assert request("/api/catalog")["ui"]["saved"]==merged["saved"]
        applied=post('mergePrefs',value=dict(incoming,light=False,view="list"))
        assert applied['light'] is False and applied['view']=="list"
        blocked(lambda:post('mergePrefs',value=dict(incoming,light=True,view='bad',saved=['rg'])),400)
        blocked(lambda:post('mergePrefs',value=dict(incoming,light=1)),400)
        for field in ['lastQueue','mode','plan','unknown']:
            blocked(lambda:post('mergePrefs',value=dict(incoming,**{field:[]})),400)
        now=request("/api/catalog")["ui"]
        assert now["view"]=="list" and now["light"] is False and now["saved"]==merged["saved"]
        assert len(request("/api/jobs"))==1
        def portable(value,approved=True,fingerprint=cat["fingerprint"]):
            return post("mergePortable",value=value,approved=approved,catalog=fingerprint)
        for invalid in [{"libraryRecent":recent},{"pick":["books"]},{"lastQueue":[]},{"root":"C:"},{"mode":"online"},{"saved":["rg"],"additionStars":["extra-"+"a"*24]},{"view":"grid","articles":[dict(page,path="../bad")]},{"saved":["rg"],"light":"false"}]:
            blocked(lambda:portable(invalid),400)
        blocked(lambda:portable({"light":True},False),400)
        blocked(lambda:portable({"light":True},True,"other"),400)
        assert request("/api/catalog")["ui"]==now
        assert portable({"view":"compact"})=={"view":"compact"}
        assert portable({"articles":[page],"view":"list"})=={"articles":[page],"view":"list"}
        assert request("/api/catalog")["ui"]==now and len(request("/api/jobs"))==1
        print("Atomic import, portable settings, deduplication and invalid path rollback passed",flush=True)
        # Simulate losing the process while reading an actual multi-item job.
        # Only synthetic files inside this process's new temporary root are used.
        big=next(t for t in cat["items"] if len(t["files"])==1 and 500_000_000<t["bytes"]<1_600_000_000)
        testfile=root/big["files"][0]["path"]
        testfile.parent.mkdir(parents=True,exist_ok=True)
        with testfile.open('xb') as fp: fp.truncate(big["bytes"])
        with file.open('xb') as fp: fp.truncate(f["size"])
        blocked(lambda:post('diagnose',readDrive='yes'),400)
        before=request("/api/status")
        local=post('diagnose',readDrive=True)
        print("Generated 32 MiB, median MB/s for SHA-256, one block worker and",local["profile"]["checks"],"block workers:",[round(local[k]/1e6) for k in ("full","one","parallel")],flush=True)
        assert local["bytes"]==32*1024*1024 and local["read"]["rate"]>0
        assert local["read"]["file"] in (testfile.name,file.name)
        assert local['read']['direct'] and local['read']['passes']==[local['read']['rate']]
        assert local['read']['bytes']==32*1024*1024 and not local['comparison']
        blocked(lambda:post('diagnose',readDrive=False,compareDrive=True),400)
        multi=post('diagnose',readDrive=True,compareDrive=True)
        sample=multi['read']
        assert multi['comparison'] and sample['direct'] and sample['bytes']==256*1024*1024
        assert len(sample['passes'])==3 and sample['rate']==sorted(sample['passes'])[1]>0
        print('Direct file reads, opt-in comparison and three-pass median passed',flush=True)
        assert all(local[k]>0 for k in ("one","parallel","full"))
        after=request("/api/status")
        assert not after["diagnosing"] and after["performance"]==before["performance"]
        assert after["last"]==before["last"] and after["summary"]==before["summary"]
        assert after["mode"]=="offline" and after["planner"]["used"]==0
        print("Local speed test sampled a generated file without changing jobs, settings or verification marks",flush=True)
        selected=[big["id"],x["id"]]
        post('verify',ids=selected)
        for _ in range(100):
            task=request("/api/status")["job"]
            if task["active"] and task["current"]==selected[0] and task["checked"]>270_000_000:
                assert task["count"]==2
                proc.kill();proc.wait(timeout=10)
                break
            time.sleep(.01)
        else: raise AssertionError("Missed active verification worker")
        start()
        assert cat["ui"]["pick"]==["books","rg"] and cat["ui"]["articles"]==[page]
        assert cat["ui"]["view"]=="list" and cat["ui"]["light"] is False
        assert cat["ui"]["libraryViews"]==views and cat['ui']['libraryRecent']==recent
        job=wait()
        history=request("/api/jobs")
        assert job["error"] and job["index"]==2,job
        assert job["saved_reads"]>=256*1024**2,job
        print("Recovered",job["saved_reads"],"bytes within the interrupted SHA-256 file",flush=True)
        assert request("/api/audit")["checks"]["recent"][0]["ok"] is False
        snapshot=request("/api/queue/"+str(history[0]["seq"]))
        assert snapshot["kind"]=="verify" and [f["id"] for f in snapshot["files"]]==selected
        assert all(f["state"]=="damaged" for f in snapshot["files"])
        old=request("/api/queue/"+str(history[1]["seq"]))
        assert old["files"][0]["state"]=="interrupted"
        assert [row["state"] for row in history[:2]]==["error","interrupted"],history
        assert all(row["ids"]==selected for row in history[:2])
        print("Killed a running verifier, recovered both IDs in order and detected damaged fixtures",flush=True)
        # Manual pause stays paused across a clean restart. A new scan never
        # inherits a stale confirmation. All data belongs to the temporary root.
        post("verifySmart",ids=selected)
        post("pause")
        wait()
        paused=request("/api/status")["last"]
        assert paused["smart"] is True
        assert paused["state"]=="paused" and paused["scan"]=={"files":0,"bytes":0}
        post("quit");proc.wait(timeout=6);start()
        assert request("/api/status")["last"]==paused
        assert not request("/api/status")["job"]["active"]
        blocked(lambda:post("resumeScan",ids=selected[::-1],seq=paused["seq"]),400)
        blocked(lambda:post("resumeScan",ids=selected,seq=paused["seq"]-1),400)
        post("resumeScan",ids=selected,seq=paused["seq"])
        resumed=wait()
        assert resumed["smart"] is True
        assert resumed["error"] and resumed["index"]==2 and resumed["reused"]==0
        blocked(lambda:post("resumeScan",ids=selected,seq=paused["seq"]),400)
        assert request("/api/status")["planner"]["used"]==0
        after_pause=request("/api/jobs")
        assert [row["state"] for row in after_pause[:2]]==["error","paused"]
        assert all(row["ids"]==selected for row in after_pause[:2])
        assert after_pause[2:]==history
        history=after_pause
        print("Paused offline scan survived restart and rejected stale or reordered reviews",flush=True)
        # Test future window persistence and suspension. Only existing synthetic files are used.
        minute=request("/api/status")["planner"]["minute"]
        future=dict(ids=selected,**{"from":(minute+60)%1440},until=(minute+120)%1440,daily=200_000_000)
        blocked(lambda:approved("schedule",plan=future),400)
        post("settings",mode="restricted",cap=1_000_000)
        blocked(lambda:approved("schedule",plan=dict(future,ids=["unknown"])),400)
        blocked(lambda:approved("schedule",plan=dict(future,ids=selected*2)),400)
        blocked(lambda:post("fetch",ids=selected),400)
        blocked(lambda:post("schedule",plan=future),400)
        blocked(lambda:post("reviewDownload",ids=selected,plan=future),400)
        view=post("reviewDownload",plan=future)
        assert view["files"] and view["ids"]==selected and view["plan"]["daily"]==future["daily"]
        assert all(pathlib.Path(f["destination"]).is_relative_to(root) for f in view["files"])
        assert all(f["asset"]["url"].startswith("https://") and f["asset"]["digest"] for f in view["files"])
        evidence=post("fileEvidence",ids=selected[:1])
        assert evidence["files"] and "token" not in evidence
        blocked(lambda:post("schedule",plan=dict(future,daily=0),approved=True,token=view["token"]),400)
        stale=post("reviewDownload",plan=future)["token"]
        blocked(lambda:post("schedule",plan=dict(future,ids=selected[::-1]),approved=True,token=stale),400)
        first=post("reviewDownload",plan=future)["token"]
        second=post("reviewDownload",plan=future)["token"]
        blocked(lambda:post("schedule",plan=future,approved=True,token=first),400)
        assert first!=second and request("/api/status")["planner"]["plan"] is None and request("/api/jobs")==history
        mode_token=post("reviewDownload",plan=future)["token"]
        post("settings",mode="restricted",cap=2_000_000)
        blocked(lambda:post("schedule",plan=future,approved=True,token=mode_token),400)
        post("settings",mode="restricted",cap=1_000_000)
        token=post("reviewDownload",plan=future)["token"]
        post("schedule",plan=future,approved=True,token=token)
        post("cancelSchedule")
        blocked(lambda:post("schedule",plan=future,approved=True,token=token),400)
        approved("schedule",plan=future)
        blocked(lambda:approved("schedule",plan=future),400)
        print("Download review, evidence, changed schedule, ordering and one-use consent passed",flush=True)
        post('quit');proc.wait(timeout=6);start()
        assert request("/api/status")["planner"]["plan"]==dict(future,paused=False)
        post("settings",mode="offline",cap=0)
        post("settings",mode="restricted",cap=0)
        assert request("/api/status")["planner"]["plan"]["paused"]
        post("cancelSchedule")
        # Known checksum conflicts must suspend even when lengths look correct.
        active=dict(future,**{"from":(minute-4)%1440},until=(minute+15)%1440)
        approved("schedule",plan=active)
        time.sleep(8.6)
        assert request("/api/status")["planner"]["plan"]["paused"]
        assert request("/api/jobs")==history
        post("cancelSchedule")
        # Use a separate, unmarked pair for a skip-by-size test.
        pair=[t for t in cat["items"] if len(t["files"])==1 and t["id"] not in selected and t["bytes"]<5_000_000][:2]
        selected=[t["id"] for t in pair]
        assert len(pair)==2
        for item in pair:
            dest=root/item["files"][0]["path"]
            dest.parent.mkdir(parents=True,exist_ok=True)
            with dest.open("xb") as fp:fp.truncate(item["bytes"])
        assert all(request("/api/status")["stats"][k]["state"]=="ready" for k in selected)
        approved("schedule",plan=dict(active,ids=selected))
        time.sleep(8.6)
        wait()
        history=request("/api/jobs")
        assert history[0]["kind"]=="schedule" and history[0]["ids"]==selected and history[0]["state"]=="complete",history
        assert request("/api/status")["planner"]["used"]==0
        post("settings",mode="offline",cap=0)
        print("Daily schedule survived restart, stayed paused after Offline, and skipped existing files in a new window",flush=True)
        if live:
            testfile.unlink()
            file.unlink()
            post('settings',mode='online',cap=0)
            for k in ('models','github'):
                try:
                    info=post("refresh",approved=True,source=k,term='Qwen' if k=='models' else 'rust')
                    print(k,len(info['items']),'results',flush=True)
                except urllib.error.HTTPError as err:print('Feed error',k,err.read()[:200],flush=True)
            try:
                release=post('release',approved=True,source='github',repo='BurntSushi/ripgrep')
                opts=release['options']
                print('GitHub release review',len(opts),'assets',flush=True)
                if opts:
                    post('addRelease',key=opts[0]['id'],review=release['token'])
                    assert len(request('/api/discover')['extras'])==1
                    assert len(request('/api/audit')['files'])==325
            except urllib.error.HTTPError as err:print('Release error',err.read()[:200],flush=True)
            post('settings',mode='restricted',cap=2_000_000)
            blocked(lambda:post('refresh',source='models'),400)
            assert f["size"]<6_000_000
            with (pathlib.Path('X:/OfflineVault')/f["path"]).open('rb') as fp:
                prefix=fp.read(4*1024*1024+913)
            assert len(prefix)<f['size']
            part.write_bytes(prefix)
            approved('fetch',ids=['devdocs-6'])
            j=wait()
            assert not j['error'],j['message']
            assert file.read_bytes().startswith(prefix) and hashlib.sha256(file.read_bytes()).hexdigest()==f['digest']
            post('verify',ids=['devdocs-6'])
            assert not wait()['error']
            assert request('/api/status')['summary']['verified']==1
            assert len(request('/api/search?id=devdocs-6&q=tuple&full=1')['results'])>0
            assert len(request('/book/devdocs-6/c-api/tuple'))>100
            print('Live unaligned resume, SHA-256, recheck and native reader passed')
            # Emulate an interruption between processing the last file and recording job completion.
            post('quit');proc.wait(timeout=8)
            db=sqlite3.connect(tmp/'db'/'vault.sqlite')
            db.execute("UPDATE transfers SET state='running' WHERE seq=(SELECT MAX(seq) FROM transfers)")
            db.commit();db.close()
            start()
            assert not wait()['error']
            fresh=request('/api/status')
            assert fresh['last']['state']=='complete' and fresh['last']['kind']=='verify'
            assert fresh['mode']=='restricted' and fresh['cap']==2_000_000
            print('Interrupted verification recovered on relaunch with saved bandwidth settings')
            old=file.read_bytes()
            damaged=old[:-1]+bytes([old[-1]^1])
            file.write_bytes(damaged)
            post('verify',ids=['devdocs-6'])
            assert wait()['error'] and request('/api/status')['summary']['conflict']==1
            idx=next(i for i,r in enumerate(request('/api/audit')['files']) if r['path']==f['path'])
            approved('fetch',ids=['restore:'+str(idx)])
            repair=wait()
            assert not repair['error'],repair
            assert file.read_bytes()==damaged
            assert (root/'Repairs'/f['path']).read_bytes()==old
            print('Damaged final block replaced in a verified separate copy. Original preserved.')
            # A small original GitHub asset exercises non-ZIM redirects and pause.
            pick=next(x for x in cat['items'] if x['id']=='rg')
            assert pick['bytes']<3_000_000
            post('settings',mode='restricted',cap=100_000)
            approved('fetch',ids=['rg'])
            for i in range(120):
                status=request('/api/status')
                if status['stats']['rg']['n']>0 or not status['job']['active']:break
                time.sleep(.1)
            assert status['job']['active'] and status['stats']['rg']['n']>0,status['job']
            post('settings',mode='offline',cap=0)
            assert wait()['message'].startswith('Paused')
            saved=request('/api/status')['stats']['rg']['n']
            assert saved>0
            post('settings',mode='restricted',cap=0)
            approved('fetch',ids=['rg'])
            final=wait()
            assert not final['error'],final
            assert request('/api/status')['stats']['rg']['verified']
            print('Direct GitHub asset pause via offline switch, restart and digest passed')
        post('quit');proc.wait(timeout=6)
        # A paused download that the owner cancels: only its own leftover goes.
        given_up=next(x for x in cat['items'] if x['id']=='gem26')
        f=given_up['files'][0];dest=root/f['path']
        leftover=dest.with_name(dest.name+'.'+f['digest'][:12]+'.part')
        leftover.parent.mkdir(parents=True,exist_ok=True)
        leftover.write_bytes(bytes(70_001))
        neighbor=leftover.with_name('my own file.txt');neighbor.write_bytes(b'keep')
        db=sqlite3.connect(tmp/'db'/'vault.sqlite')
        seq=db.execute("INSERT INTO transfers(created,kind,ids,state) VALUES(unixepoch(),'fetch','[\"gem26\"]','paused')").lastrowid
        db.execute("INSERT INTO queue_files(seq,pos,item,path,size,state,note,retries) VALUES(?,0,'gem26',?,?,'paused','',0)",[seq,f['path'],f['size']])
        db.commit();db.close()
        # Persist an isolated folder across service restarts. No drive or live profile is modified.
        start()
        status=request('/api/status')
        assert status['last']['state']=='paused' and status['stats']['gem26']['n']==70_001
        wanted=dict(id='gem26',bytes=70_001,finished=0)
        blocked(lambda:post('cancelDownload',**wanted),400)
        blocked(lambda:post('cancelDownload',**dict(wanted,bytes=70_000),approved=True),400)
        blocked(lambda:post('cancelDownload',**dict(wanted,id='../gem26'),approved=True),400)
        assert leftover.stat().st_size==70_001
        assert post('cancelDownload',**wanted,approved=True)['bytes']==70_001
        def cancelled():
            status=request('/api/status')
            assert not leftover.exists() and neighbor.read_bytes()==b'keep'
            assert status['last']['state']=='cancelled' and status['stats']['gem26']['state']=='missing' and not status['job']['active']
            assert request('/api/queue/'+str(seq))['files'][0]['state']=='cancelled'
        cancelled()
        storage=post('locations')
        assert len(storage['places'])==1 and not storage['readOnly']
        local=tmp/'scratch-storage'
        proposal=dict(op='register',path=str(local))
        review=post('reviewLocation',**proposal)
        assert not local.exists()
        blocked(lambda:post('saveLocation',op='register',path=str(tmp/'other'),approved=True,token=review['token']),400)
        assert not local.exists() and not (tmp/'other').exists()
        review=post('reviewLocation',**proposal)
        place=post('saveLocation',**proposal,approved=True,token=review['token'])['places'][1]
        assert place['connected'] and local.is_dir()
        change=dict(op='default',role='GitHub',key=place['key'])
        approval=post('reviewLocation',**change)
        post('saveLocation',**change,approved=True,token=approval['token'])
        post('quit');proc.wait(timeout=6)
        start()
        cancelled()
        print('A cancelled download deleted only its own leftover and stayed gone after a restart',flush=True)
        storage=post('locations')
        assert storage['defaults']=={'GitHub':place['key']} and storage['places'][1]['connected']
        assert pathlib.Path(plan_action()['files'][0]['destination']).is_relative_to(local)
        marker=local/'.offline-vault-location'
        token=marker.read_bytes()
        marker.write_bytes(b'0'*len(token))
        assert not post('locations')['places'][1]['connected']
        blocked(lambda:post('reviewLocation',**change),400)
        blocked(lambda:plan_action(),400)
        marker.write_bytes(token)
        assert post('locations')['places'][1]['connected']
        print('Storage review, restart and changed marker passed',flush=True)
        post('quit');proc.wait(timeout=6)
        start(preview=True)
        assert plan_action()['plan']==plan
        blocked(lambda:post('reviewGithubPlan',plan=plan),400)
        blocked(lambda:post('checkGithubPlan',plan=plan,approved=True,token='wrong'),400)
        blocked(lambda:plan_action('savePlan',approved=True),400)
        blocked(lambda:plan_action('forgetPlan',approved=True),400)
        before_app_check=request('/api/catalog')['ui']
        components=post('appFiles')
        assert components['version']==cat['version'] and len(components['files'])==7
        assert 'sample' not in components and all('path' not in row for row in components['files'])
        assert request('/api/catalog')['ui']==before_app_check
        assert post('locations')['readOnly']
        blocked(lambda:post('reviewLocation',**change),400)
        status=request('/api/status')
        assert status['preview'] and status['mode']=='offline' and not status['job']['active']
        blocked(lambda:post('alerts',op='snooze',minutes=60),400)
        blocked(lambda:post('alerts',op='save',value={}),400)
        blocked(lambda:post('save',key='notificationSettings',value={}),400)
        blocked(lambda:post('save',key='firstTour',value='completed'),400)
        blocked(lambda:post('mergePortable',approved=True,catalog=cat['fingerprint'],value={'light':True}),400)
        import tomllib
        expected=tomllib.loads((project/'Cargo.toml').read_text(encoding='utf-8'))['package']['version']
        assert request('/api/catalog')['version']==expected
        assert request('/semantic.js')==(project/'frontend'/'semantic.js').read_bytes()
        for action in ['semanticInfo','semanticBatch','semanticSearch','semanticClear']:
            blocked(lambda:post(action,id='devdocs-6',consent=True,session='stale'),400)
        rows=request('/api/recovery')
        assert 'rows' in rows and rows['summary']==request('/api/status')['summary']
        blocked(lambda:post('restoreMissing',index=0,confirm=True,token='invalid'),400)
        blocked(lambda:post('restoreReview',index=-1),400)
        if not live: assert request('/api/status')['observed']['files']==0
        for screen in ('dashboard.js','forecast.js'):
            assert request('/'+screen)==(project/'frontend'/screen).read_bytes()
        assert request('/finder.js')==(project/'frontend'/'finder.js').read_bytes()
        assert request('/finder.css')==(project/'frontend'/'finder.css').read_bytes()
        assert request('/discovery.js')==(project/'frontend'/'discovery.js').read_bytes()
        assert request('/generations.js')==(project/'frontend'/'generations.js').read_bytes()
        assert request('/newer.js')==(project/'frontend'/'newer.js').read_bytes()
        initial_feed=request('/api/discover')
        lines=initial_feed['generations']
        assert len(lines)==8
        qwen=next(x for x in lines if x['name']=='Qwen')
        assert qwen['entries'][0]['version']=='4' and all(x.get('id') for x in qwen['entries'])
        assert initial_feed['observations']==initial_feed['reviews']==initial_feed['searches']==[]
        # Nothing was asked yet, so nothing may look current or newer.
        newer=initial_feed['newer']
        assert len(newer)==60 and all(x['state']=='unchecked' and x['at'] is None and not x['files'] for x in newer)
        assert request('/api/library')['newer']==[]
        blocked(lambda:post('checkSource',source='models',repo='owner/project'),400)
        blocked(lambda:post('release',source='github',repo='owner/project'),400)
        blocked(lambda:post('addRelease',key='extra-invalid',review='stale'),400)
        assert request('/backup.js')==(project/'frontend'/'backup.js').read_bytes()
        assert root.drive[0].upper() not in post('restoreDrives')['drives']
        blocked(lambda:post('restoreSets',drive='../outside'),400)
        blocked(lambda:post('restoreSets',drive=root.drive[0].upper()),400)
        blocked(lambda:post('restorePreview',drive='../outside',id='broken',serial=2),400)
        blocked(lambda:post('restoreDrives',path='drive'),400)
        blocked(lambda:post('planRestore',selection={'drive':'Z','serial':0,'groups':[0],'fresh':False,'id':'a'*64}),400)
        blocked(lambda:post('applyRestore',selection={'drive':'Z','serial':0,'groups':[0],'fresh':False,'id':'a'*64},approved=True,token='no'),400)
        assert request('/restore.js')==(project/'frontend'/'restore.js').read_bytes()
        options=post('backupInfo')
        assert options['history']==[] and isinstance(options['additions'],list) and root.drive[0].upper() not in options['drives']
        invalid={'drive':'../outside','indices':[0],'reader':False}
        blocked(lambda:post('backupReview',selection=invalid),400)
        blocked(lambda:post('backupReview',selection=dict(invalid,drive=root.drive[0].upper())),400)
        blocked(lambda:post('backupStart',selection=invalid,token='blocked'),400)
        assert not (root/"OfflineVault-Backup").exists()
        print('Backup preview rejects arbitrary paths, same-volume destinations and writes',flush=True)
        art=request('/art.js')
        assert art==(project/'frontend'/'art.js').read_bytes()
        assert all(method not in art for method in (b'getImageData',b'putImageData',b'toDataURL',b'toBlob'))
        post('performance',profile=dict(connections=6,checks=8,readers=3))
        result=post('diagnose',readDrive=False)
        assert result["read"] is None and result["profile"]["checks"]==8 and result["full"]>0
        assert request('/api/status')['mode']=='offline'
        blocked(lambda:post('settings',mode='restricted',cap=0),400)
        blocked(lambda:post('fetch',ids=['books']),400)
        assert post('computer')['ram']>0
        blocked(lambda:post('startModel',id='tiny',backend='cpu',token='wrong',consent=True),400)
        blocked(lambda:post('benchmarkModel',session='unknown',consent=True),400)
        for server in ['8080','1234','11434']:
            blocked(lambda:post('localModels',server=server,localConsent=True),400)
        blocked(lambda:post('askLocal',question='Test',localConsent=True,sources=[dict(id='wiki',title='Example',path='Example',excerpt='Sample')]),400)
        post('quit');proc.wait(timeout=6)
        print('Preview rejects transfers, network enablement and local inference',flush=True)
    finally:
        if proc.poll() is None:proc.terminate();proc.wait(timeout=8)
