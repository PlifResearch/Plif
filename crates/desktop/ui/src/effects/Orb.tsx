import { useMemo } from 'react'
import { bayer, head, liquid, noise } from './glsl'
import { ShaderCanvas } from './ShaderCanvas'
import { currentTones } from './tone'

const fragment = `${head}
uniform vec3 uDark, uLight, uTint;
uniform float uBusy;
${bayer}${noise}${liquid}
void main() {
  vec2 p = (gl_FragCoord.xy * 2.0 - uSize) / uSize.y;
  float angle = atan(p.y, p.x);
  float wobble = 0.035 * uBusy * sin(angle * 3.0 + uTime * 2.1) + 0.022 * sin(angle * 2.0 - uTime * 1.3);
  float d = length(p) - 0.66 - wobble;
  float edge = 1.0 - smoothstep(-0.03, 0.03, d);
  float z = sqrt(max(0.0, 1.0 - dot(p, p) * 1.6));
  vec3 metal = liquid(p * (1.2 - 0.4 * z), uTime * (0.6 + 1.6 * uBusy), uDark, uLight, uTint);
  metal *= 0.55 + 0.55 * z + 0.35 * pow(max(0.0, dot(vec3(p, z), normalize(vec3(-0.5, 0.7, 0.6)))), 6.0);
  float halo = smoothstep(0.36, 0.0, d) * (1.0 - edge) * (0.3 + 0.5 * uBusy);
  float dots = step(bayer4(floor(gl_FragCoord.xy / (1.5 * uScale))), halo - 0.04);
  color = vec4(metal * edge, edge) + vec4(uTint, 1.0) * dots * 0.7 * (1.0 - edge);
}`

export function Orb({ size, busy }: { size: number; busy: boolean }) {
  const options = useMemo(
    () => ({
      fragment,
      fps: 20,
      uniforms: () => {
        const tone = currentTones()
        return { uDark: tone.metalDark, uLight: tone.metalLight, uTint: tone.accent, uBusy: busy ? 1 : 0 }
      },
    }),
    [busy],
  )
  return <ShaderCanvas className="orb" style={{ width: size, height: size }} options={options} />
}
