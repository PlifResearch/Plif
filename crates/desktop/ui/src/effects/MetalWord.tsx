import { useMemo, type ReactNode } from 'react'
import { t } from '../strings'
import { drawWord, wordHeight, wordWidth } from '../components/home/word'
import { bayer, head, liquid, noise } from './glsl'
import { ShaderCanvas } from './ShaderCanvas'
import { currentTones } from './tone'

const fragment = `${head}
uniform vec3 uDark, uLight, uTint;
uniform sampler2D uWord;
${bayer}${noise}${liquid}
void main() {
  vec2 uv = gl_FragCoord.xy / uSize;
  float letter = texture(uWord, uv).a;
  float bevel = letter - texture(uWord, uv + vec2(-0.006, 0.014)).a;
  vec2 p = (gl_FragCoord.xy - 0.5 * uSize) / uSize.y;
  vec3 metal = liquid(p * 1.5, uTime * 0.6, uDark, uLight, uTint);
  metal += max(0.0, bevel) * 0.55 - max(0.0, -bevel) * 0.25;
  float under = texture(uWord, uv + vec2(0.0, 0.11)).a * (1.0 - letter);
  float dots = step(bayer4(floor(gl_FragCoord.xy / (2.0 * uScale))) + 0.04, under * 0.5 * (1.0 - uv.y));
  color = vec4(metal * letter, letter) + vec4(uTint, 1.0) * dots * 0.6;
}`

function texture() {
  const canvas = document.createElement('canvas')
  canvas.width = wordWidth * 3
  canvas.height = wordHeight * 3
  const context = canvas.getContext('2d')
  if (context) {
    context.scale(3, 3)
    drawWord(context, '#fff')
  }
  return canvas
}

const ready = () => document.fonts.load("600 80px 'Montserrat Variable'")

export function MetalWord({ scale, fallback }: { scale: number; fallback: ReactNode }) {
  const options = useMemo(
    () => ({
      fragment,
      texture,
      fps: 24,
      uniforms: () => {
        const tone = currentTones()
        return { uDark: tone.metalDark, uLight: tone.metalLight, uTint: tone.accent }
      },
    }),
    [],
  )
  return (
    <ShaderCanvas
      label={t.appName}
      className="metal-word"
      style={{ width: wordWidth * scale, height: wordHeight * scale }}
      options={options}
      ready={ready}
      fallback={fallback}
    />
  )
}
