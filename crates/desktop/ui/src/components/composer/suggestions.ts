import { useEffect, useState } from 'react'
import { matchCommands } from '../../state/commands'
import { mentionQuery } from '../../state/mentions'
import type { Session } from '../../state/store'
import { t } from '../../strings'
import { useStore } from '../context'

export type Suggestion = {
  id: string
  group: string
  label: string
  hint: string
  kind: 'command' | 'path' | 'skill'
  value: string
}

const fileLimit = 8

export function useSuggestions(session: Session | null, text: string, caret: number) {
  const store = useStore()
  const at = session ? mentionQuery(text, caret) : null
  const query = at?.query ?? null
  const id = session?.info.id ?? null
  const [files, setFiles] = useState<{ query: string; paths: string[] } | null>(null)

  useEffect(() => {
    if (query === null || id === null) {
      setFiles(null)
      return
    }
    let current = true
    const timer = setTimeout(() => {
      void store.bridge
        .invoke('search_files', { session: id, query })
        .then((paths) => current && setFiles({ query, paths }))
        .catch(store.fail)
    }, 80)
    return () => {
      current = false
      clearTimeout(timer)
    }
  }, [query, id])

  const commands: Suggestion[] = matchCommands(text).map((name) => ({
    id: name,
    group: t.composer.commands,
    label: name,
    hint: t.commands[name],
    kind: 'command',
    value: name,
  }))

  const skills: Suggestion[] =
    query === null
      ? []
      : (session?.info.skills ?? [])
          .filter((skill) => `${skill.id} ${skill.name}`.toLowerCase().includes(query.toLowerCase()))
          .map((skill) => ({
            id: `skill-${skill.id}`,
            group: t.composer.skills,
            label: skill.name,
            hint: skill.description,
            kind: 'skill',
            value: skill.id,
          }))

  const paths: Suggestion[] =
    query === null
      ? []
      : (files?.paths ?? []).slice(0, fileLimit).map((path) => ({
          id: `path-${path}`,
          group: t.composer.files,
          label: path,
          hint: '',
          kind: 'path',
          value: path,
        }))

  const items = [...commands, ...skills, ...paths]
  const status =
    query !== null && items.length === 0
      ? files?.query === query
        ? t.composer.noFiles
        : t.composer.searching
      : null

  return { at, items, status, key: `${query ?? ''}:${commands.length > 0 ? text : ''}` }
}
