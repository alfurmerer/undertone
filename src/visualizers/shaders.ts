// Visualisers drawn by the graphics card. They fill their whole area and are
// rendered small, then enlarged, which is why they stay cheap.

import type { Frame } from "./frames";
import { toUnit } from "@/themes/color";
import type { Colors } from "./canvas";
import { SCENERY, type SceneId } from "./scenes";

const COMMON = `
#ifdef GL_FRAGMENT_PRECISION_HIGH
precision highp float;
#else
precision mediump float;
#endif
uniform vec2 res;
uniform float time, bass, mid, treble, level, beat, light, painted;
uniform vec3 c1, c2, c3, base;
float hash(vec2 p) { p = fract(p * vec2(123.34, 456.21)); p += dot(p, p + 45.32); return fract(p.x * p.y); }
float noise(vec2 p) {
  vec2 i = floor(p), f = fract(p);
  f = f * f * (3.0 - 2.0 * f);
  return mix(mix(hash(i), hash(i + vec2(1, 0)), f.x), mix(hash(i + vec2(0, 1)), hash(i + vec2(1, 1)), f.x), f.y);
}
float fbm(vec2 p) {
  float v = 0.0, a = 0.5;
  for (int i = 0; i < 4; i++) { v += a * noise(p); p = p * 2.03 + 17.0; a *= 0.5; }
  return v;
}
vec3 scene(vec2 uv, vec2 p);
void main() {
  vec2 uv = gl_FragCoord.xy / res;
  vec2 p = (gl_FragCoord.xy - 0.5 * res) / min(res.x, res.y);
  vec3 c = scene(uv, p);
  if (painted > 0.5 && light > 0.5) {
    // The light theme gets the same picture with dark and light exchanged.
    c = clamp(c, 0.0, 1.0);
    c += 1.0 - max(c.r, max(c.g, c.b)) - min(c.r, min(c.g, c.b));
    c = mix(base, c, 0.6);
  }
  // A trace of noise hides the steps in soft gradients.
  c += (hash(gl_FragCoord.xy + fract(time)) - 0.5) / 160.0;
  gl_FragColor = vec4(c, 1.0);
}`;

const SCENES = {
  aurora: `
vec3 scene(vec2 uv, vec2 p) {
  vec3 c = base;
  for (int i = 0; i < 3; i++) {
    float k = float(i);
    float n = fbm(vec2(uv.x * (1.2 + k * 0.5) + k * 3.1 + time * 0.05, time * 0.08 + k * 5.0));
    float y = 0.18 + k * 0.16 + (n - 0.5) * (0.6 + bass * 0.5);
    float d = uv.y - y;
    float curtain = d > 0.0 ? exp(-d * (3.4 - bass * 1.6)) : exp(d * 16.0);
    float rays = 0.62 + 0.38 * noise(vec2(uv.x * 34.0 + n * 9.0 + k * 9.0, time * 0.4));
    vec3 tone = i == 0 ? c1 : (i == 1 ? c2 : c3);
    c = mix(c, tone, clamp(curtain * rays * (0.36 + level * 0.75 + beat * 0.14), 0.0, 0.94));
  }
  return c;
}`,
  ripple: `
vec3 scene(vec2 uv, vec2 p) {
  float r = length(p);
  float a = atan(p.y, p.x);
  float bend = fbm(p * 2.2 + time * 0.08) * 0.6;
  float rings = sin(r * (20.0 - bass * 5.0) - time * 2.2 + bend * 6.0 + sin(a * 3.0 + time * 0.3) * 0.5);
  float line = smoothstep(0.15, 1.0, rings) * exp(-r * 1.5);
  float glow = exp(-r * (3.4 - bass * 1.7 - beat * 0.5));
  vec3 c = mix(base, c2, clamp(bend * 0.55 + 0.12, 0.0, 0.6) * (0.5 + level * 0.5));
  c = mix(c, c1, clamp(line * (0.42 + mid * 1.1), 0.0, 0.9));
  return mix(c, c3, clamp(glow * (0.25 + bass * 0.65), 0.0, 0.85));
}`,
  nebula: `
vec3 scene(vec2 uv, vec2 p) {
  vec2 q = vec2(fbm(p * 1.5 + time * 0.04), fbm(p * 1.5 + 5.2 - time * 0.035));
  float n = fbm(p * 1.7 + q * (1.9 + bass * 0.9) + time * 0.03);
  float glow = smoothstep(0.32 - level * 0.12, 0.92, n + bass * 0.1);
  vec3 c = mix(base, c2, clamp(q.x * 0.95, 0.0, 0.8) * (0.4 + level * 0.45));
  c = mix(c, c1, clamp(glow * (0.6 + level * 0.7), 0.0, 0.95));
  c = mix(c, c3, clamp(q.y * q.y * (0.35 + mid * 1.1), 0.0, 0.8));
  float star = step(0.9965 - treble * 0.003, hash(floor(gl_FragCoord.xy * 0.5)));
  return mix(c, light > 0.5 ? c1 : vec3(1.0), star * (0.15 + treble * 0.6));
}`,
};

export type ShaderName = keyof typeof SCENES | SceneId;
export const isShader = (name: string): name is ShaderName => name in SCENES || name in SCENERY;
export const isScene = (name: string): name is SceneId => name in SCENERY;

export interface Shader {
  draw: (w: number, h: number, f: Frame, c: Colors, seconds: number) => void;
  dispose: () => void;
}

const open = (canvas: HTMLCanvasElement) =>
  canvas.getContext("webgl", { alpha: false, antialias: false, depth: false, powerPreference: "low-power" });

/** Prepares one picture and returns how to paint it at a moment in time. */
function build(gl: WebGLRenderingContext, name: ShaderName) {
  const compile = (type: number, source: string) => {
    const shader = gl.createShader(type)!;
    gl.shaderSource(shader, source);
    gl.compileShader(shader);
    if (!gl.getShaderParameter(shader, gl.COMPILE_STATUS) && !gl.isContextLost()) {
      console.error(`${name}: ${gl.getShaderInfoLog(shader)}`);
    }
    return shader;
  };
  const program = gl.createProgram()!;
  const painted = isScene(name);
  gl.attachShader(program, compile(gl.VERTEX_SHADER, "attribute vec2 at; void main() { gl_Position = vec4(at, 0, 1); }"));
  gl.attachShader(program, compile(gl.FRAGMENT_SHADER, COMMON + (painted ? SCENERY[name] : SCENES[name])));
  gl.linkProgram(program);
  if (!gl.getProgramParameter(program, gl.LINK_STATUS)) return null;
  gl.useProgram(program);
  // One triangle that covers the whole canvas.
  gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer());
  gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 3, -1, -1, 3]), gl.STATIC_DRAW);
  const at = gl.getAttribLocation(program, "at");
  gl.enableVertexAttribArray(at);
  gl.vertexAttribPointer(at, 2, gl.FLOAT, false, 0, 0);
  const places = new Map<string, WebGLUniformLocation | null>();
  const place = (id: string) => {
    if (!places.has(id)) places.set(id, gl.getUniformLocation(program, id));
    return places.get(id)!;
  };
  return (w: number, h: number, f: Frame, c: Colors, time: number) => {
    gl.viewport(0, 0, w, h);
    gl.uniform2f(place("res"), w, h);
    const numbers = { time, bass: f.bass, mid: f.mid, treble: f.treble, level: f.level, beat: f.beat, light: c.light ? 1 : 0, painted: painted ? 1 : 0 };
    for (const [id, value] of Object.entries(numbers)) gl.uniform1f(place(id), value);
    const tones = { c1: c.accent, c2: c.second, c3: c.third, base: c.base };
    for (const [id, value] of Object.entries(tones)) gl.uniform3fv(place(id), toUnit(value));
    gl.drawArrays(gl.TRIANGLES, 0, 3);
  };
}

/** Frees the graphics memory now instead of whenever the canvas is collected. */
const release = (gl: WebGLRenderingContext) => gl.getExtension("WEBGL_lose_context")?.loseContext();

export function createShader(canvas: HTMLCanvasElement, name: ShaderName): Shader | null {
  const gl = open(canvas);
  const paint = gl && build(gl, name);
  if (!gl || !paint) return null;
  // Starting at a random moment keeps the picture from looking the same
  // every time.
  let time = Math.random() * 200;
  // A landscape should not race; it only leans into the music.
  const push = isScene(name) ? 0.35 : 1;
  return {
    draw(w, h, f, c, seconds) {
      // Louder music moves faster. Wraps before float precision suffers.
      time = (time + seconds * ((isScene(name) ? 1 : 0.7) + (f.level * 1.6 + f.beat * 0.8) * push)) % 1000;
      paint(w, h, f, c, time);
    },
    dispose: () => release(gl),
  };
}

/** Paints one still picture of each style, as an image address. */
export function stills(names: ShaderName[], w: number, h: number, frame: Frame, colors: Colors): Map<ShaderName, string> {
  const canvas = document.createElement("canvas");
  canvas.width = w;
  canvas.height = h;
  const found = new Map<ShaderName, string>();
  const gl = open(canvas);
  if (!gl) return found;
  for (const name of names) {
    build(gl, name)?.(w, h, frame, colors, 42);
    // Read at once: the picture is gone after the browser's next frame.
    found.set(name, canvas.toDataURL("image/webp", 0.85));
  }
  release(gl);
  return found;
}
