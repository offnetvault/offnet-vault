'use strict';
// The owner's own addresses. No file, web page or setting can change them.
const supportPage='https://ko-fi.com/offnetvault';
// Where people find newer versions and can post a report.
const projectPage='github.com/offnetvault/offnet-vault';
const reportMail='support@offnetvault.com';
const reportKinds={
 bug:['Report a problem','alert','What went wrong?','What did you try? What did you expect? What actually happened?'],
 idea:['Suggest a feature','ai','What would you like to do?','Describe the task and how this would help you.'],
 feedback:['General feedback','feedback','What worked for you?','Tell us what felt easy or confusing.'],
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
// A link in Online mode, like the other links in Vault. Otherwise only the address.
function projectLink(path=''){
 const address=projectPage+path;
 return state.mode==='online'&&!state.preview&&!state.temporary?
    '<a target="_blank" rel="noopener noreferrer" href="https://'+address+'">'+address+'</a>':'<span class="canCopy">'+address+'</span>'
}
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
// The reviewed text as a draft in the person's own email app. Vault itself sends
// nothing. Windows cuts off very long addresses, so a long text is pasted there.
const mailLimit=1900;
function reportDraft(text){
 const safe=s=>encodeURIComponent(s.toWellFormed?.()??s).replace(/[!'()*]/g,c=>'%'+c.charCodeAt(0).toString(16).toUpperCase());
 const draft=body=>'mailto:'+reportMail+'?subject='+safe(text.split('\n',1)[0])+'&body='+safe(body.replaceAll('\n','\r\n'));
 const url=draft(text);
 return url.length<=mailLimit?{url,whole:true}:{url:draft('Paste your report here.'),whole:false}
}
function openOutside(url){
 // A real link, because the Linux window ignores window.open. The Vault window
 // hands the address to the system. An email needs no empty tab in a browser.
 const link=document.createElement('a');
 link.href=url;link.rel='noopener noreferrer';
 if(catalog.desktop||!url.startsWith('mailto:'))link.target='_blank';
 link.click()
}
function openCommunity(first){
 const dialog=$('#community');
 if(dialog.open||!catalog||!state)return;
 let kind='',draft='',includeVersion=false,view='',review=null,returnTo='close',approvedPage='';
 const button=(action,title,glyph='',cl='')=>'<button type="button" data-community="'+action+'" class="'+cl+'">'+(glyph?icon(glyph,17):'')+esc(title)+'</button>';
 const privacy=()=>kind==='security'?'<div class="communityCaution">'+icon('verify',19)+
    '<span>Keep this private. Send it by email, never as a public post. An email or a saved file is not encrypted, so leave out passwords and private files.</span></div>':'';
 function showView(next,title,label,glyph,body){
    view=dialog.dataset.view=next;
    dialog.innerHTML='<div class="communityBody"><div class="communityTop"><div>'+icon(glyph,21)+esc(label)+'</div>'+
      '<button type="button" class="icon" aria-label="Close" data-community="close">'+icon('close',18)+'</button></div>'+
      '<h2 tabindex="-1" id="communityTitle">'+esc(title)+'</h2>'+body+'</div>';
    if(!dialog.open)dialog.showModal();
    dialog.scrollTop=0;
    $('#communityTitle').focus({preventScroll:true})
 }
 function support(){
    approvedPage=supportDestination();
    showView('support','Support OffNet Vault','Voluntary support','heart',
     '<p>OffNet Vault is free for everyone, with every feature. Your support helps fund development, hardware testing and new features.</p>'+
     '<div class="communityInfo">'+icon('heart',22)+'<div><b>Donations go through Ko-fi</b><p class="canCopy">'+esc(supportAddress())+'</p><p>'+
     (approvedPage?'The page opens in your normal browser. Vault sends nothing about you or your library.':
        'Vault opens websites only in Online mode. Copy the address and open it in your browser.')+'</p></div></div>'+
     '<div class="communityActions">'+button('close','Not now')+
     (approvedPage?button('openPage','Open Ko-fi','heart','primary'):button('copyPage','Copy address','copy','primary'))+'</div>'+
     '<div class="communityFoot" id="communityMessage" role="status"></div>')
 }
 function choose(){
    draft='';kind='';review=null;includeVersion=false;
    showView('choose','Feedback & issues','Help improve the app','feedback',
      '<p>What is it about? You write it here and send it from your own email app. You don’t need an account.</p><div class="communityKinds">'+
      Object.entries(reportKinds).map(([key,[title,glyph]])=>'<button type="button" data-community="'+key+'">'+icon(glyph,21)+
       '<span>'+esc(title)+'</span>'+(key==='security'?'<small>Private</small>':'')+icon('right',17)+'</button>').join('')+
      '</div><div class="communityFoot">Reports go to <span class="canCopy">'+reportMail+'</span>. No logs, files, prompts or hardware details are attached.</div>')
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
    showView('preview','Check your report','Nothing sent yet','verify',privacy()+
      '<p class="communityReview"><b>'+notice+'</b> Check for anything the filter missed. Only the text below is shared.</p>'+
      '<pre id="communityPreview" tabindex="0" aria-label="Report preview"></pre>'+
      (review.hasContent?'<label class="communityCheck"><input type="checkbox" id="communityConfirm"> I checked the text. It’s okay to share it.</label>':
      '<p class="communityWarn">There’s no visible description left. Edit the report and describe the issue without private details.</p>')+
      '<div class="communityActions">'+button('edit','Edit','left')+button('save','Save file','down')+button('copy','Copy','copy')+button('mail','Send by email','mail','primary')+'</div>'+
      '<div class="communityFoot" id="communityMessage" role="status">Send by email opens your email app with this text, addressed to '+reportMail+'. You press Send there. We will see your email address.</div>'+
      (kind==='security'?'':'<div class="communityFoot">You can also post the text on '+projectLink('/issues')+'. That needs a free GitHub account, and everyone can read it.</div>'));
    $('#communityPreview').textContent=review.text;
    const confirm=$('#communityConfirm');
    allow(false);
    if(confirm)confirm.onchange=()=>allow(confirm.checked)
 }
 function allow(yes){for(const key of ['save','copy','mail'])$('[data-community="'+key+'"]').disabled=!yes}
 async function copy(text,done,failed){
    const status=$('#communityMessage');
    try{
       await navigator.clipboard.writeText(text);
       status.textContent=done
    }catch{status.textContent=failed}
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
 // Only the text that was shown and approved leaves this window.
 function share(action){
    if(!review?.hasContent||!$('#communityConfirm')?.checked)return;
    if($('#communityPreview').textContent!==review.text)return edit();
    const status=$('#communityMessage');
    if(action==='copy')return copy(review.text,'Copied. Paste it into an email to '+reportMail+'.','The text could not be copied. Try again, or choose Save file.');
    if(action==='mail'){
       const mail=reportDraft(review.text);
       openOutside(mail.url);
       status.textContent=mail.whole?'Your email app should open with this report. Press Send there. If it doesn’t, choose Copy and send the text to '+reportMail+' from any mailbox.':
          'This report is too long to fill in. Choose Copy, paste it into the email to '+reportMail+' and press Send there.';
       return
    }
    try{
       saveLocalReport(kind,review.text);
       status.textContent='Save requested. Check your Downloads folder or the save window. You can attach the file to an email to '+reportMail+'.'
    }catch{status.textContent='The file could not be saved. Try again, or choose Copy.'}
 }
 function act(action){
    if(action==='close')return view==='discard'?edit():leave('close');
    if(action==='discard'&&view==='discard')return returnTo==='choose'?choose():close();
    if(action==='back')return leave('choose');
    if(action==='edit')return edit();
    if(action==='copyPage'&&view==='support')return copy(supportAddress(),'Copied. Paste it into your browser.','The address could not be copied. Type it into your browser instead.');
    if(action==='openPage'&&view==='support'){
       const url=supportDestination();
       if(!url||url!==approvedPage)return support();
       openOutside(url);return close()
    }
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
    if(view==='preview'&&['save','copy','mail'].includes(action))return share(action)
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
 if(first==='support')support();else choose()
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
    row('How do reports work?','You write a report, check the whole text and approve it. Send by email then opens your own email app with that text, addressed to '+reportMail+'. Nothing leaves this PC until you press Send there. We will see your email address. You can also copy the text or save it as a plain text file. The app version is optional, and no logs are attached.')+
    '<div class="communityActions">'+btn('help','Library guide','left')+btn('close','Done','','primary')+'</div></div>');
 $('.privacyGuide h2').focus({preventScroll:true})
}
