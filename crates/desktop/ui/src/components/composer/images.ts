import type { ImageInput } from '../../bridge/contract'
import { isAllowedImageType } from '../tools/images'

const limit = 8 * 1024 * 1024

export function readImage(file: File): Promise<ImageInput | null> {
  if (!isAllowedImageType(file.type) || file.size > limit) return Promise.resolve(null)
  return new Promise((resolve) => {
    const reader = new FileReader()
    reader.onerror = () => resolve(null)
    reader.onload = () => {
      const data = String(reader.result).split(',')[1]
      resolve(data ? { media_type: file.type, data } : null)
    }
    reader.readAsDataURL(file)
  })
}
