// Workshop flow · Check project. The findings and proposed edits belong to the
// demonstration bench. They do not operate on saved BenchUp documents.
(() => {
  const $ = id => document.getElementById(id);
  const { BenchView, PARTS, fmtDims } = BenchModel;
  const storeKey = 'benchup-proto-design-validation-v1';
  const palette = {oak:'#d5a369', walnut:'#946040', plywood:'#ebc994', unknown:'#c7c5ba'};
  const color = {bad:'var(--accent)', caution:'#d28b21', info:'#4f7cad', good:'var(--ok-ink)'};
  const levels = {bad:'Error',caution:'Warning',info:'Note',manual:'Workshop review'};
  const partNames = {
    'leg-fr':'Front right leg', 'leg-fl':'Front left leg', 'leg-br':'Back right leg', 'leg-bl':'Back left leg',
    'apron-f':'Front apron','apron-r':'Right apron','apron-b':'Back apron','apron-l':'Left apron',
    'str-f':'Front stretcher','str-b':'Back stretcher',top:'Bench top',shelf:'Lower shelf'
  };
  const issues = [
    {title:'Tenons collide', level:'bad', category:'Joinery', location:'Front right leg', point:[86,31,38], ids:['apron-f','apron-r','leg-fr'],
     problem:'Both aprons enter the same corner of the leg. Their tenons overlap by 8 mm and prevent the shoulders from seating.',
     metric:'8 mm overlap', caption:'Top section', legend:['Front apron','Right apron'],
     choices:[['Mitre both tenons','Keep 28 mm length with 45° tips.','The mitred tips meet without overlapping. Both tenons retain their full outside length.'],
              ['Shorten both tenons','Reduce each length from 28 to 18 mm.','The two tips stop 2 mm short of the intersecting mortises.']]},
    {title:'Roundover too large', level:'bad',category:'Shaping',location:'Lower shelf · Front edge',point:[62,30,13.8],ids:['shelf'],
     problem:'The 22 mm radius extends 4 mm past the underside of the 18 mm shelf. The edge profile cannot be cut as drawn.',
     metric:'4 mm past edge',caption:'Edge section',legend:['Shelf','Profile'],
     choices:[['Use a 6 mm radius','Leave 12 mm of straight edge.','The 6 mm roundover fits the 18 mm shelf.'],['Remove the roundover','Keep a square edge on the shelf.','The front edge stays square. The failed profile is removed.']]},
    {title:'Overlap without a joint',level:'caution',category:'Geometry',location:'Front stretcher · Left leg',point:[5.3,31,10],ids:['str-f','leg-fl'],
     problem:'The stretcher extends 12 mm into the left leg. Shorten the blank if the end should sit flush, or use the overlap for a joint.',
     metric:'12 mm overlap',caption:'Front section',legend:['Stretcher','Left leg'],
     choices:[['Trim the left end','Change the length from 782 to 770 mm.','The end sits against the inside face of the leg. The cut list now uses a 770 mm blank.'],['Create a mortise and tenon','Use the existing 12 mm overlap.','A matching mortise accepts the 12 mm tenon. The blank stays 782 mm long.']]},
    {title:'Stock too thin',level:'caution',category:'Materials',location:'Bench top · Black walnut',point:[58,17,45],ids:['top'],
     problem:'The top needs 25 mm of finished thickness. The assigned black walnut stock is only 22 mm thick.',
     metric:'3 mm short',caption:'Thickness comparison',legend:['Finished top','Stock'],
     choices:[['Choose 27 mm walnut','Allow 2 mm for surfacing.','The 27 mm stock gives 2 mm of machining allowance. The finished dimensions stay the same.'],['Choose 32 mm walnut','Allow 7 mm for surfacing.','The 32 mm stock gives 7 mm of machining allowance. The finished dimensions stay the same.']]},
    {title:'No material assigned',level:'info',category:'Materials',location:'Back left leg',point:[4.25,4.25,17],ids:['leg-bl'],
     problem:'The leg has no stock assignment. Its cost and stock requirements are missing from the material estimate.',
     metric:'No material',caption:'Stock selection',legend:['Leg','Stock'],
     choices:[['Match the other three legs','White oak · 45 × 45 mm.','All four legs now use the same white oak stock.'],['Choose black walnut','Black walnut · 45 × 45 mm.','The back left leg now uses a separate black walnut blank.']]},
    {title:'Grain and wood movement',level:'manual',category:'Workshop',location:'Solid walnut top',point:[42,18,45],ids:['top','apron-f','apron-b'],
     problem:'The top runs lengthwise. Check that the fasteners allow the 350 mm width to expand and contract across the grain.',
     metric:'Across grain',caption:'Top view',legend:['Grain direction','Movement'],
     confirm:'I checked the grain and fastener travel.'},
    {title:'Assembly order',level:'manual',category:'Workshop',location:'Lower shelf and end frames',point:[38,17,13.8],ids:['leg-fl','leg-fr','shelf','str-f','str-b'],
     problem:'Dry-fit the shelf between the end frames. Confirm the second frame can slide into place before you glue the stretchers.',
     metric:'Dry fit',caption:'Assembly sequence',legend:['Shelf','End frames'],
     confirm:'I checked the assembly sequence.'}
  ];
  const automatic = issues.slice(0,5);
  const all = issues.map((_,i)=>i);
  const fresh = () => ({
    tab:'checks', id:0, selected:'apron-f', fixes:{}, ignored:[], choices:{}, folded:{}, query:'',
    preview:false, after:true, mode:'model', xray:false, markers:true, tool:'select',
    camera:{azimuth:59,elevation:24,zoom:1}, partFilter:null
  });
  let s=fresh(), undo=[], redo=[], timer;
  try {s=JSON.parse(localStorage.getItem(storeKey)) || s;} catch {}
  const start=location.hash.slice(1);
  if(['overview','preview','report','parts'].includes(start) && performance.getEntriesByType('navigation')[0]?.type!=='reload'){
    s=fresh();
    if(start==='parts')s.tab='parts';
    if(start==='preview'){s.mode='section';s.preview=true;}
    if(start==='report'){s.fixes={0:0,1:0,2:1,3:0,4:0};s.id=5;}
  }
  const save=()=>{try{localStorage.setItem(storeKey,JSON.stringify(s));}catch{}};
  const fixed=i=>Object.hasOwn(s.fixes,i);
  const ignored=i=>s.ignored.includes(i);
  const pending=()=>all.filter(i=>i<5&&!fixed(i)&&!ignored(i));
  const openReviews=()=>[5,6].filter(i=>!fixed(i));
  const choice=i=>s.choices[i]??0;
  const visibleFix=i=>fixed(i)||s.id===i&&s.preview&&s.after;
  const variant=i=>fixed(i)?s.fixes[i]:choice(i);
  const current=()=>issues[s.id];
  const checkMode=()=>s.tab==='checks';
  const shortName=i=>fixed(i)?'Resolved':ignored(i)?'Set aside':levels[issues[i].level];
  const idsForPart=id=>all.filter(i=>i<5&&issues[i].ids.includes(id));
  const stageIcons={
    checks:'M12 2 3.5 5.5V12c0 5 5 8 8.5 10 3.5-2 8.5-5 8.5-10V5.5L12 2ZM8 12l3 3 5-6',
    isolate:'M2 8V3h5m10 0h5v5m0 8v5h-5M7 21H2v-5M7 9l5-3 5 3v6l-5 3-5-3zM7 9l5 3 5-3m-5 3v6',
    fit:'M3 9V4h5M16 4h5v5M3 15v5h5m8 0h5v-5M8 8h8v8H8z',
    pins:'M18 10c0 4-6 11-6 11S6 14 6 10a6 6 0 0 1 12 0ZM14 10a2 2 0 1 1-4 0 2 2 0 0 1 4 0Z',
    left:'M15 6l-6 6 6 6',swap:'M4 8h16l-4-4M20 16H4l4 4',
    review:'M4 4h16v16H4zM8 12l3 3 5-6', empty:'M4 4h16v16H4z'
  };
  const ic=(k,n=16)=>stageIcons[k]?`<svg class="ic" width="${n}" height="${n}" fill="none" stroke="currentColor" stroke-width="1.65" stroke-linecap="round" stroke-linejoin="round" viewBox="0 0 24 24"><path d="${stageIcons[k]}"/></svg>`:icon(k,n);
  const btn=(action,text,cls='btn',on=false,label='')=>`<button data-do="${action}" class="${cls}${on?' on':''}"${label?` aria-label="${label}" title="${label}"`:''}>${text}</button>`;
  const detail=(key,title,count,content,closed=false)=>`<details data-group="${key}" ${(s.folded[key]??closed)?'':'open'}><summary class="group-h">${ic('chevronDown',13)}${title}<span class="count">${count}</span></summary>${content}</details>`;
  const card=(title,body,meta='')=>`<section class="card"><h3>${title}<span>${meta}</span></h3>${body}</section>`;
  const swatch=c=>`<span class="swatch" style="background:${c}"></span>`;
  const note=(title,body,cls='good')=>`<div class="notice ${cls}">${ic(cls==='good'?'check':'eye',16)}<div><b>${title}</b>${body}</div></div>`;
  const groupColor=i=>fixed(i)?'good':ignored(i)?'info':issues[i].level;
  const tone=()=>pending().some(i=>issues[i].level==='bad')?'bad':pending().some(i=>issues[i].level==='caution')?'caution':pending().length?'info':'good';
  const stage=()=>s.preview?'Preview':fixed(s.id)?'Resolved':ignored(s.id)?'Set aside':current().category;
  const toast=message=>{
    clearTimeout(timer);
    $('snack').innerHTML=message;
    $('snack').hidden=false;
    timer=setTimeout(()=>$('snack').hidden=true,2400);
  };
  function record(){
    undo.push(structuredClone({...s,preview:false,after:true}));redo.length=0;
  }
  function list(){
    const q=s.query.trim().toLowerCase();
    const count=pending().length;
    $('switch').innerHTML=btn('parts',ic('layers')+'Parts','',!checkMode())+
      btn('checks',ic('checks')+'Checks <span class="tag '+tone()+'">'+count+'</span>','',checkMode());
    $('query').placeholder=checkMode()?'Find an issue or part':'Find a part';
    $('query').value=s.query;
    const rows=indices=>indices.map(i=>{
      const issue=issues[i],manual=i>=5;
      if(![issue.title,issue.category,issue.location,...issue.ids.map(id=>partNames[id])].join(' ').toLowerCase().includes(q))return '';
      const badge=manual?ic(fixed(i)?'review':'empty',19):`<span class="circle ${groupColor(i)}">${fixed(i)?ic('check',13):i+1}</span>`;
      const action=`<span class="nm">${issue.title}<small>${issue.location}</small></span>`;
      return btn('issue:'+i,badge+action+(s.id===i?ic('chevronRight',14):''),'row'+(i===s.id?' sel':''));
    }).join('');
    let html='';
    if(checkMode()){
      for(const [k,name] of [['bad','Errors'],['caution','Warnings'],['info','Notes'],['ignored','Set aside'],['fixed','Resolved']]){
        const indices=all.filter(i=>i<5&&(k==='fixed'?fixed(i):k==='ignored'?ignored(i):pending().includes(i)&&issues[i].level===k));
        const content=rows(indices);
        if(content)html+=detail(k,name,indices.length,content,k==='fixed'&&!fixed(s.id));
      }
      if(!count&&!q)html=note('No open issues',s.ignored.length?s.ignored.length+' set aside for this project.':'All five findings resolved.')+html;
      const manual=rows([5,6]);
      const resolved=automatic.filter((_,i)=>fixed(i)).length;
      $('results').innerHTML='<div class="list">'+(html||manual?'':'<div class="empty">No matching issues</div>')+html+'</div>'+
        (manual?'<div class="review list">'+detail('review','Workshop review',(2-openReviews().length)+'/2',manual)+'</div>':'')+
        `<div class="checkbar"><div class="spread"><b>Project check</b><span>${resolved} of 5 resolved</span></div>
          <div id="rail"><i style="width:${resolved*20}%"></i></div><small>12 visible parts · ${fixed(2)&&variant(2)?17:16} joints · ${fixed(1)&&variant(1)?'0 profiles':'1 profile'}</small>
          ${btn('report',ic('checks')+'Check project','btn full')}${btn('summary','View report '+ic('chevronRight',13),'link full')}</div>`;
    }else{
      for(const group of ['Panels','Legs','Aprons','Stretchers']){
        const matches=view.parts.filter(p=>p.kind===group&&partNames[p.id].toLowerCase().includes(q));
        if(!matches.length)continue;
        html+=detail(group,group,matches.length,matches.map(p=>{
          const n=idsForPart(p.id).filter(i=>pending().includes(i)).length;
          const badge=n?`<span class="tag">${n}</span>`:'';
          return btn('part:'+p.id,swatch(palette[p.material])+`<span class="nm">${partNames[p.id]}<small>${fmtDims(p)}</small></span>`+badge,'row'+(p.id===s.selected?' sel':''));
        }).join(''));
      }
      $('results').innerHTML='<div class="list">'+(html||'<div class="empty">No matching parts</div>')+'</div><div class="checkbar">'+
        btn('checks',ic('checks')+'Check project','btn full primary')+'</div>';
    }
  }
  // Section drawings use the same settings as the markers and the review cards.
  const ink='var(--ink)', muted='var(--muted)',accent='var(--accent)',ok='var(--ok-ink)';
  const blue='#90b7c2', honey='#e0b275', walnut='#9d6841';
  function figure(i,big=false){
    const changed=visibleFix(i),alt=variant(i)===1;
    const css=changed?ok:accent;
    const text=(x,y,label,fill=ink,anchor='middle',sz=10.5)=>`<text x="${x}" y="${y}" text-anchor="${anchor}" fill="${fill}" font-size="${sz}" font-weight="500">${label}</text>`;
    const line=(d,c=muted,w=.85,dash='')=>`<path d="${d}" fill="none" stroke="${c}" stroke-width="${w}" stroke-dasharray="${dash}"/>`;
    const shape=(d,c)=>`<path d="${d}" fill="${c}" stroke="#4d3f32" stroke-width=".9"/>`;
    const box=(x,y,w,h,c)=>shape(`M${x} ${y}h${w}v${h}h-${w}z`,c);
    const dim=(x,y,w,label)=>line(`M${x} ${y-4}v8m0 -4h${w}m0 -4v8`)+text(x+w/2,y-5,label);
    const id=big?'expanded':'detail';
    const hatch=`url(#${id}Hatch)`;
    let g='';
    if(i===0){
      // One drawing unit per third of a millimeter. Mortises start 20 mm from the edge.
      g=box(102,12,135,135,'#eace9e')+box(102,12,135,135,hatch);
      const short=changed&&alt;
      const h=short?54:84;
      const angle=changed&&!alt;
      g+=shape(angle?'M27 57h75v15h60l24 24v6h-84v15H27z':`M27 57h75v15h${h}v30H102v15H27z`,blue);
      g+=shape(angle?'M147 1h60v11h-15v84h-6l-24-24V12h-15z':`M147 1h60v11h-15v${h}h-30V12h-15z`,honey);
      if(angle)g+=line('M162 72l24 24',ok,1.6);
      if(!changed)g+='<rect x="162" y="72" width="24" height="24" fill="'+accent+'" fill-opacity=".85"/>'+line('M162 72l24 24m-24 0 24-24','#fff',1.3);
      g+=dim(102,166,135,'45 mm')+dim(102,43,h,'')+text(102+h/2-5,37,(short?'18':'28')+' mm', '#342616');
      g+=line('M102 47v21M'+(102+h)+' 47v21',muted,.7,'3 2');
      g+=line('M174 84l34-29h49',css,1.1)+text(253,50,changed?(alt?'2 mm gap':'45°'):'8 mm',css);
      g+=text(62,91,'Front','#253c43') + text(177,22,'Right','#473322');
    }else if(i===1){
      g+=box(36,54,214,72,'#eccb96')+box(36,54,214,72,hatch);
      const r=changed?(alt?0:24):88;
      if(r)g+=`<path d="M${250-r} 54H250V${54+r}A${r} ${r} 0 0 0 ${250-r} 54" fill="var(--bg)"/>`+
        line(`M${250-r} 54a${r} ${r} 0 0 1 ${r} ${r}`,css,2);
      g+=line('M28 54v72M24 54h8M24 126h8')+text(61,94,'18 mm','#423520')+line('M203 126h67',muted,1,'3 3');
      g+=text(210,35,r?'R'+r/4+' mm':'Square edge',css);
      if(!changed)g+=text(245,158,'4 mm',accent);
    }else if(i===2){
      g+=box(57,16,90,136,honey)+box(57,16,90,136,hatch);
      g+=box(147,44,123,80,blue);
      if(changed&&alt)g+=box(123,64,24,40,blue);
      if(!changed)g+=box(123,44,24,80,accent);
      g+=line('M147 24v116',ink,.85,'3 3')+text(204,88,'Stretcher','#203139');
      g+=dim(123,37,24,changed&&!alt?'Trim':'12 mm');
    }else if(i===3){
      const stock=changed?(alt?32:27):22;
      g+=box(35,36,230,25,walnut)+box(35,86,stock*9.2,25,honey);
      if(!changed)g+=line('M237 86h28v25h-28z',accent,1.3,'3 2');
      g+=text(35,28,'Top · 25 mm',ink,'start')+text(35,79,'Stock · '+stock+' mm',ink,'start')+
        line('M265 32v92',muted,1,'3 3')+text(150,141,changed?(stock-25)+' mm allowance':'3 mm short',css);
    }else if(i===4){
      const fill=changed?(alt?walnut:honey):'#b9b8b1';
      for(let j=0;j<4;j++){
        const x=36+62*j;
        g+=box(x,41,42,88,j===0?fill:honey)+box(x,41,42,88,hatch);
        if(!j)g+=line('M34 39h46v92H34Z',changed?ok:'var(--info-ink)',1.5);
      }
      g+=text(150,26,changed?(alt?'1 walnut · 3 oak':'4 white oak legs'):'1 leg missing stock')+text(150,149,'45 × 45 mm');
    }else if(i===5){
      g+=box(32,36,236,92,'#ac7753')+line('M54 82h190m-8-5 8 5-8 5m-174-10-8 5 8 5','#fff',1.3);
      for(const x of [90,210])g+=line(`M${x} 57V17m-5 5 5-5 5 5m-5 85v40m-5-5 5 5 5-5`,'var(--info-ink)',1.7);
      g+=text(150,156,'350 mm across grain');
    }else{
      g+=box(41,30,20,107,honey)+box(61,72,141,18,blue)+box(242,30,20,107,honey);
      g+=line('M236 81h-29l7-5m-7 5 7 5',ink,1.3)+text(134,56,'Fit shelf first')+text(216,153,'Slide frame in');
    }
    return `<svg class="figure" viewBox="0 0 300 174" role="img" aria-label="${issues[i].caption}"><defs><pattern id="${id}Hatch" width="7" height="7" patternUnits="userSpaceOnUse"><path d="M-1 1L1 -1M0 7L7 0M6 8L8 6" stroke="#805725" opacity=".25" stroke-width=".85"/></pattern></defs>${g}</svg>`;
  }
  function inspector(){
    const i=s.id,f=current(),done=fixed(i),review=i>=5;
    if(!checkMode()){
      const p=view.parts.find(p=>p.id===s.selected);
      const findings=idsForPart(p.id).filter(j=>pending().includes(j));
      const dims=fmtDims(p).split(' × ');
      $('inspector').innerHTML=`<section class="card"><h2>${partNames[p.id]}</h2><div class="sub">${p.kind}</div></section>`+
        card('Size','<div class="dims">'+dims.map((v,j)=>`<div class="dim"><label>${['Length','Width','Thickness'][j]}</label><div><b>${v}</b><span>mm</span></div></div>`).join('')+'</div>','mm')+
        card('Material','<div class="flex">'+swatch(palette[p.material])+({oak:'White oak',walnut:'Black walnut',plywood:'Birch plywood',unknown:'Unassigned'})[p.material]+'</div>')+
        card('Design validation',(findings.length?findings.map(j=>btn('issue:'+j,`<span class="circle ${issues[j].level}" style="width:20px;height:20px">${j+1}</span>${issues[j].title}`,'choice')).join(''):note('No open issues','For this part.'))+
          '<div class="cmd">'+btn('checks',ic('checks')+'Check project','btn primary')+'</div>',findings.length+' on this part');
      return;
    }
    const actions=btn('prev',ic('left',14),'btn',false,'Previous issue')+btn('next',ic('chevronRight',14),'btn',false,'Next issue');
    const label=review?(done?'Reviewed':'Manual review'):shortName(i);
    let html=`<section class="card issue-head">
      <div class="spread"><span class="tag ${groupColor(i)}">${label}</span><div class="flex"><span>${stage()}</span>${actions}</div></div>
      <h2>${f.title}</h2><div class="sub">${f.location}</div><p>${done&&!review?f.choices[variant(i)][2]:f.problem}</p>
    </section>`;
    const legend=f.legend.map((v,j)=>'<div>'+swatch((i===3?[walnut,honey]:i===1?[honey,visibleFix(i)?ok:accent]:[blue,honey])[j])+v+'</div>').join('');
    const toggle=btn(s.mode==='section'?'model':'section',s.mode==='section'?'Show model':'Enlarge '+ic('fit',13),'link');
    const alt=variant(i)===1;
    const readings=[
      [['Tenon length','28 mm',alt?'18 mm':'28 mm'],['Tip', 'Square',alt?'Square':'45° mitre'],['Overlap','8 mm','0 mm']],
      [['Radius','22 mm',alt?'None':'6 mm'],['Straight edge','0 mm',alt?'18 mm':'12 mm']],
      [['Blank','782 mm',alt?'782 mm':'770 mm'],['Joint','None',alt?'Tenon':'None'],['Interference','12 mm','0 mm']],
      [['Stock','22 mm',alt?'32 mm':'27 mm'],['Finished','25 mm','25 mm'],['Allowance','−3 mm',alt?'7 mm':'2 mm']],
      [['Material','None',alt?'Walnut':'White oak'],['Priced parts','11 of 12','12 of 12']]
    ];
    if(s.mode==='section'&&!review){
      const compare='<table class="readings"><thead><tr><th>Measure</th><th class="num">Before</th><th class="num">'+(done?'Now':'After')+'</th></tr></thead><tbody>'+
        readings[i].map(([label,was,now])=>'<tr><td>'+label+'</td><td class="num">'+was+'</td><td class="num">'+now+'</td></tr>').join('')+'</tbody></table>';
      html+=card(done?'Change applied':'Proposed change',compare,toggle);
    }else html+=card(f.caption,figure(i)+(i===0?'<div class="legend">'+legend+'</div>':''),toggle);
    if(review){
      html+=card('Workshop review','<p>Confirm this by hand. The project check cannot verify it.</p>'+
        btn('review',ic(done?'review':'empty',21)+f.confirm,'choice',done)+
        '<div class="cmd">'+btn(openReviews().some(j=>j!==i)?'next':'summary',openReviews().some(j=>j!==i)?'Next review':'View report','btn primary')+'</div>');
    }else if(done||ignored(i)){
      html+=card(done?'Resolution':'Set aside',done?note(f.choices[variant(i)][0],'Verified in the latest check.'):note('Still present','This finding remains in the report.','info'))+
        '<div class="card"><div class="flex">'+btn('restore',ic('undo')+(done?'Revert fix':'Reopen'))+btn(pending().length?'next':'summary',pending().length?'Next issue':'View report','btn primary')+'</div></div>';
    }else{
      const options=f.choices.map(([title,sub],k)=>btn('choose:'+k,`<span class="radio"></span><span><b>${title}</b><small>${sub}</small></span>`,'choice',choice(i)===k)).join('');
      const actions=s.preview?btn('apply',ic('check')+'Apply fix','btn primary')+btn('cancel','Cancel'):
        btn('preview',ic('eye')+'Preview fix','btn primary');
      html+=card('Suggested fix',options+(s.preview?note('After the change',f.choices[choice(i)][2]):'')+
        '<div class="cmd">'+actions+'</div>'+
        (f.level!=='bad'&&!s.preview?btn('ignore','Set aside for this project','link'):''));
    }
    const parts=f.ids.map(id=>{
      const part=view.parts.find(p=>p.id===id);
      return `<div class="partline">${swatch(palette[part.material])}${partNames[id]}<small>${fmtDims(part)}</small></div>`;
    }).join('');
    html+=card('Affected parts',parts,'mm');
    $('inspector').innerHTML=html;
  }
  function modelParts(){
    const parts=structuredClone(PARTS);
    const get=id=>parts.find(p=>p.id===id);
    get('leg-bl').material=visibleFix(4)?(variant(4)?'walnut':'oak'):'unknown';
    if(!visibleFix(2)||variant(2))get('str-f').min[0]=5.3;
    return parts;
  }
  // Align the grain with each projected board face. The shared renderer handles
  // the model transform, picking, depth ordering, shadows and camera controls.
  function texture(v){
    const defs=v.svg.querySelector('defs');
    const groups=v.svg.querySelectorAll('[data-part]');
    const active=checkMode()&&s.mode!=='section';
    const fade=s.mode==='isolate'&&active;
    const grain=`<pattern id="rings" width="170" height="36" patternUnits="userSpaceOnUse">
      <path d="M0 3Q29 2 56 4T121 5T170 3 M0 9Q22 9 51 12T111 11T170 9 M0 15C78 17 70 25 108 19S143 15 170 15 M0 20C67 18 76 30 116 23S138 20 170 20 M0 25Q33 24 58 28T111 28T170 25 M0 33Q17 34 65 33T170 33" fill="none" stroke="#46260e" stroke-opacity=".21" stroke-width=".85"/>
      <path d="M0 6Q26 5 52 9T98 9T170 6 M0 28Q42 28 76 31T170 28 M0 11C40 9 78 22 110 15S140 13 170 11" fill="none" stroke="#fff2d2" stroke-opacity=".16" stroke-width="1.6"/>
    </pattern>`;
    defs.insertAdjacentHTML('beforeend',grain);
    for(const [n,g] of [...groups].entries()){
      const p=v.parts.find(p=>p.id===g.dataset.part);
      const points=current().ids.includes(p.id);
      if(fade&&!points){g.setAttribute('display','none');continue;}
      const focus=active&&points;
      if(s.xray&&!focus)g.setAttribute('opacity','.19');
      else if(focus)g.setAttribute('opacity','1');
      const polys=[...g.querySelectorAll('polygon')];
      for(const poly of polys){
        const [a,b,,d]=[...poly.points];
        let dx=b.x-a.x,dy=b.y-a.y;
        if(Math.hypot(d.x-a.x,d.y-a.y)>Math.hypot(dx,dy)){dx=d.x-a.x;dy=d.y-a.y;}
        const gradient='wood-'+n+'-'+polys.indexOf(poly);
        const tint=focus&&!s.preview&&!fixed(s.id)&&s.id===0;
        if(tint&&p.id!=='leg-fr')poly.setAttribute('fill',p.id==='apron-f'?'#87a8b2':'#d4a15d');
        defs.insertAdjacentHTML('beforeend',`<pattern id="${gradient}" href="#rings" patternTransform="rotate(${Math.atan2(dy,dx)*180/Math.PI}) translate(0 ${n*13}) scale(${Math.max(.4,v._s/7)})"/>`);
        if(p.material!=='unknown'){
          const layer=poly.cloneNode(false);
          layer.setAttribute('fill','url(#'+gradient+')');
          layer.setAttribute('stroke','none');
          layer.setAttribute('pointer-events','none');
          layer.setAttribute('opacity',p.material==='walnut'?.81:.69);
          g.append(layer);
        }
        if(focus){
          poly.setAttribute('stroke',s.preview&&s.after||fixed(s.id)?ok:color[current().level]||muted);
          poly.setAttribute('stroke-width',s.id===0?'1.3':'1.6');
        }
      }
    }
  }

  function decorations(v){
    if(!v.svg.clientWidth)return;
    texture(v);
    $('labels').replaceChildren();
    if(!checkMode()||s.mode==='section')return;
    const W=v.svg.clientWidth,H=v.svg.clientHeight;
    const screen=p=>v.project(p).join(',');
    const draw=html=>v.svg.insertAdjacentHTML('beforeend','<g pointer-events="none">'+html+'</g>');
    const path=(pts,c,w=1.2,dash='')=>`<polyline points="${pts.map(screen).join(' ')}" fill="none" stroke="${c}" stroke-width="${w}" stroke-dasharray="${dash}"/>`;
    const i=s.id;
    const focus=visibleFix(i)?ok:color[current().level]||muted;
    const mark=(p,dx,dy,label,c,idx,chosen=false)=>{
      const [x,y]=v.project(p);
      if(x<0||x>W||y<0||y>H)return;
      const w=label?label.length*6.7+23:0;
      const tx=Math.min(W-(dx<0?42:16)-w/2,Math.max((dx>0?42:16)+w/2,x+dx));
      const ty=Math.min(H-88,Math.max(s.preview?86:36,y+dy));
      const px=label?tx-(w/2+10)*(dx>0?1:-1):tx,py=ty;
      const labelColor=c||muted;
      draw(`<line x1="${x}" y1="${y}" x2="${px}" y2="${py}" stroke="${labelColor}" stroke-width="${chosen?1.5:1.2}"/><circle cx="${x}" cy="${y}" r="${chosen?4.4:3}" fill="${labelColor}" stroke="white" stroke-width="1.3"/>`);
      const absy=ty+v.svg.getBoundingClientRect().top-v.svg.parentElement.getBoundingClientRect().top;
      if(label){
        const text=document.createElement('div');
        text.className='pintext';
        text.textContent=label;
        Object.assign(text.style,{left:tx+'px',top:absy+'px',color:labelColor});
        $('labels').append(text);
      }
      if(idx!==undefined){
        const pin=document.createElement('button');
        pin.type='button';
        pin.title=issues[idx].title;
        pin.setAttribute('aria-label',pin.title);
        pin.dataset.do='issue:'+idx;
        pin.classList.add('pin',groupColor(idx));
        if(chosen)pin.classList.add('chosen');
        pin.style.setProperty('--pin',labelColor);
        pin.style.left=px+'px';
        pin.style.top=absy+'px';
        pin.textContent=fixed(idx)?'✓':String(idx+1);
        $('labels').append(pin);
      }
    };
    if(i===0){
      const tip=visibleFix(0)&&variant(0)?1.8:2.8;
      const left=[[83.5,30.5,40],[83.5+tip,30.5,40],[83.5+tip,31.5,40],[83.5,31.5,40]];
      const rear=[[85.5,28.5,40],[86.5,28.5,40],[86.5,28.5+tip,40],[85.5,28.5+tip,40]];
      for(const face of [left,rear]){
        draw(path([...face,face[0]],focus,1.1,'3 2'));
        for(const p of face)draw(path([p,[p[0],p[1],36.5]],focus,1,'3 2'));
      }
      if(!visibleFix(0)){
        const prism=[[85.5,30.5,40],[86.3,30.5,40],[86.3,31.3,40],[85.5,31.3,40],[85.5,31.3,36.5],[86.3,31.3,36.5],[86.3,30.5,36.5]];
        for(const ids of [[0,1,2,3],[3,2,5,4],[2,1,6,5]])
          draw(`<polygon points="${ids.map(j=>screen(prism[j])).join(' ')}" stroke="${accent}" fill="${accent}" opacity=".8"/>`);
      }
    }
    if(i===1)draw(path([[6.5,30,13.8],[83.5,30,13.8]],focus,3.7));
    if(i===2)draw(path([[5.3,32,8],[5.3,32,12],[6.5,32,12],[6.5,32,8],[5.3,32,8]],focus,2));
    if(i===5){
      draw(path([[16,17,45],[73,17,45]],'#fff',2));
      for(const x of [16,73])draw(path([[x+(x===16?2:-2),15,45],[x,17,45],[x+(x===16?2:-2),19,45]],'#fff',2));
    }
    if(!s.markers)return;
    const offsets=[[78,-95],[44,76],[-46,40],[W<540?-25:17,-67],[-35,-20],[10,-75],[0,60]];
    if(s.mode==='model'&&!s.preview&&i<5){
      pending().filter(j=>j!==i).forEach(j=>mark(issues[j].point,...offsets[j],null,color[issues[j].level],j));
    }
    const [dx,dy]=offsets[i];
    const label=visibleFix(i)?(s.preview?'Preview · clear':i>=5?'Reviewed':'Resolved'):current().metric;
    mark(current().point,dx+Math.sign(dx)*38,dy,label,focus,i<5?i:undefined,true);
  }
  const view=new BenchView($('vp'),{
    parts:modelParts(),dims:false,fill:.93,view:s.camera,
    theme:{colors:palette,ambient:.69,diffuse:.38,grid:{minor:'#87734e12',major:'#87734e23'},shadow:'#3a291f2b'},
    onSelect:id=>{
      if(!id||s.tool==='orbit'){view.selectedId=checkMode()?null:s.selected;view.render();return;}
      if(!checkMode()){s.selected=id;render();return;}
      view.selectedId=null;view.render();
      if(s.preview)return;
      const hit=idsForPart(id).find(j=>pending().includes(j));
      if(hit!==undefined)select(hit);else toast('No open issue on this part');
    }
  });
  view.onRender=decorations;
  benchTheme.bind(view);
  function updateScene(){
    view.parts=modelParts();
    view.selectedId=checkMode()?null:s.selected;
    const isolated=checkMode()&&s.mode==='isolate';
    const targets=view.parts.filter(p=>current().ids.includes(p.id));
    const extent=[0,1,2].map(k=>[Math.min(...targets.map(p=>p.min[k])),Math.max(...targets.map(p=>p.max[k]))]);
    view.center=isolated?extent.map(([a,b])=>(a+b)/2):[45,17.5,22.5];
    view.radius=isolated?Math.max(25,Math.hypot(...extent.map(([a,b])=>b-a))/1.92):53;
    view.theme.shadow=isolated?null:benchTheme.pick('#3a291f2b','#0009');
    view.view={...s.camera,pan:[0,-10]};
    const section=checkMode()&&s.mode==='section';
    $('section').hidden=!section;
    $('vp').style.visibility=$('labels').style.visibility=section?'hidden':'visible';
    if(section)$('section').innerHTML=figure(s.id,true);
    else view.render();
  }
  function toolbar(){
    const seg=items=>'<div class="seg">'+items.join('')+'</div>';
    const section=checkMode()&&s.mode==='section';
    const views=[['3D',59,24],['Front',90,0],['Side',0,0],['Top',90,90]];
    $('look').innerHTML=(section?'<div></div>':seg(views.map(([name,az,el])=>btn('camera:'+az+':'+el,(name==='3D'?ic('cube',15):'')+name,'',s.camera.azimuth===az&&s.camera.elevation===el))))+
      (checkMode()?seg(['model','isolate','section'].map(mode=>btn(mode,mode[0].toUpperCase()+mode.slice(1),'',s.mode===mode))):'');
    const tools=[['select','select','Select'],['orbit','orbit','Orbit'],['xray','eye','X-ray'],['markers','pins','Markers'],['fit','fit','Fit']];
    $('tools').innerHTML=(section?btn('model',ic('cube',21)+'Model','tool')+btn('section',ic('section',21)+'Section','tool',true):
      tools.filter(([id])=>checkMode()||id!=='markers').map(([id,key,name])=>btn(id,ic(key,21)+name,'tool',s.tool===id||s[id]===true)).join(''))+
      '<div class="tool-sep"></div>'+btn('checks',ic('checks',22)+(checkMode()?'Report':'Checks'),'tool',false);
    $('hint').textContent=!checkMode()?'Select a part to see its checks':section?current().caption+' · Dimensions in mm':
      s.tool==='orbit'?'Drag to orbit · Scroll to zoom':s.preview?'Compare the change before applying it':'Pick a marker to inspect · Drag to orbit · Scroll to zoom';
    $('banner').hidden=!s.preview;
    if(s.preview)$('banner').innerHTML='<b>Preview</b><div class="segs">'+btn('before','Before','',!s.after)+btn('after','After','',s.after)+'</div>';
  }
  function render(){
    updateScene();list();toolbar();inspector();save();
    document.querySelector('[data-do=undo]').disabled=!undo.length;
    document.querySelector('[data-do=redo]').disabled=!redo.length;
  }
  function select(id){
    s.id=id;s.preview=false;s.after=true;s.tab='checks';
    s.camera.zoom=1;
    s.query='';
    s.folded[fixed(id)&&id<5?'fixed':ignored(id)?'ignored':id>=5?'review':current().level]=false;
    $('inspector').scrollTop=0;document.querySelector('.left').classList.remove('open');
    render();
  }
  function cycle(direction=1){
    const order=[...pending(),...openReviews()];
    const group=s.id>=5?openReviews().concat(pending()):order;
    if(!group.length)return report();
    const index=group.indexOf(s.id);
    select(group[index<0?0:(index+direction+group.length)%group.length]);
  }
  function coverage(){
    const lines=[
      ['Closed solids and loose geometry',[]],
      ['Board intersections',[2]],
      ['Joinery and tenon fit',[0]],
      ['Profile clearance',[1]],
      ['Material and stock thickness',[3,4]],
      ['Remaining wood around drilled holes',null]
    ];
    const checks=lines.map(([title,ids])=>{
      const count=ids?.filter(i=>!fixed(i)).length;
      const state=!ids?'No holes':count?count+(count===1?' finding':' findings'):'Passed';
      return `<div class="spread scope-row">${title}<span class="tag ${!ids?'':count?'caution':'good'}">${state}</span></div>`;
    });
    return detail('coverage','Checks run on visible parts','',checks.join(''),true);
  }
  function report(){
    const unresolved=pending(),work=openReviews();
    const bad=unresolved.some(i=>i<2),warning=unresolved.some(i=>i===2||i===3);
    const status=bad?'Errors need attention':warning?'Review the warnings':unresolved.length?'Only notes remain':s.ignored.length?'Review the items set aside':'All automatic checks passed';
    const summary=`${5-unresolved.length-s.ignored.length} resolved · ${unresolved.length} open · ${s.ignored.length} set aside`;
    const rows=all.map(i=>`<tr data-do="issue:${i}"><td>${issues[i].title}</td><td class="num"><span class="tag ${groupColor(i)}">${i>=5?(fixed(i)?'Reviewed':'Manual review'):shortName(i)}</span></td><td>${btn('issue:'+i,ic('chevronRight',15),'iconbtn',false,'Inspect '+issues[i].title)}</td></tr>`).join('');
    $('report').innerHTML=`<div class="card"><h2>Project check · Hall bench</h2>
      <p>12 visible parts · ${fixed(2)&&variant(2)?17:16} joints · ${fixed(1)&&variant(1)?'0 profiles':'1 profile'}</p>
      ${note(status,summary,tone())}
      ${coverage()}
      <table><thead><tr><th>Finding</th><th class="num">Status</th><th></th></tr></thead><tbody>${rows}</tbody></table>
      <p>${work.length?'Finish the workshop review by hand.':'Both workshop checks have been reviewed.'} Only the visible parts of this sample are included.</p></div>
      <div class="cmd">${btn('download',ic('download')+'Save report')}${unresolved.length||work.length?btn('resume','Continue review','btn primary'):btn('parts','Back to Design','btn primary')}${btn('dismiss','Close')}</div>`;
    $('report').showModal();
  }
  function download(){
    const body=all.map(i=>{
      const item=issues[i];
      const status=i>=5?fixed(i)?'Reviewed':'Manual review':shortName(i);
      return [status+' — '+item.title,item.location,item.problem,fixed(i)&&i<5?item.choices[variant(i)][0]:''].filter(Boolean).join('\n');
    }).join('\n\n');
    const a=document.createElement('a');a.download='Hall-bench-checks.txt';
    a.href=URL.createObjectURL(new Blob(['BenchUp · Sample project check\nHall bench · 12 visible parts\n\n'+body],{type:'text/plain;charset=utf-8'}));
    a.click();setTimeout(()=>URL.revokeObjectURL(a.href),2000);
  }
  document.addEventListener('click',event=>{
    const node=event.target.closest('[data-do]');
    if(!node)return;
    const [action,value,other]=node.dataset.do.split(':');
    if(action==='download')return download();
    if($('report').open)$('report').close();
    $('snack').hidden=true;
    switch(action){
      case 'menu':document.querySelector('.left').classList.toggle('open');return;
      case 'search':document.querySelector('.left').classList.add('open');$('query').focus();return;
      case 'undo':if(undo.length){redo.push(structuredClone(s));s=undo.pop();}break;
      case 'redo':if(redo.length){undo.push(structuredClone(s));s=redo.pop();}break;
      case 'reset':record();s=fresh();break;
      case 'part':s.selected=value;document.querySelector('.left').classList.remove('open');break;
      case 'parts':s.tab='parts';s.preview=false;s.mode='model';s.query='';s.selected=current().ids[0];break;
      case 'checks':{
        if(checkMode()&&node.classList.contains('tool'))return report();
        const related=idsForPart(s.selected).find(i=>pending().includes(i));
        return select(related??pending()[0]??openReviews()[0]??s.id);
      }
      case 'issue':return select(+value);
      case 'prev':return cycle(-1);
      case 'next':return cycle();
      case 'choose':s.choices[s.id]=+value;s.after=true;break;
      case 'preview':s.preview=true;s.after=true;s.mode='section';break;
      case 'before':case 'after':s.after=action==='after';break;
      case 'cancel':s.preview=false;s.mode='model';break;
      case 'review':{
        record();
        if(fixed(s.id))delete s.fixes[s.id];else s.fixes[s.id]=0;
        break;
      }
      case 'ignore':case 'apply':{
        record();
        if(action==='apply')s.fixes[s.id]=choice(s.id);else s.ignored.push(s.id);
        s.mode='model';s.preview=false;
        if(!pending().length){select(openReviews()[0]??s.id);return report();}
        toast((action==='apply'?'Fix applied · Checks updated':'Set aside for this project')+' '+btn('undo','Undo',''));
        return select(pending()[0]);
      }
      case 'restore':record();delete s.fixes[s.id];s.ignored=s.ignored.filter(i=>i!==s.id);return select(s.id);
      case 'summary':return report();
      case 'report':{
        const result=pending();
        if(!result.length)return report();
        s.mode='model';select(result[0]);
        toast('Project checked · '+result.length+' open '+(result.length===1?'issue':'issues')+' '+btn('summary','Report',''));
        return;
      }
      case 'resume':return select(pending()[0]??openReviews()[0]??s.id);
      case 'dismiss':return;
      case 'model':case 'section':case 'isolate':s.mode=action;s.camera.zoom=1;break;
      case 'camera':s.camera={azimuth:+value,elevation:+other,zoom:1};break;
      case 'fit':s.camera=fresh().camera;break;
      case 'orbit':case 'select':s.tool=action;break;
      case 'markers':case 'xray':s[action]=!s[action];break;
    }
    render();
  });
  document.addEventListener('toggle',event=>{
    const d=event.target;
    if(d.dataset?.group&&d.isConnected){s.folded[d.dataset.group]=!d.open;save();}
  },true);
  $('query').oninput=event=>{s.query=event.target.value;list();save();};
  document.addEventListener('keydown',event=>{
    if($('report').open||event.target.tagName==='INPUT')return;
    if(event.key==='Escape'){
      if(s.preview){s.preview=false;s.mode='model';render();}
      document.querySelector('.left').classList.remove('open');
    }
    if((event.ctrlKey||event.metaKey)&&event.key.toLowerCase()==='z'){
      event.preventDefault();document.querySelector(event.shiftKey?'[data-do=redo]':'[data-do=undo]').click();
    }
  });
  const rememberCamera=()=>{
    s.camera={azimuth:view.view.azimuth,elevation:view.view.elevation,zoom:view.view.zoom};
    toolbar();save();
  };
  $('vp').addEventListener('wheel',rememberCamera);
  $('vp').addEventListener('pointerup',rememberCamera);
  window.addEventListener('themechange',render);
  hydrateIcons();render();
  if(start==='report')report();
})();
