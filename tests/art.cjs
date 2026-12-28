// Exercise every catalog illustration on a draw-only surface. No real browser required.
const fs=require('node:fs');
const path=require('node:path');
const vm=require('node:vm');
const assert=require('node:assert/strict');
const text=file=>fs.readFileSync(path.join(__dirname,'..',file),'utf8');
const art=text('frontend/art.js');
const catalog=JSON.parse(text('assets/catalog.json'));
const items=catalog.items.flatMap(x=>x.files[0].path.endsWith('.zim')
 ? x.files.map((_,i)=>({id:x.files.length===1?x.id:x.id+'-'+i,type:'read'}))
 : [{id:x.id,type:x.group==='originals'?'weights':x.files[0].path.startsWith('Software/')&&x.id!=='kokoro'?'software':'ai'}]);
assert.equal(items.length,91);
assert.equal(items.filter(x=>x.type==='ai').length,33);
assert.equal(items.filter(x=>x.type==='weights').length,7);
const paint=vm.runInNewContext(art+'\npaint',{});
const forbidden=/\b(getImageData|putImageData|readPixels|toBlob|toDataURL|convertToBlob|captureStream|transferToImageBitmap)\b/;
for(const file of fs.readdirSync(path.join(__dirname,'../frontend')).filter(name=>name.endsWith('.js'))){
  assert.doesNotMatch(text('frontend/'+file),forbidden,file+' requests image access');
}
function draw({id:art,type},view,coverWidth=0){
  let paths=0,fills=0,strokes=0;
  const gradient=()=>({addColorStop(){}});
  const ctx={createLinearGradient:gradient,createRadialGradient:gradient,
    beginPath(){paths++},fill(){fills++},fillRect(){fills++},stroke(){strokes++}};
  for(const name of ['scale','save','restore','lineTo','moveTo','arc','quadraticCurveTo','bezierCurveTo','closePath','translate','rotate','roundRect'])ctx[name]=()=>{};
  const c={id:view==='hero'?'vista':'',dataset:{art,type,coverWidth},
    parentElement:{classList:{contains:name=>name===view}},
    getContext(kind){assert.equal(kind,'2d');return ctx}};
  paint(c);
  assert.equal(c.width,view==='hero'?2600:view==='banner'?1370:coverWidth===320?548:822);
  assert.equal(c.height,view==='cover'?(coverWidth===320?240:360):600);
  assert.ok(paths>5&&fills>0&&fills+strokes>6,art+' rendered no content');
}
for(const item of items){draw(item,'cover');draw(item,'cover',320);draw(item,'cover',740);draw(item,'banner')}
for(const key of ['wiki','repair-0','travel'])draw(items.find(x=>x.id===key),'hero');
console.log('Draw-only artwork passed for 91 cards, 91 detail banners and 3 featured landscapes.');
