// The picture backgrounds, painted by the graphics card. They have colours
// of their own, move gently by themselves, and lean into music when there is
// any. `scene` gets the place on screen twice: `uv` from 0 to 1, and `p`
// measured from the middle in heights of the window.

const STARS = `
// One layer of twinkling stars, at most one in each cell of a grid.
float stars(vec2 q, float cells, float share) {
  vec2 g = q * cells, i = floor(g), f = fract(g) - 0.5;
  float h = hash(i + cells);
  if (h > share) return 0.0;
  vec2 o = (vec2(hash(i + 7.1), hash(i + 3.7)) - 0.5) * 0.76;
  float pixel = cells / min(res.x, res.y);
  // Most are faint points; a few are bright and glow.
  float big = pow(hash(i + 1.3), 9.0);
  float size = max(pixel * 1.1, 0.012 + 0.045 * big);
  float d = length(f - o);
  float twinkle = 0.66 + 0.34 * sin(time * (0.5 + h * 9.0) + h * 80.0);
  float glow = big * 0.5 * exp(-d * d / (size * size * 14.0));
  return (smoothstep(size, 0.0, d) * (0.16 + 0.5 * pow(hash(i + 9.9), 2.5) + big * 1.6) + glow) * twinkle;
}`;

const RIDGE = `
float ridge(float x) { return noise(vec2(x, 1.7)) * 0.6 + noise(vec2(x * 2.7, 4.1)) * 0.28 + noise(vec2(x * 7.0, 9.3)) * 0.12; }`;

const HUE = `
vec3 hue(float h) { return clamp(abs(mod(h * 6.0 + vec3(0.0, 4.0, 2.0), 6.0) - 3.0) - 1.0, 0.0, 1.0); }`;

// A dark studio with a few soft lamps, as seen in something shiny. The edges
// of the lamps split into colours a little, as they do in thick glass.
const STUDIO = `
float lamps(vec3 r) {
  float top = smoothstep(0.18, 0.92, r.y + 0.22 * r.x);
  float at = r.x - 0.35 * r.y;
  float side = exp(-pow((at - 0.80) * 7.5, 2.0)) + 0.35 * exp(-pow((at + 0.86) * 9.0, 2.0));
  float low = smoothstep(0.40, 0.95, -r.y * 0.9 - r.x * 0.45);
  return top * 0.60 + side * 0.80 + low * 0.20;
}
vec3 studio(vec3 r) {
  vec3 split = vec3(0.009, 0.0, -0.009);
  return vec3(lamps(r + split.xyy), lamps(r), lamps(r + split.zyy));
}`;

export const SCENERY = {
  liquid: `${STUDIO}
float surface(vec2 q, float t) {
  // Folding space over itself a few times makes slow, thick currents.
  for (int i = 0; i < 5; i++) {
    float k = float(i);
    q += vec2(sin(q.y * 1.35 + t + k * 1.9), cos(q.x * 1.2 - t * 0.8 + k * 2.6)) * 0.62 / (1.0 + k * 0.22);
  }
  return sin(q.x * 1.9) * cos(q.y * 1.5) * 0.8 + 0.2 * sin(q.x * 1.1 + q.y * 2.4 + t);
}
vec3 scene(vec2 uv, vec2 p) {
  float t = time * 0.045;
  vec2 q = p * 3.0 + vec2(1.7, 0.4), e = vec2(0.008, 0.0);
  float h = surface(q, t);
  vec2 slope = vec2(surface(q + e.xy, t) - h, surface(q + e.yx, t) - h) / e.x;
  vec3 n = normalize(vec3(-slope * (0.40 + bass * 0.08), 1.0));
  vec3 r = reflect(normalize(vec3(p * 0.45, -1.0)), n);
  vec3 c = studio(r) + 0.05 * pow(1.0 - n.z, 1.5) + 0.010;
  // Valleys are darker, which gives the folds their depth.
  c *= 0.22 + 0.78 * smoothstep(-0.95, 0.6, h);
  return c * (0.88 + level * 0.18);
}`,

  silk: `
float folds(vec2 q, float t) {
  float a = sin(q.x * 0.9 + 1.5 * sin(q.y * 0.6 + t) + t * 0.6);
  float b = sin(q.x * 2.1 - q.y * 0.8 + 1.6 * a - t * 0.8);
  float c = sin(q.x * 3.7 + q.y * 1.3 + 1.9 * b + t);
  return a * 0.50 + b * 0.32 + c * 0.13;
}
vec3 scene(vec2 uv, vec2 p) {
  float t = time * 0.05;
  vec2 q = p * mat2(0.80, 0.60, -0.60, 0.80) * 3.1, e = vec2(0.01, 0.0);
  float h = folds(q, t);
  vec2 slope = vec2(folds(q + e.xy, t) - h, folds(q + e.yx, t) - h) / e.x;
  vec3 n = normalize(vec3(-slope * (0.80 + bass * 0.12), 1.0));
  vec3 lamp = normalize(vec3(-0.62, 0.50, 0.60)), back = normalize(vec3(0.75, -0.35, 0.55));
  float soft = max(dot(n, lamp), 0.0);
  // Cloth shines along its threads: wide across a fold, thin along it.
  float shine = pow(max(dot(n, normalize(lamp + vec3(0.0, 0.0, 1.0))), 0.0), 26.0);
  float other = pow(max(dot(n, normalize(back + vec3(0.0, 0.0, 1.0))), 0.0), 30.0);
  vec3 c = vec3(0.010) + vec3(0.15, 0.152, 0.158) * soft * soft + vec3(0.60, 0.605, 0.615) * shine * (0.8 + level * 0.3);
  c += mix(vec3(0.15, 0.158, 0.172), vec3(0.17, 0.16, 0.155), uv.x) * other;
  return c * (0.30 + 0.70 * smoothstep(-0.8, 0.5, h));
}`,

  mercury: `${STUDIO}
vec3 drop(float k, float t) {
  return vec3(1.15 * sin(t * (0.31 + k * 0.07) + k * 2.4), 0.62 * cos(t * (0.27 + k * 0.05) + k * 1.7), 0.42 * sin(t * 0.23 + k * 3.1));
}
float shape(vec3 at, float t) {
  float d = 10.0;
  for (int i = 0; i < 6; i++) {
    float k = float(i);
    float ball = length(at - drop(k, t)) - (0.40 - k * 0.042) * (1.0 + bass * 0.07);
    // Drops that come close reach for each other and melt together.
    float h = clamp(0.5 + 0.5 * (d - ball) / 0.42, 0.0, 1.0);
    d = mix(d, ball, h) - 0.42 * h * (1.0 - h);
  }
  return d;
}
vec3 scene(vec2 uv, vec2 p) {
  float t = time * 0.30;
  vec3 eye = vec3(0.0, 0.0, 3.0), ray = normalize(vec3(p, -1.55));
  vec3 c = vec3(0.020, 0.021, 0.024) + 0.055 * exp(-dot(p - vec2(-0.3, 0.45), p - vec2(-0.3, 0.45)) * 2.2);
  float far = 1.2, d = 0.0, near = 9.0;
  for (int i = 0; i < 34; i++) {
    d = shape(eye + ray * far, t);
    near = min(near, d);
    if (d < 0.004 || far > 5.0) break;
    far += d * 0.92;
  }
  if (d < 0.02) {
    vec3 at = eye + ray * far;
    vec2 e = vec2(0.004, 0.0);
    vec3 n = normalize(vec3(shape(at + e.xyy, t), shape(at + e.yxy, t), shape(at + e.yyx, t)) - d);
    vec3 r = reflect(ray, n);
    float rim = pow(1.0 - max(dot(n, -ray), 0.0), 3.0);
    c = studio(r) * 0.9 + vec3(0.022) + vec3(0.30, 0.31, 0.34) * min(rim, 0.55);
    c *= 0.55 + 0.45 * smoothstep(-0.9, 0.6, n.y);
  } else c += 0.045 * exp(-near * 9.0);
  return c * (0.92 + level * 0.14);
}`,

  cosmos: `${STARS}
vec3 scene(vec2 uv, vec2 p) {
  float t = time * 0.012;
  vec2 q = p * mat2(0.88, -0.47, 0.47, 0.88);
  vec2 bend = vec2(fbm(q * 1.3 + t), fbm(q * 1.3 + 7.3 - t));
  float gas = fbm(q * vec2(1.6, 2.4) + bend * 2.0 + t * 1.7 + 1.0);
  float dust = fbm(q * vec2(2.6, 5.5) - bend * 1.6 + 3.0);
  // The bright band of a galaxy, seen from inside.
  float at = q.y + (bend.x - 0.5) * 0.35;
  float band = exp(-at * at * 9.0), core = exp(-at * at * 42.0 - pow(q.x + 0.1, 2.0) * 1.6);
  vec3 c = mix(vec3(0.010, 0.013, 0.045), vec3(0.055, 0.03, 0.14), bend.y);
  c += vec3(0.30, 0.13, 0.62) * band * smoothstep(0.22, 0.75, gas) * (0.95 + bass * 0.7);
  c += vec3(0.95, 0.26, 0.50) * band * smoothstep(0.42, 0.8, gas) * smoothstep(0.3, 0.7, bend.x) * (0.75 + mid * 0.8);
  c += vec3(0.05, 0.36, 0.60) * smoothstep(0.38, 0.8, bend.y * 0.7 + gas * 0.4) * (0.5 + level * 0.5);
  c += vec3(1.0, 0.70, 0.52) * core * (0.34 + bass * 0.3) * (0.4 + gas);
  c *= 1.0 - 0.62 * band * smoothstep(0.44, 0.68, dust);
  vec2 s = q + vec2(time * 0.0035, 0.0);
  float far = stars(s, 52.0, 0.3 + band * 0.55) * 0.9 + stars(s + 3.3, 27.0, 0.36);
  c += far * mix(vec3(0.75, 0.85, 1.0), vec3(1.0, 0.86, 0.72), hash(floor(s * 27.0)));
  return c + stars(s * 1.2 + 9.1, 9.0, 0.4) * vec3(0.9, 0.95, 1.0) * (1.0 + treble * 0.6);
}`,

  stars: `${STARS}
vec3 scene(vec2 uv, vec2 p) {
  vec3 c = mix(vec3(0.028, 0.045, 0.10), vec3(0.004, 0.007, 0.022), smoothstep(0.0, 0.9, uv.y));
  float a = time * 0.0025;
  vec2 q = (p + vec2(0.0, 0.7)) * mat2(cos(a), -sin(a), sin(a), cos(a));
  // The Milky Way, faintly, where the small stars crowd together.
  float way0 = q.y * 0.8 - q.x * 0.55 - 0.52 + 0.16 * fbm(q * 2.0);
  float milk = exp(-way0 * way0 * 11.0);
  c += vec3(0.13, 0.16, 0.27) * milk * (0.35 + fbm(q * 4.0) * 0.95) * (0.8 + bass * 0.5);
  float s = stars(q, 64.0, 0.22 + 0.6 * milk) * 0.8 + stars(q + 5.0, 34.0, 0.36) + stars(q + 2.0, 13.0, 0.42) * (1.1 + treble * 0.5);
  c += s * mix(vec3(0.72, 0.83, 1.0), vec3(1.0, 0.9, 0.78), hash(floor(q * 27.0)));
  // Now and then one falls.
  float turn = floor(time / 7.0), age = fract(time / 7.0) * 7.0;
  vec2 from = vec2(hash(vec2(turn, 1.0)) * 1.6 - 0.5, 0.18 + hash(vec2(turn, 2.0)) * 0.32);
  vec2 way = normalize(vec2(-1.0, -0.42 - hash(vec2(turn, 3.0)) * 0.3));
  vec2 v = p - from - way * age * 1.1;
  float along = dot(v, -way), off = length(v + way * along);
  float tail = step(0.0, along) * smoothstep(0.34, 0.0, along) * smoothstep(0.0035, 0.0, off);
  return c + tail * smoothstep(1.1, 0.5, age) * vec3(0.8, 0.9, 1.0);
}`,

  snow: `
vec3 scene(vec2 uv, vec2 p) {
  vec3 c = mix(vec3(0.13, 0.19, 0.29), vec3(0.022, 0.04, 0.085), smoothstep(0.0, 1.0, uv.y));
  c += vec3(0.10, 0.12, 0.17) * fbm(p * 1.4 + vec2(time * 0.02, 0.0)) * (1.0 - uv.y);
  for (int i = 0; i < 6; i++) {
    float k = float(i), cells = 3.4 + k * 2.3;
    vec2 q = p * cells;
    q.y += time * (0.55 + 0.13 * k);
    q.x += sin(time * 0.22 + k * 1.9 + q.y * 0.35) * 0.5 + time * 0.1 * (1.0 + bass);
    vec2 g = floor(q), f = fract(q) - 0.5;
    float h = hash(g + k * 17.0);
    vec2 o = (vec2(h, hash(g + 4.4 + k)) - 0.5) * 0.6;
    o.x += sin(time * (0.4 + h) + h * 40.0) * 0.1;
    float size = 0.035 + 0.055 * hash(g + 8.8);
    // Near flakes are large and out of focus, far ones small and sharp.
    float flake = smoothstep(size, size * (0.15 + 0.12 * k), length(f - o)) * step(h, 0.72);
    c += flake * (0.36 + 0.09 * k) * vec3(0.86, 0.92, 1.0) * (0.85 + level * 0.4);
  }
  return c + vec3(0.30, 0.36, 0.46) * smoothstep(0.12, -0.02, uv.y + 0.03 * noise(vec2(uv.x * 4.0, 2.0)));
}`,

  blackhole: `${STARS}
vec3 fire(float heat) { return vec3(1.0, 0.56, 0.24) * heat + vec3(1.0, 0.82, 0.6) * heat * heat * 0.9; }
float swirl(vec2 d, float r) {
  // Matter closer in circles faster; two phases hide the winding up.
  float v = 0.0;
  for (int i = 0; i < 2; i++) {
    float s = fract(time * 0.03 + float(i) * 0.5), a = -s * 9.0 / (r * sqrt(r) * 6.0 + 0.25);
    vec2 q = mat2(cos(a), -sin(a), sin(a), cos(a)) * d;
    float n = 0.6 * noise(q * 7.0 / (0.4 + r) + r * 26.0) + 0.4 * noise(vec2(r * 60.0, 3.0 + float(i)));
    v += n * (1.0 - abs(2.0 * s - 1.0));
  }
  return v;
}
vec3 scene(vec2 uv, vec2 p) {
  p = (p - vec2(0.24, 0.05)) * mat2(0.97, -0.24, 0.24, 0.97);
  float R = 0.155, r = length(p);
  // Light from behind is bent around the hole.
  vec2 q = p * (1.0 - 1.9 * R * R / max(r * r, R * R * 0.6));
  vec3 c = vec3(0.006, 0.007, 0.014) + vec3(0.05, 0.03, 0.06) * fbm(q * 1.4 + 4.0);
  vec2 s = q + time * 0.0015;
  c += (stars(s, 34.0, 0.4) * 0.5 + stars(s + 4.0, 15.0, 0.35) * 0.9) * vec3(0.85, 0.9, 1.0);
  float push = 1.0 + bass * 0.55 + beat * 0.2;
  // One side comes towards us and is brighter.
  float side = 1.0 - 0.62 * clamp(p.x / 0.5, -1.0, 1.0);
  // The far half of the disc, lifted into a ring by gravity.
  float ring = smoothstep(R * 1.02, R * 1.16, r) * exp(-(r - R * 1.12) * (p.y > 0.0 ? 13.0 : 24.0));
  c += fire(ring * (0.5 + 0.8 * swirl(p * 1.4, r)) * 0.95 * side * push);
  c *= smoothstep(R * 0.97, R * 1.04, r);
  c += vec3(1.0, 0.86, 0.68) * exp(-pow((r - R * 1.055) * 190.0, 2.0)) * 0.95;
  // The disc itself, nearly edge-on; its near half passes in front.
  vec2 d = vec2(p.x, p.y * 7.5);
  float e = length(d);
  float disc = smoothstep(R * 1.35, R * 1.75, e) * exp(-(e - R * 1.6) * 3.6) * smoothstep(1.15, 0.6, e);
  float front = p.y < 0.0 ? 1.0 : smoothstep(R * 0.98, R * 1.1, r);
  c += fire(disc * front * (0.35 + 1.05 * swirl(d, e)) * side * push * 0.95);
  return c + vec3(0.30, 0.13, 0.05) * exp(-r * 3.4) * 0.55 * push * smoothstep(R * 0.9, R * 1.3, r);
}`,

  rainbow: `${HUE}
vec3 scene(vec2 uv, vec2 p) {
  float t = time * 0.03;
  float flow = fbm(p * 1.1 + vec2(t, -t * 0.7));
  float bend = fbm(p * 1.7 - vec2(t * 0.8, 0.0) + flow * 1.6);
  float h = uv.x * 0.62 + uv.y * 0.34 + flow * 0.55 + t * 0.35;
  vec3 c = mix(hue(h), hue(h + 0.09), 0.5);
  c = mix(vec3(dot(c, vec3(0.3, 0.55, 0.15))), c, 0.9);
  float folds = 0.5 + 0.5 * sin((bend * 5.0 + uv.x * 2.0 - uv.y * 1.4) * 3.0 + t * 4.0);
  return c * (0.24 + 0.36 * folds * folds + level * 0.22 + beat * 0.08) + 0.02;
}`,

  rain: `
vec3 scene(vec2 uv, vec2 p) {
  float mist = fbm(p * vec2(1.0, 1.7) + vec2(time * 0.03, 0.0));
  vec3 c = mix(vec3(0.085, 0.115, 0.14), vec3(0.02, 0.03, 0.045), smoothstep(0.0, 1.0, uv.y));
  c += vec3(0.06, 0.09, 0.11) * mist;
  // Lights of a street, far away and out of focus.
  for (int i = 0; i < 7; i++) {
    float k = float(i);
    vec2 at = vec2(hash(vec2(k, 1.0)) * 2.4 - 1.2, -0.42 + hash(vec2(k, 2.0)) * 0.3);
    float glow = smoothstep(0.13, 0.0, length((p - at) * vec2(1.0, 0.8)) - 0.02 * hash(vec2(k, 5.0)));
    c += glow * mix(vec3(1.0, 0.56, 0.22), vec3(0.3, 0.72, 0.8), step(0.6, hash(vec2(k, 3.0)))) * (0.16 + bass * 0.12);
  }
  for (int i = 0; i < 4; i++) {
    float k = float(i), cells = 16.0 + k * 13.0;
    vec2 q = p * vec2(cells, 1.7 + k * 0.35);
    q.x += p.y * cells * 0.09;
    float column = floor(q.x), h = hash(vec2(column, k + 1.0));
    q.y += time * (2.1 + h * 1.0 + k * 0.25) + h * 31.0;
    float drop = hash(vec2(column, floor(q.y) + k * 7.0));
    float y = fract(q.y), x = abs(fract(q.x) - 0.5);
    float streak = smoothstep(0.10, 0.0, x) * smoothstep(0.0, 0.05, y) * smoothstep(0.42, 0.05, y);
    c += streak * step(drop, 0.45 + level * 0.25) * vec3(0.62, 0.76, 0.86) * (0.30 - k * 0.045);
  }
  return c + vec3(0.13, 0.15, 0.19) * beat * beat * smoothstep(0.2, 1.0, uv.y) * mist;
}`,

  sunset: `${STARS}${RIDGE}
vec3 scene(vec2 uv, vec2 p) {
  float y = uv.y;
  vec3 c = mix(vec3(0.98, 0.52, 0.26), vec3(0.78, 0.25, 0.36), smoothstep(0.28, 0.52, y));
  c = mix(c, vec3(0.28, 0.13, 0.36), smoothstep(0.44, 0.74, y));
  c = mix(c, vec3(0.05, 0.05, 0.17), smoothstep(0.66, 1.0, y));
  vec2 sun = p - vec2(-0.18, -0.13);
  float d = length(sun);
  c += vec3(1.0, 0.55, 0.22) * exp(-d * (4.4 - bass * 1.4)) * 0.75;
  c = mix(c, vec3(1.16, 1.0, 0.74), smoothstep(0.094, 0.088, d));
  float cloud = fbm(vec2(p.x * 1.5 + time * 0.012, p.y * 7.0));
  c = mix(c, vec3(1.0, 0.63, 0.44), smoothstep(0.5, 0.86, cloud) * smoothstep(0.3, 0.5, y) * smoothstep(0.98, 0.6, y) * 0.55);
  c += stars(p + 2.0, 24.0, 0.3) * smoothstep(0.68, 0.98, y) * 0.8;
  for (int i = 0; i < 4; i++) {
    float k = float(i);
    float hill = 0.36 - k * 0.085 + (ridge(uv.x * (2.2 + k * 0.9) + k * 11.0 + time * 0.0025 * (k + 1.0)) - 0.5) * (0.22 - k * 0.022);
    vec3 tone = mix(vec3(0.52, 0.19, 0.30), vec3(0.045, 0.03, 0.09), (k + 0.5) / 3.5);
    c = mix(c, mix(tone, vec3(0.86, 0.38, 0.30), 0.35 * smoothstep(hill - 0.2, hill, y) * (1.0 - k * 0.28)), smoothstep(0.0025, -0.0025, y - hill));
  }
  return c * 0.86;
}`,

  ocean: `
vec3 scene(vec2 uv, vec2 p) {
  vec3 c = mix(vec3(0.002, 0.028, 0.065), vec3(0.015, 0.24, 0.32), pow(uv.y, 1.5));
  // Rays that fan out from a point above the water.
  vec2 v = p - vec2(0.12, 0.95);
  float a = atan(v.x, -v.y);
  float rays = noise(vec2(a * 9.0 + time * 0.07, time * 0.10)) * 0.6 + noise(vec2(a * 23.0 - time * 0.09, 4.0 + time * 0.13)) * 0.4;
  c += vec3(0.10, 0.44, 0.48) * pow(rays, 2.6) * smoothstep(0.0, 1.05, uv.y) * (1.15 + bass * 0.9);
  // Light dancing right under the surface.
  vec2 q = p * vec2(3.2, 7.0) + vec2(time * 0.08, 0.0);
  float web = abs(noise(q + time * 0.16) - noise(q * 1.3 - time * 0.12 + 5.0));
  c += vec3(0.4, 0.85, 0.8) * smoothstep(0.13, 0.0, web) * smoothstep(0.72, 1.1, uv.y) * 0.5;
  for (int i = 0; i < 3; i++) {
    float k = float(i), cells = 4.0 + k * 3.0;
    vec2 b = p * cells;
    b.y -= time * (0.22 + 0.1 * k);
    b.x += sin(b.y * 1.3 + time * 0.4 + k) * 0.18;
    vec2 g = floor(b), f = fract(b) - 0.5;
    float h = hash(g + k * 9.0), size = 0.03 + 0.07 * hash(g + 2.2);
    float d = length(f - (vec2(h, hash(g + 6.1)) - 0.5) * 0.6);
    float bubble = smoothstep(size, size * 0.8, d) * (0.18 + 0.82 * smoothstep(size * 0.45, size, d));
    c += bubble * step(h, 0.22 + level * 0.22) * vec3(0.5, 0.86, 0.9) * (0.5 - k * 0.1);
  }
  return c;
}`,

  fireflies: `${RIDGE}
vec3 scene(vec2 uv, vec2 p) {
  vec3 c = mix(vec3(0.045, 0.125, 0.105), vec3(0.010, 0.028, 0.055), smoothstep(0.05, 0.95, uv.y));
  c += vec3(0.06, 0.13, 0.09) * fbm(p * 1.5 + vec2(time * 0.015, 3.0)) * smoothstep(0.85, 0.2, uv.y);
  for (int i = 0; i < 3; i++) {
    float k = float(i);
    float x = uv.x * (9.0 + k * 5.0) * res.x / res.y * 0.6 + k * 31.0;
    // Pointed treetops, taller towards the edges.
    float tree = (0.5 - abs(fract(x) - 0.5)) * 2.0 * (0.5 + 0.7 * hash(vec2(floor(x), k)));
    float top = 0.26 - k * 0.075 + tree * 0.17 + 0.16 * pow(abs(uv.x - 0.5) * 2.0, 2.0) + 0.05 * ridge(x * 3.0);
    c = mix(c, mix(vec3(0.024, 0.068, 0.062), vec3(0.004, 0.013, 0.016), (k + 1.0) / 3.0), smoothstep(0.006, -0.006, uv.y - top));
  }
  for (int i = 0; i < 4; i++) {
    float k = float(i), cells = 3.0 + k * 1.3;
    vec2 q = p * cells + vec2(time * 0.018 * (k - 1.5), k * 3.0);
    vec2 g = floor(q), f = fract(q) - 0.5;
    float h = hash(g + k * 13.0);
    vec2 o = 0.27 * vec2(sin(time * (0.16 + h * 0.2) + h * 50.0), cos(time * (0.13 + h * 0.17) + h * 90.0));
    float d = length(f - o);
    float on = pow(0.5 + 0.5 * sin(time * (0.45 + h * 0.7) + h * 60.0), 3.0) * (0.75 + level * 0.8 + beat * 0.4);
    float glow = 0.0024 / (d * d + 0.0011) * smoothstep(0.24, 0.02, d);
    c += glow * on * step(h, 0.58) * vec3(0.95, 0.86, 0.32) * (0.85 - k * 0.12) * smoothstep(0.95, 0.6, uv.y);
  }
  return c;
}`,

  synthwave: `${STARS}
vec3 scene(vec2 uv, vec2 p) {
  float line = -0.10;
  vec3 c = mix(vec3(0.36, 0.07, 0.36), vec3(0.035, 0.012, 0.10), smoothstep(line, 0.5, p.y));
  c += stars(p + 1.0, 26.0, 0.35) * smoothstep(0.05, 0.35, p.y);
  vec2 s = p - vec2(0.0, 0.10);
  float r = length(s), size = 0.23 + bass * 0.012;
  c += vec3(0.85, 0.16, 0.5) * exp(-max(r - size, 0.0) * 7.0) * 0.38;
  float cut = fract(s.y * 21.0 - time * 0.12), gap = clamp(0.42 - s.y * 2.6, 0.0, 0.75);
  float sun = smoothstep(size, size - 0.004, r) * smoothstep(gap - 0.03, gap + 0.03, cut);
  c = mix(c, mix(vec3(1.0, 0.18, 0.52), vec3(1.0, 0.82, 0.32), smoothstep(-0.2, 0.2, s.y)), sun);
  if (p.y < line) {
    float depth = 0.16 / (line - p.y + 0.004);
    vec2 g = vec2(p.x * depth * 5.0, depth * 5.0 + time * 0.9);
    vec2 w = abs(fract(g) - 0.5), wide = vec2(depth * 5.0, depth * depth * 31.0) / min(res.x, res.y);
    vec2 l = smoothstep(0.5 - wide * 1.4 - 0.02, vec2(0.5), w);
    float fade = exp(-depth * 0.10);
    c = mix(vec3(0.045, 0.012, 0.11), vec3(0.34, 0.06, 0.34), 1.0 - exp(-depth * 0.22));
    c += vec3(0.95, 0.22, 0.85) * max(l.x, l.y) * fade * (0.62 + bass * 0.6 + beat * 0.25);
  }
  return c + vec3(1.0, 0.36, 0.7) * exp(-abs(p.y - line) * 70.0) * 0.5;
}`,

  bokeh: `
vec3 scene(vec2 uv, vec2 p) {
  vec3 c = mix(vec3(0.10, 0.05, 0.07), vec3(0.018, 0.02, 0.055), uv.y);
  for (int i = 0; i < 34; i++) {
    float k = float(i);
    vec2 h = vec2(hash(vec2(k, 1.3)), hash(vec2(k, 8.1)));
    float near = hash(vec2(k, 4.7));
    vec2 at = (h - 0.5) * vec2(2.3, 1.25) + 0.05 * vec2(sin(time * (0.05 + near * 0.06) + k), cos(time * (0.04 + h.x * 0.06) + k * 2.0));
    float size = 0.025 + near * near * 0.105;
    float d = length(p - at);
    float disc = smoothstep(size, size * 0.9, d) * (0.6 + 0.4 * smoothstep(size * 0.55, size, d));
    float tone = hash(vec2(k, 6.6));
    vec3 lamp = tone < 0.4 ? vec3(1.0, 0.62, 0.26) : (tone < 0.62 ? vec3(1.0, 0.33, 0.30) : (tone < 0.82 ? vec3(0.42, 0.62, 1.0) : vec3(0.98, 0.86, 0.66)));
    float shine = 0.65 + 0.35 * sin(time * (0.18 + h.y * 0.3) + k * 3.0);
    c += lamp * (disc * (0.62 - near * 0.36) + 0.10 * exp(-d * 8.0)) * shine * (0.85 + bass * 0.7);
  }
  return c;
}`,
};

export type SceneId = keyof typeof SCENERY;
