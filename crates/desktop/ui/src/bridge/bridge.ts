import type { Commands, PlifEnvelope } from './contract'

export type CommandName = keyof Commands

export type Bridge = {
  demo: boolean
  invoke<K extends CommandName>(name: K, args: Commands[K]['args']): Promise<Commands[K]['result']>
  listen(handler: (envelope: PlifEnvelope) => void): Promise<() => void>
  pickFolder(): Promise<string | null>
  openExternal(url: string): Promise<void>
  window: {
    minimize(): void
    toggleMaximize(): void
    close(): void
    startDragging(): void
  }
}
