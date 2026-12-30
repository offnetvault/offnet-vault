'use strict';
// Original offline cover illustrations. All coordinates are relative to a 600px high canvas.
function paint(c) {
 const hero=c.id==='vista', k=c.dataset.art, type=c.dataset.type;
 let s=17;for(const a of k)s=(s*31+a.charCodeAt(0))%2147483647;
 const rand=()=>((s=s*16807%2147483647)/2147483647),pi=Math.PI;
 // Library thumbnails are generally 300–370 CSS pixels wide. Keep at
 // least 1.25x device resolution up to the original 822px cap. Draw full
 // detail banners and hero scenes at their original resolution.
 const px=Number(c.dataset.coverWidth)*(globalThis.devicePixelRatio||1);
 const thumbnail=px>0?Math.min(.6,Math.max(.4,Math.ceil(px*12.5/1370)/10)):.6;
 const w=hero?2600:1370,h=600,scale=hero||c.parentElement.classList.contains('banner')?1:thumbnail;
 c.width=w*scale;c.height=h*scale;
 const g=c.getContext('2d');g.scale(scale,scale);
 const grad=(colors,x=0,y=0,X=0,Y=h)=>{
   let t=g.createLinearGradient(x,y,X,Y);colors.forEach((a,i)=>t.addColorStop(i/(colors.length-1),a));return t
 };
 function polygon(p,col){g.fillStyle=col;g.beginPath();p.forEach(([x,y])=>g.lineTo(x,y));g.closePath();g.fill()}
 function rect(x,y,a,b,col){g.fillStyle=col;g.fillRect(x,y,a,b)}
 function dot(x,y,r,col){g.fillStyle=col;g.beginPath();g.arc(x,y,r,0,pi*2);g.fill()}
 function pine(x,y,H,col){
   const b=H*(.11+rand()*.12);rect(x-H*.013,y-H,H*.026,H,col);
   for(let j=1;j<9;j++){let Y=y-H+j*H*.10,B=b*(.2+.085*j);
    polygon([[x,Y-H*.23],[x-B,Y+rand()*H*.035],[x,Y-H*.026],[x+B,Y+rand()*H*.035]],col)}
 }
 function landscape(){
  const sea=k==='travel',green=k==='repair-0'||k.includes('practical'),night=k==='books'||k==='dictionary'||k.includes('computers');
  const colors=sea?['#2b2521','#c98f5f','#ffdca8','#a56e4a','#6b4a38','#3b2c24','#1a1512','#0c0a09']:
     green?['#28241f','#a98a6a','#ffe3b0','#8c7358','#5d4c3d','#3a3029','#1b1714','#0c0b0a']:
     night?['#0e0d0d','#5d4c42','#e0b184','#7a6151','#4b3f37','#2f2925','#171412','#0a0909']:
     ['#2a1b13','#b5713f','#ffc077','#a0673e','#6d452c','#40291d','#1c1410','#0b0908'];
  const X=w*(hero?.745:.55),Y=hero?200:226,R=hero?133:152;
  rect(0,0,w,h,grad([colors[0],colors[1],colors[2],colors[2]],0,-75,0,342));
  const glow=g.createRadialGradient(X,Y,1,X,Y,600);
  glow.addColorStop(0,'#ffd29ac9');glow.addColorStop(1,'#f3b26d00');rect(0,0,w,h,glow);
  for(let i=0;i<130;i++)dot(rand()*w,rand()*190,rand()*1.7,'#fffbe878');
  dot(X,Y,R,grad(['#fff3dc','#ffc985'],0,Y-R,0,Y+R));
  for(let i=0;i<75;i++){
   let x=rand()*w,y=30+rand()*238,L=40+rand()*370;
   polygon([[x,y],[x+L*.33,y-3-rand()*9],[x+L*.6,y-4],[x+L,y+rand()*2]],rand()>.5?'#ffe2b82a':'#e09a6025')
  }
  function ridge(base,A,col,j,trees=false){
    const pts=[[0,h]],phase=rand()*6.28;let z=0;
    for(let x=0;x<w+4;x+=3){
     z=z*.93+(rand()-.5)*9;
     const y=base+A*(.45*Math.sin(x/215+phase)+.29*Math.cos(x/96+j)+.21*Math.sin(x/49+phase)+.06*Math.sin(x/12))+z
      -(trees?Math.max(0,x/w-.83)*560:0);
     pts.push([x,y]);if(trees&&rand()>.49)pine(x,y+13,15+rand()**3*(j===6?102:53),col)
    }
    pts.push([w,h]);polygon(pts,col)
  }
  ridge(285,75,colors[3],1);
  // A steep, fractured summit with a lit face.
  const cx=w*(hero?.858:.71),cy=134;
  const slope=[[cx-435,361],[cx-255,270],[cx-178,263],[cx-118,227],[cx-69,211],[cx-32,169],[cx-19,171],[cx,cy],[cx+38,162],[cx+64,168],[cx+106,220],[cx+159,238],[cx+287,336],[cx+437,421],[cx-460,430]];
  polygon(slope,colors[4]);
  polygon([...slope.slice(0,8),[cx-20,192],[cx-43,211],[cx-45,235],[cx-87,245],[cx-145,313],[cx-209,320],[cx-312,372]],'#ffe5a957');
  for(let j=0;j<21;j++){let a=rand()*174,b=cy+a*.75+rand()*50;polygon([[cx-a,b],[cx-a-35-rand()*88,b+52],[cx-a-12,b+17]],'#ffe7bc34')}
  ridge(354,73,colors[4],2);ridge(386,77,colors[5],3);
  if(sea){
   rect(0,390,w,210,grad(['#ffd29a','#8a5f43','#2a211c'],0,390,0,600));
   for(let i=0;i<320;i++)rect(X+(rand()-.5)*420,392+rand()*205,rand()*56,rand()*4,'#ffdb9c7d')
  }else ridge(466,82,colors[6],4,true);
  ridge(sea?614:553,75,colors[7],6,true);
  for(let i=0;i<12;i++)pine(w-34-rand()*215,613,155+rand()*223,colors[7]);
  for(let i=0;i<7;i++){
   const x=X-R-22-rand()*216,y=86+rand()*113,r=6+rand()*12;
   polygon([[x-r,y-r*.33],[x-4,y-3],[x,y],[x+6,y-5],[x+r,y-6],[x,y+4]],colors[6])
  }
 }
 function waves(){
  const palette=[['#17110c','#8a5c39','#f8d3a6'],['#121110','#6b5142','#e3c3a4'],['#1c0f09','#9a5227','#ffc992'],['#100f0f','#575049','#dcc6af'],['#1a120d','#85492a','#ffbf8c'],['#14110e','#6f5a48','#ead2b4']];
  const [a,b,d]=palette[k==='q38'?0:k==='gem26'?1:k==='oss20'?2:s%palette.length];
  rect(0,0,w,h,grad([a,b,a],0,-340,w,770));
  const shift=rand()*4;
  for(let layer=0;layer<3;layer++){
   for(let j=0;j<62;j++){
    g.beginPath();
    // Each small thumbnail needs fewer subpixel line segments.
    const stride=scale<.6?16:8;
    for(let x=0;x<w+stride;x+=stride){
     let y=280+layer*66+(j-31)*3.8+145*Math.sin(x/252+shift+layer*1.8+j/59)+47*Math.sin(x/117+layer*3-j/41);
     g.lineTo(x,y)
    }
    g.strokeStyle=j%6?d+'63':d+'b5';g.lineWidth=1.9;g.stroke()
   }
  }
  g.translate(w/2,293);g.shadowBlur=24;g.shadowColor=a;
  if(/^(gem|srcgem)/.test(k)){
   g.beginPath();g.moveTo(0,-158);g.quadraticCurveTo(14,-16,158,0);g.quadraticCurveTo(12,16,0,158);g.quadraticCurveTo(-14,14,-158,0);g.quadraticCurveTo(-15,-16,0,-158);g.fillStyle='#fff6e6';g.fill()
  }else{
   const blades=k.includes('oss')?9:k.includes('q')?7:5;
   for(let j=0;j<blades;j++){
    g.rotate(pi*2/blades);g.fillStyle='#fff6e6';g.beginPath();g.moveTo(-28,-52);
    g.bezierCurveTo(-102,-147,-47,-183,35,-141);
    g.bezierCurveTo(-24,-155,-54,-113,7,-52);g.closePath();g.fill()
   }
  }
 }
 function emblem(){
  const tool=type==='software',fix=k.startsWith('repair');
  const hue=24+s%12,full=fix?24:tool?32:40;
  rect(0,0,w,h,grad(['hsl('+hue+' '+full+'% 9%)','hsl('+hue+' '+full+'% 38%)','hsl('+(hue+6)+' '+full+'% 17%)'],0,0,w,440));
  g.translate(w/2,h/2);g.save();g.rotate(-.29);
  for(let x=-830;x<880;x+=62){rect(x,-690,2,1520,'#ffffff1d');rect(-850,x,1760,2,'#ffffff1d')}
  for(let j=0;j<6;j++){g.beginPath();g.arc(0,0,209+j*31,0,pi*2);g.strokeStyle='#ffffff2f';g.lineWidth=2;g.stroke()}
  g.restore();g.lineWidth=20;g.lineCap='round';g.lineJoin='round';g.strokeStyle='#fff';g.fillStyle='#fff';
  if(fix){
   g.rotate(.77);g.beginPath();g.moveTo(-32,-145);g.arc(0,-82,73,-2.02, -1.12,true);g.lineTo(32,-76);g.lineTo(0,-57);g.lineTo(-32,-76);g.fill();
   g.beginPath();g.roundRect(-33,-51,66,211,32);g.fill();dot(0,125,13,'#4a382d')
  }else if(tool||k.includes('devdocs')){
   g.beginPath();g.roundRect(-163,-109,326,218,26);g.moveTo(-95,-47);g.lineTo(-41,0);g.lineTo(-95,47);g.moveTo(0,46);g.lineTo(86,46);g.stroke()
  }else{
   for(let i=0;i<2;i++){g.scale(-1,1);g.beginPath();g.moveTo(0,-89);g.quadraticCurveTo(55,-130,152,-107);g.lineTo(152,103);g.quadraticCurveTo(55,78,0,122);g.closePath();g.stroke()}
  }
 }
 if(hero||['travel','books','wiki','dictionary'].includes(k)||k.includes('practical')||k.includes('computers'))landscape();
 else if(type==='ai'||type==='weights')waves();else emblem();
 // Draw only. Reading back pixels can trigger browser fingerprinting protection.
}
