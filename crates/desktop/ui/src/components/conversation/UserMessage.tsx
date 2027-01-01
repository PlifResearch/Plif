import { memo } from 'react'
import type { Item } from '../../state/conversation'
import { t } from '../../strings'
import { Icon } from '../icons/Icon'
import { safeImage } from '../tools/images'

export const UserMessage = memo(function UserMessage({ item }: { item: Extract<Item, { kind: 'user' }> }) {
  const attached = [...item.paths, ...item.skills]
  return (
    <article className="user" aria-label={t.conversation.you}>
      {item.images.map((image, index) => {
        const source = safeImage(image)
        return source && <img key={index} src={source} alt={t.conversation.imageAlt(index + 1)} />
      })}
      {item.text && <p>{item.text}</p>}
      {attached.length > 0 && (
        <ul className="attached" aria-label={t.conversation.attached}>
          {attached.map((name) => (
            <li key={name}>
              <Icon name="file" />
              {name}
            </li>
          ))}
        </ul>
      )}
    </article>
  )
})
