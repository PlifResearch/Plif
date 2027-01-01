import { reducedMotion } from '../components/icons/motion'

export type Uniforms = Record<string, number | number[]>

export type ShaderOptions = {
  fragment: string
  uniforms: (time: number) => Uniforms
  fps?: number
  density?: number
  texture?: () => TexImageSource
}

export type ShaderHandle = { redraw: () => void; dispose: () => void }

const vertex = `#version 300 es
void main() {
  vec2 corner = vec2((gl_VertexID << 1) & 2, gl_VertexID & 2);
  gl_Position = vec4(corner * 2.0 - 1.0, 0.0, 1.0);
}`

const maxPixels = 1_200_000
const stillTime = 7.3

function compile(gl: WebGL2RenderingContext, fragment: string) {
  const program = gl.createProgram()
  for (const [type, source] of [
    [gl.VERTEX_SHADER, vertex],
    [gl.FRAGMENT_SHADER, fragment],
  ] as const) {
    const shader = gl.createShader(type)
    if (!shader) return null
    gl.shaderSource(shader, source)
    gl.compileShader(shader)
    gl.attachShader(program, shader)
  }
  gl.linkProgram(program)
  return gl.getProgramParameter(program, gl.LINK_STATUS) ? program : null
}

export function mountShader(canvas: HTMLCanvasElement, options: ShaderOptions): ShaderHandle | null {
  const gl = canvas.getContext('webgl2', {
    antialias: false,
    depth: false,
    premultipliedAlpha: true,
    powerPreference: 'low-power',
  })
  if (!gl) return null
  let program = compile(gl, options.fragment)
  if (!program) return null

  const locations = new Map<string, WebGLUniformLocation | null>()
  let frame = 0
  let last = -Infinity
  let visible = true
  let disposed = false

  const set = (name: string, value: number | number[]) => {
    if (!locations.has(name)) locations.set(name, gl.getUniformLocation(program!, name))
    const location = locations.get(name) ?? null
    if (typeof value === 'number') gl.uniform1f(location, value)
    else if (value.length === 2) gl.uniform2fv(location, value)
    else if (value.length === 3) gl.uniform3fv(location, value)
    else gl.uniform4fv(location, value)
  }

  const upload = () => {
    if (!options.texture) return
    gl.bindTexture(gl.TEXTURE_2D, gl.createTexture())
    gl.pixelStorei(gl.UNPACK_FLIP_Y_WEBGL, true)
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, options.texture())
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR)
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE)
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE)
  }

  const size = () => {
    const width = canvas.clientWidth
    const height = canvas.clientHeight
    let scale = (options.density ?? 1) * Math.min(window.devicePixelRatio || 1, 2)
    if (width * height * scale * scale > maxPixels) scale = Math.sqrt(maxPixels / (width * height))
    canvas.width = Math.max(1, Math.round(width * scale))
    canvas.height = Math.max(1, Math.round(height * scale))
  }

  const paint = (seconds: number) => {
    if (disposed || gl.isContextLost() || !program) return
    gl.viewport(0, 0, canvas.width, canvas.height)
    gl.useProgram(program)
    set('uSize', [canvas.width, canvas.height])
    set('uScale', canvas.width / Math.max(1, canvas.clientWidth))
    set('uTime', seconds)
    for (const [name, value] of Object.entries(options.uniforms(seconds))) set(name, value)
    gl.drawArrays(gl.TRIANGLES, 0, 3)
  }

  const running = () => !disposed && visible && !document.hidden && !reducedMotion()

  const tick = (now: number) => {
    frame = 0
    if (!running()) return
    if (now - last >= 1000 / (options.fps ?? 30) - 2) {
      paint(now / 1000)
      last = now
    }
    frame = requestAnimationFrame(tick)
  }

  const redraw = () => {
    paint(reducedMotion() ? stillTime : performance.now() / 1000)
    if (!frame && running()) frame = requestAnimationFrame(tick)
  }

  const sizes = new ResizeObserver(() => {
    size()
    redraw()
  })
  const seen = new IntersectionObserver(([entry]) => {
    visible = entry?.isIntersecting ?? true
    if (visible) redraw()
  })
  const lost = (event: Event) => event.preventDefault()
  const restored = () => {
    locations.clear()
    program = compile(gl, options.fragment)
    upload()
    redraw()
  }

  canvas.addEventListener('webglcontextlost', lost)
  canvas.addEventListener('webglcontextrestored', restored)
  document.addEventListener('visibilitychange', redraw)
  upload()
  size()
  redraw()
  sizes.observe(canvas)
  seen.observe(canvas)

  return {
    redraw,
    dispose: () => {
      disposed = true
      cancelAnimationFrame(frame)
      sizes.disconnect()
      seen.disconnect()
      canvas.removeEventListener('webglcontextlost', lost)
      canvas.removeEventListener('webglcontextrestored', restored)
      document.removeEventListener('visibilitychange', redraw)
      gl.getExtension('WEBGL_lose_context')?.loseContext()
    },
  }
}
