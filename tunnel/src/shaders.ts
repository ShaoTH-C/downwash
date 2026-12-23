import { C, FLIP, W } from './d3q19.ts';

export interface Kind {
  size: readonly [number, number, number];
  half: boolean;
  frame: boolean;
}

const lit = (x: number) => { const s = String(x); return /[.e]/.test(s) ? s : `${s}.0`; };
const each = (f: (i: number) => string, from = 0) => C.map((_, i) => (i < from ? '' : f(i))).join('');
const along = (axis: number, name: string) =>
  C.map((c, i) => (c[axis] === 0 ? '' : `${c[axis] > 0 ? '+' : '-'}${name}${i}`)).join('').replace(/^\+/, '');

// third-order recursive collision for D3Q19 after Feng et al. 2019, no memory of the higher moments
// populations are stored without their weight; 16-bit ones are scaled by 2^15, Lehmann 2022
const SCALE = 32768;

const common = ({ size: [nx, ny, nz], half }: Kind) => `${half ? 'enable f16;' : ''}
alias real = ${half ? 'f16' : 'f32'};
const NX = ${nx}u; const NY = ${ny}u; const NZ = ${nz}u; const N = ${nx * ny * nz}u;
struct Step {
  u: vec3f, tau: f32,
  acc: vec3f, les: f32,
  spin: vec3f, slip: f32,
  dspin: vec3f, _b: f32,
  pivot: vec3f, gust: f32,
  ref_: vec3f, phase: f32,
  lo: vec3u, nest: f32,
  hi: vec3u, bulk: f32,
  gustDir: vec3f, gustLength: f32,
};
@group(0) @binding(0) var<uniform> s: Step;
const CV = array<vec3f, 19>(${C.map((c) => `vec3f(${c.join(',')})`).join(',')});
const CI = array<vec3i, 19>(${C.map((c) => `vec3i(${c.join(',')})`).join(',')});
const WT = array<f32, 19>(${W.map(lit).join(',')});
fn pop(v: real) -> f32 { return ${half ? `f32(v) * ${lit(1 / SCALE)}` : 'v'}; }
fn pack(v: f32) -> real { return ${half ? `f16(v * ${lit(SCALE)})` : 'v'}; }
${half ? `var<private> seed: u32;
// rounds up as often as the lost digits say, so that changes smaller than the last digit add up
fn dither(v: f32) -> f16 {
  seed = seed * 747796405u + 2891336453u;
  return f16(bitcast<f32>((bitcast<u32>(v * ${lit(SCALE)}) + (seed >> 19u)) & 0xffffe000u));
}` : 'fn dither(v: f32) -> f32 { return v; }'}
fn opp(i: u32) -> u32 { return select(((i - 1u) ^ 1u) + 1u, 0u, i == 0u); }
fn at(p: vec3u) -> u32 { return p.x + (p.y + p.z * NY) * NX; }
fn place(n: u32) -> vec3u { return vec3u(n % NX, (n / NX) % NY, n / (NX * NY)); }
fn eq(i: u32, drho: f32, u: vec3f) -> f32 {
  let c = 3.0 * dot(CV[i], u);
  let e = CV[i]; let v = e * u; let zero = vec3f(1.0) - abs(e);
  let axial = select(1.0, 0.0, i > 6u);
  let third = 9.0 * (v.x * v.y * (v.x + v.y) + v.x * v.z * (v.x + v.z) + v.y * v.z * (v.y + v.z)) - 9.0 * axial * dot(v, vec3f(1.0)) * dot(zero * u, u);
  return WT[i] * ((1.0 + drho) * (0.5 * c * c + c - 1.5 * dot(u, u) + third) + drho);
}
fn far(p: vec3f) -> vec3f {
  var u = s.u + cross(p - s.pivot, s.spin);
  if (s.gust != 0.0) {
    let x = (s.phase - dot(p, normalize(s.u))) / s.gustLength;
    if (x > 0.0 && x < 1.0) { u += s.gustDir * s.gust * 0.5 * (1.0 - cos(6.2831853 * x)); }
  }
  return u;
}
`;

export function step(kind: Kind) {
  const pair = (f: (a: number, b: number) => string) => Array.from({ length: 9 }, (_, k) => f(2 * k + 1, 2 * k + 2)).join('');
  const cu = (i: number) => C[i].map((v, k) => (v === 0 ? '' : `${v > 0 ? '+' : '-'}u.${'xyz'[k]}`)).join('').replace(/^\+/, '');
  const cf = (i: number) => cu(i).replaceAll('u.', 'F.');
  const stress = (a: number, b: number) => Array.from({ length: 9 }, (_, k) => {
    const i = 2 * k + 1, v = C[i][a] * C[i][b];
    return v === 0 ? '' : `${v > 0 ? '+' : '-'}2.0*n${i}`;
  }).join('').replace(/^\+/, '');
  const dev = (i: number) => [['dxx', 0, 0], ['dyy', 1, 1], ['dzz', 2, 2], ['dxy', 0, 1], ['dxz', 0, 2], ['dyz', 1, 2]].map(([n, a, b]) => {
    const v = C[i][a as number] * C[i][b as number];
    return v === 0 ? '' : `${v > 0 ? '+' : '-'}${n}`;
  }).join('').replace(/^\+/, '');
  const cubic = (i: number) => {
    const at = [0, 1, 2].filter((k) => C[i][k] !== 0), name = (...k: number[]) => `t${k.toSorted().map((v) => 'xyz'[v]).join('')}`;
    if (at.length === 1) return [0, 1, 2].filter((k) => k !== at[0]).map((k) => `-${name(at[0], k, k)}`).join('');
    const [a, b] = at;
    return `${C[i][a] > 0 ? '' : '-'}${name(a, b, b)}${C[i][b] > 0 ? '+' : '-'}${name(a, a, b)}`;
  };
  const side = (k: number, axis: string, n: string) => `let ${axis}p = ${n} + 1u; let ${axis}m = ${n} - 1u;${k ? '' : '\n  '}`;
  const from = (i: number) => {
    const [a, b, c] = C[i];
    const n = (v: number, e: string) => (v === 0 ? `p.${e}` : v > 0 ? `${e}m` : `${e}p`);
    return `f[${i}u * N + ${n(a, 'x')} + (${n(b, 'y')} + ${n(c, 'z')} * NY) * NX]`;
  };
  return `${common(kind)}
@group(1) @binding(0) var<storage, read> f: array<real>;
@group(1) @binding(1) var<storage, read_write> g: array<real>;
@group(1) @binding(2) var<storage, read> flag: array<u32>;
@compute @workgroup_size(256, 1, 1)
fn main(@builtin(global_invocation_id) p: vec3u) {
  if (p.x >= NX) { return; }
  let n = at(p);
  let mark = flag[n >> 2u] >> ((n & 3u) * 8u);
  if ((mark & 1u) != 0u) { return; }
  let mixing = f32((mark >> 2u) & 63u) / 63.0;
  ${side(0, 'x', 'p.x')}${side(1, 'y', 'p.y')}${side(2, 'z', 'p.z')}
  ${each((i) => `let q${i} = pop(${from(i)});\n  `)}
  ${kind.half ? 'seed = (bitcast<u32>(q1 + 0.37 * q4) ^ (n * 2654435769u)) * 747796405u;' : ''}
  let drho = ${C.map((_, i) => `q${i}`).join('+')};
  let rho = 1.0 + drho;
  var u = vec3f(${along(0, 'q')}, ${along(1, 'q')}, ${along(2, 'q')}) / rho;
  ${kind.frame ? `let r = vec3f(p) - s.pivot;
  let v = u + 0.5 * s.acc;
  let F = rho * (s.acc - cross(s.dspin, r) - cross(s.spin, cross(s.spin, r)) - 2.0 * cross(s.spin, v));
  u += 0.5 * F / rho;
  let uF = dot(u, F);` : ''}
  let uu = -1.5 * dot(u, u);
  let e0 = ${lit(W[0])} * (rho * uu + drho);
  ${pair((a, b) => `let c${a} = 3.0*(${cu(a)});
  let e${a} = ${lit(W[a])}*(rho*(0.5*c${a}*c${a}+uu)+drho); let o${a} = ${lit(W[a])}*rho*c${a};
  let n${a} = 0.5*(q${a}+q${b})-e${a};
  `)}
  let sxx = ${stress(0, 0)}; let syy = ${stress(1, 1)}; let szz = ${stress(2, 2)};
  let sxy = ${stress(0, 1)}; let sxz = ${stress(0, 2)}; let syz = ${stress(1, 2)};
  let shear = sqrt(sxx*sxx + syy*syy + szz*szz + 2.0*(sxy*sxy + sxz*sxz + syz*syz));
  let tau = 0.5 * (s.tau + sqrt(s.tau * s.tau + max(s.les, 25.4558 * mixing * mixing) * shear / rho));
  let we = 1.0 / tau;
  let trace = sxx + syy + szz; let kb = (1.0 - s.bulk) * 1.5 * trace;
  let ks = (1.0 - we) * 4.5; let third = trace / 3.0;
  let dxx = ks * (sxx - third); let dyy = ks * (syy - third); let dzz = ks * (szz - third);
  let dxy = 2.0 * ks * sxy; let dxz = 2.0 * ks * sxz; let dyz = 2.0 * ks * syz;
  let nd = (1.0 - we) * (vec3f(sxx, syy, szz) - third); let no = (1.0 - we) * vec3f(sxy, sxz, syz);
  let txxy = rho * u.x * u.x * u.y + 2.0 * u.x * no.x + u.y * nd.x; let txyy = rho * u.x * u.y * u.y + 2.0 * u.y * no.x + u.x * nd.y;
  let txxz = rho * u.x * u.x * u.z + 2.0 * u.x * no.y + u.z * nd.x; let txzz = rho * u.x * u.z * u.z + 2.0 * u.z * no.y + u.x * nd.z;
  let tyyz = rho * u.y * u.y * u.z + 2.0 * u.y * no.z + u.z * nd.y; let tyzz = rho * u.y * u.z * u.z + 2.0 * u.z * no.z + u.y * nd.z;
  g[n] = dither(e0 - ${lit(W[0])} * kb${kind.frame ? ` - (1.0 - 0.5 * we) * ${lit(3 * W[0])} * uF` : ''});
  ${pair((a, b) => `{ let x = e${a} + ${lit(W[a])}*(${dev(a)}${a > 6 ? '+kb' : ''})${kind.frame ? ` + (1.0-0.5*we)*${lit(3 * W[a])}*(c${a}*(${cf(a)}) - uF)` : ''};
    let y = o${a} + ${lit(9 * W[a])}*(${cubic(a)})${kind.frame ? ` + ${lit(1.5 * W[a])}*(${cf(a)})` : ''};
    g[${a}u*N+n] = dither(x + y); g[${b}u*N+n] = dither(x - y); }
  `)}
}`;
}

export const FAR = 0, OUT = 1, WRAP = 2, MIRROR = 3, NEST = 4;

export const shell = (kind: Kind) => `${common(kind)}
@group(1) @binding(0) var<storage, read_write> f: array<real>;
const FLIP = array<array<u32, 19>, 3>(${FLIP.map((t) => `array<u32, 19>(${t.map((v) => `${v}u`).join(',')})`).join(',')});
const SIZE = vec3u(NX, NY, NZ);
@compute @workgroup_size(16, 16, 1)
fn main(@builtin(global_invocation_id) id: vec3u) {
  let axis = id.z / 2u;
  let a = select(0u, 1u, axis == 0u); let b = select(2u, 1u, axis == 2u);
  if (id.x >= SIZE[a] || id.y >= SIZE[b]) { return; }
  var p: vec3u;
  p[axis] = select(0u, SIZE[axis] - 1u, (id.z & 1u) == 1u); p[a] = id.x; p[b] = id.y;
  for (var k = 0u; k < axis; k++) { if (p[k] == 0u || p[k] == SIZE[k] - 1u) { return; } }
  var from_ = p; var mirror = vec3<bool>(); var isNest = false; var isWrap = false; var isFar = false; var isOut = false;
  var normal = vec3f();
  for (var k = 0u; k < 3u; k++) {
    let low = p[k] == 0u;
    if (!low && p[k] != SIZE[k] - 1u) { continue; }
    let what = select(s.hi[k], s.lo[k], low);
    let near = select(SIZE[k] - 2u, 1u, low);
    if (what == ${NEST}u) { isNest = true; }
    else if (what == ${WRAP}u) { from_[k] = select(1u, SIZE[k] - 2u, low); isWrap = true; }
    else {
      from_[k] = near;
      if (what == ${MIRROR}u) { mirror[k] = true; }
      else if (what == ${OUT}u) { isOut = true; normal[k] = select(1.0, -1.0, low); }
      else { isFar = true; }
    }
  }
  if (isNest && !any(mirror) && !isWrap) { return; }
  let n = at(p);
  let inward = vec3i(select(vec3u(0u), vec3u(1u), p == vec3u(0u))) - vec3i(select(vec3u(0u), vec3u(1u), p == SIZE - 1u));
  if (isFar) {
    let u = far(vec3f(p));
    for (var i = 1u; i < 19u; i++) { if (all(CI[i] * inward >= abs(inward))) { f[i * N + n] = pack(eq(i, 0.0, u)); } }
    return;
  }
  let m = at(from_);
  var q: array<f32, 19>; var drho = 0.0; var u = vec3f();
  for (var i = 0u; i < 19u; i++) {
    var j = i;
    for (var k = 0u; k < 3u; k++) { if (mirror[k]) { j = FLIP[k][j]; } }
    q[i] = pop(f[j * N + m]); drho += q[i]; u += q[i] * CV[i];
  }
  if (isOut) {
    u /= 1.0 + drho;
    let v = u - min(dot(u, normal), 0.0) * normal;
    for (var i = 0u; i < 19u; i++) { q[i] += eq(i, 0.0, v) - eq(i, drho, u); }
  }
  for (var i = 1u; i < 19u; i++) { if (all(CI[i] * inward >= abs(inward))) { f[i * N + n] = pack(q[i]); } }
}`;

export const fill = (kind: Kind) => `${common(kind)}
@group(1) @binding(0) var<storage, read_write> f: array<real>;
@group(1) @binding(1) var<storage, read> start: array<vec4f>;
override custom: bool = false;
@compute @workgroup_size(64, 1, 1)
fn main(@builtin(global_invocation_id) p: vec3u) {
  if (p.x >= NX) { return; }
  let n = at(p);
  var v = vec4f(far(vec3f(p)), 0.0);
  if (custom) { v = start[n]; }
  for (var i = 0u; i < 19u; i++) { f[i * N + n] = pack(eq(i, v.w, v.xyz)); }
}`;

const link = `struct Link { cell: u32, what: u32, wall: u32 };
fn dir(l: Link) -> u32 { return l.what & 31u; }
fn gap(l: Link) -> f32 { return f32(l.what >> 16u) / 65535.0; }`;

// what comes back from a wall at rest, linear interpolation of Bouzidi 2001, and the share a moving wall adds
const bounce = `
fn back_(e: Link) -> vec2f {
  let d = dir(e); let q = gap(e); let n = e.cell;
  let here = pop(f[d * N + n]);
  if ((e.what & 32u) != 0u) { return vec2f(here, 1.0); }
  if (q < 0.5) { return vec2f(2.0 * q * here + (1.0 - 2.0 * q) * pop(f[d * N + at(vec3u(vec3i(place(n)) - CI[d]))]), 1.0); }
  return vec2f((here + (2.0 * q - 1.0) * pop(f[opp(d) * N + n])) / (2.0 * q), 0.5 / q);
}`;

// velocity next to the wall and friction of the power-law profile through a point further out, Werner and Wengle 1991
export const slide = (kind: Kind) => `${common(kind)}
struct Wall { n: vec3f, y: f32, cell: u32, first: u32, count: u32, area: f32 };
@group(1) @binding(0) var<storage, read> f: array<real>;
@group(2) @binding(0) var<storage, read> walls: array<Wall>;
@group(2) @binding(1) var<storage, read_write> slip: array<vec4f>;
@group(2) @binding(2) var<storage, read> flag: array<u32>;
fn wet(p: vec3i) -> bool {
  if (any(p < vec3i(1)) || any(p > vec3i(vec3u(NX, NY, NZ)) - 2)) { return false; }
  let n = at(vec3u(p));
  return ((flag[n >> 2u] >> ((n & 3u) * 8u)) & 1u) == 0u;
}
fn speed(n: u32) -> vec4f {
  var d = 0.0; var u = vec3f();
  for (var i = 0u; i < 19u; i++) { let q = pop(f[i * N + n]); d += q; u += q * CV[i]; }
  return vec4f(u / (1.0 + d), d);
}
@compute @workgroup_size(64, 1, 1)
fn main(@builtin(workgroup_id) w: vec3u, @builtin(local_invocation_index) l: u32) {
  let k = (w.x + w.y * 32768u) * 64u + l;
  if (k >= arrayLength(&walls)) { return; }
  let W = walls[k]; let p = vec3i(place(W.cell));
  var best = 0u; var most = -1.0;
  for (var i = 1u; i < 19u; i++) { let a = dot(CV[i], W.n) / length(CV[i]); if (a > most) { most = a; best = i; } }
  var hop = 0;
  if (wet(p + CI[best])) { hop = 1; if (wet(p + 2 * CI[best])) { hop = 2; } }
  let away = speed(at(vec3u(p + hop * CI[best])));
  let y = W.y + f32(hop) * dot(CV[best], W.n);
  let along = away.xyz - dot(away.xyz, W.n) * W.n; let ut = length(along);
  if (ut < 1e-6) { slip[k] = vec4f(); return; }
  let t = along / ut; let nu = (s.tau - 0.5) / 3.0;
  let friction = (2.0 - s.slip) * max(nu * ut / y, pow(pow(ut / 8.3, 7.0) * nu / y, 0.25));
  // never faster than twice the stream: in the corner of fin and tailplane it would feed itself
  let v = min(2.0 * length(s.u), select(ut * pow(clamp(W.y / y, 0.0, 1.0), 1.0 / 7.0), ut, s.slip > 1.5));
  slip[k] = vec4f(v * t, sqrt(friction) / nu);
}`;

// After the step the cells at the wall get the tangential velocity of the profile, those only partly covered by wall in proportion; what that takes counts as friction.
export const hold = (kind: Kind) => `${common(kind)}
struct Wall { n: vec3f, y: f32, cell: u32, first: u32, count: u32, area: f32 };
@group(1) @binding(0) var<storage, read_write> f: array<real>;
@group(2) @binding(0) var<storage, read> walls: array<Wall>;
@group(2) @binding(1) var<storage, read> slip: array<vec4f>;
@group(2) @binding(2) var<storage, read_write> part: array<vec4f>;
override base: u32 = 0u;
var<workgroup> force: array<vec3f, 64>;
var<workgroup> moment: array<vec3f, 64>;
@compute @workgroup_size(64, 1, 1)
fn main(@builtin(workgroup_id) w: vec3u, @builtin(local_invocation_index) l: u32) {
  let group = w.x + w.y * 32768u;
  let k = group * 64u + l;
  force[l] = vec3f(); moment[l] = vec3f();
  if (k < arrayLength(&walls)) {
    let W = walls[k];
    var q: array<f32, 19>; var d = 0.0; var u = vec3f();
    for (var i = 0u; i < 19u; i++) { q[i] = pop(f[i * N + W.cell]); d += q[i]; u += q[i] * CV[i]; }
    u /= 1.0 + d;
    let most = 0.3 * length(s.u);
    let v = mix(u, slip[k].xyz + clamp(dot(u, W.n), -most, most) * W.n, min(W.area, 1.0));
    for (var i = 0u; i < 19u; i++) { f[i * N + W.cell] = pack(q[i] + eq(i, d, v) - eq(i, d, u)); }
    let F = (1.0 + d) * (u - v);
    force[l] = F; moment[l] = cross(vec3f(place(W.cell)) - s.ref_, F);
  }
  workgroupBarrier();
  if (l == 0u) {
    var a = vec3f(); var b = vec3f();
    for (var i = 0u; i < 64u; i++) { a += force[i]; b += moment[i]; }
    part[2u * (base + group)] = vec4f(a, 0.0); part[2u * (base + group) + 1u] = vec4f(b, 0.0);
  }
}`;

// momentum exchange of Wen 2014
export const walls = (kind: Kind) => `${common(kind)}
${link}${bounce}
@group(1) @binding(0) var<storage, read> f: array<real>;
@group(2) @binding(0) var<storage, read> links: array<Link>;
@group(2) @binding(1) var<storage, read_write> back: array<f32>;
@group(2) @binding(2) var<storage, read_write> part: array<vec4f>;
@group(2) @binding(3) var<storage, read> slip: array<vec4f>;
var<workgroup> force: array<vec3f, 64>;
var<workgroup> moment: array<vec3f, 64>;
@compute @workgroup_size(64, 1, 1)
fn main(@builtin(workgroup_id) w: vec3u, @builtin(local_invocation_index) l: u32) {
  let group = w.x + w.y * 32768u;
  let k = group * 64u + l;
  force[l] = vec3f(); moment[l] = vec3f();
  if (k < arrayLength(&links)) {
    let e = links[k]; let d = dir(e); let here = pop(f[d * N + e.cell]); let b = back_(e); let u = slip[e.wall].xyz;
    let v = b.x - 6.0 * WT[d] * b.y * dot(CV[d], u);
    back[k] = v;
    let F = CV[d] * (here + v) - u * (here - v);
    force[l] = F; moment[l] = cross(vec3f(place(e.cell)) + gap(e) * CV[d] - s.ref_, F);
  }
  workgroupBarrier();
  if (l == 0u) {
    var a = vec3f(); var b = vec3f();
    for (var i = 0u; i < 64u; i++) { a += force[i]; b += moment[i]; }
    part[2u * group] = vec4f(a, 0.0); part[2u * group + 1u] = vec4f(b, 0.0);
  }
}`;

export const scatter = (kind: Kind) => `${common(kind)}
${link}
@group(1) @binding(0) var<storage, read_write> f: array<real>;
@group(2) @binding(0) var<storage, read> links: array<Link>;
@group(2) @binding(1) var<storage, read_write> back: array<f32>;
@compute @workgroup_size(64, 1, 1)
fn main(@builtin(workgroup_id) w: vec3u, @builtin(local_invocation_index) l: u32) {
  let k = (w.x + w.y * 32768u) * 64u + l;
  if (k >= arrayLength(&links)) { return; }
  let e = links[k]; let d = dir(e);
  f[opp(d) * N + at(vec3u(vec3i(place(e.cell)) + CI[d]))] = pack(back[k]);
}`;

export const RING = 1024;

export const total = `
struct Ring { count: u32, _a: u32, _b: u32, _c: u32, rows: array<vec4f, ${2 * RING}> };
@group(0) @binding(0) var<storage, read> part: array<vec4f>;
@group(0) @binding(1) var<storage, read_write> ring: Ring;
var<workgroup> force: array<vec3f, 64>;
var<workgroup> moment: array<vec3f, 64>;
@compute @workgroup_size(64, 1, 1)
fn main(@builtin(local_invocation_index) l: u32) {
  var a = vec3f(); var b = vec3f();
  for (var k = l; k < arrayLength(&part) / 2u; k += 64u) { a += part[2u * k].xyz; b += part[2u * k + 1u].xyz; }
  force[l] = a; moment[l] = b;
  workgroupBarrier();
  if (l == 0u) {
    a = vec3f(); b = vec3f();
    for (var i = 0u; i < 64u; i++) { a += force[i]; b += moment[i]; }
    let k = ring.count % ${RING}u;
    ring.rows[2u * k] = vec4f(a, 0.0); ring.rows[2u * k + 1u] = vec4f(b, 0.0);
    ring.count += 1u;
  }
}`;

export const pressure = (kind: Kind) => `${common(kind)}
@group(1) @binding(0) var<storage, read> f: array<real>;
@group(2) @binding(0) var<storage, read> cells: array<u32>;
@group(2) @binding(1) var<storage, read_write> sum: array<vec4f>;
@compute @workgroup_size(64, 1, 1)
fn main(@builtin(workgroup_id) w: vec3u, @builtin(local_invocation_index) l: u32) {
  let k = (w.x + w.y * 32768u) * 64u + l;
  if (k >= arrayLength(&cells)) { return; }
  var drho = 0.0; var u = vec3f();
  for (var i = 0u; i < 19u; i++) { let q = pop(f[i * N + cells[k]]); drho += q; u += q * CV[i]; }
  sum[k] += vec4f(u / (1.0 + drho), drho);
}`;

export const macros = (kind: Kind) => `${common(kind)}
@group(1) @binding(0) var<storage, read> f: array<real>;
@group(1) @binding(1) var<storage, read_write> out: array<vec4f>;
@compute @workgroup_size(64, 1, 1)
fn main(@builtin(global_invocation_id) p: vec3u) {
  if (p.x >= NX) { return; }
  let n = at(p);
  var drho = 0.0; var u = vec3f();
  for (var i = 0u; i < 19u; i++) { let q = pop(f[i * N + n]); drho += q; u += q * CV[i]; }
  out[n] = vec4f(u / (1.0 + drho), drho);
}`;

// between a grid and the one inside it: density, velocity and stress, Lagrava 2012
const moments = `
struct Moments { m: vec4f, a: vec4f, b: vec4f };
fn build(i: u32, m: Moments, scale: f32) -> f32 {
  let c = CV[i];
  let s = m.a.x*c.x*c.x + m.a.y*c.y*c.y + m.a.z*c.z*c.z + 2.0*(m.b.x*c.x*c.y + m.b.y*c.x*c.z + m.b.z*c.y*c.z) - (m.a.x + m.a.y + m.a.z) / 3.0;
  return eq(i, m.m.w, m.m.xyz) + scale * 4.5 * WT[i] * s;
}
fn reduce(q: array<f32, 19>) -> Moments {
  var d = 0.0; var u = vec3f();
  for (var i = 0u; i < 19u; i++) { d += q[i]; u += q[i] * CV[i]; }
  u /= 1.0 + d;
  var a = vec3f(); var b = vec3f();
  for (var i = 1u; i < 19u; i++) { let c = CV[i]; let n = q[i] - eq(i, d, u); a += n * c * c; b += n * c.xxy * c.yzz; }
  return Moments(vec4f(u, d), vec4f(a, 0.0), vec4f(b, 0.0));
}`;

export const gather = (kind: Kind) => `${common(kind)}${moments}
@group(1) @binding(0) var<storage, read> f: array<real>;
@group(2) @binding(0) var<storage, read> list: array<u32>;
@group(2) @binding(1) var<storage, read_write> out: array<Moments>;
@compute @workgroup_size(64, 1, 1)
fn main(@builtin(workgroup_id) w: vec3u, @builtin(local_invocation_index) l: u32) {
  let k = (w.x + w.y * 32768u) * 64u + l;
  if (k >= arrayLength(&list)) { return; }
  var q: array<f32, 19>;
  for (var i = 0u; i < 19u; i++) { q[i] = pop(f[i * N + list[k]]); }
  out[k] = reduce(q);
}`;

export const blend = (kind: Kind) => `${common(kind)}${moments}
struct Ghost { cell: u32, from_: array<u32, 8> };
override late: bool = false;
@group(1) @binding(0) var<storage, read_write> f: array<real>;
@group(2) @binding(0) var<storage, read> list: array<Ghost>;
@group(2) @binding(1) var<storage, read> m0: array<Moments>;
@group(2) @binding(2) var<storage, read> m1: array<Moments>;
@compute @workgroup_size(64, 1, 1)
fn main(@builtin(workgroup_id) w: vec3u, @builtin(local_invocation_index) l: u32) {
  let k = (w.x + w.y * 32768u) * 64u + l;
  if (k >= arrayLength(&list)) { return; }
  var sum = Moments();
  for (var j = 0u; j < 8u; j++) {
    let e = list[k].from_[j]; let at_ = e & 0x7fffffffu;
    var m = m0[at_];
    if (late) { let o = m1[at_]; m = Moments(0.5 * (m.m + o.m), 0.5 * (m.a + o.a), 0.5 * (m.b + o.b)); }
    if (e != at_) { m.m.y = -m.m.y; m.b.x = -m.b.x; m.b.z = -m.b.z; }
    let q = select(0.75, 0.25, (j & 1u) != 0u) * select(0.75, 0.25, (j & 2u) != 0u) * select(0.75, 0.25, (j & 4u) != 0u);
    sum.m += q * m.m; sum.a += q * m.a; sum.b += q * m.b;
  }
  for (var i = 0u; i < 19u; i++) { f[i * N + list[k].cell] = pack(build(i, sum, s.nest)); }
}`;

export const restrict = (kind: Kind, coarse: Kind) => `${common(kind)}${moments}
const CN = ${coarse.size[0] * coarse.size[1] * coarse.size[2]}u;
@group(1) @binding(0) var<storage, read> f: array<real>;
@group(2) @binding(0) var<storage, read> list: array<vec2u>;
@group(2) @binding(1) var<storage, read_write> c: array<real>;
@compute @workgroup_size(64, 1, 1)
fn main(@builtin(workgroup_id) w: vec3u, @builtin(local_invocation_index) l: u32) {
  let k = (w.x + w.y * 32768u) * 64u + l;
  if (k >= arrayLength(&list)) { return; }
  var sum = Moments();
  for (var j = 0u; j < 8u; j++) {
    let n = list[k].y + (j & 1u) + (((j >> 1u) & 1u) + (j >> 2u) * NY) * NX;
    var q: array<f32, 19>;
    for (var i = 0u; i < 19u; i++) { q[i] = pop(f[i * N + n]); }
    let m = reduce(q);
    sum.m += 0.125 * m.m; sum.a += 0.125 * m.a; sum.b += 0.125 * m.b;
  }
  for (var i = 0u; i < 19u; i++) { c[i * CN + list[k].x] = pack(build(i, sum, 1.0 / s.nest)); }
}`;

export const paint = (kind: Kind) => `${common(kind)}
@group(1) @binding(0) var<storage, read> f: array<real>;
@group(1) @binding(1) var<storage, read> flag: array<u32>;
@group(1) @binding(2) var out: texture_storage_3d<rgba16float, write>;
@compute @workgroup_size(4, 4, 4)
fn main(@builtin(global_invocation_id) id: vec3u) {
  if (any(id >= vec3u(NX - 2u, NY - 2u, NZ - 2u))) { return; }
  let n = at(id + 1u); let speed = dot(s.u, s.u);
  var v = vec4f();
  if (((flag[n >> 2u] >> ((n & 3u) * 8u)) & 1u) == 0u) {
    var drho = 0.0; var u = vec3f();
    for (var i = 0u; i < 19u; i++) { let q = pop(f[i * N + n]); drho += q; u += q * CV[i]; }
    v = vec4f(u / ((1.0 + drho) * sqrt(speed)), drho / (1.5 * speed));
  }
  textureStore(out, id, v);
}`;

export const shrink = `
@group(0) @binding(0) var fine: texture_3d<f32>;
@group(0) @binding(1) var out: texture_storage_3d<rgba16float, write>;
override x: u32; override y: u32; override z: u32;
@compute @workgroup_size(4, 4, 4)
fn main(@builtin(global_invocation_id) id: vec3u) {
  if (any(2u * id >= textureDimensions(fine))) { return; }
  var v = vec4f();
  for (var j = 0u; j < 8u; j++) { v += 0.125 * textureLoad(fine, 2u * id + vec3u(j & 1u, (j >> 1u) & 1u, j >> 2u), 0); }
  textureStore(out, id + vec3u(x, y, z), v);
}`;

export const swirl = (format: string, [nx, ny]: readonly number[]) => `
@group(0) @binding(2) var<storage, read> flag: array<u32>;
@group(0) @binding(0) var v: texture_3d<f32>;
@group(0) @binding(1) var out: texture_storage_3d<${format}, write>;
override cells: f32;
fn at(p: vec3i) -> vec3f { return textureLoad(v, clamp(p, vec3i(), vec3i(textureDimensions(v)) - 1), 0).xyz; }
@compute @workgroup_size(4, 4, 4)
fn main(@builtin(global_invocation_id) id: vec3u) {
  if (any(id >= textureDimensions(v))) { return; }
  let n = id.x + 1u + (id.y + 1u + (id.z + 1u) * ${ny}u) * ${nx}u;
  if (((flag[n >> 2u] >> ((n & 3u) * 8u)) & 2u) != 0u) { textureStore(out, id, vec4f()); return; }
  let p = vec3i(id); let X = vec3i(1, 0, 0); let Y = vec3i(0, 1, 0); let Z = vec3i(0, 0, 1);
  let a = 0.5 * (at(p + X) - at(p - X)); let b = 0.5 * (at(p + Y) - at(p - Y)); let c = 0.5 * (at(p + Z) - at(p - Z));
  let q = -0.5 * (a.x * a.x + b.y * b.y + c.z * c.z) - (a.y * b.x + a.z * c.x + b.z * c.y);
  textureStore(out, id, vec4f(q * cells * cells, 0.0, 0.0, 0.0));
}`;
