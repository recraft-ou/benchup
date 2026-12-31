// Decorative only. The editor has its own canvas and owns the loading overlay.
(() => {
  const figure = document.getElementById("loading-joint");
  if (!figure || !figure.isConnected) return;
  const canvas = figure.querySelector("canvas");
  const shadows = figure.querySelectorAll("i");
  const gl = canvas.getContext("webgl2", { antialias: true, powerPreference: "low-power" });
  if (!gl) {
    figure.remove();
    return;
  }
  const { PI: pi, cos, sin } = Math;

  // Three dovetails on perpendicular boards. Each pair of heights gives the
  // outer and inner edges of a sloping face across the board thickness.
  const L = 2.48,
    T = 0.52,
    H = 1.68,
    pitch = H / 3,
    bevel = 0.003;
  const data = [];
  const sub = (a, b) => a.map((v, i) => v - b[i]),
    dot = (a, b) => a.reduce((s, x, i) => s + x * b[i], 0);
  const cross = (a, b) => [
    a[1] * b[2] - a[2] * b[1],
    a[2] * b[0] - a[0] * b[2],
    a[0] * b[1] - a[1] * b[0],
  ];
  function quad(k, a, b, c, d, dir) {
    const n = cross(sub(b, a), sub(c, a)),
      m = Math.hypot(...n) * (dot(n, dir) < 0 ? -1 : 1);
    const normal = n.map((x) => x / m);
    for (const p of [a, b, c, a, c, d]) data.push(...p, ...normal, k);
  }
  function slab(k, x0, x1, y0, y1, z0, z1, skip = "") {
    const p = (a, b, c) => [a ? x1 : x0, (b ? y1 : y0)[a], c ? z1 : z0];
    const a = p(0, 0, 0),
      b = p(1, 0, 0),
      c = p(1, 1, 0),
      d = p(0, 1, 0),
      e = p(0, 0, 1),
      f = p(1, 0, 1),
      g = p(1, 1, 1),
      h = p(0, 1, 1);
    if (!skip.includes("f")) quad(k, a, b, c, d, [0, 0, -1]);
    if (!skip.includes("b")) quad(k, e, f, g, h, [0, 0, 1]);
    if (!skip.includes("l")) quad(k, a, d, h, e, [-1, 0, 0]);
    if (!skip.includes("r")) quad(k, b, c, g, f, [1, 0, 0]);
    if (!skip.includes("u")) quad(k, d, c, g, h, [0, 1, 0]);
    if (!skip.includes("d")) quad(k, a, b, f, e, [0, -1, 0]);
  }
  const zero = [0, 0],
    hiY = [H, H];
  slab(0, T, L, zero, hiY, 0, T, "l");
  slab(1, 0, T, zero, hiY, T, L, "f");
  let prev = zero;
  function pin(lo, hi) {
    slab(1, 0, T, lo, hi, 0, T, "b");
    quad(0, [T, lo[1], 0], [T, hi[1], 0], [T, hi[1], T], [T, lo[1], T], [-1, 0, 0]);
  }
  for (let i = 0; i < 3; i++) {
    const c = pitch * (i + 0.5),
      lo = [c - 0.182, c - 0.103],
      hi = [c + 0.182, c + 0.103];
    const inset = (p, s) => p.map((y) => y + s * bevel);
    slab(0, 0, T, inset(lo, 1), inset(hi, -1), 0, T, "r");
    quad(1, [0, lo[0], T], [T, lo[1], T], [T, hi[1], T], [0, hi[0], T], [0, 0, -1]);
    pin(prev, lo);
    prev = hi;
  }
  pin(prev, hiY);
  // Orthographic camera in CSS pixels. Board 1 travels along the Z axis.
  const vertex = `#version 300 es
precision highp float;
layout(location=0) in vec3 point;
layout(location=1) in vec3 normal;
layout(location=2) in float board;
uniform vec3 right, up, eye;
uniform vec2 center;
uniform float separation;
out vec3 P,N;
flat out float B;
void main(){
 vec3 q=point+vec3(0.,0.,board*separation);
 vec2 uv=vec2(dot(q,right),dot(q,up))-center;
 gl_Position=vec4(uv*vec2(2.*62./320.,2.*62./245.),-dot(q,eye)*.15,1.);
 P=point;N=normal;B=board;
}`;
  // Evaluate the distance to each board for bevel normals and contact shadows.
  // Sample grain in local board coordinates so it follows the moving pieces.
  const fragment = `#version 300 es
precision highp float;
in vec3 P,N;
flat in float B;
uniform vec3 eye,light;
uniform float separation;
uniform sampler2D noiseMap;
out vec4 outColor;
float noise2(vec2 p){return texture(noiseMap,p/256.).x-.5;}
float sat(float x){return clamp(x,0.,1.);}
float dist(vec3 p,float wood){
 float d=abs(mod(p.y,.56)-.28)-.182+.079*p.x/.52;

 float inner=wood<.5?min(.52-p.x,d+.003):min(.52-p.z,-d);
 vec3 sz=wood<.5?vec3(2.48,1.68,.52):vec3(.52,1.68,2.48);
 vec3 box=max(-p,p-sz);
 return max(max(box.x,box.y),max(box.z,inner));
}
vec3 norm(vec3 p){
 vec2 t=vec2(.021,0.);
 vec3 n=vec3(dist(p+t.xyy,B)-dist(p-t.xyy,B),dist(p+t.yxy,B)-dist(p-t.yxy,B),dist(p+t.yyx,B)-dist(p-t.yyx,B));
 return normalize(n+.003*N);
}
float woodPattern(vec3 pt,vec3 normal){
 vec3 p=B<.5?pt:pt.zyx+vec3(1.1,5.7,1.5);
 float u=p.x;
 float v=p.y+0.026*sin(u*3.1+p.y*4.)+.008*sin(u*6.+1.8*p.z);
 float w=p.z+.025*sin(u*2.2+p.y*1.9);
 float q=length(vec2(v+.38-6.25*B,(w-.88-1.5*B)*.80));
 q+=.020*noise2(vec2(u*1.55,q*3.2))+.004*noise2(vec2(u*4.7,q*17.));
 float ring=q*13.+.15*sin(35.*q)+.33*noise2(vec2(q*6.,u*1.2));
 float band=sin(ring*6.283);
 float grain=0.062*noise2(vec2(u*1.8,q*25.))+.042*noise2(vec2(u*6.,q*95.))+.05*noise2(vec2(u*26.,q*250.));
 float late=pow(max(0.,band),6.);
 grain+=.029*band-.084*late+.016;
 float pore=noise2(vec2(u*19.,q*280.));
 grain-=.067*smoothstep(.25,.49,pore);
 float endGrain=abs(dot(normal,B<.5?vec3(1.,0.,0.):vec3(0.,0.,1.)));
 grain+=endGrain*(-.091+.068*noise2(vec2(v,w)*146.)-.023*late);
 return grain;
}
void main(){
 if(dot(N,eye)<-.001) discard;
 vec3 n=norm(P);
 vec3 other=P+vec3(0.,0.,(B*2.-1.)*separation);
 float d1=max(0.,dist(other,1.-B));
 float a=.16*exp(-d1*7.)+.19*exp(-d1*44.);
 float shadow=1.;
 for(int i=1;i<=5;i++){
   float len=.048*float(i*i);
   float d=dist(other+light*len,1.-B);
   shadow=min(shadow,sat(.57+d/(len*.91)));
 }
 float g=woodPattern(P,N);
 vec3 col=mix(vec3(.879,.689,.461),vec3(.533,.315,.201),B);
 col*=1.+g*(1.04+B*.62);
 float key=max(0.,dot(n,light));
 float sky=n.y*.5+.5;
 float diffuse=.563+.315*sky+.344*key*(.38+.62*shadow);
 float spec=.143*pow(sat(dot(n,normalize(eye+light))),26.);
 float rim=.12*pow(1.-sat(dot(n,eye)),4.);
 vec3 c=col*diffuse*(1.-a)+vec3(.97,.89,.76)*(spec+rim);
 c+=vec3(.05,.026,.013)*max(0.,-dot(n,light));
 outColor=vec4(c,1.);
}`;
  function setup() {
    const prog = gl.createProgram();
    for (const [kind, source] of [
      [gl.VERTEX_SHADER, vertex],
      [gl.FRAGMENT_SHADER, fragment],
    ]) {
      const sh = gl.createShader(kind);
      gl.shaderSource(sh, source);
      gl.compileShader(sh);
      if (!gl.getShaderParameter(sh, gl.COMPILE_STATUS)) throw Error(gl.getShaderInfoLog(sh));
      gl.attachShader(prog, sh);
      gl.deleteShader(sh);
    }
    gl.linkProgram(prog);
    if (!gl.getProgramParameter(prog, gl.LINK_STATUS)) throw Error(gl.getProgramInfoLog(prog));
    gl.useProgram(prog);
    const vao = gl.createVertexArray();
    gl.bindVertexArray(vao);
    gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer());
    gl.bufferData(gl.ARRAY_BUFFER, new Float32Array(data), gl.STATIC_DRAW);
    for (let i = 0; i < 3; i++) {
      gl.enableVertexAttribArray(i);
      gl.vertexAttribPointer(i, i === 2 ? 1 : 3, gl.FLOAT, false, 28, i * 12);
    }
    let seed = 22186;
    const pixels = Uint8Array.from({ length: 65536 }, () => {
      seed = (Math.imul(seed, 1664525) + 1013904223) | 0;
      return seed >>> 24;
    });
    gl.bindTexture(gl.TEXTURE_2D, gl.createTexture());
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.R8, 256, 256, 0, gl.RED, gl.UNSIGNED_BYTE, pixels);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
    gl.enable(gl.DEPTH_TEST);
    const u = Object.fromEntries(
      ["eye", "up", "right", "light", "separation", "center"].map((n) => [
        n,
        gl.getUniformLocation(prog, n),
      ]),
    );
    return (right, up, eye, center, gap) => {
      gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);
      gl.uniform3fv(u.eye, eye);
      gl.uniform3fv(u.up, up);
      gl.uniform3fv(u.right, right);
      gl.uniform3fv(
        u.light,
        up.map((x, i) => x * 0.66 + eye[i] * 0.54 - right[i] * 0.52),
      );
      gl.uniform2fv(u.center, center);
      gl.uniform1f(u.separation, gap);
      gl.drawArrays(gl.TRIANGLES, 0, data.length / 7);
    };
  }

  let draw;
  try {
    draw = setup();
  } catch (error) {
    console.warn("BenchUp loading illustration:", error);
    figure.remove();
    gl.getExtension("WEBGL_lose_context")?.loseContext();
    return;
  }
  function pose(angle, elev, gap) {
    const right = [-cos(angle), 0, sin(angle)],
      up = [sin(elev) * sin(angle), cos(elev), sin(elev) * cos(angle)],
      eye = [-cos(elev) * sin(angle), sin(elev), -cos(elev) * cos(angle)];
    // Smooth centering as the two boards travel on their common axis.
    const mid = [1.01, H / 2, 1.01 + gap * 0.5],
      center = [dot(mid, right), dot(mid, up) + 0.105];
    draw(right, up, eye, center, gap);
    for (let i = 0; i < 2; i++) {
      const p = i ? [T / 2, -0.12, L / 2 + gap] : [L / 2, -0.12, T / 2],
        x = 160 + (dot(p, right) - center[0]) * 62 + 3,
        y = 122.5 - (dot(p, up) - center[1]) * 62 + 3;
      const dx = right[i * 2],
        dy = -up[i * 2],
        a = Math.atan2(dy, dx),
        s = Math.hypot(dx, dy);
      const w = 62 * L * s + 10,
        h = 23 / s + 4;
      shadows[i].style.cssText = `width:${w}px; height:${h}px; left:${x - w / 2}px;
        top:${y - h / 2}px; transform:rotate(${a}rad)`;
    }
  }
  function smooth(v) {
    v = Math.max(0, Math.min(1, v));
    return v * v * v * (v * (v * 6 - 15) + 10);
  }
  function render(t, stationary = false) {
    const a = 2 * pi * t,
      offset = 0.13 * 2 * pi;
    const open = smooth(t / 0.14) * (1 - smooth((t - 0.169) / 0.167));
    const gap = stationary ? 0 : 1.14 * open;
    const angle = stationary ? 0.89 : 1.17 - a + 0.81 * (sin(a - offset) + sin(offset));
    pose(angle, stationary ? 0.49 : 0.48 + 0.055 * sin(a * 2 - 0.8), gap);
  }
  // Begin with the joint open, even on a fast connection. Never slow down
  // startup to complete a cycle. A reduced-motion view needs only one draw.
  const reduced = matchMedia("(prefers-reduced-motion: reduce)");
  const start = performance.now();
  let last = -Infinity;
  let frame;
  function animate(now) {
    if (reduced.matches || now - last >= 1000 / 45 - 1) {
      render(((now - start) / 12000 + 0.15) % 1, reduced.matches);
      last = now;
    }
    if (!reduced.matches) frame = requestAnimationFrame(animate);
  }
  function restart() {
    cancelAnimationFrame(frame);
    animate(performance.now());
  }
  // Rust either removes the overlay or replaces its contents with a GPU
  // error. Stop also on download failure or loss of this WebGL context.
  const bar = document.getElementById("loading-progress");
  const observer = new MutationObserver(() => {
    if (!figure.isConnected || bar.hidden) stop();
  });
  function stop() {
    observer.disconnect();
    cancelAnimationFrame(frame);
    reduced.removeEventListener("change", restart);
    canvas.removeEventListener("webglcontextlost", stop);
    figure.remove();
    if (!gl.isContextLost()) gl.getExtension("WEBGL_lose_context")?.loseContext();
  }
  observer.observe(document.body, { childList: true });
  observer.observe(document.getElementById("loading"), { childList: true });
  observer.observe(bar, { attributes: true, attributeFilter: ["hidden"] });
  canvas.addEventListener("webglcontextlost", stop);
  reduced.addEventListener("change", restart);
  if (bar.hidden) stop();
  else restart();
})();
