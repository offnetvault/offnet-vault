'use strict';
// Only a reviewed build can set a signing key and a release directory.
// No file, web response, profile preference or URL can supply either value.
const releasePolicy=Object.freeze({channel:'private',platform:onLinux?'Linux-x64':'Windows-x64',spki:null,directory:null});
// Each download with the first bytes such a file has.
const releaseKinds=onLinux?[['.tar.gz',[31,139]],['.deb',[33,60,97,114,99,104,62]]]:[['.zip',[80,75,3,4]]];
const releaseWord=onLinux?'file':'ZIP';
const maxReleaseBytes=128*1024*1024;
const releaseHistory=[
 ['0.50.1','Reports by email, and a gold heart','Report a problem opens one window with four choices. After you have checked the text, it goes through your own email app, so you need no account. Donate has a gold heart and leads to Ko-fi. On Linux, words are no longer highlighted when you drag over a page.'],
 ['0.50.0','Vault on Linux too','OffNet Vault now also runs on Linux, in its own window with the same look. If you use Vault in Firefox, the start picture leaves right away, and the tabs of My library are easy to read in the light theme.'],
 ['0.49.1','Report a problem','Report a problem and Donate are now at the bottom of the side menu. Write what went wrong, check the text, then copy it or save it as a file. Vault sends nothing by itself. Donations are not set up yet.'],
 ['0.49.0','Every cover is a picture','AI models are sculptures, books are places and old things, and programs are technical objects. Vault opens with a round vault door. The pictures come with the app, so nothing is loaded from the internet.'],
 ['0.48.1','Pictures fit every screen','On wide and 4K screens the whole window is used, and the sunset and the road stay in view. Pictures on the cards are brighter, details show the whole picture, and the tabs in the light theme are easier to read.'],
 ['0.48.0','A new look','My library opens on a mountain landscape, and the other pages sit on brushed titanium. The side menu is shorter: Storage, Computers, Network settings, App updates and Newer versions are together in Settings. Layout, filters, Recent and My groups are under View options.'],
 ['0.47.0','New name, new look','Offline Vault is now called OffNet Vault. It has a new logo and icon, and near black, amber and ivory colors on every page. Your library, settings and backups work as before.'],
 ['0.46.34','Green only for versions you can get','A test version no longer turns a title green in Newer versions. If yours is still the newest normal version, it gets a thumbs up, and a small line names the test version.'],
 ['0.46.33','Storage shows what you saved','The bottom of Storage now lists only what you have saved, sorted by topic, with the space it takes. The things you added yourself are included.'],
 ['0.46.32','See what is newer','Project updates is now called Newer versions. After a check, green means there is a newer version, and a thumbs up means yours is up to date. Get new version opens it in Download & Store. You review the source, size and folder first, and your old copy stays.'],
 ['0.46.31','Books stay offline in any browser','If you open Vault in an ordinary browser, a page in a saved book can no longer contact a website on its own. The normal Vault window already blocked this. Your books and settings stay as they are.'],
 ['0.46.30','Open a Vault you already have','Create a Vault now offers to open the folder if it already is a Vault, so nothing has to be deleted. If Vault cannot start, it says why, and where to get a missing Microsoft part. Feedback and App updates say where to go.'],
 ['0.46.29','Cancel a download','A paused download now has a Cancel button. It asks first, then deletes what was saved so far and takes the download off your list. Setup can copy your settings from an older version, so your favorites, queue and added items come along.'],
 ['0.46.28','A clearer Setup','Setup now has buttons that say what they do, and you can open Vault as soon as it finishes. Opening the same Setup file again offers to open Vault first. Removing it always asks once more, and your library, downloads and settings stay.'],
 ['0.46.27','A simpler Download & Store','Five tabs instead of eight. Open a name such as Qwen to see each version, its size and whether it should fit this PC. Books and software are in groups too, and every tab has a search box. The speed graph moves smoothly, and words no longer turn blue when you click.'],
 ['0.46.26','Smoother and clearer','The speed line moves smoothly, and memory estimates are green, amber or red. Project updates starts with items you saved or follow. File checks in App updates explain when they have to wait for a download.'],
 ['0.46.25','Clearer names','“Collections” is gone from the menus. Groups you make are under My groups, and Download & Store has Ready-made sets. Your groups keep their names and items.'],
 ['0.46.24','Clearer file checks','File check details are readable again on the approval screen. Small helper files are kept apart from full models, with a note before you approve one.'],
 ['0.46.23','Find a model in three steps','In AI Hub, open Find a model. Search by name, choose a version explained in plain words, then check the source, size and folder on one screen before you approve. Nothing downloads without that approval.'],
 ['0.46.22','A warning you can decide on','Download & Store now warns about unusual file names and local file warnings instead of blocking them. Read the reason and tick the box if you trust the source. Damaged files and source conflicts are still blocked.'],
 ['0.46.21','Free software you can share','Offline Vault now uses the GNU GPL, version 3 or any later version. Everyone may use, share and change it. The app folder lists the software inside it, and the source code is available next to the download.'],
 ['0.46.20','Security information in plain words','Download & Store, catalog details, Downloads and the final approval screen explain what was checked, what was not and what is only advice. Red means a rule stops the download. Amber is advice and the choice stays yours.'],
 ['0.46.19','Find your downloads','Follow selections from AI Hub and Download & Store into Downloads. See the destination, saved bytes and next step. Check Needs attention for connection and source errors.'],
 ['0.46.18','Your saved library','My library, Dashboard and Security & health separate saved titles from optional catalog files. See incomplete downloads and missing previously verified files separately. Full catalog keeps the complete inventory available.'],
 ['0.46.17','Feedback save retries','Each attempt to save a report needs your approval. If the export cannot start, your reviewed text stays available. Check the box again to retry or copy the text to a local file.'],
 ['0.46.16','Windows runtime checks','Setup and the launcher now check the three Visual C++ runtime files needed by Vault. Missing or unreadable files are named before installation or launch. Existing copies can still be removed or restored.'],
 ['0.46.15','Windows setup checks','Before a fresh installation, Setup shows disk space and checks for WebView2 locally. If the desktop runtime is unavailable, use Open Vault.cmd in the installed folder. Setup never downloads a runtime.'],
 ['0.46.14','Reversible Windows removal','For a fresh copy installed with this version of Setup, close Vault and reopen the same Setup file to review removal. Run it again to restore the program and shortcut. Your library and profiles stay in place.'],
 ['0.46.13','Offline reader isolation','Book pages can load pictures and styles from the open book. Links to other books, Vault controls or sites outside the reader are disabled. Use the library to switch books.'],
 ['0.46.12','Browser access approval','The separate browser edition asks for username vault and the temporary password shown in the Vault command window. Do not save the password. The desktop opens as before.'],
 ['0.46.11','Browser sessions','Closing a tab leaves the browser server running. Use Stop server from setup or the library to review and end the session. Older tabs now detect when a different Vault starts at the same address.'],
 ['0.46.10','Private desktop requests','Each Windows session now checks for its own window key before sharing setup, library or reader data. The separate browser edition keeps its existing access rules.'],
 ['0.46.9','Saving before close','When you close the Windows app, Vault checks for pending bookmarks and preferences. If saving fails or takes too long, you can return to your library or close anyway.'],
 ['0.46.8','Desktop recovery','If the main WebView2 display exits, Vault tries once to reopen the window using the same running service. Check Downloads and any unsaved changes. Saved preferences and bookmarks stay in your profile.'],
 ['0.46.7','Private desktop sessions','The Windows desktop and preview now use WebView2 InPrivate. Saved preferences, favorites and article bookmarks still reopen from Vault settings. Older browser data and exported files may remain on your PC.'],
 ['0.46.6','Reopening the browser','Open Vault checks which Windows process is using the local port and whether it matches this profile. If it cannot confirm the match, it leaves your browser closed. Switch to your existing Vault window or check the port before retrying.'],
 ['0.46.5','Browser startup checks','Open Vault and Preview offline now use the desktop launcher to check the service and six reader files before starting. Keep the complete release together. Your browser addresses stay the same.'],
 ['0.46.4','Local model privacy','Vault now passes the temporary session key directly to the Windows model process through a one-use pipe. See Privacy & local data for what can remain after an interruption.'],
 ['0.46.3','Privacy controls','Hold Shift when opening the desktop app to forget the last Vault location in setup. Your library and profile stay in place. Find Recent and Start here in the privacy guide.'],
 ['0.46.2','Help me choose','Pick a task and size in Download & Store to see one Vault pick that fits the drive. Add it to your selection and review the files offline.'],
 ['0.46.1','Windows folder setup','Vault checks that it can save settings before creating a library. Deep program folders and non-English folder names work more reliably.'],
 ['0.46.0','Windows signature checks','Check the desktop launcher and service separately from their checksums. See how to keep your library when moving to a new version.'],
 ['0.45.0','Privacy and local data','Open Privacy & local data in Library guide to see what stays on this PC, what exports include and when a request can go online.'],
 ['0.44.0','Support and feedback','Open the heart for project support or prepare feedback, bug reports and ideas in Library guide. Review a local text file before sharing it.'],
 ['0.43.0','App updates','Compare a local ZIP with its checksum and check the installed service and reader libraries.'],
 ['0.42.0','Vault picks','Browse seven topics and 24 offline recommendations. Estimate model memory on this PC.'],
 ['0.41.0','First-use tour','Learn how to save files in eight steps. Replay the tour from Library guide.'],
 ['0.40.0','Download & Store','Choose titles or collections and review files before downloading.']
];
function releaseVersion(value){
 if(typeof value!=='string'||!/^(?:0|[1-9]\d{0,5})(?:\.(?:0|[1-9]\d{0,5})){2}$/.test(value))
    throw Error('Expected a three-part OffNet Vault version.');
 const [major,minor,patch]=value.split('.').map(Number);
 // Compare components separately so large values cannot round into one another.
 return [major,minor,patch]
}
function releaseOrder(candidate,installed){
 const a=releaseVersion(candidate),b=releaseVersion(installed);
 return Math.sign(a[0]-b[0]||a[1]-b[1]||a[2]-b[2])
}
const releaseName=(version,end=releaseKinds[0][0])=>'OffNet-Vault-'+version+'-'+releasePolicy.platform+end;
function releaseBase64(text){
 try{
    const bytes=atob(text);
    if(btoa(bytes)!==text)throw Error();
    return Uint8Array.from(bytes,c=>c.charCodeAt(0))
 }catch{throw Error('Invalid release signature encoding.')}
}
// OV1 signs the exact UTF-8 payload. Do not parse or present its content
// before the signature passes. No verification result can authorize installation.
async function signedRelease(bytes,installed,now){
 if(!releasePolicy.spki||!releasePolicy.directory)
    throw Error('No trusted release key is configured for this build. This signed record cannot be verified.');
 const line=bytes.indexOf(10);
 if(line!==92||bytes.length<=line+1)throw Error('Invalid signed release record.');
 const decode=b=>new TextDecoder('utf-8',{fatal:true,ignoreBOM:true}).decode(b);
 const header=decode(bytes.slice(0,line)),payload=bytes.slice(line+1);
 if(!header.startsWith('OV1 '))throw Error('Unknown signed release format.');
 const signature=releaseBase64(header.slice(4));
 const key=await crypto.subtle.importKey('spki',releaseBase64(releasePolicy.spki),{name:'ECDSA',namedCurve:'P-256'},false,['verify']);
 if(signature.length!==64||!await crypto.subtle.verify({name:'ECDSA',hash:'SHA-256'},key,signature,payload))
    throw Error('The release signature did not match the trusted key.');
 const text=decode(payload);
 let m;
 try{m=JSON.parse(text)}catch{throw Error('Invalid release information.')}
 const fields=['product','version','platform','channel','issued','expires','bytes','sha256','source','notes'];
 if(!m||JSON.stringify(m)!==text||Object.keys(m).length!==fields.length||!fields.every(k=>Object.hasOwn(m,k))||
    m.product!=='OffNet Vault'||m.platform!==releasePolicy.platform||m.channel!==releasePolicy.channel)
    throw Error('This record does not match the expected format, product, channel or platform.');
 if(releaseOrder(m.version,installed)<=0)throw Error('This signed release is the same version or older.');
 if(!Number.isSafeInteger(now)||!Number.isSafeInteger(m.issued)||!Number.isSafeInteger(m.expires)||
    m.issued>now||m.expires<=now||m.expires-m.issued>31*86400)
    throw Error('The signed release is expired or outside its validity window. Check the PC clock.');
 if(!Number.isSafeInteger(m.bytes)||m.bytes<4||m.bytes>maxReleaseBytes||
    typeof m.sha256!=='string'||!/^[a-f0-9]{64}$/.test(m.sha256)||
    typeof m.notes!=='string'||!m.notes.trim()||m.notes.length>2000||/[\x00-\x09\x0b-\x1f\u202a-\u202e\u2066-\u2069]/.test(m.notes)||
    !releasePolicy.directory.startsWith('https://')||!releaseKinds.some(([end])=>m.source===releasePolicy.directory+releaseName(m.version,end)))
    throw Error('Unexpected file size, checksum, release source or notes.');
 return m
}
async function releaseBytes(file,limit){
 if(!Number.isSafeInteger(file.size)||!file.size||file.size>limit)throw Error('Empty or oversized file. Choose a '+releaseWord+' up to 128 MiB and a record up to 16 KiB.');
 let buffer;
 try{buffer=await file.arrayBuffer()}catch{throw Error('Could not read this file. Reconnect the drive and choose it again.')}
 if(buffer.byteLength!==file.size)throw Error('A selected file changed. Choose both files again.');
 return new Uint8Array(buffer)
}
async function inspectRelease(files,installed){
 const wanted=onLinux?'.tar.gz or .deb file for Linux x64':'Windows x64 ZIP';
 if(files.length!==2)throw Error('Choose one '+(onLinux?wanted:'Windows ZIP')+' and its matching .sha256 or .ovrelease file together.');
 const kind=files.map(f=>releaseKinds.find(([end])=>f.name.endsWith(end))).find(Boolean);
 const zip=files.find(f=>kind&&f.name.endsWith(kind[0])),record=files.find(f=>f!==zip);
 if(!zip||!record)throw Error('Choose the original '+wanted+' and its matching record.');
 const version=/^OffNet-Vault-([0-9.]{5,20})-/.exec(zip.name)?.[1];
 if(!version||zip.name!==releaseName(version,kind[0]))throw Error('Expected an OffNet Vault '+(onLinux?wanted:'ZIP for Windows x64')+'. Keep the original file name.');
 const order=releaseOrder(version,installed);
 if(!globalThis.crypto?.subtle)throw Error('Local file verification is unavailable in this browser.');
 const bytes=await releaseBytes(record,16*1024);
 let expected,signed=null;
 if(record.name===zip.name+'.ovrelease'){
    signed=await signedRelease(bytes,installed,Math.floor(Date.now()/1000));
    if(signed.version!==version||signed.bytes!==zip.size||!signed.source.endsWith(zip.name))throw Error('The '+releaseWord+' version or size differs from the signed record.');
    expected=signed.sha256
 }else if(record.name===zip.name+'.sha256'){
    const line=new TextDecoder().decode(bytes);
    const hash=/^([a-fA-F0-9]{64})  ([^\r\n]+)(?:\r?\n)?$/.exec(line);
    if(!hash||hash[2]!==zip.name)throw Error('The checksum record must name exactly this '+releaseWord+'.');
    expected=hash[1].toLowerCase()
 }else throw Error('Choose a .sha256 or .ovrelease record named after this exact '+releaseWord+'.');
 const data=await releaseBytes(zip,maxReleaseBytes);
 const digest=Array.from(new Uint8Array(await crypto.subtle.digest('SHA-256',data)),b=>b.toString(16).padStart(2,'0')).join('');
 if(expected!==digest)throw Error('Checksum mismatch. Do not use this '+releaseWord+'. Check the source and obtain a matching pair.');
 if(!kind[1].every((byte,i)=>data[i]===byte))throw Error('The file does not start with a '+(onLinux?kind[0]:'ZIP')+' header.');
 if(signed&&Math.floor(Date.now()/1000)>=signed.expires)throw Error('The signed record expired during verification.');
 return {name:zip.name,version,order,bytes:data.length,digest,signed}
}

// All file selections remain in this page. A change of view discards the
// selected file handles, and late results never paint over a new session.
function releaseNetwork(){
 if(state.preview||state.temporary)return 'This session is limited to local checks.';
 if(state.mode==='offline')return 'Offline mode is on. You can check a '+releaseWord+' from another drive.';
 if(state.mode==='restricted')return 'Restricted mode is on. You can check a local '+releaseWord+'.';
 return 'You can check a '+releaseWord+' you already have.'
}
function releaseRows(r){
 const relation=r.order===0?'Same version':r.order>0?'Newer version':'Older version';
 const signed=r.signed;
 return '<div class="relResult"><h3>'+icon(signed?'verify':'list')+(signed?'Release signature and checksum match':'Checksum matches the selected file')+'</h3>'+
  '<p>'+(signed?'The record was signed by the configured release key.'+(onLinux?'':' Windows code signing is a separate check.'):
    'Publisher unverified. Anyone can create a checksum file. A match alone cannot establish where a '+releaseWord+' came from or whether it is safe.')+'</p>'+
  trustRow(signed?'Release':'File name',r.name)+trustRow('Version',r.version+' · '+relation+(signed?'':' by file name'))+
  trustRow('Size',size(r.bytes)+' · '+r.bytes.toLocaleString()+' bytes')+
  trustRow('Source',signed?signed.source:'Local file · original source unknown')+
  (signed?trustRow('Channel',signed.channel)+trustRow('Release notes',signed.notes):'')+
  trustRow('SHA-256',r.digest)+
  '<small>'+(r.order<0?'Older versions cannot be used as updates. ':r.order===0?'This file does not identify a newer version. ':'')+
  'No files were extracted, installed or run.</small></div>'
}
function windowsSignatureRows(report,version){
 const labels={'no-signature':'No signature found',missing:'Launcher not found',unavailable:'File unavailable',
   unsupported:'Check unavailable',failed:'Windows could not verify',unconfirmed:'Signer found · identity unconfirmed'};
 function row(field,title){
    const item=report?.[field];
    if(!item||!Object.hasOwn(labels,item.status))throw Error('Unexpected Windows signature result.');
    let more='';
    if(item.status==='unconfirmed'){
       if(!/^[0-9a-f]{64}$/i.test(item.fingerprint)||typeof item.name!=='string')throw Error('Incomplete signer details.');
       more='<details class="relExplain"><summary>Certificate details</summary>'+
          trustRow('Signer',item.name||'Name unavailable')+trustRow('SHA-256',item.fingerprint)+
          trustRow('Current date',item.timeOk===true?'Within certificate dates':'Outside certificate dates or unavailable')+'</details>'
    }else if(item.status==='failed'&&/^0x[0-9a-f]{8}$/i.test(item.code)){
       more='<code>'+esc(item.code)+'</code>'
    }
    return '<div class="relSigner"><b>'+title+'</b><span>'+labels[item.status]+'</span>'+more+'</div>'
 }
 if(report?.version!==version)throw Error('The installed version changed. Restart Vault and check again.');
 return '<div class="relResult"><h3 class="relWarn">Publisher unconfirmed</h3>'+
   row('launcher','Desktop launcher')+row('service','Vault service')+
   '<small>Windows used local trust information. No expected publisher is configured. Online revocation, ZIP verification and malware scans are outside this check.</small></div>'
}
function releaseHelp(){
 const rows=onLinux?[
  ['On a new PC','Install the .deb file, or extract the whole .tar.gz into a new folder and start offnet-vault. Keep App beside it. The window needs WebKitGTK 4.1 from your system.'],
  ['Before changing versions','Finish or pause work. Check for schedules and recovery, then close Vault and preview. Back up your settings. They are in .local/share/offnet-vault in your home folder, or with the .tar.gz in App/State and App/PreviewState. Keep a separate backup of your library.'],
  ['Keep your library','Your library stays where it is. A newer .deb file keeps your settings. With the .tar.gz, or to remove Vault, follow START HERE.txt. Keep your previous copy until you have checked the new one.']
 ]:[
  ['On a new PC','Use the Setup file or extract the whole ZIP into a new writable folder. Open OffNet Vault.exe. Keep App beside it. The desktop needs Microsoft Edge WebView2.'],
  ['Before changing versions','Finish or pause work. Check for schedules and recovery, then close Vault and preview. Back up the whole program folder, including App\\State and App\\PreviewState. Keep a separate backup of your library.'],
  ['Keep your library','Your library stays where it is. Setup can copy your settings from an older version, and it leaves that version alone. With the ZIP, or to remove Vault, follow START HERE.txt. Keep your previous copy until you have checked the new one.']
 ];
 return rows.map(([title,text])=>'<b>'+title+'</b><p>'+text+'</p>').join('')
}
function mountReleases(host){
 const current=esc(catalog.version),installed=releaseHistory.find(row=>row[0]===catalog.version);
 host.innerHTML='<div class="relPage">'+
   '<section class="relHero"><div class="relBrand">'+appMark(56)+
   '<div><div class="label">Installed version</div><h2>OffNet Vault '+current+'</h2>'+
   '<p>'+systemName+' x64 <i>·</i> Early version <i>·</i> Not signed yet</p></div></div>'+
   '<div class="relCheck">'+btn('release-check','Check for updates','recover','primary')+'<small>Checks files on this PC only</small></div></section>'+
   '<div class="relColumns"><section class="relBox"><div class="relHeading">'+icon('down',23)+'<h2>Check a local update</h2></div>'+
   '<p>Newer versions are on '+projectLink()+'. Vault does not look for them by itself.</p><p id="relMode">'+esc(releaseNetwork())+'</p><div id="relNotice" role="status" hidden></div>'+
   '<div class="relFiles"><label for="relInput">Select two files together</label>'+
   '<small>Choose the original '+(onLinux?'.tar.gz or .deb file':'Windows x64 ZIP')+' and its matching .sha256 checksum file. Hold Ctrl to select both.</small>'+
   '<input id="relInput" type="file" accept="'+(onLinux?'.gz,.deb':'.zip')+',.sha256,.ovrelease" multiple aria-describedby="relSelection">'+
   '<div id="relSelection" aria-live="polite"></div>'+
   '<div class="relButtons">'+btn('release-verify','Check files','verify','primary')+btn('release-clear','Clear','','soft')+'</div></div>'+
   '<div id="relOutcome" role="status"></div>'+
   '<details class="relExplain"><summary>What does this check?</summary><p>The '+releaseWord+' stays on this PC. Vault compares its SHA-256 checksum and file name with the record you selected. The '+releaseWord+' can be up to 128 MiB.</p>'+
   '<p>A match shows that the '+releaseWord+' arrived intact. It cannot show who made it, so get both files from '+projectLink('/releases')+'. Nothing is uploaded or installed.</p></details>'+
   '<details class="relExplain relPc"><summary>Install or update on '+systemName+'</summary>'+releaseHelp()+'</details></section>'+
   '<div class="relSide"><section class="relBox"><div class="relHeading">'+icon('list',23)+'<h2>What’s new</h2></div>'+
   (installed?'<b>'+esc(installed[1])+'</b><p>'+esc(installed[2])+'</p>':'<p>No notes bundled for this version.</p>')+
   '<details class="relExplain"><summary>Previous releases</summary>'+releaseHistory.filter(r=>releaseOrder(r[0],catalog.version)<0).map(([v,title,notes])=>
     '<b>'+esc(v+' · '+title)+'</b><p>'+esc(notes)+'</p>').join('')+'</details></section>'+
   '<section class="relBox"><div class="relHeading">'+icon('verify',23)+'<h2>Installed files</h2></div>'+
   '<p>Compare the service with its local checksum'+(onLinux?'':' and the six reader libraries with built-in checksums')+'.</p>'+
   '<p id="relBusy" class="relBusy" role="status" hidden></p>'+btn('release-installed','Check installed files','verify','soft')+'<div id="relInstalled" role="status"></div>'+
   (onLinux?'':'<div class="relWin"><b>Windows publisher</b><p>Ask Windows to check the launcher and service signatures on this PC. No files are sent.</p>'+
   btn('release-signatures','Check signatures','verify','soft')+'<div id="relSignatures" role="status"></div></div>')+'</section></div></div>'+
   '<div class="relFoot"><span>Looking for newer versions of your models and programs?</span>'+btn('page','Newer versions','right','soft','updates')+'</div></div>';
 const input=$('#relInput');
 input.onchange=()=>{
    const files=Array.from(input.files);
    $('#relSelection').innerHTML=files.length>2?'Choose only two files.':files.map(f=>'<div>'+esc(f.name)+' <small>'+size(f.size)+'</small></div>').join('');
    $('#relOutcome').replaceChildren();
    $('[data-act="release-verify"]').disabled=files.length!==2;
    $('[data-act="release-clear"]').disabled=!files.length
 };
 input.onchange();releaseLock()
}
// These checks read the drive, so they wait for a running job. Say so before
// the click and unlock the buttons on the next refresh after the job ends.
let releaseRunning='';
function releaseLock(){
 const note=$('#relBusy');
 if(page!=='releases'||!note)return;
 const j=state.job,other=j.verify||j.backup||j.recovery||j.local_copy||j.restore_set;
 for(const key of ['installed','signatures']){
    const b=$('[data-act="release-'+key+'"]');
    if(b)b.disabled=!!j.active||releaseRunning===key
 }
 const text=j.active?'You can run these checks when '+(other?'the current task':'your download')+' finishes.':'';
 if(note.textContent!==text)note.textContent=text;
 note.hidden=!text
}
async function releaseAction(key,button){
 if(page!=='releases'||!button.isConnected)return;
 const input=$('#relInput'),notice=$('#relNotice');
 if(key==='check'){
    if(input.files.length===2){
       const verify=$('[data-act="release-verify"]');
       if(!verify.disabled)await releaseAction('verify',verify);
       return
    }
    notice.hidden=false;
    notice.innerHTML='<b>Nothing was looked up online</b><p>Newer versions are on '+projectLink()+'. Already have one? Select its two files below to check them.</p>';
    input.focus({preventScroll:true});notice.scrollIntoView({block:'nearest'});
    return
 }
 if(key==='clear'){
    input.value='';input.onchange();input.focus();return
 }
 if(key==='verify'){
    const target=$('#relOutcome'),clear=$('[data-act="release-clear"]');
    input.disabled=clear.disabled=button.disabled=true;
    target.textContent='Checking the selected files on this PC…';
    try{
       const r=await inspectRelease(Array.from(input.files),catalog.version);
       if(button.isConnected)target.innerHTML=releaseRows(r)
    }catch(e){
       target.innerHTML='<p class="relWarn">'+esc(e.message)+'</p>'
    }finally{
       input.disabled=clear.disabled=button.disabled=false;
       if(button.isConnected)target.scrollIntoView({block:'nearest'})
    }
    return
 }
 if(key==='signatures'){
    const target=$('#relSignatures');
    releaseRunning=key;button.disabled=true;target.textContent='Checking Windows signatures offline…';
    try{
       const report=await call('appSignatures');
       if(button.isConnected)target.innerHTML=windowsSignatureRows(report,catalog.version)
    }catch(e){target.textContent=e.message}
    finally{releaseRunning='';button.disabled=false;releaseLock()}
    return
 }
 if(key==='installed'){
    const target=$('#relInstalled');
    releaseRunning=key;button.disabled=true;target.textContent=onLinux?'Checking the service…':'Checking the service and reader files…';
    try{
       const report=await call('appFiles');
       if(!button.isConnected)return;
       // On Linux the reader is part of the service.
       const all=onLinux?1:7;
       if(report.version!==catalog.version||report.files.length!==all)throw Error('Unexpected component list. Restart OffNet Vault and try again.');
       const count=report.files.filter(x=>x.status==='match').length;
       target.innerHTML='<div class="relResult"><h3 class="'+(count===all?'relGood':'relWarn')+'">'+(onLinux?count?'The checksum matches':'The checksum does not match':count+' of 7 checksums match')+'</h3>'+
         '<small>This check leaves your library untouched. It does not verify the launcher or publisher.</small>'+
         '<details class="relExplain"><summary>File details</summary>'+report.files.map((x,i)=>
          '<div class="relComponent"><b>'+esc(i===0?'Vault service':x.name)+'</b><span>'+esc(x.status)+'</span>'+(x.digest?'<code>'+esc(x.digest)+'</code>':'')+'</div>').join('')+'</details></div>'
    }catch(e){target.innerHTML='<p class="relWarn">'+esc(e.message)+'</p>'}
    finally{releaseRunning='';button.disabled=false;releaseLock()}
 }
}
