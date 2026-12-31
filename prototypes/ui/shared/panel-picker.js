// Optional workspace for the panel and hardware study. The original lid study
// keeps its own controls and storage. A preview never writes to the assembly.
window.panelPicker=(()=>{
 let active=false, candidate=0, hot=null, overhead=false, hidden=false, isBottom=false;
 const dimensions=i=>(i<2?300:200)+' × 120 × 12 mm';
 const part=i=>['Side (#293)','Side (#79)','End (#133)','End (#186)'][i];
 const title=i=>['Panneau arrière','Panneau avant','Panneau gauche','Panneau droit'][i];
 const paint=()=>hot===null?candidate:hot;
 const mini=i=>{
   const walls=['M19 4l29 8v17l-29-8Z','M3 13l29 8v17L3 30Z','M3 13l16-9v17L3 30Z','M32 21l16-9v17l-16 9Z'];
   return '<svg class="mini" viewBox="0 0 52 42" stroke-linejoin="round" stroke-width="1.25">'+
     [0,2,3,1,i].map((k,j)=>'<path d="'+walls[k]+'" stroke="'+(j===4?'var(--accent)':'var(--muted)')+'" fill="'+(j===4?'var(--accent)':'var(--muted)')+'" fill-opacity="'+(j===4?.73:.09)+'"/>').join('')+'</svg>';
 };
 function row(i,compact=false){
   return act(compact?'choose':'panel-'+i,mini(i)+'<span class="grow"><b>'+title(i)+'</b><small>'+dimensions(i)+'</small></span>'+
     (compact?ic('chevronRight',15):'<span class="radio">'+ic('check',14)+'</span>'),'panelRow'+(compact?' summaryRow':''),title(i)+' · '+part(i));
 }
 function summary(){
   return section('Panneau fixe',row(s.edge,true)+act('choose',ic('select')+'Choisir sur le modèle','btn full gap'));
 }
 function scene(){
   if(active)return {...s,edge:0,cam:{pitch:overhead?90:39,yaw:overhead?0:29,zoom:1},panelsUI:api,choosing:true,highlight:paint()};
   return {...s,panelsUI:api,highlight:!s.empty&&!s.saved&&s.step===0?0:null};
 }
 function targets(project,w,h,W,D){
   const top=active?120:119,anchors=[[W/2,D-6,top],[W/2,6,top],[6,D/2,top],[W-6,D/2,top]];
   const origin=project([W/2,D/2,top]);
   let out='';
   const ids=active?[0,1,2,3]:[0];
   const layer=$('targets');
   const key=active?'pick':String(s.edge);
   if(layer.dataset.key!==key){
     layer.dataset.key=key;
     layer.innerHTML=ids.map(i=>act(active?'panel-'+i:'choose',active?'<span class="dot">'+ic('check',13)+'</span>'+edges[i]:ic('lock',14)+title(s.edge)+ic('draw',14),'pin',active?title(i):'Changer le panneau fixe','id="pin'+i+'"')).join('');
   }
   for(const i of ids){
     let [x,y]=project(anchors[i]),btn=$('pin'+i);
     const side=i>1;
     let u=x,v=y;
     if(!active){
       const dir=x>=origin[0]?1:-1;
       u=x+dir*Math.min(213,w*.32);v=y+40;
     }else if(side){
       u=(i===2?1:-1)*(btn.offsetWidth/2+14)+(i===2?0:w);
       v=y+(overhead?0:i===2?-32:46);
     }else{
       u=x+(overhead?0:(i===0?1:-1)*Math.min(94,w*.135));
       v=(i===0?Math.max(36,h*.135):h-Math.max(34,h*.14));
     }
     u=clamp(u,btn.offsetWidth/2+6,w-btn.offsetWidth/2-6);
     v=clamp(v,h<380?49:74,h-(active?40:h<390?50:125));
     const emph=!active||paint()===i;
     btn.style.left=u+'px';btn.style.top=v+'px';
     btn.classList.toggle('chosen',!active||i===candidate);
     btn.classList.toggle('lit',emph);
     btn.setAttribute('aria-pressed',String(!active||candidate===i));
     const col=emph?'var(--accent)':'#fff9ee';
     out+='<path d="M'+x+' '+y+' L'+u+' '+v+'" stroke="#241b12" opacity=".5" stroke-width="3"/><path d="M'+x+' '+y+' L'+u+' '+v+'" stroke="'+col+'" stroke-width="1.5"/><circle cx="'+x+'" cy="'+y+'" r="5" stroke="#442e1e" stroke-width="3"/><circle cx="'+x+'" cy="'+y+'" r="5" stroke="white" stroke-width="1.6" fill="'+(emph?'var(--accent)':'#514236')+'"/>';
   }
   return out;
 }
 function sync(){
   if(!active)return;
   document.querySelectorAll('.panelRow').forEach((el,i)=>{
     el.classList.toggle('preview',i===hot);
     el.classList.toggle('chosen',i===candidate);
     el.setAttribute('aria-pressed',String(i===candidate));
   });
   $('pickNote').textContent=isBottom?'Le fond est horizontal. Choisissez une paroi verticale.':'Les charnières seront fixées sur le bord '+['arrière','avant','gauche','droit'][candidate]+'.';
   $('pickNote').classList.toggle('warning',isBottom);
   $('pickHelp').textContent=isBottom?'Le fond ne peut pas recevoir ces charnières.':'Cliquez sur une paroi ou sur son nom.';
   render();
 }
 function preview(i){
   if(!active||hot===i)return;
   hot=i;isBottom=false;sync();
 }
 function choose(i){candidate=i;hot=null;isBottom=false;sync()}
 function finish(apply){
   active=false;hot=null;isBottom=false;
   if(apply&&candidate!==s.edge){
     mark();s.edge=candidate;s.visited=0;s.angle=Math.min(65,end());s.face=0;
   }
   update(true);
 }
 function refresh(){
   document.body.classList.toggle('picking',active);
   const layer=$('targets');
   layer.hidden=!(active||!s.saved&&!s.empty&&s.step===0);
   if(layer.hidden){layer.replaceChildren();delete layer.dataset.key}
   if(active){
     $('right').innerHTML=section('', '<div class="between"><h1>Panneau fixe</h1>'+act('cancelpick',ic('close'),'iconbtn','Annuler')+'</div><p>Sur quelle paroi voulez-vous fixer les charnières du couvercle ?</p>')+
       section('Parois compatibles <span>4</span>',edges.map((_,i)=>row(i)).join('')+'<p id="pickNote" role="status"></p>')+
       section('',act('applypick','Confirmer le panneau','btn full primary')+act('cancelpick','Annuler','btn full gap'));
     $('views').innerHTML='<div class="seg">'+option('pick3d',ic('cube',16)+'3D',!overhead)+option('picktop','Dessus',overhead)+'</div><span class="hiddenLid">'+ic('hide')+'Couvercle masqué</span>';
     $('tools').innerHTML=act('cancelpick','Annuler <kbd>Échap</kbd>','btn');
     $('hint').innerHTML='<span id="pickHelp"></span>';
     sync();
   }else{
     $('tools').innerHTML=option('select',ic('select',21)+'Sélectionner',!s.orbit&&!drawing(),'tool')+option('orbit',ic('orbit',21)+'Orbite',s.orbit&&!drawing(),'tool');
     if(!s.orbit&&!drawing()&&!s.empty)$('hint').textContent='Cliquez sur le couvercle pour l’ouvrir ou le fermer · Glissez pour ajuster l’angle';
     $('scene').style.cursor=s.orbit?'grab':'default';
     // Navigation between steps stays in Configuration.
     if(!s.empty&&!s.saved&&s.step<3)$('right').querySelector('[data-act=next]')?.closest('.card').remove();
   }
   hardwareStudy.decorate(active);
 }
 function action(id){
   if(id==='choose'){
     stop();active=true;candidate=s.edge;hot=null;isBottom=false;hidden=false;s.hideSidebars=false;
     document.body.classList.remove('wideView');update(true);return true;
   }
   if(active){
     if(id==='cancelpick'||id==='applypick')finish(id==='applypick');
     else if(id.startsWith('panel-'))choose(+id.slice(6));
     else if(id==='picktop'||id==='pick3d'){overhead=id==='picktop';s.pickerTop=overhead;update()}
     else if(['menu','grid','help'].includes(id))return false;
     else if(id.startsWith('step-')){active=false;return false}
     return true;
   }
   return hardwareStudy.action(id);
 }
 function init(){
   overhead=!!s.pickerTop;
   hidden=!!s.hideSidebars;
   document.body.classList.toggle('wideView',hidden);
   if(location.hash==='#panneau'){s.step=0;s.empty=false;s.saved=false;active=true;candidate=s.edge;document.body.classList.remove('wideView');hidden=false}
   const target=e=>e.target.closest('[data-act^="panel-"]');
   for(const type of ['pointerover','focusin'])document.addEventListener(type,e=>{const el=target(e);if(el)preview(+el.dataset.act.slice(6))});
   for(const type of ['pointerout','focusout'])document.addEventListener(type,e=>{const el=target(e);if(el&&!el.contains(e.relatedTarget))preview(null)});
   canvas.addEventListener('pointermove',e=>{
     if(!active)return;
     const hit=view.hit(e.offsetX,e.offsetY);
     canvas.style.cursor=Number.isInteger(hit)?'pointer':hit==='base'?'not-allowed':'default';
     preview(Number.isInteger(hit)?hit:null);
   });
   canvas.addEventListener('pointerleave',()=>preview(null));
   canvas.addEventListener('click',e=>{
     if(!active)return;
     const hit=view.hit(e.offsetX,e.offsetY);
     if(Number.isInteger(hit))choose(hit);
     else if(hit==='base'){isBottom=true;sync()}
   });
   document.addEventListener('keydown',e=>{
     if($('modal').open||e.target.matches('input,select,textarea'))return;
     if(e.key==='Tab'&&!e.shiftKey&&!active&&!$('partsPopup').matches(':popover-open')&&e.target===document.body){
       e.preventDefault();action('sidebars');return;
     }
     if(!active)return;
     if(e.key==='Escape')finish(false);
     else if(e.key==='Enter'&&e.target===document.body)finish(true);
     else if(e.key.startsWith('Arrow'))choose(({ArrowUp:0,ArrowDown:1,ArrowLeft:2,ArrowRight:3})[e.key]);
     else if(e.key==='Tab'||(e.key==='Enter'&&e.target.matches('button')))return;
     else if(e.key!==' '&&!e.ctrlKey&&!e.metaKey)return;
     e.preventDefault();e.stopImmediatePropagation();
   },true);
   hardwareStudy.init();
 }
 const api={get picking(){return active},init,scene,refresh,action,summary,targets,mini,title,dimensions};
 return api;
})();
