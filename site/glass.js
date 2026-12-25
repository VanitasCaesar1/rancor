// Liquid glass, drawn by the graphics card. Two passes: the desktop (two worlds, and the claw marks between them),
// then the glass, which bends what the first pass has drawn. All sizes are CSS pixels, y grows downwards.
const VERT = `#version 300 es
void main(){ vec2 p = vec2((gl_VertexID<<1)&2, gl_VertexID&2); gl_Position = vec4(p*2.-1., 0, 1); }`;

const WORLD = `#version 300 es
precision highp float;
uniform vec2 R; uniform float T; uniform vec2 P; uniform sampler2D M;
uniform vec3 A[5]; uniform vec3 B[5]; uniform vec2 K; uniform vec4 Z; uniform float ZA; uniform float ZB;
out vec4 o;
vec3 pal(vec3 c[5], float t){ t = clamp(t,0.,1.)*4.; int i = int(min(t,3.)); return mix(c[i], c[i+1], smoothstep(0.,1.,t-float(i))); }
// Sheets of coloured glass-paper, each lying on the one before and throwing a shadow on it.
vec3 world(vec3 c[5], float seed, vec2 q){
  if (seed < 0.) return mix(c[0], c[1], q.y+.5) + .03*sin(q.x*1.7);
  float a = -.62 + .22*sin(seed*1.7);
  vec2 p = mat2(cos(a),-sin(a),sin(a),cos(a))*q;
  float px = 1.6/R.y;
  vec3 col = pal(c, .12 + .2*(p.y+.5));
  for (int i=0;i<8;i++){
    float f = float(i), s1 = seed*3.1+f*1.93;
    float x = p.x + P.x*.012*f, w = .9+.5*sin(s1*2.7);
    float e = .74 - f*.2 + P.y*.01*f
      + .15*sin(x*1.5*w + s1 + T*.11*(1.+.3*f)) + .055*sin(x*3.7 - s1*1.6 - T*.17) + .012*sin(x*9. + s1*4. + T*.3);
    float slope = cos(x*1.5*w + s1 + T*.11*(1.+.3*f));
    float s = e - p.y;
    col *= 1. - .55*exp(min(s,0.)*17.);
    float tone = .5 + .42*sin(f*2.35 + seed*1.3) + .16*slope - s*1.05;
    vec3 sh = pal(c, tone) + pal(c,1.)*.34*exp(-max(s,0.)*42.);
    col = mix(col, sh, smoothstep(-px, px, s));
  }
  return col;
}
float box(vec2 p, vec2 b){ vec2 d = abs(p)-b; return length(max(d,0.)); }
void main(){
  vec2 uv = gl_FragCoord.xy/R, q = (gl_FragCoord.xy-.5*R)/R.y;
  float m = texture(M, uv).r, soft = textureLod(M, uv + vec2(-.004,.008), 3.5).r;
  vec2 top = vec2(gl_FragCoord.x, R.y-gl_FragCoord.y);
  float shade = ZA*(1.-smoothstep(0., R.y*.34, box(top-Z.xy, Z.zw)));
  float cut = smoothstep(.42,.58,m);
  vec3 col = vec3(0);
  if (cut < 1.) { col = world(A, K.x, q); col = mix(col, A[0], shade); 
    float near = textureLod(M, uv, 2.5).r; col += near*near*.22; }
  if (cut > 0.) { vec3 b = world(B, K.y, q); b = mix(b, B[0], shade*ZB);
    b *= mix(.3, 1., smoothstep(.45,1.,soft)); col = mix(col, b, cut); }
  float n = fract(sin(dot(gl_FragCoord.xy, vec2(12.9898,78.233)))*43758.5453);
  o = vec4(col + (n-.5)*.014, 1);
}`;

const GLASS = `#version 300 es
precision highp float;
uniform sampler2D W; uniform sampler2D X0; uniform sampler2D X1;
uniform vec2 V; uniform float S; uniform vec4 G[14]; uniform float Q[14]; uniform int N; uniform float J;
uniform vec4 XR[2]; uniform vec3 XS[2]; uniform vec3 D; uniform vec2 L;
uniform float Fr; uniform float Ti; uniform vec3 Tc; uniform float Re;
out vec4 o;
float smin(float a, float b, float k){ float h = max(k-abs(a-b),0.)/k; return min(a,b)-h*h*k*.25; }
float rbox(vec2 p, vec2 b, float r){ vec2 q = abs(p)-b+r; return min(max(q.x,q.y),0.)+length(max(q,0.))-r; }
// A word: its distance field, how far one unit of it reaches, and how much has melted away.
float word(sampler2D t, vec4 r, vec3 s, vec2 p){
  vec2 u = (p-r.xy)/r.zw, c = clamp(u, 0., 1.);
  return texture(t, c).r*s.x + length((u-c)*r.zw) + s.y;
}
vec2 field(vec2 p){
  float b = 1e4;
  for (int i=0;i<N;i++) { vec4 g = G[i]; if (g.z > .5 && g.w > .5) b = smin(b, rbox(p-g.xy, g.zw, min(Q[i], min(g.z,g.w))), J); }
  float t = 1e4;
  if (XS[0].z > 0.) t = word(X0, XR[0], XS[0], p);
  if (XS[1].z > 0.) t = min(t, word(X1, XR[1], XS[1], p));
  if (D.z > .5) t = smin(t, length(p-D.xy)-D.z, 46.);
  return vec2(smin(t, b, max(J, 1.)*1.6), clamp(.5+(t-b)*.03, 0., 1.));
}
vec3 look(vec2 p, float l){
  vec2 u = vec2(p.x/V.x, 1.-p.y/V.y);
  if (l < .3) return textureLod(W, u, l).rgb;
  vec2 r = exp2(l)*.62/(V*S);
  return (textureLod(W,u,l).rgb*2. + textureLod(W,u+r*vec2(1,.4),l).rgb + textureLod(W,u+r*vec2(-.4,1),l).rgb
    + textureLod(W,u+r*vec2(-1,-.4),l).rgb + textureLod(W,u+r*vec2(.4,-1),l).rgb)/6.;
}
void main(){
  vec2 p = vec2(gl_FragCoord.x/S, V.y-gl_FragCoord.y/S);
  vec3 bg = texelFetch(W, ivec2(gl_FragCoord.xy), 0).rgb;
  vec2 f = field(p); float d = f.x;
  if (d > 60.) { o = vec4(bg,1); return; }
  float sh = field(p-vec2(0,13)).x;
  bg *= 1. - .42*exp(-max(sh,0.)/17.)*smoothstep(-1.,2.,d);
  if (d > 1.5) { o = vec4(bg,1); return; }
  vec2 h = vec2(1.2,0);
  vec2 g = vec2(field(p+h.xy).x-field(p-h.xy).x, field(p+h.yx).x-field(p-h.yx).x);
  float gl = length(g); vec2 n = g/max(gl,1e-4); float firm = clamp(gl/2.4,0.,1.);
  float panel = f.y, bevel = mix(XS[0].z > 0. ? XS[0].z : XS[1].z, 20., panel);
  float e = clamp(1.+d/bevel, 0., 1.), bend = 1.-sqrt(max(1.-e*e, 0.));
  vec2 off = -n*bend*firm*bevel*mix(2.7, 2.1, panel)*Re;
  float lod = mix(.35, Fr, panel);
  vec3 c = look(p+off, lod);
  if (bend > .02) { c.r = look(p+off*.86, lod).r; c.b = look(p+off*1.16, lod).b; }
  c = mix(c*1.1+.035, mix(c, Tc, Ti), panel);
  // Light gathers in the rim, on the side of the lamp and across from it.
  vec2 l = normalize(L-p+.01);
  float lit = dot(n,l), rim = exp(-abs(d+1.3)*1.15), wide = e*e*e*firm;
  float a = pow(max(lit,0.),2.), b = pow(max(-lit,0.),3.);
  c += rim*(.16 + .95*a + .6*b)*mix(1.,.7,panel);
  c += wide*(a*.34 + b*.16)*mix(1.,.45,panel);
  c -= wide*(1.-a)*(1.-b)*.1*(1.-panel);
  o = vec4(mix(bg, c, smoothstep(.6,-.6,d)), 1);
}`;

export function glass(canvas) {
  const gl = canvas.getContext('webgl2', { antialias: false, alpha: false, powerPreference: 'high-performance' });
  if (!gl) return null;
  const make = src => {
    const p = gl.createProgram();
    for (const [t, s] of [[gl.VERTEX_SHADER, VERT], [gl.FRAGMENT_SHADER, src]]) {
      const h = gl.createShader(t); gl.shaderSource(h, s); gl.compileShader(h); gl.attachShader(p, h);
    }
    gl.linkProgram(p);
    return p;
  };
  const world = make(WORLD), pane = make(GLASS);
  for (const p of [world, pane]) if (!gl.getProgramParameter(p, gl.LINK_STATUS)) {
    console.warn(gl.getAttachedShaders(p).map(s => gl.getShaderInfoLog(s)).join('') || gl.getProgramInfoLog(p));
    return null;
  }
  const at = p => new Proxy({}, { get: (c, n) => n in c ? c[n] : c[n] = gl.getUniformLocation(p, n) });
  const w = at(world), g = at(pane);
  const tex = (unit, min) => {
    const t = gl.createTexture();
    gl.activeTexture(gl.TEXTURE0 + unit); gl.bindTexture(gl.TEXTURE_2D, t);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, min); gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE); gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
    return t;
  };
  const shot = tex(0, gl.LINEAR_MIPMAP_LINEAR), mask = tex(1, gl.LINEAR_MIPMAP_LINEAR);
  gl.texImage2D(gl.TEXTURE_2D, 0, gl.R8, 1, 1, 0, gl.RED, gl.UNSIGNED_BYTE, new Uint8Array(1));
  gl.generateMipmap(gl.TEXTURE_2D);
  for (const u of [2, 3]) { tex(u, gl.LINEAR); gl.texImage2D(gl.TEXTURE_2D, 0, gl.R16F, 1, 1, 0, gl.RED, gl.FLOAT, new Float32Array([99])); }
  const fb = gl.createFramebuffer();
  gl.bindFramebuffer(gl.FRAMEBUFFER, fb);
  gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, shot, 0);
  gl.bindVertexArray(gl.createVertexArray());
  let W = 1, H = 1, S = 1;
  return {
    gl,
    size(cw, ch, scale) {
      S = scale; W = canvas.width = Math.round(cw * S); H = canvas.height = Math.round(ch * S);
      gl.activeTexture(gl.TEXTURE0); gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, W, H, 0, gl.RGBA, gl.UNSIGNED_BYTE, null);
    },
    mask(c) {
      gl.activeTexture(gl.TEXTURE1); gl.pixelStorei(gl.UNPACK_FLIP_Y_WEBGL, true);
      gl.texImage2D(gl.TEXTURE_2D, 0, gl.R8, gl.RED, gl.UNSIGNED_BYTE, c); gl.generateMipmap(gl.TEXTURE_2D);
      gl.pixelStorei(gl.UNPACK_FLIP_Y_WEBGL, false);
    },
    word(i, f) { gl.activeTexture(gl.TEXTURE2 + i); gl.texImage2D(gl.TEXTURE_2D, 0, gl.R16F, f.w, f.h, 0, gl.RED, gl.FLOAT, f.data); },
    draw(s) {
      gl.viewport(0, 0, W, H);
      gl.useProgram(world); gl.bindFramebuffer(gl.FRAMEBUFFER, fb);
      gl.uniform2f(w.R, W, H); gl.uniform1f(w.T, s.time); gl.uniform2f(w.P, s.lean[0], s.lean[1]); gl.uniform1i(w.M, 1);
      gl.uniform3fv(w.A, s.a.c); gl.uniform3fv(w.B, s.b.c); gl.uniform2f(w.K, s.a.seed, s.b.seed);
      gl.uniform4f(w.Z, ...s.shade.map(v => v * S)); gl.uniform1f(w.ZA, s.dark); gl.uniform1f(w.ZB, s.under);
      gl.drawArrays(gl.TRIANGLES, 0, 3);
      gl.activeTexture(gl.TEXTURE0); gl.generateMipmap(gl.TEXTURE_2D);
      gl.useProgram(pane); gl.bindFramebuffer(gl.FRAMEBUFFER, null);
      gl.uniform1i(g.W, 0); gl.uniform1i(g.X0, 2); gl.uniform1i(g.X1, 3);
      gl.uniform2f(g.V, W / S, H / S); gl.uniform1f(g.S, S);
      gl.uniform4fv(g.G, s.boxes); gl.uniform1fv(g.Q, s.radii); gl.uniform1i(g.N, s.count); gl.uniform1f(g.J, s.join);
      gl.uniform4fv(g.XR, s.words.rect); gl.uniform3fv(g.XS, s.words.how);
      gl.uniform3f(g.D, ...s.drop); gl.uniform2f(g.L, ...s.lamp);
      gl.uniform1f(g.Fr, s.frost + Math.log2(Math.max(S, .5))); gl.uniform1f(g.Ti, s.tint); gl.uniform3f(g.Tc, ...s.tone); gl.uniform1f(g.Re, s.bend);
      gl.drawArrays(gl.TRIANGLES, 0, 3);
    },
  };
}

// The distance from every point to the edge of the letters, negative inside (after Felzenszwalb and Huttenlocher).
export function letters(lines, font, stretch, weight = 900) {
  const EM = 260, PAD = 44, c = document.createElement('canvas'), x = c.getContext('2d', { willReadFrequently: true });
  const type = () => { x.font = `${weight} ${EM}px ${font}`; if ('fontStretch' in x) x.fontStretch = stretch; if ('letterSpacing' in x) x.letterSpacing = '6px'; };
  type();
  const m = lines.map(l => x.measureText(l)), up = Math.max(...m.map(v => v.actualBoundingBoxAscent)), step = up * 1.16;
  const left = Math.max(...m.map(v => v.actualBoundingBoxLeft)), wide = Math.max(...m.map(v => v.actualBoundingBoxLeft + v.actualBoundingBoxRight));
  const down = Math.max(0, m.at(-1).actualBoundingBoxDescent);
  const w = c.width = Math.ceil(wide + PAD * 2), h = c.height = Math.ceil(up + step * (lines.length - 1) + down + PAD * 2);
  type(); x.fillStyle = '#fff';
  lines.forEach((l, i) => x.fillText(l, PAD + left, PAD + up + step * i));
  const px = x.getImageData(0, 0, w, h).data, n = w * h, FAR = 1e10, out = new Float64Array(n), inn = new Float64Array(n);
  for (let i = 0; i < n; i++) {
    const a = px[i * 4 + 3] / 255;
    out[i] = a === 1 ? 0 : a === 0 ? FAR : Math.max(0, .5 - a) ** 2;
    inn[i] = a === 1 ? FAR : a === 0 ? 0 : Math.max(0, a - .5) ** 2;
  }
  const most = Math.max(w, h), f = new Float64Array(most), v = new Uint16Array(most), z = new Float64Array(most + 1);
  const line = (g, o, s, len) => {
    let k = 0, q, r, t; v[0] = 0; z[0] = -FAR; z[1] = FAR; f[0] = g[o];
    for (q = 1; q < len; q++) {
      f[q] = g[o + q * s];
      do { r = v[k]; t = (f[q] - f[r] + q * q - r * r) / (q - r) / 2; } while (t <= z[k] && --k > -1);
      k++; v[k] = q; z[k] = t; z[k + 1] = FAR;
    }
    for (q = 0, k = 0; q < len; q++) { while (z[k + 1] < q) k++; r = v[k]; g[o + q * s] = f[r] + (q - r) ** 2; }
  };
  for (const g of [out, inn]) { for (let i = 0; i < w; i++) line(g, i, w, h); for (let i = 0; i < h; i++) line(g, i * w, 1, w); }
  let d = new Float32Array(n), e = new Float32Array(n);
  for (let i = 0; i < n; i++) d[i] = Math.sqrt(out[i]) - Math.sqrt(inn[i]);
  // Soften it, so that the ridge along the middle of a stroke is round and not a crease.
  for (let pass = 0; pass < 6; pass++) {
    const s = pass % 2 ? w : 1;
    for (let i = 0; i < n; i++) e[i] = (d[Math.max(0, i - 2 * s)] + d[Math.max(0, i - s)] + d[i] + d[Math.min(n - 1, i + s)] + d[Math.min(n - 1, i + 2 * s)]) / 5;
    [d, e] = [e, d];
  }
  return { w, h, pad: PAD, data: d };
}
