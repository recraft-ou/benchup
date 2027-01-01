// Orthographic cabinet preview for Assembly. Positions and drilling layouts are in mm.
// The canvas is independent of the sample bench so this page still opens offline.
function cabinetView(canvas) {
  const gl = canvas.getContext("webgl", {antialias:true, alpha:true});
  const ctx = gl ? null : canvas.getContext("2d");
  const rad = Math.PI/180, {sin,cos,min,max} = Math;
  let faces, project, width, height, scale, data, shader, buf;
  const clip = v => [v[0]*2/width-1, 1-v[1]*2/height, -v[2]/5000];
  if(gl) {
    shader=gl.createProgram();
    for (const [kind,source] of [
      [gl.VERTEX_SHADER,`
        attribute vec3 p, tint;
        attribute vec2 uv, span;
        attribute float material;
        varying vec2 st, size;
        varying vec3 paint;
        varying float wood;
        void main(){
          gl_Position=vec4(p,1.);
          st=uv; size=span; paint=tint; wood=material;
        }`],
      [gl.FRAGMENT_SHADER,`
        precision highp float;
        varying vec2 st, size;
        varying vec3 paint;
        varying float wood;
        float hash(float a){return fract(sin(a*31.783)*4375.53);}
        float noise(float u){
          float f=fract(u);
          return mix(hash(floor(u)),hash(floor(u)+1.),f*f*(3.-2.*f));
        }
        void main(){
          vec3 c=paint;
          vec2 d=min(st,size-st);
          float dist=min(d.x,d.y);
          if(wood>0.){
            float x=st.x+wood*159., y=st.y+wood*75.;
            float w=y+3.1*sin(x*.008+y*.047)+1.35*sin(x*.017+y*.09)+7.*noise(y*.022+x*.0008);
            float g=.88+.085*noise(w*.054)+.075*noise(w*.22)+.063*noise(w*.76);
            g+=.025*sin(w*.63+.8*sin(w*1.23));
            c*=g;
            c*=.91+.09*smoothstep(0.,24.,dist);
          }
          if(wood<0.) c*=.9+.16*smoothstep(0.,size.y,st.y);
          c*=.65+.35*smoothstep(.15,1.15,dist);
          gl_FragColor=vec4(c,1.);
        }`]
    ]){
      const sh=gl.createShader(kind);
      gl.shaderSource(sh,source); gl.compileShader(sh);
      if(!gl.getShaderParameter(sh,gl.COMPILE_STATUS)) throw Error(gl.getShaderInfoLog(sh));
      gl.attachShader(shader,sh);
    }
    gl.linkProgram(shader);gl.useProgram(shader);
    buf=gl.createBuffer();gl.bindBuffer(gl.ARRAY_BUFFER,buf);
    let offset=0;
    for(const [key,n] of Object.entries({p:3,tint:3,uv:2,span:2,material:1})){
      const loc=gl.getAttribLocation(shader,key);
      gl.enableVertexAttribArray(loc);gl.vertexAttribPointer(loc,n,gl.FLOAT,false,44,offset*4);offset+=n;
    }
    gl.enable(gl.DEPTH_TEST);gl.depthFunc(gl.LEQUAL);
  }
  function paint(){
    // Depth is also kept for picking a visible part without reading pixels back.
    if(gl){
      gl.viewport(0,0,canvas.width,canvas.height);
      gl.clear(gl.COLOR_BUFFER_BIT|gl.DEPTH_BUFFER_BIT);
      gl.bufferData(gl.ARRAY_BUFFER,new Float32Array(data),gl.DYNAMIC_DRAW);
      gl.drawArrays(gl.TRIANGLES,0,data.length/11);
    } else {
      // Browsers without WebGL use flat colors and a capped software depth buffer.
      // Sorting the boards by center depth would show the runners through the sides.
      const w=canvas.width,h=canvas.height,ratio=w/width;
      const image=ctx.createImageData(w,h),depth=new Float32Array(w*h).fill(-Infinity);
      const pixels=image.data;
      for(const {pts,color} of faces){
        const [a,b,,d]=pts;
        const u=b[0]-a[0],v=b[1]-a[1],m=d[0]-a[0],n=d[1]-a[1],det=u*n-m*v;
        const du=Math.hypot(u,v),dv=Math.hypot(m,n);
        const left=max(0,Math.floor(min(...pts.map(p=>p[0]))*ratio));
        const right=min(w,Math.ceil(max(...pts.map(p=>p[0]))*ratio));
        const top=max(0,Math.floor(min(...pts.map(p=>p[1]))*ratio));
        const bottom=min(h,Math.ceil(max(...pts.map(p=>p[1]))*ratio));
        for(let y=top;y<bottom;y++)for(let x=left;x<right;x++){
          const dx=(x+.5)/ratio-a[0],dy=(y+.5)/ratio-a[1];
          const i=(dx*n-dy*m)/det,j=(dy*u-dx*v)/det;
          if(i<0||j<0||i>1||j>1)continue;
          const pos=y*w+x,z=a[2]+(b[2]-a[2])*i+(d[2]-a[2])*j;
          if(z<depth[pos])continue;
          depth[pos]=z;
          const edge=min(min(i,1-i)*du,min(j,1-j)*dv);
          const shade=edge<.65?178:255;
          for(let k=0;k<3;k++)pixels[4*pos+k]=color[k]*shade;
          pixels[4*pos+3]=255;
        }
      }
      ctx.putImageData(image,0,0);
    }
  }
  function hit(x,y){
    let depth=-Infinity,part=null;
    for(const {pts,id} of faces){
      const [a,b,,d]=pts, dx=x-a[0],dy=y-a[1];
      const u=b[0]-a[0],v=b[1]-a[1],w=d[0]-a[0],h=d[1]-a[1],det=u*h-w*v;
      if(Math.abs(det)<.01) continue;
      const i=(dx*h-dy*w)/det,j=(dy*u-dx*v)/det;
      const z=a[2]+(b[2]-a[2])*i+(d[2]-a[2])*j;
      if(i>=0&&j>=0&&i<=1&&j<=1&&z>depth){ depth=z;part=id; }
    }
    return part;
  }
  function render(s){
    const {cam,part,kind,mode,angle,travel,hinge,pulls,shelf,contact}=s;
    const dark=document.documentElement.dataset.theme==='dark';
    const yaw=cam.yaw*rad,el=cam.pitch*rad;
    width=canvas.clientWidth;height=canvas.clientHeight;
    const ratio=min(devicePixelRatio*1.5,2,gl?2:Math.sqrt(1500000/(width*height)));
    if(!width||!height)return;
    if(canvas.width!==Math.round(width*ratio)||canvas.height!==Math.round(height*ratio)){
      canvas.width=Math.round(width*ratio);canvas.height=Math.round(height*ratio);
    }
    const raw=([x,y,z])=>[x*cos(yaw)+y*sin(yaw),(x*sin(yaw)-y*cos(yaw))*sin(el)-z*cos(el),
      (x*sin(yaw)-y*cos(yaw))*cos(el)+z*sin(el)];
    const a=angle*rad, door=(x,y,z)=>[2+x*cos(a)+y*sin(a),-20-x*sin(a)+y*cos(a),z];
    const moving=part==='door',drawer=part[0]==='d'&&!moving;
    const short=height<480,top=short?42:65,bottom=short?63:128;
    const bounds=[];
    for(const x of [-10,1010]) for(const z of [0,752]) for(const y of [-30,430]) bounds.push(raw([x,y,z]));
    // Use the entire travel range to keep the camera stationary while scrubbing.
    for(const z of [163,728]){
      if(drawer)bounds.push(raw([500,-405,z]),raw([1000,-405,z]));
      else for(let t=0;t<=110;t+=5)bounds.push(raw([498*cos(t*rad),-20-498*sin(t*rad),z]));
    }
    const range=i=>[min(...bounds.map(p=>p[i])),max(...bounds.map(p=>p[i]))];
    const [l,r]=range(0),[u,b]=range(1);
    scale=min(width*.88/(r-l),(height-top-bottom)*.9/(b-u))*cam.zoom;
    project=p=>{const [x,y,z]=raw(p);return [width/2+(x-(r+l)/2)*scale,top+(height-bottom-top)/2+(y-(b+u)/2)*scale,z]};
    const point=p=>project(p).slice(0,2).join(',');
    const path=pts=>pts.map(point).join(' ');
    faces=[];data=[];
    let seed=0;
    // Box faces use the longest board axis for grain and bevel shading.
    const box=(id,x,y,z,w,d,h,hex,xf=null,grain=true)=>{
      const color=[16,8,0].map(n=>((hex>>n)&255)/255);
      const corners=Array.from({length:8},(_,i)=>{
        const xyz=[x+(i&1?w:0),y+(i&2?d:0),z+(i&4?h:0)];
        return project(xf?xf(...xyz):xyz);
      });
      const mat=grain?++seed:-1;
      for(const [ids,L,H,lit] of [
        [[0,1,5,4],w,h,1],[[3,2,6,7],w,h,.87],[[2,0,4,6],d,h,.90],
        [[1,3,7,5],d,h,.8],[[4,5,7,6],w,d,1.12],[[2,3,1,0],w,d,.65]
      ]){
        const pts=ids.map(i=>corners[i]);
        const tint=color.map(v=>v*lit*(dark?.89:1));
        const [p,q,,r]=pts;
        if((q[0]-p[0])*(r[1]-p[1]) >= (r[0]-p[0])*(q[1]-p[1]))continue;
        faces.push({id,pts,color:tint});
        if(!gl)continue;
        const span=L>=H?[L,H]:[H,L];
        for(const i of [0,1,2,2,3,0]){
          const uv=[i===1||i===2?L:0,i>1?H:0];
          data.push(...clip(pts[i]),...tint,...(L>=H?uv:uv.reverse()),...span,mat);
        }
      }
    };
    const oak=0xd7a66d,light=0xe3b77e,inner=0xb68350,steel=0xb3b9bc,black=0x373637;
    const metal=(id,x,y,z,w,d,h,c=steel,xf)=>box(id,x,y,z,w,d,h,c,xf,false);
    // Raised plinth and four feet.
    for(const x of [52,900]) for(const y of [40,340])box(null,x,y,0,48,48,144,0x8c5b3c);
    for(const y of [49,350])box(null,97,y,86,809,30,58,0x99623f);
    for(const x of [60,910])box(null,x,85,86,28,260,58,0x835133);
    box(null,0,2,144,1000,412,22,oak);
    box(null,18,396,166,964,16,562,0x96683f);
    for(const x of [0,491,982])box(null,x,2,166,18,412,562,oak);
    box(null,-6,-24,728,1012,442,24,0xd6a36a);
    box('shelf',20,14,shelf.height,469,379,18,0xc2915e);
    for(const x of [18,481])for(const y of [38,351])metal('shelf',x,y,shelf.height-8,10,9,8);
    for (const z of [353,539])metal(null,501,-1,z,498,2,2,0x533620);
    const handle=(id,x,y,z,vertical,xf)=>{
      const {span,reach,finish}=pulls[id],c=finish?black:0xc6994d;
      const put=(i,j,k,w,d,h,col)=>metal(id,x+i,y+j,z+k,w,d,h,col,xf);
      for(const sign of [-1,1]){
        const delta=span/2*sign;
        put((vertical?0:delta)-6,-reach+7,(vertical?delta:0)-6,12,reach-6,12,c);
      }
      put(vertical?-6:-span/2-12,-reach,vertical?-span/2-12:-6,vertical?12:span+24,10,vertical?span+24:12,c);
      put(vertical?-6:-span/2-12,-reach-.2,vertical?-span/2-12:3,vertical?2:span+24,1,vertical?span+24:2,finish?0x64636a:0xffda8b);
    };
    for(let i=0;i<3;i++){
      const id='d'+i,z=541-i*186,ext=part===id?travel:0;
      const yy=2-ext;
      box(id,527,yy,z+12,436,353,12,inner);
      box(id,527,yy+338,z+24,436,15,119,light);
      for(const x of [527,948]){
        box(id,x,yy,z+24,15,338,119,0xe3ba86);
        const sx=x===527?513:963;
        metal(id,sx,yy,z+52,14,350,36);
        metal(id,sx-1,yy+9,z+62,16,331,13,0x666e75);
        metal(id,sx-2,yy+14+ext*.48,z+65,18,331,6,0xd0d3cd);
      }
      box(id,502,yy-22,z,496,18,184,i===1?0xd1a06a:oak);
      handle(id,750,yy-22,z+92,false);
    }
    box('door',0,0,169,496,18,556,0xd6a26a,door);
    handle('door',448,0,447,true,door);
    const hinges=Array.from({length:hinge.count},(_,i)=>169+hinge.bottom+i*(556-hinge.bottom-hinge.top)/(hinge.count-1));
    for(const z of hinges){
      metal('door',18,12,z-24,6,48,48,0x82878b);
      metal('door',24,22,z-16,7,29,32);
      metal('door',20,18,z-27,26,4,54,steel,door);
      metal('door',14,21,z-15,26,9,30,0x81868b,door);
      const armStart=-1-20*sin(a);
      metal('door',19,armStart,z-9,14,45-armStart,18,0xbec2c4);
      metal('door',22,armStart+2,z+9,8,35-armStart,2,0xedece4);
      metal('door',22,8,z-3,12,8,6,black);
    }
    paint();
    const accent=dark?'#ff7d61':'#d63b32',dim=dark?'#dbc9a9':'#856d50';
    const line=(pts,c=accent,extra='')=>`<polyline points="${path(pts)}" fill="none" stroke="${c}" stroke-width="1.6" stroke-linejoin="round" ${extra}/>`;
    const rect=(x,y,z,w,d)=>[[x,y,z],[x+w,y,z],[x+w,y+d,z],[x,y+d,z],[x,y,z]];
    let floor='<defs><filter id="shadow" x="-50%" y="-50%" width="200%" height="200%"><feGaussianBlur stdDeviation="'+(scale*25)+'"/></filter></defs>';
    for(let i=-3000;i<=3000;i+=100){
      const opt='opacity="'+(i%500===0?.125:.055)+'" style="stroke-width:1"';
      floor+=line([[i,-3000,0],[i,3000,0]],dim,opt)+line([[-3000,i,0],[3000,i,0]],dim,opt);
    }
    const shadow=(pts,alpha)=>`<polygon points="${path(pts)}" fill="${dark?'#000':'#422f19'}" opacity="${alpha}" filter="url(#shadow)"/>`;
    floor+=shadow(rect(25,10,0,954,400),dark?.66:.20)+shadow([door(0,-9,0),door(490,-9,0),door(490,40,0),door(0,40,0)],.13);
    for(const x of [52,900])for(const y of [40,340])floor+=shadow(rect(x-13,y-15,0,76,78),.25);
    let over='';
    function dot(p,c=accent,r=5){
      const [x,y]=project(p);
      return `<circle cx="${x}" cy="${y}" r="${r+5}" fill="${c}" opacity=".2"/><circle cx="${x}" cy="${y}" r="${r}" fill="${c}" stroke="white" stroke-width="1.6"/>`;
    }
    function label(p,text,dx,dy,c='var(--ink)'){
      let [x,y]=project(p);const w=text.length*6.6+20;
      const X=max(w/2+6,min(width-w/2-6,x+dx)),Y=max(65,min(height-bottom-8,y+dy));
      return `<path d="M${x},${y} L${X},${Y}" stroke="${c}" opacity=".65" stroke-width="1"/><rect x="${X-w/2}" y="${Y-12}" width="${w}" height="24" fill="var(--glass-strong)" stroke="var(--line-strong)" rx="7"/><text x="${X}" y="${Y+4}" text-anchor="middle" font-size="12" font-weight="500" fill="${c}">${text}</text>`;
    }
    if(moving){
      const arc=t=>[2+496*cos(t*rad),-20-496*sin(t*rad),152];
      const sweep=t=>Array.from({length:49},(_,i)=>arc(i*t/48));
      const active=angle>=contact-.02;
      const edge=cos(yaw+a)>0?0:18;
      over+=line([[0,169],[496,169],[496,725],[0,725],[0,169]].map(([x,z])=>door(x,edge,z)));
      if(s.path){
        const sector=[[2,-20,152],...sweep(min(hinge.limit,contact))];
        floor+=`<polygon points="${path(sector)}" fill="${accent}" opacity=".09"/>`;
        over+=line(sweep(hinge.limit),accent,'stroke-dasharray="5 5" opacity=".8"');
        over+=line(sweep(angle))+dot(arc(angle));
        if(cam.pitch>6)over+=label(arc(angle*.52),Math.round(angle)+'°',10,30,accent);
      }
      if(mode==='motion'){
        const wall=[[-100,-540,0],[-100,410,0],[-100,410,806],[-100,-540,806],[-100,-540,0]];
        floor+=`<polygon points="${path(wall)}" fill="${active?accent:dim}" opacity=".12"/>`+line(wall,active?accent:dim,'stroke-dasharray="5 4" opacity=".65"');
        const p=door(454,-pulls.door.reach,447);
        if(active)over+=dot(p,accent,7)+label(p,'Pull hits wall',-65,-46,accent);
        else over+=label(wall[3],'Side wall',0,-23);
      } else if(kind==='hinge'){
        hinges.forEach((z,i)=>{
          const p=[25,0,z];over+=dot(p);
          if(i===hinges.length-1&&cam.pitch<70)over+=label(p,'Top hinge',-58,-48);
        });
      } else over+=dot(door(448,-pulls.door.reach,447));
    } else if(drawer){
      const z=541-Number(part[1])*186,y=-20-travel;
      over+=line([[502,y,z],[998,y,z],[998,y,z+184],[502,y,z+184],[502,y,z]]);
      if(s.path){
        const p=[1000,y,z+86];over+=line([[1000,-20,z+86],p],accent,'stroke-dasharray="5 4"')+dot(p)+label(p,Math.round(travel)+' mm',62,26,accent);
      }
      if(kind==='pull')over+=dot([750,y-pulls[part].reach,z+92]);
    } else {
      over+=line(rect(20,14,shelf.height+18,469,379));
      for(const x of [22,486])for(const y of [38,351])over+=dot([x,y,shelf.height-4]);
    }
    document.querySelector('#floor').innerHTML=floor;
    document.querySelector('#guides').innerHTML=over;
  }
  return {render,hit};
}
