// Hand-built, reusable SVG cover symbols. No fonts, scripts or images from other sites.
'use strict';
function illustration(index,row) {
  const [a,b,c,d]=row[3].split(' ').map(s=>'#'+s);
  const n='i'+index+'-', u=x=>'url(#'+n+x+')';
  let seed=499+index*791;
  const random=()=>((seed=seed*16807%2147483647)/2147483647);
  const fixed=x=>Math.round(x*10)/10;
  const repeat=(count,f)=>Array.from({length:count},(_,i)=>f(i)).join('');
  const path=(s,fill,o=1,extra='')=>'<path d="'+s+'" fill="'+fill+'" opacity="'+o+'" '+extra+'/>';
  const line=(s,col,w=1,o=1)=>path(s,'none',o,'stroke="'+col+'" stroke-width="'+w+'" stroke-linecap="round" stroke-linejoin="round"');
  const disc=(x,y,r,color,o=1)=>'<circle cx="'+x+'" cy="'+y+'" r="'+r+'" fill="'+color+'" opacity="'+o+'"/>';
  const group=(transform,content)=>'<g transform="'+transform+'">'+content+'</g>';
  const gradient=(id,colors,radial=false)=>{
    const tag=radial?'radialGradient':'linearGradient';
    return '<'+tag+' id="'+n+id+'" '+(radial?'':'x2="0" y2="1"')+'>'+colors.map((v,i)=>'<stop offset="'+i/(colors.length-1)+'" stop-color="'+v[0]+'" stop-opacity="'+(v[1]??1)+'"/>').join('')+'</'+tag+'>'
  };
  const base='#0b1027', snow='#fffdf4';
  let svg='<symbol id="cover'+index+'" viewBox="0 0 800 300" preserveAspectRatio="xMidYMid slice">'+
    gradient('bg',[[a],[b],[c]])+gradient('light',[[d,.85],[c,.34],[c,0]],true)+
    gradient('planet',[[d],[c],[b],[a]])+gradient('sun',[[snow],[d],[c]])+
    gradient('sea',[[b],[a],[base]])+gradient('rays',[[c,0],[d,.5],[d,0]]);
  const X=index===0?446:400,Y=index===0?120:135;
  svg+=path('M0 0H800V300H0Z',u('bg'))+disc(X,Y,265,u('light'),.84);
  svg+=repeat(104,i=>{
    let x=fixed(random()*800),y=fixed(random()*178),r=fixed(.35+random()*1.2);
    return i%15===0?group('translate('+x+' '+y+')',path('M0-7L1-1L6 0L1 1L0 7L-1 1L-6 0L-1-1Z',snow,.8)):disc(x,y,r,snow,fixed(.2+random()*.65))
  });
  const ridge=(y,range,fill,alpha,rough=true)=>{
    let s='M0 302';
    for(let x=0;x<=800;x+=10){
      const t=Math.cos(x/96+index*2+y)+.58*Math.sin(x/46)+.27*Math.sin(x/16+y);
      s+='L'+x+' '+fixed(y+t*range+(rough?random()*14:0)-Math.abs(x-400)*.06)
    }
    return path(s+'V302Z',fill,alpha)
  };
  const peaks=()=>ridge(218,20,a,.45)+ridge(242,22,a,.74)+ridge(272,21,base,.9);
  const sea=()=>path('M0 208H800V300H0Z',u('sea'))+line('M0 208H800',d,2,.65)+
    repeat(64,()=>{let y=random()*88,x=400+(random()-.5)*(260-y*2);return line('M'+fixed(x)+' '+fixed(210+y)+'h'+fixed(2+random()*56),d,1+random(),fixed(.1+random()*.48))});
  const ray=(x,y)=>group('translate('+x+' '+y+')',repeat(42,i=>group('rotate('+(i*360/42)+')',line('M0-107V-'+(i%3?120:137),d,i%3?1:2.5,.7))));
  const waves=(opacity=.44)=>repeat(19,i=>line('M-20 '+(168+i*4)+'Q135 '+(64+i*2)+' 285 '+(173+i*3)+'T550 '+(162+i)+'T840 '+(144+i*4),d,1.3,opacity));
  const mid=s=>group('translate(400 135)',s);
  if(index===0){
    svg+=line('M103 114L274 52M146 161L207 139M599 82L736 32',d,1,.4)+disc(225,97,18,u('planet'))+disc(609,48,6,d);
    svg+=group('translate(446 120) rotate(-18)',
        repeat(5,i=>'<ellipse rx="'+(176+i*7)+'" ry="'+(28+i*3)+'" fill="none" stroke="'+d+'" stroke-width="'+(i===2?7:1.5)+'" opacity=".68"/>')+
        disc(0,0,89,u('planet'))+
        '<clipPath id="'+n+'clip"><circle r="89"/></clipPath><g clip-path="'+u('clip')+'">'+
        repeat(14,i=>line('M-106 '+(-79+i*13)+'q95 28 214 2',i%3?d:a,i%4?2:5,.25))+'</g>'+
        repeat(5,i=>line('M-'+(176+i*7)+' 0a'+(176+i*7)+' '+(28+i*3)+' 0 0 0 '+(352+i*14)+' 0',i===2?snow:d,i===2?7:1.5,.92))+
        disc(-114,28,6,snow))+peaks();
  }else if(index===1){
    svg+=ray(400,142)+disc(400,142,98,u('sun'))+disc(400,142,80,a)+disc(400,142,77,u('sea'))+
        disc(314,111,50,u('light'))+disc(314,111,5,snow);
    const chips=repeat(7,i=>{const y=80+i*17,x=170+(i*71)%95;return line('M0 '+y+'H'+(x-30)+'l22 -16h48',d,1.6,.58)+disc(x+40,y-16,3,d)});
    svg+=chips+group('translate(800 0) scale(-1 1)',chips)+ridge(226,10,a,.84)+path('M0 214H800V300H0Z',u('sea'))+
        repeat(19,i=>line('M400 194L'+(-380+86*i)+' 300',c,1.3,.56))+
        repeat(11,i=>line('M0 '+(214+.85*i*i)+'H800',d,1,.7))+line('M0 214H800',snow,2,.9);
  }else if(index===2){
    svg+=repeat(18,i=>path('M'+(45+41*i)+' 0h13l-85 190h-39Z',u('rays'),.34));
    svg+=ridge(196,26,a,.6)+ridge(211,17,a,.8)+sea();
    const facets=[['M0-111L-78 0L-20-23Z',snow],['M0-111L-20-23L40 2Z',d],['M0-111L40 2L78 0Z',c],
        ['M-78 0L-20-23L0 96Z',c],['M-20-23L40 2L0 96Z',b],['M40 2L78 0L0 96Z',a],['M-78 0L0 96L-20 31Z',d]];
    svg+=group('translate(400 124)',facets.map(v=>path(v[0],v[1])).join('')+
        line('M0-111L-78 0L0 96L78 0ZM-78 0L-20-23L40 2L78 0M0-111L-20-23L0 96',snow,1.4,.8)+
        disc(-27,-31,44,u('light'))+path('M-28-62L-24-34L2-30L-24-26L-28 1L-32-26L-58-30L-32-34Z',snow));
  }else if(index===3){
    svg+=disc(416,137,104,u('sun'))+peaks();
    svg+=mid(path('M-113 112L-110 52L-124 29Q-103 26 -97 41Q-65 22 -15 30L2-43L-4-82Q-4-107 14-72L23-61L39-97Q50-83 41-54Q59-47 60-34L87-18Q94-1 70 0L46-1Q34 43 45 74L32 116L14 116L12 82L-53 81L-65 116H-81L-80 90L-94 116Z',a)+line('M-9 8Q19 21 40 14',c,7)+disc(42,-34,3,snow));
  }else if(index===4){
    svg+=mid(repeat(4,i=>'<circle r="'+(52+i*22)+'" fill="none" stroke="'+d+'" opacity=".45"/>')+
      path('M0-106L55 96H-55Z',a)+path('M0-106L0 96H-33Z',c)+path('M0-48L24 52L-8 36Z',d)+disc(0,-87,34,u('light'))+disc(0,-87,7,snow))+peaks();
  }else if(index===5){
    svg+=waves(.27)+mid(repeat(57,i=>{
      let x=(i-28)*9,h=6+Math.abs(Math.sin(i*.43))*Math.exp(-x*x/23000)*99;
      return line('M'+x+' '+fixed(-h)+'V'+fixed(h),i%4?d:snow,5,.95)
    }));
  }else if(index===6){
    svg+=disc(438,127,83,u('sun'))+repeat(6,i=>path('M0 '+(143+i*21)+'Q192 '+(82+i*27)+' 398 '+(182+i*16)+'T800 '+(135+i*34)+'V300H0Z',i%2?b:a,.32+i*.103));
    svg+=mid(line('M-118-39H16a29 29 0 1 0-27-36M-132-5H92a25 25 0 1 0-22-35M-90 29H34a26 26 0 1 1-25 33',snow,11));
  }else if(index===7){
    svg+=peaks()+mid(line('M-58-45L-123 0L-58 45M58-45L123 0L58 45M26-83L-26 83',snow,16));
  }else if(index===8){
    const pts=[[-174,23],[-100,-40],[-32,53],[42,-71],[100,51],[164,-4],[0,-3]];
    svg+=mid(line('M-174 23L-100-40L-32 53L42-71L100 51L164-4L42-71L0-3L-100-40M-32 53L100 51L0-3',d,3)+pts.map(([x,y])=>disc(x,y,37,u('light'))+disc(x,y,10,snow)).join(''));
  }else if(index===9){
    svg+=peaks()+line('M-20 124Q180 54 168 141T332 162',d,2)+mid(path('M-145-15L144-82L18 4Z',snow)+path('M144-82L-46 23L-43 79Z',a)+path('M144-82L-29 17L45 72Z',d));
  }else if(index===10){
    svg+=sea()+group('translate(400 188)',repeat(7,i=>group('rotate('+(i*24-72)+')',path('M0 0Q-70-67 0-148Q70-67 0 0',i%2?c:d,.9)+line('M0 0V-134',a,1,.6)))+disc(0,0,46,u('light')));
  }else if(index===11){
    svg+=mid(repeat(8,i=>group('rotate('+(i*45)+')',path('M-8-43L36-86L92-31L39-37Z',i%2?snow:d)))+disc(0,0,34,u('light')))+waves(.16);
  }else if(index===12){
    svg+=peaks()+mid(disc(0,0,96,u('light'))+path('M-8-103H67L12-14H69L-53 113L-17 22H-73Z',snow));
  }else if(index===13){
    svg+=waves(.32)+mid(repeat(17,i=>line('M-148 '+(i*3-24)+'C-83 '+(-185+i*3)+' 83 '+(147+i*3)+' 148 '+(i*3-24)+'C83 '+(-185+i*3)+'-83 '+(147+i*3)+'-148 '+(i*3-24),d,1.6,.8)));
  }else{
    svg+=peaks()+mid(group('rotate(-8)',path('M-109-70H109V70H-109Z',a)+repeat(9,i=>path('M'+(-98+i*23)+'-61h12v9h-12ZM'+(-98+i*23)+' 53h12v9h-12Z',d))+path('M-24-38L44 0L-24 38Z',snow)))
  }
  return svg+'</symbol>'
}
if(typeof module!=='undefined')module.exports=illustration;
