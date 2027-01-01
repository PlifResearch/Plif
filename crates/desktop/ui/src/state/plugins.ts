import type { PluginList } from '../bridge/contract'

export type Plugins =
  | { status: 'loading' }
  | { status: 'failed'; message: string }
  | { status: 'ready'; list: PluginList }
