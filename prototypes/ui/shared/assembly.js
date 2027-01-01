// Interactive design study. All dimensions, drilling patterns and prices are samples.
(() => {
  const $=id=>document.getElementById(id);
  const key='benchup-proto-assembly-v1';
  const names={door:'Left door',d0:'Top drawer',d1:'Middle drawer',d2:'Bottom drawer',shelf:'Adjustable shelf'};
  const groups={hinge:'Hinges',slide:'Slides',pull:'Pulls',pin:'Shelf pins'};
  const catalog={
    hinge:[['Concealed hinge','110° · Soft close',6.50,110],['Compact hinge','95° · Soft close',5.25,95]],
    slide:[['Full extension','350 mm · Side mount',24,350],['Partial extension','260 mm · Side mount',16,260]],
    pull:[['Brushed brass','32 mm projection',8,32],['Matte black','24 mm projection',6,24]],
    pin:[['Nickel shelf pin','5 mm · Round',.5,5],['Brass shelf pin','6 mm · Round',.85,6]]
  };
  const defaults=()=>({
    part:'door',kind:'hinge',mode:'hardware',angle:92,travel:210,path:true,orbit:false,
    cam:{yaw:34,pitch:22,zoom:1},face:0,
    hinge:{count:2,top:95,bottom:95,variant:0,limit:110,drill:true},
    slides:Array.from({length:3},()=>({variant:0,limit:350,drill:true,offset:35})),
    pulls:Object.fromEntries(['door','d0','d1','d2'].map(k=>[k,{variant:0,finish:0,reach:32,span:128,drill:true}])),
    shelf:{height:432,variant:0,drill:true},fold:{assemblies:true,hardware:true}
  });
  // Restore only the known model fields and typed values used in the diagrams.
  function restore(target,saved){
    if(!saved||typeof saved!=='object')return;
    for(const [name,fallback] of Object.entries(target)){
      const value=saved[name];
      if(typeof fallback==='object')restore(fallback,value);
      else if(typeof fallback==='number'&&Number.isFinite(value)){
        if(name==='variant'&&value!==0&&value!==1)continue;
        if(name==='count'&&![2,3,4].includes(value))continue;
        target[name]=Number(value);
      }else if(typeof fallback==='boolean'&&typeof value==='boolean')target[name]=value;
    }
  }
  const undo=[],redo=[],search=$('search');
  let s=defaults(),frame,toastTimer;
  try {
    const saved=JSON.parse(localStorage.getItem(key));
    if(saved){
      restore(s,saved);
      s.part=Object.keys(names).find(id=>id===saved.part)||'door';
      const kinds=s.part==='shelf'?['pin']:[s.part==='door'?'hinge':'slide','pull'];
      s.kind=kinds.find(id=>id===saved.kind)||kinds[0];
      s.mode=['hardware','drilling','motion'].find(id=>id===saved.mode)||'hardware';
      search.value=localStorage.getItem(key+'-search')??saved.filter??'';
    }
  } catch {}
  const link=['hardware','drilling','motion','drawer'].find(id=>location.hash==='#'+id);
  if(link&&performance.getEntriesByType('navigation')[0]?.type!=='reload'){
    s=defaults();search.value='';
    if(link==='drawer')Object.assign(s,{kind:'slide',part:'d0',mode:'motion',angle:0,travel:298});
    else s.mode=link;
    if(link==='motion')s.angle=110;
  }
  const view=cabinetView($('scene'));
  const money=n=>'$'+n.toFixed(2);
  const isDoor=()=>s.part==='door',isShelf=()=>s.part==='shelf';
  const slide=()=>s.slides[Number(s.part[1])];
  const item=()=>({hinge:s.hinge,pin:s.shelf,slide:slide(),pull:s.pulls[s.part]})[s.kind];
  const product=()=>catalog[s.kind][item().variant];
  const stop=()=>isDoor()?s.hinge.limit:isShelf()?0:slide().limit;
  const position=()=>isDoor()?s.angle:s.travel;
  const unit=()=>isDoor()?'°':' mm';
  const camera=()=>defaults().cam;
  // Left wall at x = −100, pivot at +2. Test the outer corner of the pull
  // and the free edge of the door against that plane through the swing.
  function gap(a){
    const t=a*Math.PI/180;
    return Math.min(102+454*Math.cos(t)-s.pulls.door.reach*Math.sin(t),102+496*Math.cos(t));
  }
  function contact(){
    let low=90,high=110;
    for(let i=0;i<20;i++){
      const mid=(low+high)/2;
      if(gap(mid)>0)low=mid;else high=mid;
    }
    return high;
  }
  const clash=()=>s.hinge.limit>contact();
  const maxTravel=()=>isDoor()?Math.min(contact(),stop()):stop();
  function save(){
    try{
      localStorage.setItem(key,JSON.stringify(s));
      localStorage.setItem(key+'-search',search.value);
    }catch{}
  }
  function checkpoint(){
    undo.push(structuredClone(s));if(undo.length>40)undo.shift();redo.length=0;
  }
  function notice(text){
    clearTimeout(toastTimer);$('toast').textContent=text;$('toast').classList.add('show');
    toastTimer=setTimeout(()=>$('toast').classList.remove('show'),2400);
  }
  function pause(){
    cancelAnimationFrame(frame);frame=null;
    if($('play'))$('play').innerHTML=glyph('play',17);
  }
  function move(value){
    const n=Math.max(0,Math.min(maxTravel(),value));
    if(isDoor())s.angle=n;else s.travel=n;
  }
  function choose(part,kind,mode='hardware'){
    pause();
    const changed=part!==s.part;
    s.part=part;
    s.kind=kind||(isDoor()?'hinge':isShelf()?'pin':'slide');
    s.mode=mode;s.face=0;s.orbit=false;
    if(changed||mode==='hardware'){
      s.angle=isDoor()?Math.min(92,maxTravel()):isShelf()?94:0;
      s.travel=isDoor()||isShelf()?0:Math.min(215,stop());
    }
    $('right').scrollTop=0;
    document.querySelector('.left').classList.remove('show');
  }
  function switchMode(mode){
    pause();s.mode=mode;s.orbit=false;s.face=0;
    if(mode==='motion'&&s.kind==='pull')s.kind=isDoor()?'hinge':'slide';
    $('right').scrollTop=0;
  }
  const paths={
    hinge:'M4 5l7-2v18l-7-2zM13 4l7 2v12l-7 2M7.5 8v.2m0 7.6v.2M16.5 9v.2m0 5.6v.2',
    slide:'M2 6h18v5H2zM5 13h17v5H5zM5 8.5h.2M17 8.5h.2M8 15.5h.2M19 15.5h.2',
    pull:'M5 16v-4M19 16v-4M2 8h20v4H2zM3 17h4M17 17h4',
    pin:'M6 3v18M6 9H3v5h3M6 7h4v9H6M10 9h9a2.5 2.5 0 0 1 0 5h-9',
    door:'M4 3h16v18H4zM5 3l12 2v14L5 21M14 11v2',
    drawer:'M3 8l4-4h10l4 4v11H3zM3 9h18M10 13h4',
    motion:'M3 19h18M3 19V4M4 4a15 15 0 0 1 15 12m-4-3 4 3 2-5M3 19l11-10',
    play:'M7 4l12 8-12 8z',pause:'M8 5v14M16 5v14',
    fit:'M4 9V4h5M15 4h5v5M20 15v5h-5M9 20H4v-5M9 9h6v6H9z'
  };
  const glyph=(name,n=18)=>paths[name]?`<svg class="ic" width="${n}" height="${n}" viewBox="0 0 24 24" stroke="currentColor" stroke-width="1.6" stroke-linejoin="round" stroke-linecap="round" fill="none"><path d="${paths[name]}"/></svg>`:icon(name,n);
  const badge=warn=>`<span class="badge ${warn?'warn':'ok'}">${warn?'!':glyph('check',13)}</span>`;
  // Resolve clicks only to commands generated by the prototype.
  const commands=new Map();
  function command(action){
    if(!commands.has(action))commands.set(action,action.split(':'));
    return action;
  }
  ['menu','undo','redo','search','reset','add'].forEach(command);
  const button=(action,text,style='btn',on=false,title='')=>`<button class="${style}${on?' on':''}" data-action="${command(action)}" ${title?'title="'+title+'"':''}>${text}</button>`;
  const note=(warn,title,body='')=>`<div class="note">${badge(warn)}<div><b>${title}</b>${body}</div></div>`;
  const card=(title,body,extra='')=>`<section class="card"><h3>${title}<span>${extra}</span></h3>${body}</section>`;
  // Keep the original typed choices. Never use DOM option text as markup.
  const choicesByField=new Map();
  function field(name,options,value,label){
    choicesByField.set(name,options.map(([key])=>key));
    return `<div class="field"><label for="${name}">${label}</label><select class="select" id="${name}" data-prop="${name}">${options.map(([k,text])=>`<option value="${k}" ${String(value)===String(k)?'selected':''}>${text}</option>`).join('')}</select></div>`;
  }
  const choice=el=>choicesByField.get(el.id)?.[el.selectedIndex];
  const minInset=55,maxInset=180;
  const dim=(name,label)=>`<label class="dim"><small>${label}</small><div><input type="number" min="${minInset}" max="${maxInset}" step="1" data-prop="${name}" value="${item()[name]}"><span>mm</span></div></label>`;
  const stat=(label,value)=>`<div class="stat"><span>${label}</span><b>${value}</b></div>`;
  const pair=body=>`<div class="dims two">${body}</div>`;
  function art(kind,variant){
    const metal=variant?'#72787b':'#aab3bb';
    const brass=variant?'#464546':'#cca35a';
    const parts={
      hinge:`<path fill="#abb1b5" d="M4 22 26 10l15 7v5L18 35 4 28z"/><path fill="#e4e6e5" d="M4 22 26 10l15 7-23 12z"/><ellipse cx="18" cy="21" rx="9" ry="5" fill="#868c92"/><path fill="${metal}" d="M44 12 58 5l9 6v23l-15 8-8-6z"/><path fill="#eff1ef" d="M44 12l14-7 9 6-15 7z"/><path d="M52 18v24M56 20l7-4M56 36l7-4"/><path fill="${metal}" d="M14 19l8-4 20 10 7-4 8 5v5l-11 6-24-10-8-1z"/><path fill="#f4f5f4" d="M14 19l9-6 19 10 7-4 8 5-11 6z"/><path d="M46 30v7M30 22l6-3M24 19l6-3"/>`,
      slide:`<path fill="#b5bcc3" d="M4 22 56 5l10 4v11L14 38 4 33z"/><path fill="#eff0ee" d="M4 22 56 5l10 4-52 18z"/><path d="M14 27v11M18 30l44-16M18 34l44-16"/><path fill="${metal}" d="M6 31 44 18l8 3v6L14 41 6 37z"/><path fill="#f7f7f7" d="M6 31 44 18l8 3-38 14z"/>`,
      pull:`<path fill="${brass}" d="M13 24v14l6 2 4-2V23M50 12v14l6 2 4-2V11"/><path fill="${brass}" d="M4 25 58 5l9 4v7L13 36l-9-4z"/><path fill="${variant?'#868583':'#f6d791'}" d="M4 25 58 5l9 4-54 20z"/><path d="M13 29v7"/>`,
      pin:[0,1].map(i=>`<g transform="translate(${i*24+3} ${12-i*9})"><path fill="${variant?'#cca35a':metal}" d="M5 17 29 4q9-1 6 9L11 27Q1 27 5 17Z"/><ellipse cx="9" cy="22" rx="5" ry="6" fill="#e6e3dc"/><ellipse cx="17" cy="18" rx="7" ry="9" fill="none"/></g>`).join('')
    };
    return `<svg width="100%" viewBox="0 0 72 46" fill="none" stroke="#474440" stroke-width="1.1" stroke-linejoin="round">${parts[kind]}</svg>`;
  }
  function bill(){
    const rows=[];
    function add(k,obj,n,id){
      const [name,desc,cost]=catalog[k][obj.variant];
      const spec=k==='pull'?obj.span+' mm pull':desc.split(' · ')[0];
      const existing=rows.find(r=>r.name===name&&r.spec===spec);
      if(existing)existing.qty+=n;
      else rows.push({name,spec,cost,qty:n,id,k});
    }
    add('hinge',s.hinge,s.hinge.count,'door');
    s.slides.forEach((obj,i)=>add('slide',obj,1,'d'+i));
    for(const [id,obj] of Object.entries(s.pulls))add('pull',obj,1,id);
    add('pin',s.shelf,4,'shelf');
    if(s.hinge.limit===90&&catalog.hinge[s.hinge.variant][3]>90)
      rows.push({name:'Opening restrictor',spec:'90° clip',qty:s.hinge.count,cost:1.25,id:'door',k:'hinge'});
    return rows;
  }
  const total=rows=>money(rows.reduce((sum,r)=>sum+r.qty*r.cost,0));
  function list(){
    const query=search.value.toLowerCase().trim();
    const group=(title,rows)=>rows?`<div class="group-h">${title}</div>${rows}`:'';
    const row=(act,ic,name,sub,end,sel)=>button(act,glyph(ic,21)+`<span class="nm">${name}<small>${sub}</small></span>`+end,'row'+(sel?' sel':''));
    let html='';
    for(const [title,ids] of [['Hinged',['door']],['Sliding',['d0','d1','d2']],['Fixed',['shelf']]]){
      html+=group(title,ids.map(id=>{
        const ic=id==='door'?'door':id==='shelf'?'board':'drawer';
        const sub=id==='door'?s.hinge.count+' hinges · '+s.hinge.limit+'°':id==='shelf'?'4 pins · '+s.shelf.height+' mm':'Slides · '+s.slides[+id[1]].limit+' mm';
        const text=names[id]+' '+sub+(s.pulls[id]?' pull '+catalog.pull[s.pulls[id].variant][0]:'');
        return text.toLowerCase().includes(query)?row('part:'+id,ic,names[id],sub,badge(id==='door'&&clash()),s.part===id):'';
      }).join(''));
    }
    $('parts').innerHTML=html||'<div class="empty">No matching assemblies</div>';
    const rows=bill();
    $('qty').textContent=rows.reduce((a,r)=>a+r.qty,0);
    $('items').innerHTML=rows.map(r=>row('edit:'+r.id+':'+r.k,r.k,r.name,r.spec,'<span class="tag">× '+r.qty+'</span>',false)).join('');
    $('summary').innerHTML=stat('Hardware cost',total(rows))+button('bill',glyph('list',16)+'Hardware list','btn full');
    $('status').textContent='Saved locally · 5 assemblies';
    for(const [k,n] of [['undo',undo.length],['redo',redo.length]])document.querySelector('[data-action="'+k+'"]').disabled=!n;
  }
  function editor(){
    const obj=item(),k=s.kind,door=isDoor(),pin=isShelf(),motion=s.mode==='motion';
    const fixed=door?'Left panel':pin?'Left panel + divider':'Divider + right panel';
    const options=Object.entries(names).filter(([id])=>k==='pull'?id!=='shelf':k==='slide'?id.startsWith('d')&&id!=='door':id===s.part);
    let out=`<section class="card"><div class="headrow"><h2>${names[s.part]}</h2><span class="tag">${pin?'Fixed':door?'Swing':'Slide'}</span></div><div class="sub">${glyph('lock',14)}${fixed}</div></section>`;
    if(s.mode==='hardware'){
      const tiles=Object.entries(groups).map(([id,label])=>button('kind:'+id,glyph(id,24)+label,'tile',id===k)).join('');
      const [name,desc,price]=product();
      out+=card('Hardware',`<div class="tiles">${tiles}</div>`+
        button('catalog',art(k,obj.variant)+`<span><b>${name}</b><small>${desc}</small></span>`+glyph('chevronRight',16),'product'),money(price)+(k==='slide'?' / pair':' each'));
      let placement=options.length>1?field('target',options,s.part,'Mount on'):'';
      if(k==='hinge'){
        placement+=pair(dim('top','From top')+dim('bottom','From bottom'))+
          field('count',[[2,'2 hinges'],[3,'3 hinges'],[4,'4 hinges']],obj.count,'Quantity');
      }else if(k==='slide'){
        placement+=field('offset',[[25,'25 mm'],[35,'35 mm'],[50,'50 mm']],obj.offset,'Front offset');
      }else if(k==='pull'){
        placement+=field('span',[96,128,160,192].map(n=>[n,n+' mm']),obj.span,'Hole spacing');
      }else{
        placement+=field('height',[336,368,400,432,464,496,528].map(n=>[n,n+' mm']),obj.height,'Shelf height');
      }
      out+=card('Placement',placement+mountingDiagram(),k==='hinge'?'Left edge':k==='slide'?'Both sides':k==='pull'?(door?'Vertical':'Horizontal'):'Four corners');
      out+=card('Fit check',note(false,k==='hinge'?'Cups fit the 18 mm door':k==='slide'?'Both slides fit the cabinet':k==='pin'?'Pins align on both panels':'Mounting holes fit the front')+
        (door&&clash()?note(true,'Pull hits the side wall at '+Math.round(contact())+'°',button('mode:motion','Inspect motion')):'')+
        '<div class="stack">'+button('mode:drilling','Review drilling'+glyph('chevronRight',16),'btn primary')+'</div>');
    }else if(s.mode==='drilling'){
      const ops=holes(),count=ops.reduce((a,o)=>a+o.n,0);
      out+=card('Drilling pattern',`<div class="flex">${glyph(k,22)}<div><b>${product()[0]}</b><small>${product()[1]}</small></div></div>
        <label class="check"><input type="checkbox" data-prop="drill" ${obj.drill?'checked':''}>Include holes in Shaping</label>`,obj.drill?count+' holes':'Preview only');
      out+=card('Operations',`<table><thead><tr><th>Feature</th><th>Qty</th><th>Ø</th><th>Depth</th></tr></thead><tbody>${ops.map(o=>`<tr><td>${o.label}</td><td>${o.n}</td><td>${o.d}</td><td>${o.depth}</td></tr>`).join('')}</tbody></table>
        ${note(false,k==='hinge'?'5 mm of wood behind each cup':k==='pull'?'Through holes for pull screws':'Pilot holes stay inside the board')}
        <small>Illustrative pattern. Check the fitting template before drilling.</small>`,'mm');
      out+=card('Next step','<div class="stack">'+button('mode:hardware','Back')+button(pin?'bill':'mode:motion',pin?'Hardware list':'Test motion'+glyph('play',15),'btn primary')+'</div>');
    }else{
      const range=catalog[k][obj.variant][3];
      const choices=door?[[range,'Full swing · '+range+'°'],[90,'90° restrictor']]:[[range,'Full travel · '+range+' mm'],[200,'Stop at 200 mm']];
      out+=card(door?'Door swing':'Drawer travel',
        field('limit',choices,stop(),door?'Opening':'Extension')+
        `<div id="playbar">${button('play',glyph('play',17),'btn',false,'Play or pause motion').replace('<button','<button id="play"')}<input type="range" min="0" max="${stop()}" step="0.1" id="position" aria-label="Opening position"><output id="value"></output></div>
        <div class="segs">${button('close','Closed','')}${button('half','Halfway','')}${button('open','Open','')}</div>
        <label class="check"><input data-prop="path" type="checkbox" ${s.path?'checked':''}>Show motion path</label>`);
      const warn=door&&clash();
      out+=card('Clearance',`<div id="plan"></div>`+(warn?
        note(true,'Pull hits the side wall at '+Math.round(contact())+'°','Playback stops at first contact. A 90° restrictor leaves '+Math.round(gap(90))+' mm of clearance.<br>'+button('limit','Fit 90° restrictors')):
        note(false,door?Math.round(gap(stop()))+' mm clear at '+stop()+'°':'Drawer clears the cabinet',door?'The pull stays clear throughout the swing.':'Both slides stay within their travel range.')));
      out+='<section class="card">'+stat('Hardware cost',total(bill()))+'<div class="stack">'+button('mode:hardware','Edit fitting')+button('bill','Hardware list','btn primary')+'</div></section>';
    }
    $('right').innerHTML=out;
  }
  function mountingDiagram(){
    if(s.kind!=='hinge')return '';
    const {top,bottom,count}=s.hinge;
    const x=20+top*240/556,end=260-bottom*240/556;
    return `<svg viewBox="0 0 280 79" style="display:block;margin-top:12px" class="diagram">
      <rect x="20" y="35" width="240" height="30" rx="1" stroke="#96683e" fill="#dfb783"/>
      <path d="M20 35V20H${x}V48M260 35V20H${end}V48" stroke="var(--muted)" fill="none"/>
      <g font-size="10" text-anchor="middle" fill="var(--ink)"><text x="${(x+20)/2}" y="15">${top}</text><text x="${(end+260)/2}" y="15">${bottom}</text><text x="140" y="24" fill="var(--muted)">556 mm</text></g>
      ${Array.from({length:count},(_,i)=>`<circle cx="${x+i*(end-x)/(count-1)}" cy="48" r="7.5" fill="var(--paper)" stroke="var(--accent)" stroke-width="1.6"/>`).join('')}</svg>`;
  }
  function holes(){
    const obj=item(),n=s.hinge.count;
    const op=(label,n,d,depth)=>({label,n,d,depth});
    switch(s.kind){
      case 'hinge':return [op('Cup',n,35,13),op('Cup screws',2*n,3,10),op('Plate screws',2*n,5,12)];
      case 'slide':return [op('Drawer',6,3,10),op('Cabinet',6,3,12)];
      case 'pin':return [op('Shelf pin',4,product()[3],10)];
      case 'pull':return [op('Pull',2,5,'Thru')];
    }
  }
  function faces(){
    switch(s.kind){
      case 'hinge':return ['Door inside','Left panel'];
      case 'slide':return ['Drawer side','Cabinet side'];
      case 'pin':return ['Left panel','Divider'];
      case 'pull':return [isDoor()?'Door front':'Drawer front'];
    }
  }
  function drawPattern(){
    const k=s.kind,f=s.face,obj=item(),pin=k==='pin',door=k==='hinge'&&!f||k==='pull'&&isDoor();
    const w=door||k==='pull'?496:k==='slide'&&!f?353:394;
    const h=door?556:k==='pull'?184:k==='slide'&&!f?131:562;
    let body='';
    const text=(x,y,v,c='var(--ink)',size=14)=>`<text x="${x}" y="${y}" font-size="${size}" fill="${c}" text-anchor="middle" font-weight="500">${v}</text>`;
    const stroke=(x,y,X,Y,c='var(--muted)',d='')=>`<path d="M${x} ${y}L${X} ${Y}" stroke="${c}" stroke-width="1" ${d}/>`;
    function bore(x,y,d){
      body+=`<circle cx="${x}" cy="${y}" r="${Math.max(3,d/2)}" fill="#fff9ef" stroke="var(--accent)" stroke-width="1.8"/>`;
      const r=d/2+5;
      body+=stroke(x-r,y,x+r,y)+stroke(x,y-r,x,y+r);
    }
    function ydim(x,y,Y){
      body+=stroke(x,y,-35,y)+stroke(x,Y,-35,Y)+stroke(-29,y,-29,Y)+text(-54,(y+Y)/2+5,Math.round(Y-y));
    }
    function xdim(x,X,y){
      body+=stroke(x,y,x,-30)+stroke(X,y,X,-30)+stroke(x,-25,X,-25)+text((x+X)/2,-36,X-x);
    }
    if(k==='hinge'){
      const x=f?37:22;
      for(let i=0;i<obj.count;i++){
        const y=obj.top+i*(556-obj.top-obj.bottom)/(obj.count-1)+(f?3:0);
        if(!f)bore(x,y,35);
        for(const sign of [-1,1])bore(f?x:x+10,y+sign*(f?16:22.5),f?5:3);
        if(!i){
          ydim(x,0,y);xdim(0,x,y);
          body+=stroke(x+10,y,108,y-36)+text(170,y-32,f?'Ø5 × 12':'Ø35 × 13');
        }
        if(i===obj.count-1)ydim(x,y,h);
      }
    }else if(k==='pull'){
      const x=isDoor()?48:w/2,y=h/2;
      for(const sign of [-1,1])bore(x+(door?0:sign*obj.span/2),y+(door?sign*obj.span/2:0),5);
      if(door){ydim(x,y-obj.span/2,y+obj.span/2);xdim(0,x,y-obj.span/2);}
      else xdim(x-obj.span/2,x+obj.span/2,y);
    }else if(pin){
      const y=728-obj.height+4;
      bore(36,y,product()[3]);bore(349,y,product()[3]);xdim(36,349,y);ydim(36,y,h);
    }else{
      const y=f?728-(541-Number(s.part[1])*186+70):73;
      for(const x of [obj.offset,175,315])bore(x,y,3);
      xdim(0,obj.offset,y);ydim(obj.offset,y,h);
    }
    const tick='stroke-dasharray="5 4"';
    const grain=Array.from({length:48},(_,i)=>`<path d="M${i*w/48} 0q-4 ${h/2} 1 ${h}" stroke="#96683e" opacity=".10" fill="none"/>`).join('');
    const svg=$('drawing'),short=svg.clientHeight<480;
    svg.setAttribute('viewBox',[-85,-68,w+170,h+142].join(' '));
    svg.style.padding=short?'40px 10px 60px':'65px 20px 124px';
    svg.innerHTML=`<rect width="${w}" height="${h}" fill="#eac695" stroke="#865733" rx="1"/>${grain}
      ${stroke(w/2,0,w/2,h,'#997854',tick)}${body}
      ${text(w/2,h+32,faces()[f]+' · '+w+' × '+h+' mm','var(--ink)',16)}
      ${text(w/2,h+56,k==='slide'?'Mirrored on the opposite side':pin?'Front edge at left':door&&k==='hinge'?'Hinge edge at left':'Dimensions in mm','var(--muted)',13)}`;
  }
  function plan(){
    const n=position();
    const t=n*Math.PI/180,x=68+155*Math.cos(t),y=40+155*Math.sin(t);
    const warn=isDoor()&&n>=contact()-.02;
    const px=68+142*Math.cos(t)-s.pulls.door.reach*.312*Math.sin(t);
    const py=40+142*Math.sin(t)+s.pulls.door.reach*.312*Math.cos(t);
    const path=isDoor()?`<rect x="24" y="11" width="12" height="190" fill="var(--line-strong)"/>
      <rect x="68" y="11" width="203" height="24" fill="#c69a68"/>
      <path d="M223 40A155 155 0 0 1 ${x} ${y}L68 40Z" fill="var(--accent)" fill-opacity=".08" stroke="var(--accent)" stroke-dasharray="4 4"/>
      <g transform="translate(68,40) rotate(${n})"><path d="M0 0H155" stroke="#c39256" stroke-width="7"/><path d="M142 0v${s.pulls.door.reach*.312}" stroke="#74614a" stroke-width="5"/></g>
      <circle cx="68" cy="40" r="4" fill="var(--accent)"/>
      <path d="M36 ${py}H${px}" stroke="var(--muted)" stroke-dasharray="3 2"/>
      <circle cx="${px}" cy="${py}" r="4" fill="${warn?'var(--accent)':'var(--ink)'}"/>
      <text x="215" y="171" font-size="18" text-anchor="middle" fill="var(--ink)">${Math.max(0,Math.round(gap(n)))} mm</text>
      <text x="215" y="188" font-size="12" text-anchor="middle" fill="var(--muted)">Pull clearance</text>`:
      `<path d="M34 104V14h212v90" stroke="#c39862" stroke-width="8" fill="none"/>
       <g transform="translate(0,${n*.25})"><rect x="45" y="18" width="190" height="88" stroke="#b18a5c" stroke-width="5" fill="#e2c49a" fill-opacity=".5"/><path d="M34 108H246" stroke="#966435" stroke-width="7"/></g>`;
    $('plan').innerHTML=`<svg viewBox="0 0 280 210" style="height:clamp(120px,20vh,195px)" class="diagram">${path}</svg>`;
    $('position').value=n;$('value').textContent=Math.round(n)+unit();
  }
  function draw(){
    if(s.mode==='drilling')return drawPattern();
    if(s.mode==='motion')plan();
    view.render({...s,contact:contact()});
  }
  function render(){
    const drilling=s.mode==='drilling';
    $('drawing').classList.toggle('open',drilling);
    const seg=items=>'<div class="seg">'+items.join('')+'</div>';
    $('look').innerHTML=drilling?seg(faces().map((label,i)=>button('face:'+i,label,'',i===s.face))):
      seg([['3D',34,22],['Front',0,0],['Side',90,0],['Top',0,90]].map(([label,y,p])=>button('view:'+y+':'+p,(label==='3D'?glyph('cube',15):'')+label,'',s.cam.yaw===y&&s.cam.pitch===p)))+
      seg([button('path',glyph('motion',16)+'Path','',s.path,'Show motion path'),button('fit',glyph('fit',16),'',false,'Fit assembly')]);
    $('tools').innerHTML=[['hardware','hinge','Hardware'],['drilling','hole','Drilling'],['motion','motion','Motion']].filter(([id])=>!isShelf()||id!=='motion').map(([id,ic,label])=>button('mode:'+id,glyph(ic,23)+label,'tool',s.mode===id&&!s.orbit)).join('')+
      (drilling?'':'<div class="tool-sep"></div>'+button('orbit',glyph('orbit',23)+'Orbit','tool',s.orbit));
    $('hint').textContent=drilling?'Red circles mark the drilling centers':s.orbit?'Drag to orbit · Scroll to zoom':isShelf()?'Choose a shelf height to move all four pins':'Drag a door or drawer to move it · Drag the background to orbit';
    list();editor();draw();save();
  }
  function modal(title,body,actions=''){
    $('toast').classList.remove('show');
    $('modal').innerHTML='<div class="card"><h2>'+title+'</h2>'+body+'</div><footer>'+actions+button('dismiss','Close')+'</footer>';
    $('modal').showModal();
  }
  let mountForm;
  function paintMount(){
    const {part,kind,pick}=mountForm;
    const fixed=kind==='pull'?names[part]+' front':part==='door'?'Left panel':part==='shelf'?'Left panel and divider':'Divider and right panel';
    const options=part==='shelf'?['pin']:[part==='door'?'hinge':'slide','pull'];
    const effect={hinge:'The door swings from its left edge.',slide:'Both slides move with the drawer box.',pull:'The pull travels with the front.',pin:'Four pins support the shelf.'};
    $('mount').innerHTML=field('member',Object.entries(names),part,'Part')+
      field('fitting',options.map(k=>[k,groups[k]]),kind,'Fitting')+
      '<div class="note">'+glyph('lock',17)+'<div><b>'+fixed+'</b>'+effect[kind]+'</div></div>'+
      catalog[kind].map(([name,desc,cost],i)=>button('mount-option:'+i,art(kind,i)+'<span><b>'+name+'</b><small>'+desc+'</small></span>'+money(cost),'product',i===pick)).join('')+
      '<small>Replaces the existing fitting on this part. Review its placement and drilling next.</small>';
  }
  $('modal').onchange=e=>{
    const id=choice(e.target);
    if(id===undefined)return;
    if(e.target.id==='member'){
      mountForm={part:id,kind:id==='door'?'hinge':id==='shelf'?'pin':'slide',pick:0};
    } else if(e.target.id==='fitting'){
      mountForm.kind=id;mountForm.pick=0;
    }
    paintMount();
  };
  function changeVariant(index){
    const obj=item();obj.variant=index;
    if(s.kind==='pull'){obj.reach=product()[3];obj.finish=index;}
    if(s.kind==='hinge'||s.kind==='slide')obj.limit=product()[3];
    if(!isShelf())move(position());
  }
  function displayBill(){
    const rows=bill();
    modal('Hardware list',`<div class="sub">Oak sideboard · Sample prices in USD</div>
      <table><thead><tr><th>Fitting</th><th>Qty</th><th class="num">Each</th><th class="num">Total</th></tr></thead><tbody>
      ${rows.map(r=>`<tr data-action="${command('edit:'+r.id+':'+r.k)}"><td>${r.name}<small>${r.spec}</small></td><td>${r.qty}</td><td class="num">${money(r.cost)}</td><td class="num">${money(r.cost*r.qty)}</td></tr>`).join('')}</tbody></table>
      ${stat('Estimate · Hardware',total(rows))}<small>Slides are counted in pairs. Select a row to edit a fitting.</small>
      ${clash()?note(true,'Left door needs a smaller opening angle',button('inspect','Review clearance')):note(false,'All five assemblies clear')}`,
      button('export',glyph('download',16)+'Download CSV','btn primary'));
  }
  function playback(){
    if(frame){pause();save();return;}
    const end=maxTravel(),start=position()>=end-.1?0:position();
    const time=performance.now();
    $('play').innerHTML=glyph('pause',17);
    function tick(now){
      const t=Math.min(1,(now-time)/1700);
      move(start+(end-start)*(.5-.5*Math.cos(t*Math.PI)));draw();
      if(t<1)frame=requestAnimationFrame(tick);
      else {pause();save();if(isDoor()&&clash())notice('Stopped at first contact');}
    }
    frame=requestAnimationFrame(tick);
  }
  document.addEventListener('click',e=>{
    const target=e.target.closest('[data-action]');
    const args=commands.get(target?.dataset.action);
    if(!args)return;
    const [act,v,k]=args;
    if(act==='mount-option'){mountForm.pick=+v;paintMount();return;}
    if(act==='play')return playback();
    pause();
    if($('modal').open)$('modal').close();
    switch(act){
      case 'dismiss':return;
      case 'add':{
        mountForm={part:s.part,kind:s.kind,pick:item().variant};
        modal('Fit hardware','<div id="mount"></div>',button('mount','Fit hardware','btn primary'));
        paintMount();return;
      }
      case 'mount':{
        checkpoint();
        choose(mountForm.part,mountForm.kind);
        if(item().variant!==mountForm.pick)changeVariant(mountForm.pick);
        notice('Fitting selected · Review placement');
        break;
      }
      case 'menu':document.querySelector('.left').classList.toggle('show');return;
      case 'search':$('assemblies').open=true;document.querySelector('.left').classList.add('show');$('search').focus();$('search').select();return;
      case 'undo':if(undo.length){redo.push(s);s=undo.pop();}break;
      case 'redo':if(redo.length){undo.push(s);s=redo.pop();}break;
      case 'reset':checkpoint();s=defaults();search.value='';for(const d of document.querySelectorAll('details'))d.open=true;notice('Sample restored');break;
      case 'path':s.path=!s.path;break;
      case 'orbit':s.orbit=!s.orbit;break;
      case 'view':s.cam={yaw:+v,pitch:+k,zoom:1};break;
      case 'fit':s.cam=camera();break;
      case 'face':s.face=+v;break;
      case 'part':case 'edit':choose(v,k);break;
      case 'kind':choose(({hinge:'door',pin:'shelf',slide:isDoor()||isShelf()?'d0':s.part,pull:isShelf()?'door':s.part})[v],v);break;
      case 'mode':switchMode(v);break;
      case 'open':case 'close':case 'half':move(stop()*({open:1,close:0,half:.5})[act]);break;
      case 'inspect':choose('door','hinge','motion');move(110);break;
      case 'limit':checkpoint();s.hinge.limit=90;move(90);notice('90° restrictors added to the hardware list');break;
      case 'bill':return displayBill();
      case 'catalog':return modal(groups[s.kind],'<div class="sub">Choose a fitting for '+names[s.part].toLowerCase()+'</div>'+catalog[s.kind].map(([name,desc,cost],i)=>button('product:'+i,art(s.kind,i)+'<span><b>'+name+'</b><small>'+desc+'</small></span>'+money(cost),'product',i===item().variant)).join(''));
      case 'product':{
        if(item().variant!==+v){checkpoint();changeVariant(+v);}
        break;
      }
      case 'export':{
        const csv=['Fitting,Specification,Quantity,Unit USD,Total USD',...bill().map(r=>[r.name,r.spec,r.qty,r.cost.toFixed(2),(r.qty*r.cost).toFixed(2)].join(','))].join('\r\n');
        const a=document.createElement('a');a.href=URL.createObjectURL(new Blob([csv],{type:'text/csv'}));
        a.download='Oak-sideboard-hardware.csv';a.click();setTimeout(()=>URL.revokeObjectURL(a.href),2000);return;
      }
    }
    render();
  });
  $('right').addEventListener('change',e=>{
    const el=e.target,k=el.dataset.prop;
    if(!k)return;
    let value;
    if(k==='path'||k==='drill')value=el.checked===true;
    else if(k==='top'||k==='bottom'){
      if(!Number.isFinite(el.valueAsNumber))return render();
      value=Math.round(Math.min(maxInset,Math.max(minInset,el.valueAsNumber)));
    }else{
      value=choice(el);
      if(value===undefined||k!==el.id)return;
    }
    pause();
    if(k==='target')choose(value,s.kind);
    else if(k==='path')s.path=value;
    else{
      checkpoint();
      item()[k]=k==='drill'?value:Number(value);
      if(k==='limit')move(stop());
    }
    render();
  });
  $('right').addEventListener('input',e=>{
    if(e.target.id==='position'){pause();move(Number(e.target.valueAsNumber));draw();save();}
  });
  search.oninput=()=>{list();save();};
  for(const d of document.querySelectorAll('details')){
    d.open=s.fold[d.id]!==false;
    d.ontoggle=()=>{s.fold[d.id]=d.open;save();};
  }
  let drag=null;
  const canvas=$('scene');
  canvas.onpointerdown=e=>{
    pause();canvas.setPointerCapture(e.pointerId);
    const id=!s.orbit&&view.hit(e.offsetX,e.offsetY);
    drag={id,x:e.clientX,y:e.clientY,cam:{...s.cam},pos:position(),moved:false};
  };
  canvas.onpointermove=e=>{
    if(!drag)return;
    const dx=e.clientX-drag.x,dy=e.clientY-drag.y;
    if(!drag.moved&&Math.hypot(dx,dy)<4)return;
    const {id,cam}=drag;
    if(id&&id!=='shelf'){
      if(!drag.moved){
        if(id!==s.part)choose(id);
        switchMode('motion');drag.pos=position();render();
      }
      move(drag.pos+(isDoor()?(-dx+dy*.4)*.43:dy*1.8-dx));
    }else{
      s.cam.yaw=cam.yaw+dx*.35;s.cam.pitch=Math.min(90,Math.max(-15,cam.pitch+dy*.35));
    }
    drag.moved=true;draw();
  };
  canvas.onlostpointercapture=()=>{
    if(!drag)return;
    if(!drag.moved&&drag.id)choose(drag.id);
    drag=null;render();
  };
  canvas.onwheel=e=>{
    e.preventDefault();s.cam.zoom=Math.max(.45,Math.min(3,s.cam.zoom*Math.exp(-e.deltaY*.001)));draw();save();
  };
  window.addEventListener('themechange',draw);
  new ResizeObserver(draw).observe(canvas);
  hydrateIcons();
  if(isDoor())move(s.angle);
  render();
})();
