import { solar } from './solar'

export type IconName = keyof typeof solar

export function Icon({ name, spin = false }: { name: IconName; spin?: boolean }) {
  return (
    <svg className={spin ? 'icon spin' : 'icon'} viewBox="0 0 24 24" aria-hidden="true">
      {solar[name].map(([path, rule], index) => (
        <path key={index} d={path} fillRule={rule} clipRule={rule} />
      ))}
    </svg>
  )
}

export function MorphIcon({ names, active }: { names: [IconName, IconName]; active: boolean }) {
  return (
    <span className="morph" data-active={active || undefined}>
      <Icon name={names[0]} />
      <Icon name={names[1]} spin={names[1] === 'running'} />
    </span>
  )
}

const windowShapes = {
  minimize: 'M5 12h14',
  maximize: 'M8 5.5h8a2.500 2.500 0 0 1 2.500 2.500v8a2.500 2.500 0 0 1-2.500 2.500H8a2.500 2.500 0 0 1-2.500-2.500V8A2.500 2.500 0 0 1 8 5.500z',
}

export function WindowIcon({ name }: { name: keyof typeof windowShapes }) {
  return (
    <svg className="icon icon-window" viewBox="0 0 24 24" aria-hidden="true">
      <path d={windowShapes[name]} />
    </svg>
  )
}
