import { useEffect, useRef, useState, type CSSProperties, type ReactNode } from 'react'
import { mountShader, type ShaderHandle, type ShaderOptions } from './shader'

export function ShaderCanvas({
  options,
  className,
  style,
  handle,
  ready,
  version = '',
  fallback,
  label,
}: {
  options: ShaderOptions
  className: string
  style?: CSSProperties
  handle?: { current: ShaderHandle | null }
  ready?: () => Promise<unknown>
  version?: string
  fallback?: ReactNode
  label?: string
}) {
  const ref = useRef<HTMLCanvasElement>(null)
  const latest = useRef(options)
  const [failed, setFailed] = useState(false)
  latest.current = options

  useEffect(() => {
    const canvas = ref.current
    if (!canvas) return
    let mounted: ShaderHandle | null = null
    let cancelled = false
    void (ready?.() ?? Promise.resolve()).then(() => {
      if (cancelled) return
      mounted = mountShader(canvas, {
        ...latest.current,
        uniforms: (time) => latest.current.uniforms(time),
      })
      if (!mounted) return setFailed(true)
      if (handle) handle.current = mounted
    })
    return () => {
      cancelled = true
      mounted?.dispose()
      if (handle) handle.current = null
    }
  }, [version])

  if (failed && fallback !== undefined) return fallback

  return (
    <canvas
      key={version}
      ref={ref}
      className={failed ? `${className} no-gl` : className}
      style={style}
      role={label ? 'img' : undefined}
      aria-label={label}
      aria-hidden={label ? undefined : true}
    />
  )
}
