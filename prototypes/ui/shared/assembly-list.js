// Interactive study for the box project. Drafts are separate from the saved list.
const $=id=>document.getElementById(id), view=lidView($('scene'));
const paths={
  trash:'<path d="M3 6h18M9 6V3h6v3M6 6l1 15h10l1-15M10 10v7m4-7v7"/>',
  close:'<path d="M5 5l14 14M5 19L19 5"/>',
  grid:'<rect x="3" y="3" width="18" height="18" rx="2"/><path d="M3 12h18M12 3v18"/>',
  fit:'<path d="M4 9V4h5m6 0h5v5m0 6v5h-5M9 20H4v-5"/><circle cx="12" cy="12" r="4"/>',
  watch:'<circle cx="12" cy="12" r="9"/><path d="M12 7v5l4 2"/>',
  horizontal:'<path d="M2 12h20M5 9l-3 3 3 3m14-6 3 3-3 3"/>',
  vertical:'<path d="M12 2v20M9 5l3-3 3 3M9 19l3 3 3-3"/>'
};
function ic(name,size=16){
  return paths[name]?'<svg class="ic" width="'+size+'" height="'+size+'" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linejoin="round" stroke-linecap="round">'+paths[name]+'</svg>':icon(name,size);
}
function btn(act,txt,cls='btn',title='',off=false){
  return '<button data-act="'+act+'" class="'+cls+'" '+(title?'title="'+title+'" aria-label="'+title+'"':'')+(off?' disabled':'')+'>'+txt+'</button>';
}
const defs={
  pull:{name:'Poignée droite',article:'la poignée',price:8,spec:'Noir mat · 128 mm'},
  knob:{name:'Bouton carré',article:'le bouton',price:4.5,spec:'Laiton · 26 mm'},
  hinge:{name:'Charnières',article:'les charnières',price:13,spec:'2 × laiton satiné'}
};
function art(k){
  const shape={
    pull:'<path fill="#62656b" d="M6 19l5 2v10l-5-2zm37-11 5 2v10l-5-2z"/><path fill="#303337" d="M11 21l4-1v9l-4 2zm37-11 5-2v10l-5 2z"/><path fill="#929599" d="M2 15 47 2l8 4L10 19z"/><path fill="#4c5057" d="M10 19 55 6v6L10 25z"/><path fill="#6c7076" d="M2 15l8 4v6l-8-4z"/>',
    hinge:'<path fill="#c39045" d="M4 6l22 6 25-7v23l-25 7-22-6z"/><path fill="#e6bc71" d="M4 5l22 6v22L4 27zm23 6L51 4v22l-24 7z"/><path stroke="#9a6b2b" stroke-width="6" d="M27 10v24"/><path stroke="#fce0a5" stroke-width="2" d="M26 10v24"/><path stroke="#91652e" d="M24 18h6m-6 8h6"/><g fill="#80592c"><circle cx="13" cy="14" r="2"/><circle cx="13" cy="23" r="2"/><circle cx="41" cy="14" r="2"/><circle cx="41" cy="23" r="2"/></g>',
    knob:'<path fill="#996627" d="M17 15h20v13l-10 5-10-5z"/><path fill="#c39244" d="M27 16h10v12l-10 5z"/><path fill="#cd9c49" d="M9 10l17 7v9L9 18z"/><path fill="#af7f38" d="M26 17l20-7v8l-20 8z"/><path fill="#f2cb80" d="M9 10l20-7 17 7-20 8z"/><path fill="none" stroke="#fbdeaf" d="M9 10l17 8 20-8"/>'
  };
  return '<svg class="thumbnail" viewBox="0 0 56 37" aria-hidden="true">'+shape[k]+'</svg>';
}
const money=n=>n.toFixed(2).replace('.',',')+' $';
const hinge=f=>f?.kind==='hinge', pull=f=>f?.kind==='pull';
const defaults=(kind,id)=>({kind,id,x:150,y:100,vertical:false,limit:90,inset:45,drill:true});
const initial=()=>[defaults('pull',1),defaults('hinge',2)];
let saved=initial(),active=1,draft=null,compare=false,sheet=false,rear=false,tool='select',grid=true,open=false,cam,which;
let past=[],future=[],timer,drag;
const pose=which=>({yaw:[33,0,90,0][which],pitch:[30,0,0,90][which],zoom:1});
cam=pose(0);which=0;
const original=()=>saved.find(i=>i.id===active);
const fitted=()=>draft&&!compare?[...saved.filter(i=>i.id!==draft.id),draft]:saved;
const shown=()=>draft&&!compare?draft:original();
const currentHinge=()=>fitted().find(hinge);
const centers=()=>{const f=currentHinge();return f?[f.inset,300-f.inset]:[]};
function holes(f){
  if(!f||!f.drill)return [];
  if(hinge(f))return [f.inset,300-f.inset].flatMap(x=>[[x-9,6],[x+9,6]]);
  if(!pull(f))return [[f.x,f.y]];
  return [-64,64].map(d=>[f.x+(f.vertical?0:d),f.y+(f.vertical?d:0)]);
}
const count=f=>holes(f).length*(hinge(f)?2:1);
const desc=f=>hinge(f)?'Arrière · '+f.limit+'°':(pull(f)?(f.vertical?'Verticale':'Horizontale'):f.x===150&&f.y===100?'Centré':'Décalé');
const label=f=>defs[f.kind].name;
const mini=(l,r,changed=false)=>'<div class="mini"><span>'+l+'</span><b class="'+(changed?'changed':'')+'">'+r+'</b></div>';
const block=(t,body)=>'<section class="block"><div class="minor">'+t+'</div>'+body+'</section>';
const info=(f,sub)=>'<div class="itemInfo">'+art(f.kind)+'<div><b>'+label(f)+'</b><small>'+sub+'</small></div></div>';
const tick='<span class="tick">'+ic('check',14)+'</span>';
const segment=(arr,on,cls='')=>'<div class="seg '+cls+'">'+arr.map(([a,t],i)=>btn(a,t,(i===on?'on ':'')+a)).join('')+'</div>';
function diff(f,old){
  if(!old)return 'Couvercle · '+money(defs[f.kind].price)+'<br>Pas encore dans le projet';
  const changes=[];
  if(f.vertical!==old.vertical)changes.push(f.vertical?'Horizontale → Verticale':'Verticale → Horizontale');
  for(const [key,name,unit] of [['x','Gauche',' mm'],['y','Arrière',' mm'],['inset','Retrait',' mm'],['limit','Ouverture','°']]){
    if(f[key]!==old[key])changes.push(name+' '+old[key]+' → '+f[key]+unit);
  }
  if(f.drill!==old.drill)changes.push(f.drill?'Perçages activés':'Perçages désactivés');
  return changes.join('<br>')||'Aucun changement';
}
function changed(){return JSON.stringify(draft)!==JSON.stringify(original())}
function left(){
  const old=original();
  const pending=draft?'<div class="draftBox"><div class="minor">'+ic(old?'draw':'plus',15)+(old?'Modification en cours':'Ajout en cours')+'</div>'+
    info(draft,diff(draft,old))+segment([['before','Projet actuel'],['preview',ic('eye',14)+'Aperçu']],compare?0:1,'compare')+
    '<div class="actions">'+btn('commit',old?'Appliquer':'Ajouter au projet','btn primary','',!changed())+btn('discard','Annuler')+'</div></div>':'';
  const rows=saved.map(f=>{
    const sel=active===f.id;
    return '<article class="mount '+(sel?'current':'')+'">'+
      btn('pick-'+f.id,art(f.kind)+'<span class="grow"><b>'+label(f)+'</b><small>Couvercle · '+desc(f)+'</small></span>'+tick,'listrow','Afficher '+defs[f.kind].article)+
      (!draft?'<div class="actions">'+btn('edit-'+f.id,ic('draw',14)+'Modifier','','Modifier '+defs[f.kind].article)+btn('remove-'+f.id,ic('trash',14)+'Retirer','remove','Retirer '+defs[f.kind].article)+'</div>':'')+'</article>';
  }).join('');
  $('left').innerHTML='<div class="head">Assemblages</div>'+(!draft?btn('add',ic('plus',18)+'Ajouter un assemblage','btn primary full newAssembly'):'')+pending+
   '<div class="groupLabel">Dans le projet <span>'+saved.length+' assemblage'+(saved.length===1?'':'s')+'</span></div>'+
   (rows||'<div class="emptyList">'+ic('cube',28)+'<b>Aucun assemblage</b><p>Les pièces de la boîte sont conservées.</p></div>')+
   '<section class="block">'+mini('Quincaillerie appliquée',money(saved.reduce((n,f)=>n+defs[f.kind].price,0)))+mini('Perçages liés',saved.reduce((n,f)=>n+count(f),0))+'</section>';
}
function slider(key,text,lo,hi,f){
  return '<div class="fields"><label for="'+key+'">'+text+'</label><input type="range" min="'+lo+'" max="'+hi+'" value="'+f[key]+'" id="'+key+'"><output>'+f[key]+(key==='limit'?'°':' mm')+'</output></div>';
}
function bounds(f){return pull(f)?(f.vertical?[16,80]:[80,16]):[18,18]}
function clamp(f){
  const [x,y]=bounds(f);
  f.x=Math.min(300-x,Math.max(x,Math.round(f.x)));f.y=Math.min(200-y,Math.max(y,Math.round(f.y)));
}
function map(f,editable){
  const x=f.x,y=f.y;
  return '<svg class="miniature '+(editable?'editable':'')+'" viewBox="-34 -32 368 264" role="img" aria-label="Position de la quincaillerie sur le couvercle"><rect width="300" height="200" rx="4" fill="#d5ad7e"/><path d="M0 100H300M150 0V200" stroke="#836446" stroke-dasharray="5 5"/><g font-size="14" fill="var(--muted)" text-anchor="middle"><text x="150" y="-10">Arrière</text><text x="150" y="221">Avant</text></g>'+
  (hinge(f)?[f.inset,300-f.inset].map(a=>'<rect x="'+(a-15)+'" y="0" width="30" height="11" fill="#eec981" stroke="#5d421e"/>').join(''):
  pull(f)?'<rect x="'+(x-72)+'" y="'+(y-6)+'" width="144" height="12" rx="3" fill="#302f2c" transform="rotate('+(f.vertical?90:0)+' '+x+' '+y+')"/>':'<rect x="'+(x-13)+'" y="'+(y-13)+'" width="26" height="26" rx="2" fill="#e6b059" stroke="#785224"/>')+
  holes(f).map(([a,b])=>'<circle cx="'+a+'" cy="'+b+'" r="4" fill="#26221d" stroke="#ff805c" stroke-width="2"/>').join('')+'</svg>';
}
function right(){
  const f=shown()||draft;
  if(!f){$('right').innerHTML='<div class="head"><h1>Couvercle</h1></div>'+mini('Dimensions','300 × 200 × 17 mm')+'<p>Ajoutez une poignée ou des charnières au couvercle.</p>'+btn('add','Ajouter un assemblage','btn full primary');return}
  const editing=draft&&!compare,unapplied=draft&&compare&&!original();
  const pill=editing?'<span class="pill drafting">'+ic('watch',14)+'Aperçu</span>':'<span class="pill">'+ic('check',14)+'Dans le projet</span>';
  const heading='<div class="head"><h1>'+(sheet?'Plan de perçage':'Couvercle')+'</h1>'+pill+'</div>';
  if(unapplied){$('right').innerHTML=heading+'<p>Cet assemblage n’a pas encore été ajouté.</p>'+btn('preview','Revenir à l’aperçu','btn full');return}
  const details=defs[f.kind];
  const check='<label class="control"><input type="checkbox" id="drill" '+(f.drill?'checked':'')+'>Créer les perçages liés</label>';
  const actions=draft?(compare?btn('preview','Revenir à l’aperçu','btn full primary'):''):btn('edit-'+f.id,ic('draw',15)+'Modifier '+details.article,'btn full primary');
  let body=info(f,details.spec)+actions;
  if(sheet){
    if(hinge(f))body+=block('Pièce à percer',segment([['lid','Couvercle'],['back','Panneau arrière']],+rear,'wide'));
    body+=block('Perçages liés',mini('Nombre',holes(f).length)+mini('Diamètre',hinge(f)?'2 mm':'5 mm')+mini('Profondeur',hinge(f)?'8 mm':'Traversant')+(editing?check:''));
    if(f.drill)body+=block('Centre des trous','<div class="holes"><span>N°</span><span>Gauche</span><span>'+(hinge(f)&&rear?'Bord arrière':'Arrière')+'</span>'+holes(f).map(([a,b],i)=>'<b>'+(i+1)+'</b><div>'+a+' mm</div><div>'+b+' mm</div>').join('')+'</div>')+'<p class="helper">Les cotes partent du coin supérieur gauche du plan.</p>';
    if(editing)body+=btn('model','Ajuster la position','btn full');
  }else{
    const [x,y]=bounds(f);
    let settings=hinge(f)?(editing?slider('limit','Ouverture',45,110,f)+slider('inset','Retrait',25,100,f):mini('Ouverture',f.limit+'°')+mini('Retrait des bords',f.inset+' mm')):
      (editing?((pull(f)?segment([['horizontal',ic('horizontal')+'Horizontale'],['vertical',ic('vertical')+'Verticale']],+f.vertical,'wide'):'')+slider('x','Gauche',x,300-x,f)+slider('y','Arrière',y,200-y,f)):
       (pull(f)?mini('Orientation',f.vertical?'Verticale':'Horizontale'):'')+mini('Depuis la gauche',f.x+' mm')+mini('Depuis l’arrière',f.y+' mm'));
    settings+=map(f,editing&&!hinge(f));
    if(editing&&!hinge(f))settings+='<p class="helper">Cliquez sur le schéma pour déplacer '+details.article+'.</p>'+btn('center','Centrer sur le couvercle','btn full');
    body+=block('Positionnement',settings)+block('Perçage',(editing?check:'')+mini('Trous liés',count(f))+btn('sheet',ic('hole')+'Voir le plan de perçage','btn full'));
  }
  $('right').innerHTML=heading+body+block('Quincaillerie',mini('Quantité',hinge(f)?'2':'1')+mini('Coût',money(details.price)));
}
function hardware(box,lift){
  for(const f of fitted()){
    if(hinge(f))continue;
    const {x,y,id,vertical}=f;
    const color=draft&&!compare&&draft.id===id?0xff7951:pull(f)?0x383b41:0xe8b661;
    if(pull(f)){
      for(const d of [-64,64])box(id,x-5+(vertical?0:d),y-5+(vertical?d:0),140,10,10,22,color,lift,false);
      box(id,x-(vertical?6:73),y-(vertical?73:6),162,vertical?12:146,vertical?146:12,10,color,lift,false);
    }else{
      box(id,x-5,y-5,140,10,10,16,color,lift,false);
      box(id,x-13,y-13,156,26,26,10,color,lift,false);
    }
  }
}
function renderModel(){
  const h=currentHinge(),angle=open&&h?h.limit:0;
  view.render({grid,cam,edge:0,step:3,angle,limit:h?.limit||0,fitPose:true,drawHardware:hardware,
    stock:{front:0xcba474,side:0xc49e6d,lid:0x8a583b},saved:true,finish:0,
    overlay:(project,lift)=>{
      const f=shown();
      if(!f||!draft||compare)return '';
      const pt=(x,y,z)=>project(lift(x,y,z)).slice(0,2).join(',');
      if(hinge(f))return centers().map(x=>'<circle cx="'+pt(x,199,124).split(',')[0]+'" cy="'+pt(x,199,124).split(',')[1]+'" r="5" stroke="white" fill="var(--accent)"/>').join('');
      if(cam.pitch===0||open)return '';
      const w=pull(f)?(f.vertical?9:76):16,d=pull(f)?(f.vertical?76:9):16;
      return '<polygon points="'+[[-w,-d],[w,-d],[w,d],[-w,d]].map(([a,b])=>pt(f.x+a,f.y+b,pull(f)?172:166)).join(' ')+'" stroke="var(--accent)" stroke-width="1.3" fill="none" stroke-dasharray="5 3"/>';
    }
  });
}
function plan(){
  const f=shown();
  const h=rear&&hinge(f)?12:200;
  const points=holes(f);
  const dim=(x,y,a,b,text,dy)=>'<g stroke="var(--muted)" stroke-width="1.2" fill="none"><path d="M'+x+' '+y+'L'+a+' '+b+'"/><path d="M'+x+' '+(y-5)+'v10M'+a+' '+(b-5)+'v10"/></g><text x="'+(a+x)/2+'" y="'+(y+dy)+'">'+text+'</text>';
  const marks=points.map(([x,y],i)=>{
    const X=100+x*2,Y=y*2+100;
    const dy=y<h/2?34:-34;
    return '<g transform="translate('+X+' '+Y+')"><circle r="6" fill="#fff6ec" stroke="#c85536" stroke-width="1.5"/><path d="M-11 0H11M0 -11V11" stroke="#b24a2f"/><path d="M0 '+Math.sign(dy)*9+'V'+dy+'" stroke="#9b4f39"/><circle cy="'+dy+'" r="11" fill="#412e25"/><text y="'+(dy+4)+'" fill="#fff" font-size="12">'+(i+1)+'</text></g>';
  }).join('');
  let dims=dim(100,58,700,58,'300 mm',-10);
  if(points.length&&!hinge(f)){
    const [x,y]=points[0],X=100+2*x,Y=100+2*y;
    dims+='<path stroke="var(--muted)" fill="none" d="M100 95V54M700 95V54M'+X+' '+Y+'V78M'+X+' '+Y+'H74M100 100H74"/>'+dim(100,82,X,82,x,-5)+'<path stroke="var(--muted)" d="M78 100V'+Y+'"/><text x="55" y="'+((100+Y)/2+4)+'">'+y+'</text>';
    if(pull(f)){
      const [a,b]=points[1],xx=100+a*2,yy=100+b*2;
      dims+='<path stroke="#725337" stroke-dasharray="6 5" d="M'+X+' '+Y+'L'+xx+' '+yy+'"/><text fill="#543b25" x="'+((X+xx)/2+(f.vertical?27:0))+'" y="'+((Y+yy)/2+(f.vertical?5:dyOffset(y)))+'">128</text>';
    }
  }
  function dyOffset(y){return y<50?21:-10}
  const title=(rear&&hinge(f)?'Panneau arrière · Chant supérieur':'Couvercle')+' · 300 × '+h+' mm';
  $('plan').innerHTML='<svg viewBox="0 0 800 '+(h*2+205)+'" text-anchor="middle" font-size="15" fill="var(--ink)"><defs><pattern id="wood" width="30" height="14" patternUnits="userSpaceOnUse"><path d="M0 0H30M0 4H30" fill="none" stroke="#7b5128" stroke-opacity=".12"/></pattern></defs><rect x="100" y="100" width="600" height="'+h*2+'" rx="2" fill="#e1bb8a"/><rect x="100" y="100" width="600" height="'+h*2+'" fill="url(#wood)"/><path d="M400 100v'+h*2+'" stroke="#987352" stroke-dasharray="5 5"/>'+dims+marks+'<text x="400" y="'+(h*2+145)+'" font-size="17" font-weight="550">'+title+'</text><text x="400" y="'+(h*2+173)+'" fill="var(--muted)">'+(points.length?points.length+' trous · '+(hinge(f)?'Ø 2 mm · profondeur 8 mm':'Ø 5 mm · traversants'):'Aucun perçage pour cet assemblage')+'</text></svg>';
}
function viewport(){
  $('vp').classList.toggle('sheet',sheet);
  $('plan').hidden=!sheet;
  for(const id of ['scene','guide','floor','rail'])$(id).hidden=sheet;
  $('views').innerHTML=segment([['model','Quincaillerie'],['sheet','Perçage']],+sheet)+(!sheet?
    segment([['view-0',ic('cube',14)+'3D'],['view-1','Avant'],['view-2','Côté'],['view-3','Dessus']],which)+
    (currentHinge()?segment([['shut','Fermé'],['open','Ouvert']],+open,'pose'):''):'');
  $('toolbar').innerHTML='<b>Modèle</b><span class="muted">/</span><span class="muted grow">Aucun groupe ouvert</span>'+
    (!sheet?btn('grid',ic('grid'),'btn '+(grid?'on':''),'Grille')+btn('fit',ic('fit'),'btn','Cadrer le modèle'):'')+
    '<span class="gap"></span>'+btn('sidebars',ic('panel'),'iconbtn','Afficher ou masquer les panneaux');
  $('tools').innerHTML=sheet?'':btn('select',ic('select',20)+'Sélectionner','tool '+(tool==='select'?'on':''))+btn('orbit',ic('orbit',20)+'Orbite','tool '+(tool==='orbit'?'on':''));
  $('scene').classList.toggle('orbit',tool==='orbit');
  if(sheet)plan();else renderModel();
}
function savePrefs(){
  try{localStorage.setItem('benchup-list-v1',JSON.stringify({saved,active,draft,compare,sheet,rear,tool,grid,open,cam,which}))}catch{}
}
function update(){
  if(!saved.length&&!draft)sheet=false;
  left();
  right();
  if(draft)$('right').insertAdjacentHTML('afterbegin','<div id="mobileDraft">'+$('left').querySelector('.draftBox').innerHTML+'</div>');
  viewport();
  for(const key of ['undo','redo'])document.querySelector('.brand [data-act="'+key+'"]').disabled=!!draft||!(key==='undo'?past:future).length;
  savePrefs();
}
const snapshot=()=>({saved:saved.slice(),active});
function mark(){past.push(snapshot());future=[]}
function undo(redo){
  const stack=redo?future:past;if(!stack.length||draft)return;
  (redo?past:future).push(snapshot());
  ({saved,active}=stack.pop());rear=false;open=false;update();
}
function toast(t,revert=false){
  $('toast').innerHTML=tick+t+(revert?btn('undo','Annuler',''):'');$('toast').hidden=false;
  clearTimeout(timer);timer=setTimeout(()=>$('toast').hidden=true,4800);
}
const dialog=$('modal');
function modal(title,body,footer){
  dialog.innerHTML='<div class="top"><h2 class="grow">'+title+'</h2>'+btn('close',ic('close',19),'iconbtn','Fermer')+'</div><div class="dialogBody">'+body+'</div><footer>'+footer+btn('close','Annuler')+'</footer>';
  if(!dialog.open)dialog.showModal();
  dialog.querySelector('footer [data-act=close]').focus();
}
function add(){
  modal('Ajouter au couvercle',Object.entries(defs).map(([kind,d])=>{
    const exists=kind==='hinge'&&saved.some(hinge);
    return btn('new-'+kind,art(kind)+'<span class="grow"><b>'+d.name+'</b><small>'+(exists?'Déjà dans le projet':d.spec+' · '+money(d.price))+'</small></span>'+(exists?tick:ic('chevronRight')),'listrow','',exists);
  }).join('')+'<p class="helper">Choisissez un modèle pour voir son aperçu sur la boîte.</p>','');
}
function remove(f){
  modal('Retirer '+defs[f.kind].article+' ?',info(f,'Couvercle · '+defs[f.kind].spec)+
    '<p>Le couvercle et les autres assemblages resteront en place.</p>'+block('Éléments retirés',mini('Quincaillerie',hinge(f)?'2 charnières':label(f))+(hinge(f)?mini('Ouverture',f.limit+'°'):'')+mini('Perçages liés',count(f))+mini('Coût retiré',money(defs[f.kind].price))),btn('confirm-'+f.id,'Retirer du projet','btn danger'));
}
function handle(action){
  const [a,key]=action.split('-'),id=Number(key);
  $('toast').hidden=true;
  if(a==='close'){dialog.close();return}
  if(a==='menu'){document.querySelector('.body').classList.remove('focusView');$('left').classList.toggle('open');return}
  if(a==='sidebars'){document.querySelector('.body').classList.toggle('focusView');return}
  if(a==='help'){modal('Essayer la maquette','<ol><li>Choisissez <b>Modifier</b> sous la poignée, puis déplacez-la sur le schéma.</li><li>Comparez <b>Projet actuel</b> et <b>Aperçu</b>, puis passez au <b>Perçage</b>.</li><li>Appliquez le changement ou annulez-le. Retirez la poignée et essayez un autre modèle avec <b>Ajouter un assemblage</b>.</li></ol>','');return}
  if(a==='add'){add();return}
  if(a==='remove'){remove(saved.find(f=>f.id===id));return}
  if(a==='undo'||a==='redo'){undo(a==='redo');return}
  if(a==='reset'){saved=initial();active=1;draft=null;sheet=rear=open=compare=false;tool='select';grid=true;cam=pose(0);which=0;past=[];future=[];document.querySelector('.body').classList.remove('focusView')}
  if(a==='pick'){
    if(draft){if(id===active)compare=true;else{toast('Appliquez ou annulez le changement en cours.');return}}
    else{active=id;rear=false;open=hinge(original())}
  }
  if(a==='edit'){active=id;draft={...original()};compare=false;open=hinge(draft);if(!open)rear=false}
  if(a==='new'){
    dialog.close();draft=defaults(key,1+Math.max(0,...saved.map(f=>f.id)));active=draft.id;
    if(!hinge(draft))draft.y=[100,42,158,74,126].find(y=>saved.every(f=>hinge(f)||Math.abs(y-f.y)>24))||100;
    compare=rear=sheet=false;open=hinge(draft);
  }
  if(a==='commit'&&draft){
    const old=original();if(!old)active=saved[0]?.id??0;
    mark();active=draft.id;saved=old?saved.map(f=>f.id===active?draft:f):[draft,...saved];
    draft=null;compare=false;toast(old?'Modification appliquée':'Assemblage ajouté',true);
  }
  if(a==='discard'){if(!original())active=saved[0]?.id??0;draft=null;compare=rear=open=false;toast('Aperçu annulé')}
  if(a==='confirm'){
    dialog.close();mark();saved=saved.filter(f=>f.id!==id);
    if(id===active)active=saved[0]?.id??0;
    rear=open=false;toast('Assemblage retiré',true);
  }
  if(a==='before'||a==='preview')compare=a==='before';
  if(a==='model'||a==='sheet')sheet=a==='sheet';
  if(a==='back'||a==='lid')rear=a==='back';
  if(a==='horizontal'||a==='vertical'){draft.vertical=a==='vertical';clamp(draft)}
  if(a==='center'){draft.x=150;draft.y=100}
  if(a==='open'||a==='shut')open=a==='open';
  if(a==='select'||a==='orbit')tool=a;
  if(a==='fit'||a==='view'){which=id||0;cam=pose(which)}
  if(a==='grid')grid=!grid;
  if(['edit','new','pick','model','sheet','commit','discard'].includes(a))$('left').classList.remove('open');
  update();
}
document.addEventListener('click',e=>{
  const act=e.target.closest('[data-act]')?.dataset.act;
  if(act){handle(act);return}
  if(e.target===dialog)dialog.close();
  const map=e.target.closest('.editable');
  if(map){
    const p=new DOMPoint(e.clientX,e.clientY).matrixTransform(map.getScreenCTM().inverse());
    draft.x=p.x;draft.y=p.y;clamp(draft);update();
  }
});
$('right').addEventListener('input',e=>{
  const t=e.target;if(!draft)return;
  if(t.type==='checkbox'){draft.drill=t.checked;update();return}
  if(t.type==='range'){
    draft[t.id]=+t.value;
    t.nextElementSibling.textContent=t.value+(t.id==='limit'?'°':' mm');
    left();viewport();savePrefs();
    $('mobileDraft').innerHTML=$('left').querySelector('.draftBox').innerHTML;
    const old=$('right').querySelector('.miniature');
    if(old)old.outerHTML=map(draft,!hinge(draft));
  }
});
$('scene').addEventListener('wheel',e=>{
  e.preventDefault();cam.zoom=Math.max(.45,Math.min(2.1,cam.zoom*Math.exp(-e.deltaY*.001)));renderModel();savePrefs();
},{passive:false});
$('scene').onpointerdown=e=>{
  $('scene').setPointerCapture(e.pointerId);drag=[e.clientX,e.clientY,cam.yaw,cam.pitch,view.hit(e.offsetX,e.offsetY)];
};
$('scene').onpointermove=e=>{
  if(!drag||tool!=='orbit')return;
  cam.yaw=drag[2]+(e.clientX-drag[0])*.45;cam.pitch=Math.max(0,Math.min(90,drag[3]+(e.clientY-drag[1])*.4));which=0;renderModel();
};
$('scene').onpointercancel=()=>drag=null;
$('scene').onpointerup=()=>{
  if(!drag)return;
  const hit=drag[4];drag=null;
  if(tool==='select'&&hit){
    if(typeof hit==='number'&&!draft){handle('pick-'+hit);return}
    if(currentHinge())open=!open;
  }
  viewport();savePrefs();
};
document.addEventListener('keydown',e=>{
  if(dialog.open)return;
  if(e.key==='Escape'){$('left').classList.remove('open');document.querySelector('.body').classList.remove('focusView');if(draft)handle('discard')}
  if((e.metaKey||e.ctrlKey)&&e.key==='z'){e.preventDefault();handle(e.shiftKey?'redo':'undo')}
});
try{
  const s=JSON.parse(localStorage.getItem('benchup-list-v1'));
  if(s)({saved,active,draft,compare,sheet,rear,tool,grid,open,cam,which}=s);
}catch{}
hydrateIcons();
update();
new ResizeObserver(()=>{if(!sheet)renderModel()}).observe($('vp'));
window.addEventListener('themechange',()=>{if(!sheet)renderModel()});
