// Visual design study. Project fittings keep a snapshot of the chosen product.
window.hardwareStudy=(()=>{
 const groups=['Couvercle','Porte','Coulisses','Poignées','Taquets'];
 const tasks=['Lever un couvercle','Faire pivoter une porte','Faire glisser un tiroir','Ajouter une poignée','Soutenir une tablette'];
 const sizes=['Largeur','Ouverture','Longueur','Entraxe','Diamètre'];
 const units=['mm','°','mm','mm','mm'];
 const defaults=[
  [0,'Charnière de boîte','Laiton satiné',30,6.5],[0,'Charnière à plat','Acier brossé',30,4.5],
  [1,'Charnière invisible','Nickel mat',110,7.9],[2,'Coulisses à billes','Acier zingué',350,18],
  [2,'Coulisses amorties','Acier brossé',400,29],[3,'Poignée droite','Noir mat',128,8],
  [3,'Poignée en U','Laiton brossé',96,9.5],[4,'Taquet cylindrique','Nickel mat',5,.4]
 ].map(([type,name,finish,size,price],id)=>({id,type,name,finish,size,price}));
 const storage='benchup-hardware-study-1';
 let stock=defaults,category=-1,query='',draft,phase,editing,entry,source;
 try{stock=JSON.parse(localStorage.getItem(storage))||defaults}catch{}
 const escape=t=>String(t).replaceAll('&','&amp;').replaceAll('<','&lt;').replaceAll('>','&gt;').replaceAll('"','&quot;');
 const dollars=n=>n.toFixed(2).replace('.',',')+' $';
 const measure=p=>String(p.size).replace('.',',')+(p.type===1?'':' ')+units[p.type];
 const caption=p=>escape(p.finish)+' · '+measure(p);
 const iconPath=path=>`<svg class="ic" width="17" height="17" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linejoin="round" stroke-linecap="round">${path}</svg>`;
 const gear=iconPath('<path d="M3 7h4m5 0h9M3 17h9m5 0h4"/><circle cx="9.5" cy="7" r="2.5"/><circle cx="14.5" cy="17" r="2.5"/>');
 const trash=iconPath('<path d="M3 6h18M9 6V3h6v3M6 6l1 15h10l1-15M10 10v7m4-7v7"/>');
 function art(p){
   const gold=/laiton|doré/i.test(p.finish),black=/noir/i.test(p.finish);
   const base=gold?'#dca761':black?'#505155':'#b4bbc4',light=gold?'#ffe7ae':black?'#999a9c':'#f2f4f6',dark=gold?'#80552c':black?'#191a20':'#606970';
   const holes=(x,y)=>`<circle cx="${x}" cy="${y}" r="3.6" fill="${dark}" stroke="${light}"/>`;
   const shape=[
    `<g transform="translate(13 11) skewY(12) scale(1 .87)"><rect x="0" y="2" width="35" height="45" rx="3"/><path d="M36 2L70 -12V33L36 47Z" fill="${base}"/><path d="M36 2L70 -12" stroke="${light}" stroke-width="2"/><rect x="30" width="10" height="49" rx="4" fill="${dark}"/><path stroke="${light}" d="M33 3v42M30 16h10m-10 16h10" stroke-width="2"/>${holes(14,13)+holes(14,36)+holes(55,5)+holes(55,27)}</g>`,
    `<path d="M3 37l22-17 21 11 21-13 26 13-21 17-20-8-23 15Z"/><path d="M21 29l14-9 21 7 14-9 9 6-25 21Z" fill="${dark}"/><path d="M20 24l15-9 22 8 13-9 10 6-26 19Z"/>${holes(16,37)+holes(70,36)}`,
    [12,33].map(y=>`<g transform="translate(4 ${y+15}) skewY(-10)"><rect width="86" height="13" rx="2"/><path d="M4 7h77" stroke="${dark}" stroke-width="7"/><path d="M15 6h73" stroke="${light}" stroke-width="3"/><circle cx="7" cy="7" r="2" fill="${base}"/></g>`).join(''),
    `<path d="M15 55V34L80 12V33" fill="none" stroke="${dark}" stroke-width="12"/><path d="M12 54V31L77 9V30" stroke="${base}" stroke-width="9" fill="none"/><path d="M8 52V27L81 3" stroke="${light}" stroke-width="2" fill="none"/>`,
    [13,51].map((x,i)=>`<g transform="translate(${x} ${32-i*8}) rotate(-25)"><rect y="-5" width="33" height="12" rx="4"/><rect x="13" y="-10" width="19" height="22" rx="5"/><ellipse cx="30" cy="1" rx="5" ry="10" fill="${dark}"/></g>`).join('')
   ][p.type];
   return `<svg class="art" aria-hidden="true" viewBox="0 0 96 64" stroke-linejoin="round" fill="${base}" stroke="${dark}">${shape}</svg>`;
 }
 const row=(id,p,tail,cls='hwRow',description=caption(p))=>act(id,art(p)+`<span class="grow"><b>${escape(p.name)}</b><small>${description}</small></span>`+tail,cls);
 const button=(id,text,cls='')=>act(id,text,'btn '+cls);
 const project=()=>[...(!s.empty?[{p:s.product||defaults[s.finish],count:s.n,side:s.edge,offset:s.gap,drill:s.drill}]:[]),...s.extra||[]];
 const sum=()=>project().reduce((v,r)=>v+r.p.price*r.count,0);
 const listHTML=()=>project().map((r,i)=>row('change-'+i,r.p,'<span class="tag">× '+r.count+'</span>'+ic('chevronRight',13),'hwRow',place(r)+' · '+dollars(r.count*r.p.price))).join('');
 function decorate(active){
   const header=$('left').querySelector('summary');
   if(!header.querySelector('.addButton'))header.insertAdjacentHTML('beforeend',act('addHardware',ic('plus',18),'addButton','Ajouter un montage','popovertarget="partsPopup"'));
   if(s.empty&&s.extra?.length)$('left').insertAdjacentHTML('beforeend',fold('hardware','Quincaillerie',''));
   const section=$('left').querySelector('[data-fold="hardware"]');
   if(section){
     const title=section.querySelector('summary');
     title.querySelector('.count').textContent=project().reduce((n,r)=>n+r.count,0);
     section.replaceChildren(title);
     section.insertAdjacentHTML('beforeend',listHTML()+line('Coût estimé',dollars(sum()))+button('catalogue',gear+'Gérer la quincaillerie','full gap'));
   }
   window.assemblyRemoval?.decorate(active,trash);
   const tools=$('toolbar');
   const crumb=tools.querySelector('[data-act="parts"]');
   if(crumb)crumb.outerHTML='<div class="trail"><b>Modèle</b><i>/</i><span>Aucun groupe ouvert</span></div>';
   tools.lastElementChild.outerHTML=act('sidebars',ic('panel'),'btn','Panneaux latéraux (Tab)');
   if(active){
     document.querySelectorAll('.addButton,[data-act="catalogue"],[data-act^="change-"],[data-act="sidebars"],[data-act="path"],[data-act="fit"]').forEach(b=>b.disabled=true);
   }else{
     document.querySelector('.hdr-actions [data-act="catalogue"]').disabled=false;
     if($('limit'))$('limit').closest('.field').outerHTML='<div class="minor">Angle maximal</div><div class="angles">'+[...new Set([45,60,75,90,110,s.limit])].sort((a,b)=>a-b).map(n=>option('limitTo-'+n,`<svg viewBox="0 0 38 23"><path d="M10 20h24" stroke="currentColor"/><path d="M10 20h18" transform="rotate(${-n} 10 20)" stroke="currentColor" stroke-width="3" stroke-linecap="round"/></svg>${n}°`,s.limit===n,'',n===90?'Vertical':n+'°')).join('')+'</div>';
     if($('finish'))$('finish').closest('.card').innerHTML='<h3>Modèle</h3>'+row('change-0',project()[0].p,ic('chevronRight',15),'pickCard')+line('Prix unitaire',cost(1));
   }
 }
 const search=(id,value='')=>`<label class="query">${ic('search',16)}<input type="search" autocomplete="off" id="${id}" placeholder="Rechercher un modèle, une finition…" value="${escape(value)}"></label>`;
 const norm=x=>x.toLowerCase().normalize('NFD').replace(/[\u0300-\u036f]/g,'');
 const matches=(p,q)=>norm([p.name,p.finish,measure(p),groups[p.type],tasks[p.type]].join(' ')).includes(norm(q.trim()));
 function popup(){
   const pop=$('partsPopup'),r=document.querySelector('.addButton').getBoundingClientRect();
   pop.style.left=Math.max(8,r.right-270)+'px';pop.style.top=r.bottom+6+'px';
   pop.innerHTML='<h2>Ajouter un montage</h2>'+search('lookup')+'<div id="results"></div>'+button('catalogue',gear+'Gérer la quincaillerie','full');
   const refresh=()=>{
     const list=stock.filter(p=>matches(p,$('lookup').value));
     $('results').innerHTML=groups.map((_,i)=>{
       const models=list.filter(p=>p.type===i);
       if(!models.length)return '';
       return row('chooseType-'+models[0].id,{...models[0],name:tasks[i]},ic('chevronRight',15),'hwRow',models.length>1?models.length+' modèles':escape(models[0].name));
     }).join('')||'<p>Aucun modèle trouvé.</p>';
   };
   $('lookup').oninput=refresh;
   $('lookup').onkeydown=e=>{if(e.key==='Enter')$('results').querySelector('button')?.click()};
   refresh();$('lookup').focus();
 }
 function show(title,body,footer,steps='',cls=''){
   const dialog=$('modal');stop();
   dialog.className='big '+cls;
   dialog.innerHTML=`<div class="modalTop"><h2 class="grow">${title}</h2>${act('dismiss',ic('close'),'iconbtn','Fermer')}</div>${steps}<div class="modalBody">${body}</div><footer>${footer}</footer>`;
   if(!dialog.open)dialog.showModal();
   else dialog.querySelector('.modalTop button').focus({preventScroll:true});
 }
 const cancel=()=>button('dismiss','Annuler');
 const noteText=t=>'<p class="helpNote">'+t+'</p>';
 const sep='<div class="sep"></div>';
 const figure=(p,info)=>`<div class="figure"><div class="artwork">${art(p)}</div><div class="minor">${groups[p.type]}</div><b>${escape(p.name)}</b><small>${caption(p)}</small>${info}</div>`;
 const split=(left,right)=>'<div class="fitSplit">'+left+'<div>'+right+'</div></div>';

 const faces=[[],['Porte gauche','Porte droite'],['Tiroir du haut','Tiroir du bas'],['Tiroir du haut','Tiroir du bas','Porte gauche','Porte droite'],['Tablette du haut','Tablette du bas']];
 const place=r=>r.p.type?faces[r.p.type][r.side]:picker.title(r.side);
 function illustration(r,small=false){
   const {p,side,count,offset}=r;
   const wood='#b78758',accent='var(--accent)';
   const region=(i,shape)=>`<g data-act="surface-${i}" fill="${i===side?accent:wood}" stroke="${i===side?'#ffeada':'#634529'}" stroke-width="1.6">${shape}</g>`;
   let svg='';
   if(!p.type){
     svg='<path d="M45 118l103-69 151 46-102 75Z" fill="#68472d"/>';
     const walls=['M148 18l151 46v81l-151-46Z','M45 87l152 46v81L45 168Z','M45 87l103-69v81L45 168Z','M197 133l102-69v81l-102 69Z'];
     svg+=[0,2,3,1].map(i=>region(i,'<path d="'+walls[i]+'"/>')).join('');
     const [x,y,dx,dy]=[[148,18,151,46],[45,87,152,46],[45,87,103,-69],[197,133,102,-69]][side];
     const gap=offset/(side<2?300:200);
     for(let i=0;i<count;i++){
       const k=gap+i/(count-1)*(1-2*gap);
       svg+=`<g transform="translate(${x+k*dx} ${y+k*dy}) rotate(${Math.atan2(dy,dx)*180/Math.PI})" pointer-events="none"><rect x="-9" y="-8" width="18" height="16" rx="2" fill="${/laiton/i.test(p.finish)?'#fff0c6':'#d5d9df'}" stroke="#634529"/><path d="M-9 0H9" stroke="#85592e" stroke-width="3"/></g>`;
     }
   }else{
     svg='<rect x="54" y="10" width="236" height="212" rx="4" stroke="#c59866" stroke-width="8" fill="#654b33"/>';
     const boxes=p.type===1?[[60,16,108,200],[176,16,108,200]]:p.type===4?[[60,79,224,11],[60,153,224,11]]:[[60,16,224,48],[60,68,224,48],[60,120,108,96],[176,120,108,96]];
     svg+=boxes.map(([x,y,w,h],i)=>i<faces[p.type].length?region(i,`<rect x="${x}" y="${y}" width="${w}" height="${h}" rx="2"/>`):`<rect x="${x}" y="${y}" width="${w}" height="${h}" fill="${wood}"/>`).join('');
     const [x,y,w,h]=boxes[side];
     let marks='';
     if(p.type===1)for(let i=0;i<count;i++)marks+=`<rect x="${side?w-12:0}" y="${offset*.5+i*(h-offset-14)/(count-1)}" width="12" height="14"/>`;
     if(p.type===2)marks=`<path d="M0 ${h-offset*.5}h${w}" stroke="#fff2dc" stroke-width="5"/>`;
     if(p.type===3)marks=`<path d="M${w/2-24} ${offset*.5}h48" stroke="#322d27" stroke-linecap="round" stroke-width="7"/>`;
     if(p.type===4)marks=`<circle cx="6" cy="16" r="5"/><circle cx="218" cy="16" r="5"/>`;
     svg+=`<g transform="translate(${x} ${y})" fill="#fff2dc" stroke="#57442d" pointer-events="none">${marks}</g>`;
   }
   return `<svg class="${small?'mini':'drawing'}" viewBox="0 0 344 232" stroke-linejoin="round">${small?svg.replace(/data-act="[^"]+"/g,''):svg}</svg>`;
 }
 function fit(){
   const {p,side,offset,count,drill}=draft,type=p.type;
   const labels=['Modèle','Pièces','Pose'];
   const steps='<div class="stageLine">'+labels.map((l,i)=>act('phase-'+i,'<span>'+(i<phase?ic('check',13):i+1)+'</span>'+l,'phase '+(i===phase?'current':i<phase?'done':''),'',i>phase?'disabled':'')).join('<i></i>')+'</div>';
   const total=line('Coût du montage',dollars(count*p.price));
   let content;
   if(!phase){
     const products=stock.filter(q=>q.type===type),has=products.some(q=>JSON.stringify(q)===JSON.stringify(p));
     const choices=(has?products:[p,...products]).map((q,i)=>row('model-'+(has?i:i-1),q,dollars(q.price),'pickCard'+(JSON.stringify(q)===JSON.stringify(p)?' on':''),caption(q)+(!has&&!i?' · Projet':''))).join('');
     content=split(figure(p,''),'<h3>Quel modèle voulez-vous utiliser ?</h3><div class="productList">'+choices+'</div>'+noteText(type===2?'Prix par paire de coulisses.':'Prix à l’unité.')+sep+act('manage',gear+'Modifier le catalogue','textlink'));
   }else{
     const image=`<div class="figure" id="diagramHw">${illustration(draft)}<b>${place(draft)}</b><small>${type?'Meuble d’exemple':'Boîte à couvercle · '+picker.dimensions(side)}</small></div>`;
     let right;
     if(phase===1){
       const labels=type?faces[type]:edges;
       right='<h3>'+['Où fixer le couvercle ?','Quelle porte doit pivoter ?','Quel tiroir doit coulisser ?','Où poser la poignée ?','Quelle tablette soutenir ?'][type]+'</h3><div class="chipGrid">'+labels.map((label,i)=>option('surface-'+i,(type?illustration({...draft,side:i},true):picker.mini(i))+label,i===side,'pickCard')).join('')+'</div>'+noteText(['Sélectionnez la paroi fixe. Le bord opposé du couvercle se soulève.','Les charnières se fixent au montant '+(side?'droit.':'gauche.'),'Une coulisse de chaque côté du tiroir.','La poignée sera centrée sur la façade.','Deux taquets par côté, sous la tablette.'][type]);
     }else{
       const slider=(id,text,min,max,value,suffix='')=>`<div class="fieldRow"><label for="${id}">${text}</label><input type="range" id="${id}" min="${min}" max="${max}" value="${value}"><output>${value}${suffix}</output></div>`;
       right='<h3>'+escape(p.name)+'</h3><small>'+caption(p)+'</small>'+sep+
        (type<2?slider('count','Quantité',2,4,count):line('Quantité',['','','1 paire','1 poignée','4 taquets'][type]))+
        (type===4?'':slider('offset',['Des extrémités','Des extrémités','Depuis le bas','Depuis le haut'][type],type<2?22:10,type===0?Math.floor(((side<2?300:200)-(count-1)*40)/2):type===1?100:80,offset,' mm'))+
        `<label class="checks"><input type="checkbox" id="pilot" ${drill?'checked':''}>Créer les perçages liés</label>`+sep+line('Emplacement',place(draft))+total+noteText(type?'Cette pose sur le meuble d’exemple sera ajoutée à la liste.':'Le panneau, les charnières et les perçages restent modifiables dans Configuration.');
     }
     content=split(image,right);
   }
   const back=phase?button('previous',ic('back')+'Retour','back'):editing>=0?button(type?'unfit':'remove',trash+'Retirer','back danger'):'';
   show(tasks[type],content,back+button('forward',phase===2?(editing>=0?'Appliquer':'Ajouter'):'Continuer '+ic('arrow',15),'primary')+cancel(),steps);
   for(const id of ['offset','count'])if($(id))$(id).oninput=e=>{
     draft[id]=+e.target.value;
     e.target.nextElementSibling.textContent=draft[id]+(id==='offset'?' mm':'');
     if(id==='count'){
       if(!type){
         $('offset').max=Math.floor(((side<2?300:200)-(draft.count-1)*40)/2);
         draft.offset=+$('offset').value;$('offset').nextElementSibling.textContent=draft.offset+' mm';
       }
       document.querySelector('#modal .stat:last-of-type b').textContent=dollars(p.price*draft.count);
     }
     $('diagramHw').querySelector('svg').outerHTML=illustration(draft);
   };
   if($('pilot'))$('pilot').onchange=e=>draft.drill=e.target.checked;
 }
 function begin(p,index=-1){
   editing=p.type===0&&!s.empty?0:index;
   draft=editing>=0?clone(project()[editing]):{count:[2,2,1,1,4][p.type],offset:40,drill:true,side:0};
   draft.p=clone(p);phase=0;fit();
 }
 function apply(){
   mark();
   if(!draft.p.type){
     Object.assign(s,{edge:draft.side,product:draft.p,finish:/laiton/i.test(draft.p.finish)?0:1,n:draft.count,gap:draft.offset,drill:draft.drill});
     step(1);
   }else{
     s.extra??=[];
     if(editing>=0)s.extra[editing-Number(!s.empty)]=draft;else s.extra.push(draft);
   }
   $('modal').close();update(true);
 }

 function save(next){
   stock=next;
   try{localStorage.setItem(storage,JSON.stringify(stock))}catch{}
   category=-1;query='';catalogue();
 }
 function rows(){
   const items=stock.filter(p=>(category<0||p.type===category)&&matches(p,query));
   $('stock').innerHTML=items.map(p=>`<div class="hwTable">${row('product-'+p.id,p,'','hwRow',escape(p.finish))}<span class="measure">${measure(p)}</span><span class="money">${dollars(p.price)}</span><span class="actions">${act('product-'+p.id,ic('draw',16),'iconbtn','Modifier')+act('delete-'+p.id,trash,'iconbtn danger','Supprimer')}</span></div>`).join('')||'<div class="empty">Aucun modèle. Modifiez votre recherche ou ajoutez une référence.</div>';
 }
 function catalogue(){
   const nav=`<div class="prefs"><div class="minor">Espace de travail</div><div class="pref">Général</div><div class="pref">Apparence</div><div class="minor">Commandes</div><div class="pref">Raccourcis clavier</div><div class="minor">Matériaux et estimations</div><div class="pref">Matériaux</div><div class="pref on">${ic('screw')}Quincaillerie</div><div class="pref">Coûts</div></div>`;
   const filters=['Tout',...groups].map((g,i)=>option('filter-'+i,g,category===i-1)).join('');
   const body=`<div class="prefsBody"><h3>Quincaillerie</h3><small>Les modifications s’appliquent aux prochaines poses. Les montages existants gardent leur prix.</small>${sep}<div class="between">${search('filterStock',query)}${button('newItem',ic('plus')+'Ajouter','primary')}</div><div class="filters">${filters}</div><div class="hwTable head"><span>Modèle et finition</span><span class="measure">Dimension</span><span class="money">Prix</span><span></span></div><div id="stock"></div></div>`;
   show('Paramètres',nav+body,button('resetStock',ic('rotate',15)+'Valeurs par défaut','back')+button('dismiss',source?'Retour à la pose':'Fermer'),'', 'settings');
   $('filterStock').oninput=e=>{query=e.target.value;rows()};rows();
 }
 function edit(){
   const p=entry;
   const types=groups.map((g,i)=>option('kind-'+i,g,p.type===i)).join('');
   const input=(key,label,number=false,unit='')=>`<label class="${number?'':'span'}">${label}<div class="input"><input required id="hw_${key}" value="${escape(p[key])}" ${number?'type="number" step="0.01" min="'+(key==='price'?0:.01)+'" max="99999"':'maxlength="48" pattern=".*\\S.*"'}>${unit}</div></label>`;
   const fields=`<form id="editForm" class="formGrid">${input('name','Nom du modèle')+input('finish','Finition')+input('size',sizes[p.type],true,units[p.type])+input('price',p.type===2?'Prix par paire':'Prix unitaire',true,'$')}</form>`;
   show(p.id<0?'Ajouter un modèle':'Modifier le modèle','<div class="minor">Famille</div><div class="filters">'+types+'</div>'+split('<div id="preview">'+figure(p,'')+'</div>',fields+noteText('Enregistré dans le catalogue de ce navigateur.')),act('saveItem','Enregistrer','btn primary','','type="submit" form="editForm"')+button('catalogBack','Annuler'));
   $('editForm').oninput=e=>{
     const target=e.target;
     p[target.id.slice(3)]=target.type==='number'?Number(target.value):target.value;
     $('preview').innerHTML=figure(p,'');
   };
   $('editForm').onsubmit=e=>{
     e.preventDefault();
     save(p.id<0?[{...p,id:Date.now()},...stock]:stock.map(q=>q.id===p.id?p:q));
   };
 }
 function confirmChange(title,info,id,label){
   show(title,info+noteText('Les montages en place restent inchangés.'),button(id,label,'primary')+button('catalogBack','Annuler'));
 }
 function dismiss(){
   if(source){source=false;fit()}else $('modal').close();
 }
 function action(id){
   const [key,num]=id.split('-'),n=Number(num);
   const product=()=>stock.find(p=>p.id===n);
   switch(key){
     case 'remove':
       show('Retirer les charnières ?',noteText('Le couvercle perdra son mouvement et ses perçages liés. Les autres montages seront conservés.'),button('detachLid','Retirer','primary')+cancel());break;
     case 'detachLid':
       mark();s.empty=true;s.saved=false;s.angle=0;s.step=0;s.visited=0;
       $('modal').close();update(true);break;
     case 'sidebars':s.hideSidebars=document.body.classList.toggle('wideView');persist();break;
     case 'limitTo':mark();s.limit=n;update();break;
     case 'addHardware':break;
     case 'dismiss':dismiss();break;
     case 'manage':case 'catalogue':case 'bill':
       $('partsPopup').hidePopover();source=key==='manage';query='';category=-1;catalogue();break;
     case 'filter':category=n-1;catalogue();break;
     case 'catalogBack':catalogue();break;
     case 'newItem':entry={...defaults[0],id:-1,name:''};edit();$('hw_name').focus();break;
     case 'product':entry=clone(product());edit();break;
     case 'kind':
       if(n!==entry.type){entry.type=n;entry.size=defaults.find(p=>p.type===n).size;edit()}break;
     case 'saveItem':break;
     case 'delete':
       confirmChange('Supprimer ce modèle ?',row('product-'+n,product(),dollars(product().price),'pickCard'),'erase-'+n,'Supprimer');break;
     case 'erase':save(stock.filter(p=>p.id!==n));break;
     case 'resetStock':
       confirmChange('Rétablir les modèles par défaut ?','<div class="notice">Les huit références d’origine remplaceront votre catalogue, y compris vos ajouts.</div>','restoreStock','Rétablir');break;
     case 'restoreStock':save(clone(defaults));break;
     case 'chooseType':$('partsPopup').hidePopover();begin(product());break;
     case 'change':begin(project()[n].p,n);break;
     case 'phase':phase=n;fit();break;
     case 'previous':phase--;fit();break;
     case 'forward':if(phase===2)apply();else{phase++;fit()}break;
     case 'model':if(num===undefined)return false;
       if(n<0)break;
       draft.p=clone(stock.filter(p=>p.type===draft.p.type)[n]);fit();break;
     case 'surface':draft.side=n;
       if(!draft.p.type)draft.offset=Math.min(draft.offset,Math.floor(((n<2?300:200)-(draft.count-1)*40)/2));
       fit();break;
     case 'unfit':show('Retirer ce montage ?',escape(draft.p.name)+' · '+place(draft),button('detach','Retirer','primary')+button('phase-0','Annuler'));break;
     case 'detach':mark();s.extra.splice(editing-Number(!s.empty),1);$('modal').close();update();break;
     default:return false;
   }
   return true;
 }
 function init(){
   document.querySelector('.hdr-actions').insertAdjacentHTML('afterbegin',act('catalogue',gear,'iconbtn','Paramètres · Quincaillerie'));
   document.body.insertAdjacentHTML('beforeend','<div id="partsPopup" popover="auto"></div>');
   $('partsPopup').ontoggle=e=>{
     const open=e.newState==='open';
     document.querySelector('.addButton')?.classList.toggle('on',open);
     if(open)popup();
   };
   $('modal').addEventListener('cancel',e=>{
     if(source){e.preventDefault();dismiss()}
   });
   $('modal').addEventListener('close',()=>{$('modal').className='';source=false});
   queueMicrotask(()=>{
     if(location.hash==='#pose')begin(defaults[0]);
     if(location.hash==='#catalogue')catalogue();
   });
 }
 return {init,action,decorate,escape};
})();
