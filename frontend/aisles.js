'use strict';
// The three lists in Download & Store, like aisles in a shop. Every catalog
// title sits in exactly one group with one plain line about it. Edit the words
// here. The catalog records stay as they are, and tests/picks.cjs checks that
// no title is missing or listed twice.
const originalsLine='The publisher’s full files, for training or converting models.';
const aisles={
 ai:[
  {key:'qwen',part:'Chat models',name:'Qwen',noun:'version',about:'Chat, coding and reading screenshots. By Alibaba.',titles:[
   ['tiny','Very small. Only for simple questions, so check its answers.'],
   ['q4b','A small chat model for laptops and PCs without a graphics card.'],
   ['q8b','An older chat model. Text only.'],
   ['q9b','A good first choice. Answers everyday questions and can look at screenshots.'],
   ['q38','A larger chat model that can also look at screenshots.'],
   ['q38-8bit','The same 27B model in higher quality. Needs more memory.'],
   ['qwen4','A newer, large chat model in three parts. Needs a recent version of llama.cpp.'],
   ['qwen4-8bit','The same 35B model in higher quality. Needs even more memory.'],
   ['coder','For writing and checking code.'],
   ['next','A larger coding model for PCs with a lot of memory.']
  ],originals:['src4','src9','src27','src35','srccode']},
  {key:'gpt',part:'Chat models',name:'GPT',noun:'version',about:'Reasoning and math. The open models from OpenAI.',titles:[
   ['oss20','Reasoning, math and a second opinion on code. Text only.'],
   ['oss120','The large version. Needs a PC with a lot of memory.']
  ]},
  {key:'gemma',part:'Chat models',name:'Gemma',noun:'version',about:'Chat, pictures and translation. By Google.',titles:[
   ['gem12','A lighter model that can read diagrams and document pages.'],
   ['translate','Translates text. Test the languages you need first.'],
   ['gem26','A larger model for charts, pictures and page images.'],
   ['gem31','The largest Gemma model here, for pictures and writing.'],
   ['gem26-8bit','The same 26B model in higher quality. Needs more memory.']
  ],originals:['srcgem']},
  {key:'glm',part:'Chat models',name:'GLM',noun:'version',about:'Logic and code, or reading text in scans. By Z.ai.',titles:[
   ['ocr','Reads the text in pictures of pages. It isn’t a chat model.'],
   ['glm47','Another choice for logic and code. Text only.']
  ]},
  {key:'llama',part:'Chat models',name:'Llama',noun:'version',about:'One small chat model. By Meta.',titles:[
   ['llama3b','A small text-only chat model. Read Meta’s license terms first.']
  ]},
  {key:'mistral',part:'Chat models',name:'Mistral',noun:'version',about:'Coding, or one very large chat model. By Mistral AI.',titles:[
   ['devstral','For fixing code across several files.'],
   ['mistral119','A very large chat model that can also look at pictures.']
  ]},
  {key:'speech',part:'Speech, pictures and more',name:'Speech',about:'Turn recordings into text, or read text aloud.',titles:[
   ['base-en','Turns English recordings into text. Small and quick.'],
   ['turbo','Turns recordings into text. Faster than the full version.'],
   ['whisper-v3','The full version, for many languages. Slower.'],
   ['piper','Reads text aloud in an English voice. Very small.'],
   ['kokoro','Reads longer text aloud, with several English voices.']
  ]},
  {key:'pictures',part:'Speech, pictures and more',name:'Pictures',about:'Make new pictures or edit your own.',titles:[
   ['sdxl','Makes pictures from a description. Everything is in one model file.'],
   ['flux','Edits pictures or makes new ones.'],
   ['zimage','Makes pictures from a description, quickly.']
  ]},
  {key:'video',part:'Speech, pictures and more',name:'Video',about:'Make short clips.',titles:[
   ['wan','Makes short clips from a description or a picture. Needs a lot of memory.']
  ]},
  {key:'search',part:'Speech, pictures and more',name:'Search helpers',about:'Find passages by meaning. These don’t chat.',titles:[
   ['embed','Helps search documents by meaning.'],
   ['bge','Another choice, made for many languages.']
  ],originals:['srcembed']}
 ],
 read:[
  {key:'encyclopedias',name:'Encyclopedias',about:'Wikipedia, a dictionary and travel guides.',titles:[
   ['wiki','The English encyclopedia, with pictures. Very large.'],
   ['dictionary','A large dictionary, explained in English.'],
   ['travel','Destinations, routes and places to stay.']
  ]},
  {key:'books',name:'Books',about:'Classic books and free textbooks.',titles:[
   ['books','Thousands of classic books. Very large.'],
   ['education-0','Free textbooks and how-to guides on many subjects.'],
   ['education-1','Free college textbooks.']
  ]},
  {key:'learning',name:'Learning',about:'Learn to code, or explore science and math.',titles:[
   ['education-2','Lessons for learning to write code.'],
   ['education-3','Interactive science and math simulations.']
  ]},
  {key:'home',name:'Home & repair',about:'Phones, appliances, homes, gardens and cars.',titles:[
   ['repair-0','Repairs with pictures for phones, laptops and appliances.'],
   ['repair-1','Repair tips for small appliances and electronics.'],
   ['practical-0','Answers about fixing and improving a home.'],
   ['practical-1','Answers about plants, lawns and garden problems.'],
   ['practical-3','Answers about repairing cars and other vehicles.'],
   ['practical-2','Answers about circuits and components.'],
   ['practical-4','Practical projects for sustainable living.']
  ]},
  {key:'computers',cover:'zeal',name:'Computer help',about:'Windows, Linux, servers and Raspberry Pi.',titles:[
   ['computers-0','Answers about Windows, programs and home computers.'],
   ['computers-1','Answers about Ubuntu Linux.'],
   ['computers-4','Answers about Linux and similar systems.'],
   ['computers-3','Answers about Raspberry Pi projects.'],
   ['computers-2','Answers for people who look after servers.'],
   ['repair-2','The manual for FreeCAD, a free 3D design program.']
  ]},
  {key:'manuals',name:'Programming manuals',about:'Look up code. These are to read, not to run.',titles:[
   ['devdocs-6','The Python manual. The program itself is in Software.'],
   ['devdocs-4','The JavaScript manual.'],
   ['devdocs-3','For building web pages.'],
   ['devdocs-2','For styling web pages.'],
   ['devdocs-1','The C++ manual.'],
   ['devdocs-7','The Rust manual.'],
   ['devdocs-0','For PowerShell commands and scripts.'],
   ['devdocs-5','For Git commands.'],
   ['stack','Programming questions and answers. Very large.']
  ]}
 ],
 // Most programs in the catalog are for Windows, so Linux gets its own order.
 software:onLinux?[
  {key:'run',name:'Run AI models',about:'The program that opens the models you save.',titles:[
   ['ubuntu','Runs GGUF models, with or without a graphics card.']
  ]},
  {key:'backup',name:'Rescue disk',about:'Recover a PC that doesn’t start.',titles:[
   ['rescue','Starts a PC from USB to back up or restore whole drives.']
  ]},
  {key:'windows',cover:'zip',name:'For Windows PCs',about:'Keep them for a Windows PC. They don’t run on Linux.',titles:[
   ['ollama','A program that runs models. It isn’t a model itself.'],
   ['llama-win','Runs GGUF models, with or without a graphics card.'],
   ['whisper-win','Turns recordings into text. Needs a Whisper model.'],
   ['sd-win','Makes pictures. Needs a picture model.'],
   ['kobold','Runs GGUF models and opens its own chat page.'],
   ['zip','Opens ZIP, 7z and other packed files.'],
   ['naps','Scans paper and saves it as PDF.'],
   ['kiwix','Opens saved books and guides outside Vault.'],
   ['pandoc','Turns documents into other formats. You type commands to use it.'],
   ['restic','Backs up your own files. You type commands to use it.'],
   ['rufus','Makes a bootable USB drive. This erases the USB drive.'],
   ['python','The Python programming language, as an installer.'],
   ['git','Keeps track of changes in code projects.'],
   ['uv','Sets up Python projects and their packages.'],
   ['zeal','Reads programming manuals offline.'],
   ['rg','Finds text in files quickly. You type commands to use it.']
  ]},
  {key:'other',name:'For other computers',about:'Run models on a Mac or a computer with an Arm chip.',titles:[
   ['mac','Runs GGUF models on Macs with Apple chips.'],
   ['arm','Runs GGUF models on Arm computers with Ubuntu Linux.'],
   ['winarm','Runs GGUF models on Windows PCs with Arm chips.']
  ]}
 ]:[
  {key:'run',name:'Run AI models',about:'Programs that open the models you save, such as Ollama.',titles:[
   ['ollama','A program that runs models. It isn’t a model itself.'],
   ['llama-win','Runs GGUF models, with or without a graphics card.'],
   ['whisper-win','Turns recordings into text. Needs a Whisper model.'],
   ['sd-win','Makes pictures. Needs a picture model.'],
   ['kobold','Runs GGUF models and opens its own chat page.']
  ]},
  {key:'everyday',name:'Everyday tools',about:'Packed files, paper scans, documents and saved books.',titles:[
   ['zip','Opens ZIP, 7z and other packed files.'],
   ['naps','Scans paper and saves it as PDF.'],
   ['kiwix','Opens saved books and guides outside Vault.'],
   ['pandoc','Turns documents into other formats. You type commands to use it.']
  ]},
  {key:'backup',name:'Backup & rescue',about:'Copy your files safely, or recover a PC.',titles:[
   ['restic','Backs up your own files. You type commands to use it.'],
   ['rufus','Makes a bootable USB drive. This erases the USB drive.'],
   ['rescue','Starts a PC from USB to back up or restore whole drives.']
  ]},
  {key:'coding',name:'Coding',about:'Python, Git and other tools for writing code.',titles:[
   ['python','The Python programming language, as an installer.'],
   ['git','Keeps track of changes in code projects.'],
   ['uv','Sets up Python projects and their packages.'],
   ['zeal','Reads programming manuals offline.'],
   ['rg','Finds text in files quickly. You type commands to use it.']
  ]},
  {key:'other',name:'For other computers',about:'Run models on Linux, Mac or Windows on Arm.',titles:[
   ['ubuntu','Runs GGUF models on Ubuntu Linux.'],
   ['mac','Runs GGUF models on Macs with Apple chips.'],
   ['arm','Runs GGUF models on Arm computers with Ubuntu Linux.'],
   ['winarm','Runs GGUF models on Windows PCs with Arm chips.']
  ]}
 ]
};
const aisleWords={ai:['model','AI models'],read:['title','books or guides'],software:['program','programs']};
const aisleIndex=new Map(Object.entries(aisles).flatMap(([tab,groups])=>groups.flatMap(group=>
 [...group.titles,...(group.originals||[]).map(id=>[id,originalsLine])].map(([id,line])=>[id,{tab,group,line}]))));

// Storage sorts what is saved with the same words as the lists above.
function savedTopic(x){
 if(x.added)return x.type==='ai'?'AI models you added':'Programs you added';
 const {tab,group}=aisleIndex.get(x.id);
 return group.originals?.includes(x.id)?'Original model files':tab==='ai'?group.part:tab==='software'?'Programs':group.name
}
function savedTopicRows(saved){
 const rows=new Map();
 for(const x of saved){
   const name=savedTopic(x),row=rows.get(name)||{name,count:0,bytes:0};
   ++row.count;row.bytes+=x.bytes+(x.vision?.bytes||0);rows.set(name,row)
 }
 return [...rows.values()].sort((a,b)=>b.bytes-a.bytes||a.name.localeCompare(b.name))
}

function aisleMatches(tab,term){
 const hit=id=>{
   const {group,line}=aisleIndex.get(id);
   return by[id]&&(!term||findMatch([searchText.get(id)||by[id].name,group.name,line].join(' '),term))
 };
 return aisles[tab].map(group=>({group,titles:group.titles.map(([id])=>id).filter(hit),originals:(group.originals||[]).filter(hit)})).
   filter(row=>row.titles.length||row.originals.length)
}
const aisleTotal=(tab,term)=>aisleMatches(tab,term).reduce((n,row)=>n+row.titles.length+(term?row.originals.length:0),0);
// A typed name can belong to another list, for example a program among models.
function aisleElsewhere(tab,term){
 return term?Object.keys(aisles).filter(other=>other!==tab).map(other=>[other,aisleTotal(other,term)]).filter(([,n])=>n).
   map(([other,n])=>btn('store-look',n+(n===1?' match in ':' matches in ')+storeTabs.find(([key])=>key===other)[1],'right','soft',other)).join(''):''
}
const roughSize=n=>n>=9.95e9?Math.round(n/1e9)+' GB':n>=1e9?(n/1e9).toFixed(1)+' GB':Math.max(1,Math.round(n/1e6))+' MB';
function aisleRow(id){
 const x=by[id],chosen=storeView.chosen.has(id);
 return '<article class="storeRow aisleRow'+(chosen?' chosen':'')+'">'+
   '<button class="storeItem" data-act="store-info" data-id="'+esc(id)+'"><span class="storeWords"><b>'+esc(x.name)+'</b>'+
   (pickIndex.get(id)?.first?'<span class="aisleTag">Suggested</span>':'')+
   '<small>'+esc(aisleIndex.get(id)?.line||x.role)+'</small>'+storeFacts(x)+'</span></button>'+storeControl(x)+'</article>'
}
function aisleGroup(tab,{group,titles,originals},term){
 const key=tab+':'+group.key,all=group.titles.map(([id])=>id).filter(id=>by[id]);
 const ids=[...all,...(group.originals||[])],sizes=all.map(id=>by[id].bytes);
 const low=roughSize(Math.min(...sizes)),high=roughSize(Math.max(...sizes));
 const chosen=ids.filter(id=>storeView.chosen.has(id)).length,saved=ids.filter(id=>by[id]&&ready(id)).length;
 const word=group.noun||aisleWords[tab][0];
 // A search opens what it finds without changing which groups were left open.
 return '<details class="aisle" data-aisle="'+key+'"'+(term||storeView.open.has(key)?' open':'')+'><summary>'+
   '<span class="cover">'+coverArt(by[group.cover||all[0]])+'</span><span class="storeWords"><b>'+esc(group.name)+'</b><small>'+esc(group.about)+'</small></span>'+
   '<span class="aisleFacts"><b>'+(term?titles.length+originals.length+' found':storeCount(all.length,word))+'</b><small>'+(low===high?low:low+' – '+high)+'</small>'+
   (chosen?'<small class="warn">'+chosen+' selected</small>':'')+(saved?'<small class="good">'+saved+' saved</small>':'')+'</span>'+icon('right',18)+'</summary>'+
   titles.map(aisleRow).join('')+
   (originals.length?'<details class="aisleMore" data-aisle="'+key+'+"'+((term?!titles.length:storeView.open.has(key+'+'))?' open':'')+'><summary>Original files · '+originals.length+'</summary>'+
     '<p>'+originalsLine+' Large, and most people don’t need them.</p>'+originals.map(aisleRow).join('')+'</details>':'')+'</details>'
}
function aisleHelp(tab,term,found){
 if(!found)return '';
 const elsewhere=aisleElsewhere(tab,term);
 if(elsewhere)return '<span class="aisleElse">Also '+elsewhere+'</span>';
 if(tab==='read')return 'Read them here in Vault once they’re saved.';
 if(tab==='software')return 'Vault saves these programs. It never installs them.';
 if(pickView.reading)return 'Checking this PC’s memory…';
 if(pickView.problem)return '<span class="aisleElse">Can’t read this PC’s memory. You can still save models. '+btn('store-estimate','Try again','recover','soft')+'</span>';
 return detectedProfiles(storeView.pc).length?'You can save any of them. “Should fit” is about this PC’s memory.':'You can save any of them. This PC’s memory isn’t known.'
}
function drawAisle(tab,term){
 const host=$('#storeResults'),rows=aisleMatches(tab,term);
 const [word,many]=aisleWords[tab];
 const spot=host.contains(document.activeElement)&&document.activeElement.tagName==='SUMMARY'?document.activeElement.parentElement.dataset.aisle:'';
 $('#storeMatches').textContent=storeCount(aisleTotal(tab,term),word);
 $('#storeHelp').innerHTML=aisleHelp(tab,term,rows.length);
 let part='';
 host.innerHTML=rows.map(row=>{
   const heading=row.group.part&&row.group.part!==part?'<h3 class="aislePart">'+esc(part=row.group.part)+'</h3>':'';
   return heading+aisleGroup(tab,row,term)
 }).join('')||'<div class="storeEmpty">'+icon('search',26)+'<b>No '+many+' here match “'+esc(term)+'”</b><div class="actions">'+aisleElsewhere(tab,term)+storeMore(tab)+btn('store-reset-search','Clear search','close','soft')+'</div></div>';
 if(tab==='ai'&&!term)host.insertAdjacentHTML('beforeend','<p class="aisleNote">'+(onLinux?'The program that runs models is':'Ollama and other programs that run models are')+' in Software. '+btn('store-tab','Open Software','right','soft','software')+'</p>');
 if(spot)host.querySelector('[data-aisle="'+spot+'"]>summary')?.focus({preventScroll:true})
}
// Toggle events don't bubble, so the list listens while they travel down.
function rememberAisle(e){
 const key=e.target.dataset?.aisle;
 if(key&&!finderTerm())storeView.open[e.target.open?'add':'delete'](key)
}
