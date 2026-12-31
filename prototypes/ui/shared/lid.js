// A design prototype. Dimensions, pilot holes and prices belong to this example.
const $=id=>document.getElementById(id);
const picker=window.panelPicker;
const key=window.assemblyRemoval?'benchup-proto-remove-v1':picker?'benchup-proto-panel-v1':'benchup-proto-lid-v1',clone=o=>JSON.parse(JSON.stringify(o));
const base={step:0,edge:0,angle:65,limit:90,n:2,gap:45,finish:0,drill:true,face:0,path:true,
  shelf:false,grid:true,cam:{yaw:32,pitch:24,zoom:1},saved:false,empty:false,visited:0,
  folds:{},orbit:false,plan:true};
let s=clone(base);
try{Object.assign(s,JSON.parse(localStorage.getItem(key)))}catch{}
const persist=()=>{try{localStorage.setItem(key,JSON.stringify(s))}catch{}};
const view=lidView($('scene')),undo=[],redo=[];
const titles=['Ouverture','Charnières','Perçage','Vérification'];
const edges=['Arrière','Avant','Gauche','Droite'],panels=['Panneau arrière','Panneau avant','Côté gauche','Côté droit'];
const width=()=>s.edge<2?300:200,depth=()=>500-width();
const centers=()=>Array.from({length:s.n},(_,i)=>Math.round(s.gap+(width()-2*s.gap)*i/(s.n-1)));
const clamp=(x,a,b)=>Math.max(a,Math.min(b,x));
const maxGap=()=>Math.floor((width()-40*(s.n-1))/2);
const metal=()=>picker&&s.product?hardwareStudy.escape(s.product.finish):s.finish?'Acier brossé':'Laiton satiné',unit=()=>picker&&s.product?s.product.price:s.finish?4.5:6.5;
const cost=n=>(n*unit()).toFixed(2).replace('.',',')+' $';
const angleAtShelf=()=>Math.floor((Math.asin(155/Math.hypot(depth(),18.5))-Math.atan2(18.5,depth()))*180/Math.PI);
const conflict=()=>s.shelf&&s.limit>angleAtShelf();
const end=()=>s.shelf?Math.min(s.limit,angleAtShelf()):s.limit;
const overhead=()=>{let a=Math.min(s.limit*Math.PI/180,Math.atan2(depth(),18.5));return Math.ceil(depth()*Math.sin(a)+18.5*Math.cos(a))};
const drawing=()=>s.step===2&&s.plan&&!s.empty;
const guideIcons={
  motion:'<path d="M3 20V4l16 12M6 17a12 12 0 0 0 14-10M16 10l4-4 1 6"/>',
  hinge:'<path d="M11 4L3 2v19l8-2zM13 4l8-2v19l-8-2zM7 7h.2M7 15h.2M17 7h.2M17 15h.2" />',
  play:'<path d="M7 4l12 8-12 8z"/>',pause:'<path d="M8 5v14M16 5v14" stroke-width="3"/>',
  arrow:'<path d="M4 12h16m-6-6 6 6-6 6"/>',back:'<path d="M20 12H4m6-6-6 6 6 6"/>',
  grid:'<path d="M3 3h18v18H3zM3 12h18M12 3v18"/>',
  fit:'<path d="M3 9V3h6m6 0h6v6m0 6v6h-6m-6 0H3v-6"/><circle cx="12" cy="12" r="4"/>',
  close:'<path d="m6 6 12 12M6 18 18 6"/>',
  lid:'<path d="m3 12 11 3 7-4-11-3zM3 12v6l11 3 7-4v-6m-7 4v6M10 8V2l11 3v6"/>'
};
const ic=(id,size=17)=>guideIcons[id]?icon('none',size).replace('</svg>',guideIcons[id]+'</svg>'):icon(id,size);
const act=(id,body,cls='',label='',attr='')=>`<button class="${cls}" data-act="${id}" ${label?'title="'+label+'" aria-label="'+label+'"':''} ${attr}>${body}</button>`;
const option=(id,body,yes,cls='',label='')=>act(id,body,cls+(yes?' on':''),label,'aria-pressed="'+yes+'"');
const line=(a,b)=>`<div class="stat"><span>${a}</span><b>${b}</b></div>`;
const check=(id,label)=>`<label class="checks"><input type="checkbox" id="${id}" ${s[id]?'checked':''}>${label}</label>`;
const select=(id,name,opts,value)=>`<div class="field"><label for="${id}">${name}</label><select id="${id}">${opts.map(([v,t])=>`<option value="${v}" ${v===value?'selected':''}>${t}</option>`).join('')}</select></div>`;
const section=(title,body)=>`<section class="card">${title?'<h3>'+title+'</h3>':''}${body}</section>`;
const note=(title,body='',warn=false)=>`<div class="message"><span class="tick ${warn?'warn':''}">${warn?'!':ic('check',14)}</span><div><b>${title}</b>${body?'<small>'+body+'</small>':''}</div></div>`;
const fold=(id,title,body,count='')=>`<details data-fold="${id}" ${s.folds[id]?'':'open'}><summary class="sectionTitle">${title} <span class="count">${count}</span><span class="grow"></span>${ic('chevronDown',15)}</summary>${body}</details>`;
function hingeArt(){
 const a=s.finish?'#d3dadc':'#f6d984',b=s.finish?'#838b91':'#a7722f';
 return `<svg width="47" height="36" viewBox="0 0 50 36"><g stroke="${b}" stroke-linejoin="round">
 <path fill="${a}" d="M3 6l22-4v15L3 21z"/><path fill="${b}" d="M3 21l22-4 21 8v3L24 33 3 24Z"/>
 <path fill="${a}" d="M3 21l22-4 21 8-23 5Z"/><path stroke-width="5" d="M3 21l23-4"/><path stroke="${a}" stroke-width="2.5" stroke-dasharray="5 1" d="M3 20l23-4"/>
 <g fill="${b}" stroke="none"><circle cx="9" cy="13" r="2"/><circle cx="19" cy="11" r="2"/><ellipse cx="19" cy="24" rx="3" ry="1.3"/><ellipse cx="30" cy="22" rx="3" ry="1.3"/></g></g></svg>`;
}
function left(){
 const summaries=[edges[s.edge]+' · '+s.limit+'°',s.n+' × '+metal().toLowerCase(),s.drill?s.n*4+' avant-trous liés':'Sans perçage',s.saved?'Enregistré':conflict()?'Obstacle détecté':'Tester le mouvement'];
 const assembly=act('start',ic('lid',23)+'<span class="grow"><b>Couvercle</b><small>'+(s.empty?'Configurer l’ouverture':s.saved?'Ouverture à '+s.limit+'°':'En cours')+'</small></span>'+ic(s.saved?'check':'chevronRight',16),'item sel rightmark');
 const steps=titles.map((t,i)=>{
   const done=s.saved||i<s.visited,on=!s.saved&&s.step===i;
   return option('step-'+i,`<span class="num">${done&&!on?ic('check',15):i+1}</span><span class="grow"><b>${t}</b><small>${summaries[i]}</small></span>${on?ic('chevronRight',15):''}`,on,'step'+(done?' done':''));
 }).join('');
 const parts=`<div class="item hardware">${hingeArt()}<div class="grow"><b>Charnière de boîte</b><small>${metal()} · 30 mm</small></div><span class="tag">× ${s.n}</span></div>`+line(s.saved?'Coût total':'Coût estimé',cost(s.n))+act('bill',ic('list')+'Liste de quincaillerie','btn full');
 $('left').innerHTML=fold('assembly','Assemblages',assembly,s.empty?0:1)+(s.empty?'':fold('steps','Configuration',steps)+fold('hardware','Quincaillerie',parts,s.n));
}
function edgeArt(i){
 const edge=['M6 5h34','M6 27h34','M6 5v22','M40 5v22'][i];
 return `<svg viewBox="0 0 46 32" fill="none" stroke="currentColor"><rect x="6" y="5" width="34" height="22" rx="2" stroke-width="1.5" fill="currentColor" fill-opacity=".055"/><path d="${edge}" stroke-width="4" stroke-linecap="round"/><path d="M23 22V11m-4 4 4-4 4 4" transform="rotate(${[0,180,-90,90][i]} 23 16)" stroke-linecap="round" stroke-linejoin="round" stroke-width="1.6"/></svg>`;
}
function opening(){
 return (picker?picker.summary():section('Bord des charnières',`<div class="choices">${edges.map((e,i)=>option('edge-'+i,edgeArt(i)+e,s.edge===i,'choice')).join('')}</div>
 <div class="caption">${ic('lock',16)}<span>Pièce fixe &nbsp; <b>${panels[s.edge]}</b></span></div>`))+
 section('Ouverture vers le haut',select('limit','Angle maximal',[...new Set([45,60,75,90,110,s.limit])].sort((a,b)=>a-b).map(v=>[v,v+'°'+(v===90?' · Vertical':'')]),s.limit)+playback()+check('path','Afficher la trajectoire'));
}
function playback(){
 return `<div class="play">${act('play',ic('play',16),'btn','Lire l’ouverture')}<input type="range" aria-label="Angle du couvercle" id="angle" min="0" max="${end()}" value="${s.angle}"><output id="degrees"></output></div>
 <div class="segs">${['Fermé','Mi-course','Ouvert'].map((t,i)=>act('pose-'+i,t)).join('')}</div>`;
}
function hardware(){
 const positions=centers().map(n=>20+240*n/width());
 const field=(id,name,min,max,suffix)=>`<div class="field"><label for="${id}">${name}</label><div class="line"><input aria-label="${name}" id="${id}" type="range" min="${min}" max="${max}" value="${s[id]}"><output id="${id}Val">${s[id]}${suffix}</output></div></div>`;
 return section('Modèle',`<div class="product line">${hingeArt()}<div class="grow"><b>Charnière de boîte</b><small>30 mm · ${cost(1)} l’unité</small></div></div>`+
 select('finish','Finition',[[0,'Laiton satiné'],[1,'Acier brossé']],s.finish))+
 section('Répartition sur le bord '+edges[s.edge].toLowerCase(),field('n','Quantité',2,4,'')+
 `<div class="field"><label for="gap">Distance du bout</label><div class="input"><input id="gap" type="number" min="22" max="${maxGap()}" value="${s.gap}">mm</div></div>
 <svg class="diagram" viewBox="0 0 280 105">
 <rect x="20" y="40" width="240" height="32" rx="2" fill="#bc8953"/>
 <path d="M20 22H260M20 18V38M260 18V38" stroke="var(--muted)"/>
 ${positions.map((x,i)=>`<rect x="${x-3600/width()}" y="37" width="${7200/width()}" height="21" rx="2" fill="var(--accent-soft)" stroke="var(--accent)"/><path d="M${x} 18V67" stroke="var(--accent)" stroke-dasharray="3 2"/><text x="${x}" y="15" text-anchor="middle" font-size="11" fill="var(--ink)">${centers()[i]}</text>`).join('')}
 <text x="140" y="92" text-anchor="middle" font-size="11" fill="var(--muted)">${width()} mm</text></svg>
 <p>Les centres sont répartis à intervalles égaux. Le premier et le dernier sont à ${s.gap} mm des extrémités.</p>`);
}
function drilling(){
 return section('Faces à percer',`<div class="segs">${option('face-0','Couvercle',!s.face)}${option('face-1',panels[s.edge],s.face)}</div>
 <div class="caption">${ic('layers')} ${s.face?'Chant supérieur':'Face intérieure'} · ${s.n*2} avant-trous</div>`)+
 section('Gabarit de la charnière',line('Diamètre','2 mm')+line('Profondeur','8 mm')+line('Distance au bord','6 mm')+
 check('drill','Créer les avant-trous dans Façonnage')+
 `<p>${s.drill?'Les '+s.n*4+' trous suivront les charnières si vous les déplacez.':'Le gabarit reste visible. Aucun trou ne sera créé.'}</p>`);
}
function review(){
 const needed=overhead(),stop=angleAtShelf();
 return section('Essai d’ouverture',playback()+check('path','Afficher la trajectoire'))+
 section('Dégagement',line('Hauteur requise',needed+' mm')+'<small>Mesurée au-dessus de l’axe des charnières.</small>'+
 check('shelf','Simuler une tablette à 155 mm')+
 (conflict()?note('Contact à '+(stop+1)+'°','La tablette empêche l’ouverture à '+s.limit+'°. Réduisez l’angle ou retirez la tablette.',true)+act('fix','Limiter à '+(stop-2)+'°','btn full gap'):
 note(s.shelf?'Marge de '+(155-needed)+' mm':'Ouverture libre à '+s.limit+'°','Simulation de la boîte d’exemple.')));
}
function right(){
 if(s.empty){
   $('right').innerHTML=section('',`<h1>Quelle pièce doit bouger ?</h1><p>Sélectionnez le couvercle sur la boîte pour configurer son ouverture.</p>`)+
   section('Pièce mobile',act('start',ic('lid',23)+'<span class="grow"><b>Couvercle</b><small>300 × 200 × 17 mm</small></span>'+ic('chevronRight'),'item sel')+act('start','Configurer le couvercle '+ic('arrow'),'btn primary full gap'));return;
 }
 const desc=['Choisissez le bord qui reste fixe. Le bord opposé se soulève.','Ajustez le nombre de charnières et leur position sur le couvercle.','Vérifiez les deux faces avant de créer les avant-trous.','Ouvrez le couvercle pour vérifier l’espace nécessaire.'];
 if(picker)desc[0]='Les charnières relient le couvercle au panneau fixe, sur le bord '+edges[s.edge].toLowerCase()+'.';
 const heading=s.saved?'Couvercle':titles[s.step];
 let html=section('',`<div class="between"><h1>${heading}</h1><span class="tag">${s.saved?'Enregistré':'Étape '+(s.step+1)+' sur 4'}</span></div><p>${s.saved?'Le couvercle se lève sur le bord '+edges[s.edge].toLowerCase()+'.':desc[s.step]}</p>`);
 if(s.saved)html+=section('Mouvement',playback()+check('path','Afficher la trajectoire'))+
   section('Montage',line('Pièce fixe',panels[s.edge])+line('Charnières',s.n+' × '+metal())+line('Angle maximal',s.limit+'°')+line('Avant-trous liés',s.drill?s.n*4:0)+line('Coût',cost(s.n))+
   act('edit','Modifier le montage','btn primary full gap')+act('remove','Retirer les charnières','btn full gap danger'));
 else{
   const next=['Placer les charnières','Vérifier le perçage','Tester l’ouverture','Enregistrer le montage'][s.step];
   html+=[opening,hardware,drilling,review][s.step]();
   html+=section('',(s.step===3?line('Charnières',s.n+' × '+metal())+line('Avant-trous liés',s.drill?s.n*4:0)+line('Coût total',cost(s.n)):'')+
    '<div class="foot" style="'+(s.step!==3?'margin-top:0':'')+'">'+(s.step?act('back',ic('back',16),'btn','Étape précédente'):'')+
    act('next',next+' '+ic(s.step===3?'check':'arrow',16),'btn primary','',s.step===3&&conflict()?'disabled':'')+'</div>');
 }
 $('right').innerHTML=html;
}
function plan(){
 const W=width(),D=s.face?12:depth(),x=55,y=146,k=490/W,H=D*k;
 const X=v=>x+k*v;
 const marks=centers().map((n,i)=>`
  <path d="M${X(n)} ${y-25}v54" stroke="var(--muted)" stroke-dasharray="3 4"/>
  <text x="${X(n)}" y="${y-32}" font-size="14" fill="var(--ink)">${n}</text>
  <rect x="${X(n-15)}" y="${y+1}" width="${30*k}" height="${11*k-1}" fill="var(--accent)" fill-opacity=".14" stroke="var(--accent)" rx="2"/>
  ${[-9,9].map(dx=>`<circle cx="${X(n+dx)}" cy="${y+6*k}" r="4.5" fill="var(--bg)" stroke="var(--accent)" stroke-width="2"/>`).join('')}`).join('');
 const h=Math.max(430,H+270),t=s.face?panels[s.edge]+' · Chant supérieur':'Couvercle · Face intérieure';
 $('plan').innerHTML=`<svg viewBox="0 0 600 ${h}" text-anchor="middle" fill="var(--ink)" font-size="14">
  <text x="300" y="62" font-weight="600" font-size="19">${t}</text>
  <text x="300" y="85" fill="var(--muted)">Bord ${edges[s.edge].toLowerCase()} · Cotes en mm</text>
  <rect x="${x}" y="${y}" width="490" height="${H}" fill="#bb874d" fill-opacity=".23" stroke="#bb874d"/>
  <path d="M55 ${y}h490" stroke="var(--accent)" stroke-width="3"/>
  <path d="M55 ${y-16}h490 M55 ${y-21}v20 M545 ${y-21}v20" stroke="var(--muted)"/>
  ${marks}
  <text x="34" y="${y+H/2+5}" fill="var(--muted)">${D}</text>
  <text x="300" y="${y+H+24}" fill="var(--muted)">${W}</text>
  <path d="M${X(centers()[0]-9)} ${y+6*k}l-15 44h94" stroke="var(--accent)" fill="none"/>
  <text x="${X(centers()[0]-9)+33}" y="${y+6*k+65}" font-weight="500">Ø 2 × 8 mm</text>
  <text x="300" y="${h-65}">Centres depuis le bord gauche · ${centers().join(' / ')} mm</text>
  <text x="300" y="${h-41}" fill="var(--muted)" font-size="12">Exemple uniquement · Vérifier le gabarit du fabricant</text>
 </svg>`;
}
function chrome(){
 $('status').textContent=s.saved?'Enregistré dans la maquette':'Prototype interactif';
 for(const [a,list] of [['undo',undo],['redo',redo]])document.querySelector('button[data-act="'+a+'"]').disabled=!list.length;
 const flat=drawing(),hover=s.step===2&&!s.saved&&!s.empty;
 $('toolbar').innerHTML=option('menu',ic('panel'),$('left').classList.contains('open'),'iconbtn compact','Étapes')+
  act('parts',ic('layers')+' Couvercle '+ic('chevronDown',13),'btn','Pièces liées')+'<div class="grow"></div>'+
  (flat?'':option('grid',ic('grid'),s.grid,'btn','Quadrillage')+option('path',ic('motion')+' Trajet',s.path,'btn','Trajectoire')+act('fit',ic('fit'),'btn','Cadrer le modèle'))+
  act('bill',ic('list'),'btn','Quincaillerie');
 const camera=['3D','Face','Côté','Dessus'];
 const current=s.cam.pitch===90?3:s.cam.pitch===0?(s.cam.yaw===0?1:2):0;
 $('views').innerHTML=(flat?'':`<div class="seg">${camera.map((v,i)=>option('view-'+i,(i===0?ic('cube',15):'')+v,current===i)).join('')}</div>`)+
  (hover?'<div class="seg">'+option('plan','Gabarit',flat)+option('model','Modèle 3D',!flat)+'</div>':!s.empty?'<div class="seg">'+option('pose-0','Fermé',!s.angle)+option('pose-2','Ouvert',s.angle===end())+'</div>':'');
 $('plan').hidden=!flat;
 if(flat)plan();
 $('hint').textContent=flat?'Sélectionnez une face pour voir ses avant-trous.':s.empty?'Cliquez sur le couvercle pour commencer.':s.orbit?'Glissez pour tourner autour de la boîte.':'Glissez le couvercle pour le lever ou le fond pour tourner.';
 $('tools').innerHTML=option('select',ic('select',21)+'Sélection',!s.orbit&&s.empty,'tool')+option('orbit',ic('orbit',21)+'Orbite',s.orbit&&!flat,'tool')+
  '<div class="tool-sep"></div>'+[["hinge","Charnières",1],["hole","Perçage",2],["motion","Mouvement",3]].map(([i,t,n])=>option('step-'+n,ic(i,21)+t,!s.orbit&&!s.empty&&(s.step===n||(s.step===0&&n===3)),'tool')).join('');
}
function render(){
 if(!drawing())view.render(picker?picker.scene():s);
 const label=$('degrees');
 if(label){
   $('angle').value=s.angle;
   label.textContent=Math.round(s.angle)+'°';
   const play=document.querySelector('[data-act=play]');
   const title=anim?'Pause':s.angle===end()?'Fermer':'Ouvrir';
   if(play.title!==title){play.title=title;play.setAttribute('aria-label',title);play.innerHTML=ic(anim?'pause':'play',16)}
 }
 for(const el of document.querySelectorAll('[data-act^="pose-"]')){
   const on=s.angle===Math.round(end()*Number(el.dataset.act.slice(-1))/2);
   el.classList.toggle('on',on);el.setAttribute('aria-pressed',on);
 }
}
let anim=0;
function stop(){cancelAnimationFrame(anim);anim=0}
function play(){
 if(anim){stop();render();persist();return}
 let start,from=s.angle,to=from===end()?0:end();
 function tick(now){
   start??=now;
   const t=Math.min(1,(now-start)/Math.max(480,Math.abs(to-from)*17));
   s.angle=Math.round(from+(to-from)*(.5-.5*Math.cos(t*Math.PI)));
   anim=t<1?requestAnimationFrame(tick):0;
   render();if(!anim)persist();
 }
 anim=requestAnimationFrame(tick);render();
}
function update(scroll=false){
 stop();s.angle=clamp(s.angle,0,end());s.gap=clamp(s.gap,22,maxGap());
 left();right();chrome();picker?.refresh();render();persist();
 if(scroll)$('right').scrollTop=0;
}
function mark(){undo.push(clone(s));if(undo.length>50)undo.shift();redo.length=0}
function step(i){
 if(s.saved)s.visited=0;
 s.saved=false;s.empty=false;s.orbit=false;s.step=i;s.visited=Math.max(i,s.visited);
 if(i===1)s.angle=end();
 if(i===2)s.plan=true;
 if(i===3)s.angle=0;
}
function modal(title,body,action=''){
 const dialog=$('modal');
 dialog.innerHTML=section('',`<div class="between"><h2>${title}</h2>${act('close',ic('close'),'iconbtn','Fermer')}</div>`)+section('',body)+
  '<footer>'+action+act('close',action?'Annuler':'Fermer','btn')+'</footer>';
 if(!dialog.open)dialog.showModal();
}
function bill(){
 modal('Liste de quincaillerie',s.empty?'<p>Aucune charnière dans la maquette.</p>':
  `<div class="line">${hingeArt()}<div><b>Charnière de boîte · 30 mm</b><small>${metal()} · ${panels[s.edge]}</small></div></div>
  <table class="gap"><thead><tr><th>Pièce</th><th>Qté</th><th>Unité</th><th>Total</th></tr></thead>
  <tbody><tr><td>Couvercle</td><td>${s.n}</td><td>${cost(1)}</td><td>${cost(s.n)}</td></tr></tbody></table>
  <p>Prix fictifs pour cette maquette. Vis comprises.</p>`+act('csv',ic('download')+'Exporter en CSV','btn gap'));
}
function action(id){
 if(window.assemblyRemoval?.action(id))return;
 if(picker?.action(id))return;
 const [a,v]=id.split('-'),i=Number(v);
 if(id==='play'){play();return}
 if(id==='close'){$('modal').close();return}
 if(id==='menu'){$('left').classList.toggle('open');return}
 if(id==='help')return modal('Ouvrir le couvercle',`<ol><li>Choisissez le bord arrière et un angle de 90°.</li><li>Placez les charnières à égale distance des deux bouts.</li><li>Vérifiez le perçage du couvercle et du panneau arrière.</li><li>Essayez le mouvement, puis enregistrez le montage.</li></ol><p>Maquette indépendante de BenchUp. Les réglages restent dans ce navigateur.</p>`);
 if(id==='parts')return modal('Pièces du montage',line('Pièce mobile','Couvercle')+line('Dimensions','300 × 200 × 17 mm')+line('Pièce fixe',panels[s.edge])+line('Axe',edges[s.edge])+'<p>Le panneau fixe suit le bord choisi pour les charnières.</p>',act('step-0','Choisir le bord','btn primary'));
 if(id==='bill')return bill();
 if(id==='csv'){
   const link=document.createElement('a');link.href='data:text/csv;charset=utf-8,'+encodeURIComponent('\uFEFFPièce;Modèle;Finition;Quantité;Unité;Total\r\nCouvercle;Charnière de boîte 30 mm;'+metal()+';'+s.n+';'+cost(1)+';'+cost(s.n));
   link.download='Boite-quincaillerie.csv';link.click();return;
 }
 if(id==='reset'||id==='remove')return modal(id==='reset'?'Recommencer la démonstration ?':'Retirer les charnières ?',id==='reset'?'<p>Revenez à la sélection de la pièce de la boîte d’exemple.</p>':'<p>Les charnières, le mouvement et les avant-trous associés seront retirés de la maquette.</p>',act('clear',id==='reset'?'Recommencer':'Retirer','btn primary'));
 if($('modal').open)$('modal').close();
 $('left').classList.remove('open');
 if(id==='undo'||id==='redo'){
   const list=id==='undo'?undo:redo;
   if(!list.length)return;
   (id==='undo'?redo:undo).push(clone(s));s=list.pop();update(true);return;
 }
 if(['edge','next','step','clear','fix','start','edit','back'].includes(a))mark();
 if(s.empty&&a==='step'){step(0);s.angle=65;update(true);return}
 switch(a){
   case 'clear':s={...clone(base),angle:0,empty:true};break;
   case 'start':case 'edit':step(0);s.angle=Math.min(65,end());break;
   case 'step':step(i);break;
   case 'back':step(s.step-1);break;
   case 'next':if(s.step<3)step(s.step+1);else if(!conflict()){s.saved=true;s.angle=end();s.visited=4}break;
   case 'edge':s.edge=i;s.angle=Math.min(65,end());s.cam=clone(base.cam);s.visited=0;break;
   case 'face':s.face=i;s.plan=true;break;
   case 'plan':s.plan=true;break;
   case 'model':s.plan=false;break;
   case 'fix':s.limit=angleAtShelf()-2;s.angle=s.limit;break;
   case 'pose':s.angle=Math.round(i*end()/2);break;
   case 'view':s.cam={yaw:[32,0,90,0][i],pitch:[24,0,0,90][i],zoom:1};break;
   case 'fit':s.cam=clone(base.cam);break;
   case 'grid':case 'path':s[id]=!s[id];break;
   case 'select':s.orbit=false;s.plan=false;break;
   case 'orbit':s.orbit=!s.orbit;s.plan=false;break;
 }
 update(['back','step','next','edit','clear','start'].includes(a));
}
document.addEventListener('click',e=>{
 const b=e.target.closest('[data-act]');
 if(b)action(b.dataset.act);
 else if(!e.target.closest('#left'))$('left').classList.remove('open');
});
$('left').addEventListener('toggle',e=>{if(e.target.dataset.fold){s.folds[e.target.dataset.fold]=!e.target.open;persist()}},true);
$('right').addEventListener('input',e=>{
 let el=e.target;
 if(el.id==='angle'){stop();s.angle=+el.value;render();persist()}
 if(el.id==='n'){
   if(s.n!==+el.value){mark();s.n=+el.value;s.gap=Math.min(s.gap,maxGap());$('nVal').textContent=s.n;
   $('gap').max=maxGap();$('gap').value=s.gap;render();left();if(picker)hardwareStudy.decorate(false)}
 }
});
$('right').addEventListener('change',e=>{
 const el=e.target,id=el.id;
 if(id==='angle')return;
 if(id!=='n')mark();
 s[id]=el.type==='checkbox'?el.checked:Math.round(+el.value);
 if(id==='limit')s.angle=end();
 if(id==='shelf')s.angle=end();
 if(id==='gap'||id==='finish'||id==='n')s.visited=1;
 update();
});
let drag=null;
const canvas=$('scene');
canvas.onpointerdown=e=>{
 if(picker?.picking)return;
 stop();$('left').classList.remove('open');
 const hit=view.hit(e.offsetX,e.offsetY);
 drag={x:e.clientX,y:e.clientY,yaw:s.cam.yaw,pitch:s.cam.pitch,angle:s.angle,lift:hit==='lid'&&!s.orbit&&e.button===0,moved:false};
 canvas.setPointerCapture(e.pointerId);
};
canvas.onpointermove=e=>{
 if(picker?.picking)return;
 if(!drag)return;
 const dx=e.clientX-drag.x,dy=e.clientY-drag.y;
 if(Math.hypot(dx,dy)<3&&!drag.moved)return;
 drag.moved=true;
 if(drag.lift){
   if(s.empty){mark();step(0);update(true)}
   s.angle=clamp(Math.round(drag.angle-dy*120/Math.min(canvas.clientHeight*.65,320)),0,end());
 }else{
   if(picker&&!s.orbit)return;
   s.cam.yaw=drag.yaw+dx*.38;s.cam.pitch=clamp(drag.pitch+dy*.32,0,90);
 }
 render();
};
canvas.onpointerup=e=>{
 if(picker?.picking)return;
 if(drag?.lift&&!drag.moved){
   if(s.empty)action('start');else play();
 }else if(picker){update()}else{chrome();persist()}
 drag=null;
};
canvas.onpointercancel=()=>{drag=null;persist()};
canvas.onwheel=e=>{e.preventDefault();if(picker?.picking)return;s.cam.zoom=clamp(s.cam.zoom*Math.exp(-e.deltaY*.001),.6,2.7);render();persist()};
document.addEventListener('keydown',e=>{
 if($('modal').open||['INPUT','SELECT'].includes(e.target.tagName))return;
 if(e.key==='Escape')$('left').classList.remove('open');
 if((e.ctrlKey||e.metaKey)&&e.key.toLowerCase()==='z'){e.preventDefault();action(e.shiftKey?'redo':'undo')}
 if(e.code==='Space'&&e.target===document.body&&!drawing()&&!s.empty){e.preventDefault();play()}
});
picker?.init();
hydrateIcons();
new ResizeObserver(render).observe($('vp'));
window.addEventListener('themechange',render);
update();
