// Lid study. Quad renderer and offline fallback adapted from the Assembly prototype.
function lidView(canvas) {
  const gl = canvas.getContext("webgl", {antialias:true, alpha:true});
  const ctx = gl ? null : canvas.getContext("2d");
  const rad = Math.PI/180, {sin,cos,min,max} = Math;
  let groundKey,faces, project, width, height, scale, data, shader, buf;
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
            float x=st.x*2.8+wood*159., y=st.y*3.6+wood*75.;
            float w=y+3.1*sin(x*.008+y*.047)+1.35*sin(x*.017+y*.09)+7.*noise(y*.022+x*.0008);
            float g=.85+.105*noise(w*.054)+.09*noise(w*.22)+.093*noise(w*.76);
            g+=.025*sin(w*.63+.8*sin(w*1.23));
            c*=g;
            c*=.89+.11*smoothstep(0.,8.,dist);
          }
          if(wood<0.) c*=.9+.16*smoothstep(0.,size.y,st.y);
          c*=.65+.35*smoothstep(.04,.60,dist);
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
    const {panelsUI,choosing}=s;
    const {cam,angle,edge,step,limit}=s, W=edge<2?300:200,D=500-W, offset=[0,180,-90,90][edge];
    const dark=document.documentElement.dataset.theme==='dark';
    const yaw=(cam.yaw+offset)*rad,el=cam.pitch*rad;
    width=canvas.clientWidth;height=canvas.clientHeight;
    const ratio=min(devicePixelRatio*1.15,2,gl?2:Math.sqrt(1500000/(width*height)));
    if(!width||!height)return;
    if(canvas.width!==Math.round(width*ratio)||canvas.height!==Math.round(height*ratio)){
      canvas.width=Math.round(width*ratio);canvas.height=Math.round(height*ratio);
    }
    const raw=([x,y,z])=>[x*cos(yaw)+y*sin(yaw),(x*sin(yaw)-y*cos(yaw))*sin(el)-z*cos(el),
      (x*sin(yaw)-y*cos(yaw))*cos(el)+z*sin(el)];
    const lift=(x,y,z,t=angle*rad)=>[x,D+(y-D)*cos(t)+(z-121.5)*sin(t),121.5+(D-y)*sin(t)+(z-121.5)*cos(t)];
    const tiny=height<480,top=tiny?43:62,bottom=tiny?53:height<710?100:124;
    const bounds=[];
    for(const x of [0,W]) for(const y of [0,D]){
      bounds.push(raw([x,y,0]),raw([x,y,120]));
      if(choosing)continue;
      if(s.fitPose)bounds.push(raw(lift(x,y,175)));
      else for(let t=0;t<=110;t+=5)bounds.push(raw(lift(x,y,140,t*rad)));
    }
    const range=i=>[min(...bounds.map(p=>p[i])),max(...bounds.map(p=>p[i]))];
    const [l,r]=range(0),[u,b]=range(1);
    scale=choosing?min((width-min(246,width*.35))/(r-l),(height-2*min(149,height*.28))/(b-u)):
      min(width*.78/(r-l),(height-top-bottom)*.9/(b-u))*cam.zoom;
    project=p=>{const [x,y,z]=raw(p);return [width/2+(x-(r+l)/2)*scale,(choosing?height/2:top+(height-bottom-top)/2)+(y-(b+u)/2)*scale,z]};
    const point=p=>project(p).slice(0,2).join(',');
    const path=pts=>pts.map(point).join(' ');
    faces=[];data=[];
    let seed=0;
    // Box faces use the longest board axis for grain and bevel shading.
    const box=(id,x,y,z,w,d,h,hex,xf=null,grain=true)=>{
      if(panelsUI&&grain&&Number.isInteger(id)){
        if(id===s.highlight)hex=0xff805b;
        else if(choosing)hex=0xc4976c;
      }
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
        const tint=color.map(v=>v*lit*(dark?.94:1));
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
    // Panels overlap only at alternating fingers. Each finish stays with its panel.
    const ends=edge<2, front=s.stock?.front??(ends?0xb57b4b:0xdca06a),side=s.stock?.side??(ends?0xe0ad77:0xb57b4b);
    box('base',12,12,6,W-24,D-24,6,0xa87448);
    const wall=(horizontal,x,y)=>panelsUI?(horizontal?(y?0:1):(x?3:2)):(horizontal&&y?'fixed':'base');
    for(const y of [0,D-12])box(wall(true,0,y),12,y,0,W-24,12,120,front);
    for(const x of [0,W-12])box(wall(false,x,0),x,12,0,12,D-24,120,side);
    for(let i=0;i<8;i++)for(const x of [0,W-12])for(const y of [0,D-12])
      box(panelsUI?wall(i%2,x,y):'base',x,y,i*15,12,12,15,(i+Number(ends))%2?0x96603b:0xcd945b);
    const brass=s.finish===0,metal=brass?0xe6b95c:0xcbd1d6,shadow=brass?0x916629:0x757c84;
    if(choosing){ /* Expose the four mounting faces. */ }
    else if(s.empty)box('lid',0,0,123,W,D,17,0xe6b77e);
    else {
      box('lid',0,0,123,W,D,17,s.stock?.lid??0xe6b77e,lift);
      // Two leaves on opposite faces of the joint, with a common barrel.
      for(const x of centers()){
        for(const [id,z,xf] of [['fixed',120,null],['lid',121.5,lift]]){
          box(id,x-15,D-11,z,30,10,1.48,metal,xf,false);
          for(const dx of [-9,9])box(id,x+dx-1.3,D-7.3,z+(xf?-.2:1.45),2.6,2.6,.25,shadow,xf,false);
        }
        for(let j=0;j<5;j++){
          box('hinge',x-15+6*j,D-2.3,119.2,5.8,4.6,4.6,j%2?metal:shadow,null,false);
          box('hinge',x-15+6*j,D-2.6,121,5.8,.4,1,0xffdf97,null,false);
        }
      }
    }
    s.drawHardware?.(box,lift);
    paint();
    const floor=document.getElementById('floor'),guide=document.getElementById('guide');
    const accent='var(--accent)',ink='var(--ink)',bg='var(--panel)';
    const line=(pts,c,w=1,prop='')=>`<polyline points="${path(pts)}" stroke="${c}" stroke-linejoin="round" stroke-linecap="round" stroke-width="${w}" fill="none" ${prop}/>`;
    const dot=(p,r,c=accent)=>{let [x,y]=project(p);return `<circle cx="${x}" cy="${y}" r="${r}" fill="${c}" stroke="#fff" stroke-width="1.5"/>`};
    const label=(p,txt,dx,dy,col=ink)=>{
      const [x,y]=project(p),w=txt.length*6.7+18,X=max(w/2+4,min(width-w/2-4,x+dx)),Y=max(top+6,min(height-bottom-4,y+dy));
      return `<path d="M${x} ${y} L${X} ${Y}" stroke="${col}" opacity=".85"/><rect x="${X-w/2}" y="${Y-12}" width="${w}" height="24" rx="6" fill="${bg}" stroke="var(--line-strong)"/><text x="${X}" y="${Y+4}" text-anchor="middle" font-size="12" font-weight="550" fill="${col}">${txt}</text>`;
    };
    const outline=[[0,0,0],[W,0,0],[W,D,0],[0,D,0]];
    const key=[width,height,scale,edge,yaw,el,s.grid,dark].join();
    if(key!==groundKey){
      groundKey=key;
      let grid='';
      if(s.grid && cam.pitch>2){
        for(let i=-40;i<=40;i++){
          const n=i*25, alpha=i%4?'.052':'.105',c=dark?'#eee9dc':'#786f60';
          grid+=line([[n,-1000,0],[n,1000,0]],c,1,`opacity="${alpha}"`)+line([[-1000,n,0],[1000,n,0]],c,1,`opacity="${alpha}"`);
        }
      }

      floor.innerHTML=grid+`<defs><filter id="soft" x="-50%" y="-50%" width="200%" height="200%"><feGaussianBlur stdDeviation="${12*scale}"/></filter></defs><polygon points="${path(outline)}" filter="url(#soft)" fill="#100902" opacity="${dark?.87:.28}"/>`;
    }
    const hinge=x=>[x,D,121.5], tip=t=>lift(sin(yaw)>=0?W:0,0,131.5,t*rad);
    let out='';
    if(choosing){
      out=panelsUI.targets(project,width,height,W,D);
    }else if(s.empty){
      out=line([...outline,outline[0]].map(([x,y])=>[x,y,140]),accent,2);
    }else{
      const curve=(a,b)=>Array.from({length:61},(_,i)=>tip(a+(b-a)*i/60));
      const corners=outline.map(([x,y])=>lift(x,y,123));
      if(s.path){
        out+=line(curve(0,limit),accent,1.6,'stroke-dasharray="4 5"');
        out+=line(curve(0,angle),accent,2);
        out+=dot(tip(0),3);
      }
      if(!s.saved||s.selected)out+=line([...corners,corners[0]],accent,1.35);
      if(!s.saved&&step!==3){
        out+=line([hinge(0),hinge(W)],accent,2.4);
        for(const x of centers())out+=dot(hinge(x),4.6);
        if(panelsUI&&step===0)out+=panelsUI.targets(project,width,height,W,D);
        else if(!tiny&&step===0)out+=label(hinge(W*.5),['Axe arrière','Axe avant','Axe gauche','Axe droit'][edge],0,32);
        if(step===1&&!tiny)for(const x of centers())out+=label(hinge(x),Math.min(x,W-x)+' mm',0,-36);
      }
      if(s.path||step===0)out+=label(tip(angle),Math.round(angle)+'°',sin(yaw)>=0?38:-38,-18,accent)+dot(tip(angle),6);
      if(s.shelf&&step===3){
        const z=121.5+155;
        const plane=outline.map(([x,y])=>[x,y,z]);
        out+=`<polygon points="${path(plane)}" fill="#e7ac47" fill-opacity=".09" stroke="#d5a457" stroke-dasharray="5 4"/>`+label(plane[0],'Tablette',0,-28,'var(--warn-ink)');
      }
    }
    if(!tiny&&width>450){
      const x=width-45,y=height-55;
      const axis=(d,c,t)=>{
        const a=raw(d),X=x+a[0],Y=y+a[1];
        return `<path d="M${x} ${y} L${X} ${Y}" stroke="${c}" stroke-width="1.6"/><circle cx="${X}" cy="${Y}" r="8" fill="${c}"/><text x="${X}" y="${Y+3}" font-size="9" fill="white" text-anchor="middle">${t}</text>`;
      };
      let a=offset*rad;
      out+=axis([27*cos(a),27*sin(a),0],'#bd5643','X')+axis([-27*sin(a),27*cos(a),0],'#649155','Y')+axis([0,0,27],'#528ec2','Z');
    }
    guide.innerHTML=out+(s.overlay?.(project,lift)??"");
    handle=choosing?[-100,-100]:project(tip(angle));
  }
  let handle=[];
  return {render,hit:(x,y)=>Math.hypot(x-handle[0],y-handle[1])<15?'lid':hit(x,y)};
}
