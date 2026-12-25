import type { ListenerPose } from '../../lib/listenerLife';
import type { Rgb } from '../../lib/spectralColour';

/** One vertex as scripts/showroom-listener/listener.py writes it. */
const VERTEX_BYTES = 16;
const MATERIAL_COUNT = 8;
const RADIANS = Math.PI / 180;

const VERTEX_SHADER = `#version 300 es
layout(location = 0) in vec4 place;  // xyz in units of 1/6000, w: how much it follows the head
layout(location = 1) in vec3 facing;
layout(location = 2) in float openness;
layout(location = 3) in vec2 kind;   // part, material

uniform vec3 head;      // yaw, pitch, roll
uniform float heading;  // the shoulders' own turn
uniform float breath;
uniform vec4 lids;      // upper left, upper right, lower left, lower right: elevation of the edge
uniform vec2 brows;

out vec3 normal;
out vec3 fromEye;
out float sky;
flat out ivec2 what;

const vec3 EYE = vec3(0.34, -0.63, 0.98);
const vec3 JOINT = vec3(0.0, 0.02, 0.12);
const vec3 CAMERA = vec3(0.0, -30.0, 2.2);
const vec3 AHEAD = vec3(0.0, 0.998042, -0.062544);
const vec3 UP = vec3(0.0, 0.062544, 0.998042);

vec3 turn(vec3 v, vec3 by) {
  vec3 c = cos(by), s = sin(by);
  v = vec3(v.x * c.z + v.z * s.z, v.y, v.z * c.z - v.x * s.z);
  v = vec3(v.x, v.y * c.y - v.z * s.y, v.y * s.y + v.z * c.y);
  return vec3(v.x * c.x - v.y * s.x, v.x * s.x + v.y * c.x, v.z);
}

vec3 lift(vec3 v, float angle) {
  float c = cos(angle), s = sin(angle);
  return vec3(v.x, v.y * c + v.z * s, v.z * c - v.y * s);
}

void main() {
  what = ivec2(kind);
  sky = openness;
  vec3 at = place.xyz * (32767.0 / 6000.0);
  vec3 n = facing;
  int part = what.x;
  int side = part & 1;
  vec3 eye = vec3(side == 0 ? -EYE.x : EYE.x, EYE.yz);
  fromEye = at - eye;
  if (part >= 2 && part < 6) {
    float angle = lids[part - 2];
    at = eye + lift(fromEye, angle);
    n = lift(n, angle);
  } else if (part >= 8) {
    at.z += brows[side];
  }
  float follow = place.w;
  vec3 by = head * follow;
  at = JOINT + turn(at - JOINT, by);
  at.z += breath * (1.0 + 0.4 * (1.0 - follow));
  n = turn(n, by);
  vec3 body = vec3(heading, 0.0, 0.0);
  at = turn(at, body);
  n = turn(n, body);
  normal = vec3(n.x, dot(n, UP), -dot(n, AHEAD));
  vec3 seen = at - CAMERA;
  float depth = dot(seen, AHEAD);
  gl_Position = vec4(vec2(seen.x, dot(seen, UP)) * (30.0 / 2.7), (depth - 30.0) * 0.1 * depth, depth);
}`;

const FRAGMENT_SHADER = `#version 300 es
precision highp float;
in vec3 normal;
in vec3 fromEye;
in float sky;
flat in ivec2 what;

uniform sampler2D materials;
uniform vec3 music;  // the colour the bar has here, times how strongly it shines
uniform vec3 look[2];
uniform vec4 lids;
out vec4 colour;

const int RING = 6, EYE = 7;

vec3 under(float row, vec2 at) {
  return texture(materials, vec2((float(what.y) + at.x) / ${MATERIAL_COUNT}.0, (row + at.y) * 0.5)).rgb;
}

void main() {
  vec3 n = normalize(normal);
  vec2 at = vec2(0.5 + n.x * 0.485, 0.5 - n.y * 0.485);
  vec3 own = under(0.0, at);
  vec3 lit = what.y == RING ? vec3(1.0) : under(1.0, at);
  float shade = mix(0.22, 1.0, sky);

  if (what.y == EYE) {
    int side = what.x & 1;
    vec3 d = normalize(fromEye);
    float away = acos(clamp(dot(d, look[side]), -1.0, 1.0));
    float soft = fwidth(away) + 0.01;
    float iris = 1.0 - smoothstep(0.68 - soft, 0.68 + soft, away);
    float pupil = 1.0 - smoothstep(0.34 - soft, 0.34 + soft, away);
    vec3 tone = mix(vec3(0.16, 0.62, 0.60), vec3(0.03, 0.16, 0.20), smoothstep(0.40, 0.68, away));
    own = mix(own, tone * (0.55 + 0.75 * own), iris);
    own = mix(own, vec3(0.012, 0.014, 0.022), pupil);
    lit *= 1.0 - 0.8 * iris;
    // The lid throws a shadow on the ball below its edge.
    float edge = lids[side];
    float below = -(d.z * cos(edge) + d.y * sin(edge));
    shade = mix(0.42, 1.0, smoothstep(0.0, 0.42, below));
    float glint = 1.0 - smoothstep(0.13, 0.13 + fwidth(n.x) + 0.02, distance(n.xy, vec2(-0.30, 0.34)));
    float second = 1.0 - smoothstep(0.06, 0.06 + fwidth(n.x) + 0.02, distance(n.xy, vec2(0.18, -0.12)));
    own += glint * 0.95 + second * 0.28;
  }
  colour = vec4(own * shade + lit * music * mix(0.5, 1.0, sky), 1.0);
}`;

export interface ListenerAssets {
  readonly mesh: ArrayBuffer;
  readonly materials: HTMLImageElement;
}

export interface ListenerModel {
  /** `shine` is how strongly the music's colour lies on the figure, 0 to 1. */
  draw(pose: ListenerPose, breath: number, colour: Rgb, shine: number): void;
}

export async function loadListenerAssets(): Promise<ListenerAssets> {
  const base = `${import.meta.env.BASE_URL}media/listener/`;
  const materials = new Image();
  materials.src = `${base}listener-materials.webp`;
  const [response] = await Promise.all([fetch(`${base}listener.bin`), materials.decode()]);
  if (!response.ok || !response.body) throw new Error(`listener.bin: ${response.status}`);
  const unpacked = response.body.pipeThrough(new DecompressionStream('gzip'));
  return { mesh: await new Response(unpacked).arrayBuffer(), materials };
}

function link(gl: WebGL2RenderingContext): WebGLProgram | null {
  const program = gl.createProgram();
  for (const [type, source] of [
    [gl.VERTEX_SHADER, VERTEX_SHADER],
    [gl.FRAGMENT_SHADER, FRAGMENT_SHADER],
  ] as const) {
    const shader = gl.createShader(type);
    if (!shader) return null;
    gl.shaderSource(shader, source);
    gl.compileShader(shader);
    gl.attachShader(program, shader);
  }
  gl.linkProgram(program);
  return gl.getProgramParameter(program, gl.LINK_STATUS) ? program : null;
}

/** Straight ahead is -y in the figure's own space. */
function lookVector(yaw: number, pitch: number): [number, number, number] {
  const flat = Math.cos(pitch * RADIANS);
  return [
    Math.sin(yaw * RADIANS) * flat,
    -Math.cos(yaw * RADIANS) * flat,
    -Math.sin(pitch * RADIANS),
  ];
}

/** The shoulders stay turned towards the track. */
const HEADING = -18;
const UPPER_OPEN = 27;
const LOWER_OPEN = -30;
const SHUT = -13;

export function createListenerModel(
  canvas: HTMLCanvasElement,
  { mesh, materials }: ListenerAssets,
): ListenerModel | null {
  // Without a graphics card the page would draw this on the processor; the still picture is better.
  const gl = canvas.getContext('webgl2', { antialias: true, failIfMajorPerformanceCaveat: true });
  const program = gl && link(gl);
  if (!gl || !program) return null;
  // Both counts head the file in four bytes each; the vertices are few enough for the first two.
  const [vertexCount = 0] = new Uint16Array(mesh, 0, 1);
  const indicesAt = 8 + vertexCount * VERTEX_BYTES;
  const indexCount = (mesh.byteLength - indicesAt) / 2;

  gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer());
  gl.bufferData(gl.ARRAY_BUFFER, new Uint8Array(mesh, 8, indicesAt - 8), gl.STATIC_DRAW);
  gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, gl.createBuffer());
  gl.bufferData(
    gl.ELEMENT_ARRAY_BUFFER,
    new Uint16Array(mesh, indicesAt, indexCount),
    gl.STATIC_DRAW,
  );
  gl.vertexAttribPointer(0, 4, gl.SHORT, true, VERTEX_BYTES, 0);
  gl.vertexAttribPointer(1, 3, gl.BYTE, true, VERTEX_BYTES, 8);
  gl.vertexAttribPointer(2, 1, gl.UNSIGNED_BYTE, true, VERTEX_BYTES, 11);
  gl.vertexAttribPointer(3, 2, gl.UNSIGNED_BYTE, false, VERTEX_BYTES, 12);
  for (let index = 0; index < 4; index += 1) gl.enableVertexAttribArray(index);

  gl.bindTexture(gl.TEXTURE_2D, gl.createTexture());
  gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGB, gl.RGB, gl.UNSIGNED_BYTE, materials);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);

  // biome-ignore lint/correctness/useHookAtTopLevel: a WebGL call, not a React hook.
  gl.useProgram(program);
  gl.enable(gl.DEPTH_TEST);
  const at = (name: string) => gl.getUniformLocation(program, name);
  const uniforms = {
    head: at('head'),
    heading: at('heading'),
    breath: at('breath'),
    lids: at('lids'),
    brows: at('brows'),
    look: at('look'),
    music: at('music'),
  };

  return {
    draw({ head, eyes, closed, smile }, breath, [red, green, blue], shine) {
      gl.viewport(0, 0, canvas.width, canvas.height);
      gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);
      gl.uniform1f(uniforms.heading, HEADING * RADIANS);
      gl.uniform3f(
        uniforms.head,
        (head.yaw - HEADING) * RADIANS,
        head.pitch * RADIANS,
        head.roll * RADIANS,
      );
      gl.uniform1f(uniforms.breath, breath);
      // The lids go along with the eyes, as they do on a face.
      const upper = UPPER_OPEN - eyes.pitch * 0.55;
      const lower = LOWER_OPEN - eyes.pitch * 0.25 + smile * 7;
      const lid = (open: number, amount: number) => (open + (SHUT - open) * amount) * RADIANS;
      gl.uniform4f(
        uniforms.lids,
        lid(upper, closed[0]),
        lid(upper, closed[1]),
        lid(lower, closed[0]),
        lid(lower, closed[1]),
      );
      const raise = Math.max(-0.02, -eyes.pitch * 0.003) + smile * 0.035;
      gl.uniform2f(uniforms.brows, raise - closed[0] * 0.03, raise - closed[1] * 0.03);
      const look = lookVector(eyes.yaw, eyes.pitch);
      gl.uniform3fv(uniforms.look, [...look, ...look]);
      gl.uniform3f(uniforms.music, red * shine, green * shine, blue * shine);
      gl.drawElements(gl.TRIANGLES, indexCount, gl.UNSIGNED_SHORT, 0);
    },
  };
}
