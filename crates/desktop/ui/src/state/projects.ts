import type { ChatInfo, ProjectInfo } from '../bridge/contract'
import { baseName } from './format'

export type OpenChat = { session: string; chat: string; project: string; title: string; updated_ms: number }

export type ChatEntry = ChatInfo & { session: string | null }

export type ProjectEntry = { path: string; name: string; chats: ChatEntry[] }

export function projectsView(listed: ProjectInfo[], open: OpenChat[]): ProjectEntry[] {
  const known = new Set(listed.map((p) => p.path))
  const extra = [...new Set(open.map((o) => o.project))].filter((path) => !known.has(path))
  const all = [...listed, ...extra.map((path) => ({ path, name: baseName(path), chats: [] }))]
  return all.map((project) => {
    const mine = open.filter((o) => o.project === project.path)
    const chats: ChatEntry[] = project.chats.map((chat) => ({
      ...chat,
      session: mine.find((o) => o.chat === chat.id)?.session ?? null,
    }))
    const fresh = mine
      .filter((o) => o.title && !project.chats.some((chat) => chat.id === o.chat))
      .map((o) => ({ id: o.chat, title: o.title, updated_ms: o.updated_ms, session: o.session }))
      .reverse()
    return { path: project.path, name: project.name, chats: [...fresh, ...chats] }
  })
}

export function withProject(listed: ProjectInfo[], path: string): ProjectInfo[] {
  if (listed.some((p) => p.path === path)) return listed
  return [{ path, name: baseName(path), chats: [] }, ...listed]
}

export function parentName(path: string): string {
  return path.replace(/[\\/]+$/, '').split(/[\\/]/).at(-2) ?? ''
}
