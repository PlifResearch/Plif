import { bayer, head, liquid, noise } from '../../effects/glsl'

export const zone = 56
export const trackHeight = 44

export const trackShader = `${head}
uniform float uThumb, uTrack, uCharge, uTension, uPlif, uFlash, uDefault, uStops;
uniform vec3 uDark, uLight, uTint, uInk;
${bayer}${noise}${liquid}

float box(vec2 p, vec2 half_, float r) {
  vec2 d = abs(p) - half_ + r;
  return length(max(d, 0.0)) + min(max(d.x, d.y), 0.0) - r;
}

vec4 over(vec4 base, vec3 ink, float a) {
  return vec4(ink * a, a) + base * (1.0 - a);
}

void main() {
  vec2 p = vec2(gl_FragCoord.x, uSize.y - gl_FragCoord.y) / uScale;
  float width = uSize.x / uScale;
  float height = uSize.y / uScale;
  float mid = height * 0.5;
  float shake = uCharge * uCharge * 1.8;
  p += shake * vec2(noise(vec2(uTime * 46.0, 1.0)) - 0.5, noise(vec2(uTime * 41.0, 9.0)) - 0.5) * 2.0;

  float end = mix(uTrack, width, uPlif);
  float body = 1.0 - smoothstep(-0.5, 0.5, box(p - vec2(end * 0.5, mid), vec2(end * 0.5, 13.0), 7.0));
  vec4 result = vec4(uInk, 1.0) * body * 0.07;

  vec2 cell = floor(p / 4.0);
  float dotShape = step(max(abs(fract(p.x / 4.0) - 0.45), abs(fract(p.y / 4.0) - 0.45)), 0.34);
  float reach = max(uThumb, 1.0);
  float along = clamp(p.x / reach, 0.0, 1.0);
  float wave = noise(vec2(p.x / 26.0 - uTime * 0.55, p.y / 11.0));
  float density = 0.12 + 0.82 * along * along + 0.35 * (wave - 0.5);
  float lit = step(bayer4(cell), density) * step(p.x, uThumb) * (1.0 - uDefault);
  vec3 ramp = mix(mix(uDark, uTint, smoothstep(0.0, 0.7, along)), uLight, smoothstep(0.72, 1.0, along));
  result = over(result, ramp, lit * dotShape * body);
  result = over(result, uInk, (1.0 - lit) * dotShape * body * 0.13);

  float stop = 0.0;
  for (float i = 0.0; i < 8.0; i++) {
    if (i >= uStops) break;
    float at = uStops < 2.0 ? uTrack : clamp(uTrack * i / (uStops - 1.0), 6.0, uTrack - 6.0);
    stop = max(stop, 1.0 - smoothstep(1.2, 2.0, distance(p, vec2(at, mid))));
  }
  result = over(result, uLight, stop * 0.75);

  float beyond = step(uTrack + 8.0, p.x) * (1.0 - smoothstep(-0.5, 0.5, box(p - vec2(width - zone_ * 0.5 + 4.0, mid), vec2(zone_ * 0.5 - 5.0, 13.0), 7.0)));
  float ghost = step(bayer4(cell), 0.2 + 0.6 * uTension);
  result = over(result, mix(uInk, uTint, uTension), beyond * ghost * dotShape * (0.3 + 0.55 * uTension) * (1.0 - uPlif));

  float bend = uTension * 6.0 * exp(-pow((p.y - mid) / 9.0, 2.0));
  float bar = 1.0 - smoothstep(1.0, 2.0, abs(p.x - uTrack - 4.0 - bend));
  bar *= step(abs(p.y - mid), 17.0);
  float gap = smoothstep(2.0, 9.0, abs(p.y - mid));
  result = over(result, mix(uInk, uLight, uTension), bar * mix(0.55 + 0.45 * uTension, 0.5 * gap, uPlif));

  for (float i = 0.0; i < 6.0; i++) {
    float born = smoothstep(i / 7.0, i / 7.0 + 0.16, uCharge);
    float side = mod(i, 2.0) * 2.0 - 1.0;
    float length_ = (16.0 + 9.0 * i) * born;
    float back = uTrack + 4.0 + bend - p.x;
    float path = mid + side * (1.0 + back * (0.08 + 0.07 * i)) + (noise(vec2(back / 4.0, i * 7.0)) - 0.5) * 9.0;
    float crack = (1.0 - smoothstep(0.5, 1.4, abs(p.y - path))) * step(0.0, back) * step(back, length_) * body;
    result = over(result, uLight, crack * born);
  }

  float spark = smoothstep(46.0, 6.0, distance(p, vec2(uThumb, mid))) * max(0.0, uCharge - 0.3);
  float fleck = step(bayer8(floor(p / 2.0)) + 0.55 - 0.5 * spark, noise(floor(p / 2.0) + floor(uTime * 24.0)));
  result = over(result, uLight, fleck * step(0.01, spark));

  vec2 q = p - vec2(uThumb, mid);
  vec2 half_ = vec2(9.0 + 5.0 * uTension, 18.0 - 4.0 * uTension);
  float d = box(q, half_, 7.0);
  float thumb = 1.0 - smoothstep(-0.6, 0.6, d);
  float shadow = (1.0 - smoothstep(0.0, 7.0, d)) * (1.0 - thumb);
  result = over(result, vec3(0.0), shadow * 0.35);
  vec3 metal = liquid(q / 15.0, uTime * (1.2 + 3.0 * uTension), uDark, uLight, uTint);
  metal += 0.4 * smoothstep(-2.6, -0.4, d) - 0.12 * step(0.0, q.y) * smoothstep(-4.0, 0.0, d);
  if (uDefault > 0.5) {
    result = over(result, uInk, (1.0 - smoothstep(0.4, 1.4, abs(d + 1.0))) * 0.7);
  } else {
    result = over(result, metal, thumb);
  }

  if (uFlash > 0.0) {
    float radius = uFlash * 220.0;
    float ring = 1.0 - smoothstep(0.0, 34.0, abs(distance(p, vec2(uThumb, mid)) - radius));
    float on = step(bayer4(floor(p / 3.0)) + 0.04, ring);
    result = over(result, uLight, on * (1.0 - uFlash * 0.6));
  }
  color = result;
}`.replaceAll('zone_', `${zone}.0`)
