'use strict';
// No donation page is set. A reviewed one must be a fixed HTTPS address and
// never receives report content.
const supportPage=null;
// Where people find newer versions and can send a report.
const projectPage='the GitHub page where you got OffNet Vault';
const reportKinds={
 feedback:['General feedback','feedback','What worked for you?','Tell us what felt easy or confusing.'],
 bug:['Report a problem','alert','What went wrong?','What did you try? What did you expect? What actually happened?'],
 idea:['Suggest a feature','ai','What would you like to do?','Describe the task and how this would help you.'],
 security:['Security concern','verify','What did you notice?','Describe the concern briefly. Leave out secrets, private files and identifying details.']
};
const reportLimit=4000;
const hiddenLine='[hidden]';
// The address itself. Showing it opens nothing.
function supportAddress(){
 if(!supportPage)return '';
 try{
    const address=new URL(supportPage);
    if(address.protocol==='https:'&&address.hostname.includes('.')&&!address.port&&
       !address.username&&!address.password&&!address.search&&!address.hash&&address.href===supportPage)return address.href
 }catch{}
 return ''
}
function supportDestination(){return state.preview||state.temporary||state.mode!=='online'?'':supportAddress()}
// Work on bounded, user-entered lines only. Dropping the entire suspect line
// keeps fragments, query parameters and paths with spaces out of the result.
function screenReport(input){
 if(typeof input!=='string'||input.length>reportLimit)throw Error('Use up to 4,000 characters.');
 const risk=[
   /(?:[a-z]:[\\/]|\\\\|[a-z][\w+.-]{0,24}:\/\/|www\.|(?:^|[\s"'=(])(?:~|\.\.?)?\/[^\s/])/i,
   /@|\b(?:\d{1,3}\.){3}\d{1,3}\b|::|(?:[\da-f]{1,4}:){3}/i,
   /(?:^|[^a-z0-9])(?:api[\s_-]*key|access[\s_-]*key|(?:access|auth|refresh|id|api)?[\s_-]*token|authorization|bearer|password|passwd|passphrase|secret|session[\s_-]*id|cookie|private[\s_-]*key|recovery[\s_-]*(?:key|phrase))(?![a-z0-9])/i,
   /(?:^|[^a-z0-9])(?:sk-|hf_|gh[pousr]_|github_pat_|xox[baprs]-)|[a-z0-9_+/=-]{32,}/i,
   /\b(?:device|machine|host|user|computer)[\s_-]*(?:name|id)["']?\s*[=:]|\b(?:prompt|library|serial(?: number)?|hostname|username)["']?\s*[=:]/i,
   /[\x00-\x08\x0b-\x1f\x7f\u200b-\u200f\u202a-\u202e\u2066-\u2069]/
 ];
 let block=false,removed=0;
 const lines=input.replace(/\r\n?|\u2028|\u2029/g,'\n').split('\n').map(line=>{
    const check=line.normalize('NFKC');
    if(/-----BEGIN .*PRIVATE KEY-----/i.test(check))block=true;
    const hide=block||risk.some(re=>re.test(check));
    if(/-----END .*PRIVATE KEY-----/i.test(check))block=false;
    if(hide){removed++;return hiddenLine}
    return line
 });
 return {text:lines.join('\n').trim(),removed,hasContent:lines.some(s=>s.replaceAll(hiddenLine,'').trim().length>0)}
}
function prepareReport(kind,input,version){
 if(!Object.hasOwn(reportKinds,kind))throw Error('Choose a report type.');
 const checked=screenReport(input);
 const heading='OffNet Vault · '+reportKinds[kind][0];
 const build=version&&/^\d+\.\d+\.\d+$/.test(version)?'\nVersion '+version:'';
 return {...checked,text:heading+build+'\n\n'+checked.text}
}
function saveLocalReport(kind,report){
 // Fixed names only. Never treat report text as markup or as a file name.
 const file=new Blob([report],{type:'text/plain;charset=utf-8'});
 const link=document.createElement('a');
 link.download='OffNet-Vault-'+kind+'.txt';
 const url=URL.createObjectURL(file);
 try{
    link.href=url;
    link.click()
 }catch(error){
    URL.revokeObjectURL(url);
    throw error
 }
 // Allow the browser time to consume the URL only after a successful handoff.
 setTimeout(()=>URL.revokeObjectURL(url),30000)
}
function openCommunity(first){
 const dialog=$('#community');
 if(dialog.open||!catalog||!state)return;
 let kind='',draft='',includeVersion=false,view='',review=null,returnTo=first,approvedPage='';
 const button=(action,title,glyph='',cl='')=>'<button type="button" data-community="'+action+'" class="'+cl+'">'+(glyph?icon(glyph,17):'')+esc(title)+'</button>';
 const privacy=()=>kind==='security'?'<div class="communityCaution">'+icon('verify',19)+
    '<span>Keep this private. Do not post it as a public issue. On '+projectPage+', open Security, then Report a vulnerability. A saved text file is unencrypted.</span></div>':'';
 function showView(next,title,label,glyph,body){
    view=next;
    dialog.innerHTML='<div class="communityBody"><div class="communityTop"><div>'+icon(glyph,21)+esc(label)+'</div>'+
      '<button type="button" class="icon" aria-label="Close" data-community="close">'+icon('close',18)+'</button></div>'+
      '<h2 tabindex="-1" id="communityTitle">'+esc(title)+'</h2>'+body+'</div>';
    if(!dialog.open)dialog.showModal();
    dialog.scrollTop=0;
    $('#communityTitle').focus({preventScroll:true})
 }
 function support(){
    approvedPage='';
    showView('support','Support OffNet Vault','Voluntary support','heart',
     '<p>Help keep the project running. Support would fund Windows signing, testing on more PCs and maintenance of the offline catalog.</p>'+
     '<div class="communityInfo">'+icon('heart',22)+'<div><b>Every feature is available without a donation.</b><p>'+
     (!supportPage?'Donations aren’t set up yet. You can help by describing your experience or suggesting an improvement.':
       supportDestination()?'Donations happen on a separate website. You can review the destination first.':
        'Donations happen on a separate website. Vault doesn’t open it in this mode. Type this address in your browser:')+'</p>'+
        (supportPage&&!supportDestination()?'<p class="canCopy">'+esc(supportAddress())+'</p>':'')+'</div></div>'+
     '<div class="communityActions">'+button('close','Close')+button('choose','Feedback & issues','feedback',supportDestination()?'':'primary')+
     (supportDestination()?button('reviewPage','Review donation link','heart','primary'):'')+'</div>')
 }
 function reviewPage(){
    approvedPage=supportDestination();
    if(!approvedPage)return support();
    showView('destination','Open a donation website?','Voluntary support','heart',
      '<p>This opens your default browser. The provider will receive a normal visit. OffNet Vault won’t send your report or library details.</p>'+
      '<div class="communityInfo">'+esc(approvedPage)+'</div><div class="communityActions">'+button('support','Cancel')+
      button('openPage','Open website','right','primary')+'</div>')
 }
 function choose(){
    draft='';kind='';review=null;includeVersion=false;
    showView('choose','Feedback & issues','Help improve the app','feedback',
      '<p>Write a report without an account. Nothing is sent from this window.</p><div class="communityKinds">'+
      Object.entries(reportKinds).map(([key,[title,glyph]])=>'<button type="button" data-community="'+key+'">'+icon(glyph,21)+
       '<span>'+esc(title)+'</span>'+(key==='security'?'<small>Private</small>':'')+icon('right',17)+'</button>').join('')+
      '</div><div class="communityFoot">No logs, files, prompts or hardware details are attached. To send feedback, a bug or an idea, paste your text into a new issue on '+projectPage+'. That needs a free GitHub account, and everyone can read it.</div>')
 }
 function edit(){
    review=null;
    const [title,glyph,question,hint]=reportKinds[kind];
    showView('edit',title,'Write a report',glyph,privacy()+
      '<label for="communityText">'+esc(question)+'</label>'+
      '<textarea id="communityText" rows="6" maxlength="'+reportLimit+'" placeholder="'+esc(hint)+'" aria-describedby="communityHint" spellcheck="false" autocomplete="off" autocorrect="off" autocapitalize="off"></textarea>'+
      '<div class="communityTools">'+button('hide','Hide selected text','','soft')+'<small id="communityCount"></small></div>'+
      '<p id="communityHint">Write only what you want to share. Avoid names, file paths and secrets. The preview hides lines with common signs of sensitive data.</p>'+
      '<label class="communityCheck"><input type="checkbox" id="communityVersion"> Include app version '+esc(catalog.version)+'</label>'+
      '<div class="communityActions">'+button('back','Back','left')+button('preview','Preview report','right','primary')+'</div>');
    const body=$('#communityText');
    body.value=draft;
    const update=()=>{
       draft=body.value;
       $('#communityCount').textContent=draft.length+' / '+reportLimit;
       $('[data-community="preview"]').disabled=!draft.trim()||draft.length>reportLimit
    };
    // A delayed select event can arrive after the preview replaced this form.
    const hide=$('[data-community="hide"]');
    const selection=()=>hide.disabled=body.selectionStart===body.selectionEnd;
    body.oninput=()=>{update();selection()};
    body.onselect=body.onkeyup=body.onmouseup=body.onselectionchange=selection;
    $('#communityVersion').checked=includeVersion;
    $('#communityVersion').onchange=e=>includeVersion=e.target.checked;
    update();selection();body.focus({preventScroll:true})
 }
 function preview(){
    draft=$('#communityText').value;
    includeVersion=$('#communityVersion').checked;
    if(!draft.trim()||draft.length>reportLimit)return;
    review=prepareReport(kind,draft,includeVersion?catalog.version:'');
    const removed=review.removed;
    const notice=removed?removed+' possible sensitive '+(removed===1?'line hidden.':'lines hidden.'):'No automatic changes.';
    showView('preview','Check your report','Local preview','verify',privacy()+
      '<p class="communityReview"><b>'+notice+'</b> Check for anything the filter missed. Only the text below is copied or saved.</p>'+
      '<pre id="communityPreview" tabindex="0" aria-label="Report preview"></pre>'+
      (review.hasContent?'<label class="communityCheck"><input type="checkbox" id="communityConfirm"> I checked the text. It’s okay to copy or save it.</label>':
      '<p class="communityWarn">There’s no visible description left. Edit the report and describe the issue without private details.</p>')+
      '<div class="communityActions">'+button('edit','Edit','left')+button('save','Save text file','down')+button('copy','Copy text','copy','primary')+'</div>'+
      '<div class="communityFoot" id="communityMessage" role="status">Nothing has been sent.</div>'+
      (kind==='security'?'':'<div class="communityFoot">To send it, paste the text into a new issue on '+projectPage+'. That needs a free GitHub account, and everyone can read it.</div>'));
    $('#communityPreview').textContent=review.text;
    const confirm=$('#communityConfirm');
    allow(false);
    if(confirm)confirm.onchange=()=>allow(confirm.checked)
 }
 function allow(yes){for(const key of ['save','copy'])$('[data-community="'+key+'"]').disabled=!yes}
 async function copyReport(status,confirm){
    try{
       await navigator.clipboard.writeText(review.text);
       status.textContent='Copied. Nothing was sent.'
    }catch{
       status.textContent='The text could not be copied. Check the box again to retry, or save a text file.';
       if(confirm.isConnected)confirm.focus()
    }
 }
 function close(){
    draft='';review=null;kind='';includeVersion=false;approvedPage='';
    dialog.onclick=dialog.oncancel=dialog.onkeydown=null;
    dialog.replaceChildren();dialog.close()
 }
 function leave(to){
    if(!draft.trim())return to==='choose'?choose():close();
    returnTo=to;
    showView('discard','Discard this draft?','Local draft','feedback',
      '<p>Closing removes the draft from this window. Any text file you already saved will remain on this PC.</p>'+
      '<div class="communityActions">'+button('discard','Discard draft')+button('edit','Keep editing','left','primary')+'</div>');
    $('[data-community="edit"]').focus()
 }
 function act(action){
    if(action==='close')return view==='discard'?edit():leave('close');
    if(action==='discard'&&view==='discard')return returnTo==='choose'?choose():close();
    if(action==='back')return leave('choose');
    if(action==='edit')return edit();
    if(action==='support')return support();
    if(action==='reviewPage')return reviewPage();
    if(action==='openPage'&&view==='destination'){
       const url=supportDestination();
       if(!url||url!==approvedPage)return support();
       window.open(url,'_blank','noopener,noreferrer');return close()
    }
    if(action==='choose')return choose();
    if(view==='choose'&&Object.hasOwn(reportKinds,action)){kind=action;return edit()}
    if(action==='hide'&&view==='edit'){
       const field=$('#communityText');
       if(field.selectionStart!==field.selectionEnd){
          const newSize=field.value.length-field.selectionEnd+field.selectionStart+hiddenLine.length;
          field.setRangeText(newSize<=reportLimit?hiddenLine:'',field.selectionStart,field.selectionEnd,'end');
          field.oninput()
       }
       field.focus()
    }
    if(action==='preview'&&view==='edit')return preview();
    if((action==='save'||action==='copy')&&view==='preview'&&review?.hasContent&&$('#communityConfirm')?.checked){
       if($('#communityPreview').textContent!==review.text)return edit();
       const status=$('#communityMessage'),confirm=$('#communityConfirm');
       // One approval covers one attempt, even if the browser cannot start it.
       confirm.checked=false;
       allow(false);
       if(action==='copy')return copyReport(status,confirm);
       try{
          saveLocalReport(kind,review.text);
          status.textContent='Save requested. Check your Downloads folder or save prompt. Nothing was sent.'
       }catch{
          status.textContent='The export could not start. Check the box again to retry, or copy the reviewed text above to a local file.';
          confirm.focus()
       }
    }
 }
 dialog.onclick=e=>{
    const b=e.target.closest('[data-community]');
    if(b&&!b.disabled)act(b.dataset.community)
 };
 dialog.oncancel=e=>{e.preventDefault();act('close')};
 dialog.onkeydown=e=>{
    e.stopPropagation();
    if((e.ctrlKey||e.metaKey)&&e.key.toLowerCase()==='k')e.preventDefault()
 };
 if(first==='support')support();else if(first==='bug'){kind='bug';edit()}else choose()
}

// Keep this explanation free of personal paths, filenames and session data.
function privacyGuide(){
 const mode=state.preview||state.temporary?'offline':state.mode;
 const modes={
    offline:['Offline','Vault pauses internet transfers. Local files and search still work.'],
    restricted:['Restricted','Approved downloads and existing schedules can use the internet. Online discovery is off.'],
    online:['Online','You can also request searches and source checks. Sites receive your requests and network address.']
 };
 const [title,detail]=modes[mode]||['Check network settings','Reopen the guide after reconnecting.'];
 const row=(label,copy,actions='')=>'<details><summary>'+esc(label)+'</summary><p>'+esc(copy)+'</p>'+actions+'</details>';
 show('<div class="inside privacyGuide"><div class="label">Library guide</div><h2 tabindex="-1">Privacy &amp; local data</h2>'+
    '<div class="communityInfo">'+icon('verify',20)+'<div><b>'+esc(title)+' when opened</b><p>'+esc(detail)+'</p></div></div>'+
    '<p>Vault works without an account. Keep your app folder private, especially on a shared PC.</p>'+
    row('What stays on this PC?',(state.temporary?'This reader uses a temporary profile. Closing normally discards it. ':
       'Your local profile can include the library location, bookmarks, searches, covers, transfer history and errors. ')+
       'To say whether a model should fit, the AI models list, Local AI and Computers read how much memory this PC has. That reading isn’t sent anywhere. It is saved only if you save a computer profile. '+
       (onLinux?'The window uses a private WebKitGTK session. ':'The desktop uses WebView2 InPrivate. ')+'Vault keeps saved preferences and bookmarks in its settings database. Older browser data, runtime files and exports can remain on disk. The browser edition uses your usual browser settings.')+
    row('How do I forget the last Vault location?','Close Vault. '+(onLinux?'Right-click its icon and pick Choose another library, or start offnet-vault with --setup.':'Hold Shift while opening the regular Windows desktop app.')+' In setup, choose Forget last Vault location and review the folder. This works even if the drive is disconnected. It stops automatic opening through that record. An original installation still opens its usual library. Files and profiles stay in place and may still contain the path. Open a Vault saves the location again.')+
    row('How do I manage recent activity?','In My library, open View options → Recent. Pause history, remove one item or confirm Clear history to remove recent items and reading positions. Your downloads, bookmarks and saved Vault location stay in place.',
      state.temporary||state.preview?'':btn('recentHub','Recent','clock','soft'))+
    row('How do I change my start page?','In the regular app, open Download & Store → Start here. Check the start page box and choose a page. Choose My library to return to the default. This changes which page you see after the Vault opens.',
      state.temporary||state.preview?'':btn('store-start','Start here','tune','soft'))+
    row('Can other people see my library?',(catalog.desktop?'The desktop checks a new window key each time it opens. Other software with access to your files can still read them. ':'Closing this tab leaves the server running. Each browser launch uses a temporary password from '+(onLinux?'the terminal':'the Vault command window')+'. Do not save it. Anyone using the same browser profile may have access until the server stops. Use Stop server when finished and close all Vault tabs. ')+'Vault does not encrypt your library or settings. Use a private '+(onLinux?'user account':'Windows account')+' and close Vault when finished.')+
    row('What stays after a local model session?','When you approve a model launch, Vault sends a temporary session key directly to that process through a one-use '+(onLinux?'':'Windows ')+'pipe. Vault writes no new key file. Stop model ends the session. A crash can leave temporary runtime files on this PC. Older versions may also have left key files. Vault leaves older folders alone.')+
    row('When can data leave this PC?','Approved schedules and interrupted downloads can resume when allowed. Links can open your browser. '+(onLinux?'Other':'Windows checks, other')+' apps and local AI servers have their own network settings. Review which excerpts you send to a model.')+
    row('What should I keep private?','Settings and backup lists can reveal bookmarks, file names and selections. Activity and error messages may include paths. Keep your State and PreviewState folders private. Share only the details you choose.')+
    row('How does feedback work?','Feedback stays in the dialog until you copy it or request a plain text file. The version is optional. No logs are attached. Check every line before copying or saving. Discarding a draft leaves existing files on disk.')+
    '<div class="communityActions">'+btn('help','Library guide','left')+btn('close','Done','','primary')+'</div></div>');
 $('.privacyGuide h2').focus({preventScroll:true})
}
