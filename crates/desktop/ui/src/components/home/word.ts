import { t } from '../../strings'

export const wordWidth = 280
export const wordHeight = 112
const baseline = 82

export function drawWord(context: CanvasRenderingContext2D, color: string) {
  context.font = "600 80px 'Montserrat Variable'"
  context.textBaseline = 'alphabetic'
  context.fillStyle = color
  const word = t.appName
  const start = (wordWidth - context.measureText(word).width) / 2
  context.fillText(word, start, baseline)
  const left = start + context.measureText('P').width
  const ascent = context.measureText('l').actualBoundingBoxAscent
  const stem = context.measureText('l').width
  context.save()
  context.globalCompositeOperation = 'destination-out'
  context.beginPath()
  context.moveTo(left - 1, baseline - ascent - 1)
  context.lineTo(left + stem + 1, baseline - ascent - 1)
  context.lineTo(left - 1, baseline - ascent + stem + 1)
  context.fill()
  context.restore()
}
