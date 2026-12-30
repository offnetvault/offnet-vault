'use strict';
// Only the user's explicit Save sends a cover to this Vault's loopback service.
// Reuse the curated family map, never infer identity from a custom picture.
const coverState=()=>catalog?.covers||{choices:{},revision:0,bytes:0};
const familyKey=f=>'family:'+f.name;
function effectiveCover(id,scope='item'){
 const map=coverState().choices,f=coverIndex.get(id);
 const own=scope==='item'&&map[id],family=f&&map[familyKey(f)];
 if(own)return own;
 // A family that keeps its own cover may still have a title with its own picture.
 if(family&&!(scope==='item'&&family.choice==='art:'+f.name))return family;
 return {choice:'original',x:50,y:50}
}
function coverPicture(x,option,preview=''){
 const name=option.choice,art=coverFamilies.findIndex(row=>'art:'+row[0]===name);
 const f=coverIndex.get(x.id);
 const tag=f?'<span class="familyName">'+esc(f.name)+'</span>':'';
 if(art>=0)return '<span class="'+sceneClass(art)+'" aria-hidden="true"></span>'+tag;
 if(/^image:[a-f0-9]{64}$/.test(name)||preview){
   const src=preview||'/api/covers/'+name.slice(6);
   const position=[option.x,option.y].map(v=>Number.isInteger(v)&&v>=0&&v<=100?v+'%':'50%').join(' ');
   return '<img alt="" decoding="async" loading="lazy" class="customPicture" style="object-position:'+position+'" src="'+esc(src)+'">'+tag
 }
 const own=builtPicture(x);
 if(own&&!(f&&own===familyPicture(f.name)))return photo(own)+tag;
 return isModel(x)?familyScene(x):canvas(x)
}
function savedArtwork(x){return coverPicture(x,effectiveCover(x.id))}
function heroArt(x){
 return effectiveCover(x.id).choice==='original'?canvas(x,'vista'):'<div id="vista">'+savedArtwork(x)+'</div>'
}
function redrawCovers(changed){
 for(const id of changed){
    const entry=cardPool.get(id);
    if(entry){
       if(entry.art)observer.unobserve(entry.art);
       const cover=entry.node.querySelector('.cover');
       cover.innerHTML=savedArtwork(by[id]);
       entry.art=cover.querySelector('canvas');
       if(entry.art&&entry.node.isConnected)observer.observe(entry.art)
    }
    for(const node of $$('.compareCover'))if(node.dataset.model===id)node.innerHTML=savedArtwork(by[id])
 }
 if(page==='home'&&changed.includes(featured[slide])){
    $('#hero').dataset.rendered='';feature()
 }
}
function showCoverEditor(id){
 const x=by[id],f=coverIndex.get(id),members=f?coverFamilies[f.index][2].split(' '):[id];
 const choices=coverState().choices,revision=coverState().revision;
 const overrides=members.filter(k=>choices[k]).length;
 const names=coverFamilies.map(([family,scene],i)=>'<button type="button" class="artTile" data-art-index="'+i+'" aria-label="'+esc(scene)+'" title="'+esc(scene)+'"><span class="'+sceneClass(i)+'"></span><span>'+esc(family)+'</span></button>').join('');
 const familyControl=f?'<div class="coverScope" role="group" aria-label="Apply cover to">'+
   '<button type="button" id="coverSingle">This item</button><button type="button" id="coverFamily">'+esc(f.name)+' family · '+members.length+'</button></div>':'';
 show('<section class="coverEditor"><div class="label">Library artwork</div><h2>Edit cover</h2>'+
    '<p class="coverTitle">'+esc(x.name)+'</p>'+familyControl+
    '<div class="coverStage"><div id="coverSample"></div><span id="coverLabel"></span></div>'+
    '<div class="coverUpload"><input id="coverFile" type="file" hidden accept="image/png,image/jpeg,image/webp">'+
    '<button type="button" id="choosePicture">'+icon('folder',17)+'Choose picture</button><small>Still PNG, JPG or WebP<br>Up to 5 MiB · 16 megapixels</small></div>'+
    '<div id="coverCrop" hidden><label>Horizontal<input aria-label="Horizontal framing" type="range" min="0" max="100" value="50"></label>'+
    '<label>Vertical<input aria-label="Vertical framing" type="range" min="0" max="100" value="50"></label></div>'+
    '<h3>Built-in covers</h3><div class="coverChoices">'+names+'</div>'+
    '<div class="coverLinks"><button id="restorePicture">Restore original</button><button id="useFamily">Use family cover</button></div>'+
    '<label class="coverReplace" hidden><input type="checkbox" id="replaceChoices">Replace '+overrides+' individual '+(overrides===1?'cover':'covers')+' too</label>'+
    '<small class="coverHint" role="status"></small><p class="coverAlert" role="alert" hidden></p>'+
    '<small class="coverPrivacy">'+(state.temporary?'Temporary session. Pictures are discarded on close.':'Saved locally in this profile, including any picture metadata.')+' '+(coverState().bytes/1048576).toFixed(1)+' of 64 MiB used.</small>'+
    '<div class="coverFooter"><button type="button" id="cancelCover">Cancel</button><button type="button" class="primary" id="applyCover">'+icon('ok',16)+'Save cover</button></div></section>');
 const editor=$('.coverEditor'),modal=$('#modal'),picker=$('#coverFile'),sample=$('#coverSample'),error=$('.coverAlert'),apply=$('#applyCover');
 const replace=$('#replaceChoices'),sliders=$$('#coverCrop input'),tiles=$$('.artTile');
 let scope='item',file=null,url='',pending=false,saving=false,ticket=0,dirty=false,option={...effectiveCover(id)};
 const active=()=>editor.isConnected&&modal.open;
 const changed=()=>scope==='family'?members:[id];
 const warn=message=>{error.textContent=message;error.hidden=!message};
 function render(){
   const whole=scope==='family',hasFamily=!!(f&&choices[familyKey(f)]);
   const selected=option.choice==='reset'&&!whole&&hasFamily?choices[familyKey(f)]:option;
   const art=coverFamilies.find(row=>'art:'+row[0]===selected.choice);
   const isImage=!!file||selected.choice.startsWith('image:');
   if(f){
      $('#coverSingle').setAttribute('aria-pressed',String(!whole));
      $('#coverFamily').setAttribute('aria-pressed',String(whole))
   }
   $('#useFamily').hidden=whole||!hasFamily;
   $('.coverReplace').hidden=!whole||!overrides;
   $('#coverCrop').hidden=!isImage||option.choice==='reset';
   sample.innerHTML=coverPicture(x,selected,url);
   const can=sample.querySelector('canvas');if(can)paint(can);
   $('#coverLabel').textContent=pending?'Checking picture…':art?art[1]:isImage?'Your picture':'Original artwork';
   tiles.forEach((el,i)=>el.setAttribute('aria-pressed',String(art===coverFamilies[i])));
   sliders.forEach((el,i)=>el.value=i?option.y:option.x);
   const n=whole&&!replace.checked?members.length-overrides:whole?members.length:1;
   const note=whole?'Applies to '+n+' of '+members.length+' '+f.name+' entries.'+
     (overrides&&!replace.checked?' Individual choices will stay in place.':''):
     option.choice==='reset'&&hasFamily?'This item will follow the family cover.':'Only this item will change.';
   $('.coverHint').textContent=note;
   apply.disabled=saving||pending||!(dirty||whole&&replace.checked&&overrides)||!n;
 }
 function select(next){
    ticket++;file=null;url='';pending=false;dirty=true;warn('');
    option={choice:next,x:50,y:50};render()
 }
 function setScope(value){
    if(scope===value||saving)return;
    scope=value;replace.checked=false;warn('');
    if(!dirty||['reset','original'].includes(option.choice)){
       option={...effectiveCover(id,scope)};dirty=false
    }
    render()
 }
 if(f){
   $('#coverSingle').onclick=()=>setScope('item');
   $('#coverFamily').onclick=()=>setScope('family')
 }
 tiles.forEach((el,i)=>el.onclick=()=>select('art:'+coverFamilies[i][0]));
 replace.onchange=render;
 $('#restorePicture').onclick=()=>select(scope==='item'&&f&&choices[familyKey(f)]?'original':'reset');
 $('#useFamily').onclick=()=>select('reset');
 $('#cancelCover').onclick=()=>{ticket++;detail(id)};
 $('#choosePicture').onclick=()=>picker.click();
 sliders.forEach((el,i)=>el.oninput=()=>{
    option[i?'y':'x']=Number(el.value);
    const img=sample.querySelector('img');
    if(img)img.style.objectPosition=option.x+'% '+option.y+'%';
    dirty=true;apply.disabled=pending||saving||scope==='family'&&!replace.checked&&overrides===members.length
 });
 picker.onchange=async()=>{
    const chosen=picker.files[0];picker.value='';if(!chosen||saving)return;
    const token=++ticket;
    pending=true;warn('');render();
    try{
       if(!['image/png','image/jpeg','image/webp'].includes(chosen.type)||!chosen.size||chosen.size>5*1024*1024)
         throw Error('Choose a PNG, JPG or WebP picture up to 5 MiB.');
       const data=await new Promise((resolve,reject)=>{
          const reader=new FileReader();
          reader.onerror=()=>reject(Error('Could not read that file.'));
          reader.onload=()=>resolve(reader.result);
          reader.readAsDataURL(chosen)
       });
       const img=new Image();img.src=data;
       try{await img.decode()}catch{throw Error('That file could not be opened as a picture.')}
       if(!img.naturalWidth||!img.naturalHeight||Math.max(img.naturalWidth,img.naturalHeight)>8192||img.naturalWidth*img.naturalHeight>16000000)
         throw Error('Use a picture up to 16 megapixels and 8192 pixels per side.');
       if(token!==ticket||!active())return;
       file=chosen;url=data;option={choice:'upload',x:50,y:50};dirty=true
    }catch(e){if(active()&&token===ticket)warn(e.message)}
    finally{if(active()&&token===ticket){pending=false;render()}}
 };
 apply.onclick=async()=>{
    if(pending||saving||apply.disabled)return;
    const selection=scope==='family'&&option.choice==='original'?{...option,choice:'reset'}:option;
    const ids=changed(),params=new URLSearchParams({id,scope,revision,...selection,replace:scope==='family'&&replace.checked});
    saving=true;warn('');
    const controls=Array.from(modal.querySelectorAll('button,input')).filter(el=>!el.disabled);
    controls.forEach(el=>el.disabled=true);
    const block=e=>e.preventDefault();
    modal.addEventListener('cancel',block);
    try{
       const next=await data('/api/covers?'+params,{method:'POST',headers:{'X-Vault':catalog.key,'Content-Type':'application/octet-stream'},body:file});
       catalog.covers=next;
       redrawCovers(ids);
       if(active())detail(id);
       toast(scope==='family'?'Family cover saved':'Cover saved')
    }catch(e){
       if(active()){controls.forEach(el=>el.disabled=false);warn(e.message);error.scrollIntoView({block:'nearest'})}
    }finally{modal.removeEventListener('cancel',block);saving=false}
 };
 render();$('#choosePicture').focus({preventScroll:true})
}
