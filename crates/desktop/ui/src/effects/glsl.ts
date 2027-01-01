export const head = `#version 300 es
precision highp float;
uniform vec2 uSize;
uniform float uScale;
uniform float uTime;
out vec4 color;
`

export const bayer = `
float bayer2(vec2 a) { a = floor(a); return fract(a.x / 2.0 + a.y * a.y * 0.75); }
float bayer4(vec2 a) { return bayer2(0.5 * a) * 0.25 + bayer2(a); }
float bayer8(vec2 a) { return bayer4(0.5 * a) * 0.25 + bayer2(a); }
`

export const noise = `
float hash(vec2 p) { return fract(sin(dot(p, vec2(41.3, 289.1))) * 43758.5453); }
float noise(vec2 p) {
  vec2 i = floor(p), f = fract(p);
  f = f * f * (3.0 - 2.0 * f);
  return mix(mix(hash(i), hash(i + vec2(1, 0)), f.x), mix(hash(i + vec2(0, 1)), hash(i + vec2(1, 1)), f.x), f.y);
}
`

export const liquid = `
vec3 liquid(vec2 p, float time, vec3 dark, vec3 light, vec3 tint) {
  float t = time * 0.35;
  vec2 q = vec2(noise(p * 1.6 + t), noise(p * 1.6 - t + 7.0));
  vec2 r = vec2(noise(p * 1.3 + 2.4 * q + t * 0.7), noise(p * 1.3 + 2.4 * q + 3.1));
  float band = 0.5 + 0.5 * sin((p.x * 0.9 + p.y * 1.7 + 3.2 * r.x + 1.6 * r.y) * 3.14159);
  float shine = smoothstep(0.35, 0.98, band);
  vec3 metal = mix(dark, light, shine);
  metal = mix(metal, tint, 0.55 * smoothstep(0.55, 0.05, abs(band - 0.34)) * r.y);
  return metal + pow(band, 12.0) * 0.35;
}
`
