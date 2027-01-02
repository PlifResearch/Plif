import { useEffect, useRef, useState } from 'react'

const slack = 32

export function useFollow(key: string, userMessages: number) {
  const scroller = useRef<HTMLDivElement>(null)
  const content = useRef<HTMLDivElement>(null)
  const pinned = useRef(true)
  const top = useRef(0)
  const [away, setAway] = useState(false)

  const toEnd = () => {
    pinned.current = true
    setAway(false)
    const element = scroller.current
    if (element) element.scrollTop = element.scrollHeight
  }

  useEffect(toEnd, [key, userMessages])

  useEffect(() => {
    const observer = new ResizeObserver(() => {
      const element = scroller.current
      if (element && pinned.current) element.scrollTop = element.scrollHeight
    })
    if (content.current) observer.observe(content.current)
    if (scroller.current) observer.observe(scroller.current)
    return () => observer.disconnect()
  }, [key])

  const onScroll = () => {
    const element = scroller.current
    if (!element) return
    const atEnd = element.scrollHeight - element.scrollTop - element.clientHeight < slack
    const wentUp = element.scrollTop < top.current - 1
    top.current = element.scrollTop
    pinned.current = atEnd || (pinned.current && !wentUp)
    setAway(!pinned.current)
  }

  return { scroller, content, away, onScroll, toEnd }
}
