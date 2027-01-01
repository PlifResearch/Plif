import { bayer, head, noise } from './glsl'
import { ShaderCanvas } from './ShaderCanvas'
import { currentTones } from './tone'

const fragment = `${head}
uniform vec3 uTint, uInk;
uniform float uStrength;
${bayer}${noise}
void main() {
  vec2 cell = floor(gl_FragCoord.xy / (3.0 * uScale));
  vec2 uv = gl_FragCoord.xy / uSize;
  float t = uTime * 0.03;
  float flow = noise(uv * vec2(3.0, 2.0) + vec2(t, -t * 0.6) + noise(uv * 4.0 - t) * 1.4);
  float source = 1.0 - smoothstep(0.0, 1.15, distance(uv * vec2(1.0, 0.7), vec2(0.82, 0.78)));
  float low = 1.0 - smoothstep(0.0, 0.7, distance(uv, vec2(0.0, 0.0)));
  float amount = smoothstep(0.25, 0.95, flow) * (0.85 * source + 0.55 * low);
  float on = step(bayer8(cell) + 0.04, amount);
  vec3 ink = mix(uInk, uTint, clamp(source * 1.6, 0.0, 1.0));
  color = vec4(ink, 1.0) * on * uStrength;
}`

const options = {
  fragment,
  fps: 12,
  density: 0.5,
  uniforms: () => {
    const tone = currentTones()
    return { uTint: tone.accent, uInk: tone.ink, uStrength: tone.light ? 0.3 : 0.4 }
  },
}

export function Field({ palette }: { palette: string }) {
  return <ShaderCanvas className="field-canvas" options={options} version={palette} />
}
