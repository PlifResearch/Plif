const allowed = ['image/png', 'image/jpeg', 'image/gif', 'image/webp']

export function safeImage(image: { media_type: string; data: string }): string | null {
  return allowed.includes(image.media_type) && /^[A-Za-z0-9+/=\s]+$/.test(image.data)
    ? `data:${image.media_type};base64,${image.data}`
    : null
}

export const isAllowedImageType = (type: string) => allowed.includes(type)
