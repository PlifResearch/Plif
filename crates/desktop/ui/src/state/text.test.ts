import { describe, expect, it } from 'vitest'
import { splitBlocks } from '../components/conversation/blocks'
import { answersOf, emptySelection, toggle } from '../components/requests/answers'
import { matchCommands } from './commands'
import { diffChange } from './diff'
import { insertMention, mentionQuery, mentionsIn } from './mentions'
import { toolTarget } from './tools'

describe('composer text', () => {
  it('finds and replaces a mention at the start of a word only', () => {
    expect(mentionQuery('mail@host', 9)).toBeNull()
    const at = mentionQuery('veja @cli', 9)!
    expect(at.query).toBe('cli')
    expect(insertMention('veja @cli', at, 'src/client.rs').draft).toBe('veja @src/client.rs ')
  })

  it('only attaches mentions still present in the text', () => {
    const known = [{ kind: 'path' as const, value: 'a.rs' }, { kind: 'skill' as const, value: 'revisao' }]
    expect(mentionsIn('use @revisao', known)).toEqual({ paths: [], skills: ['revisao'] })
  })

  it('suggests commands only while the first word is being typed', () => {
    expect(matchCommands('/co')).toEqual(['/compact'])
    expect(matchCommands('/goal x')).toEqual([])
  })
})

describe('rendering helpers', () => {
  it('does not split a fenced block on blank lines', () => {
    expect(splitBlocks('a\n\n```\nx\n\ny\n```\n\nb')).toEqual(['a', '```\nx\n\ny\n```', 'b'])
  })

  it('counts added and removed lines', () => {
    expect(diffChange({ path: 'a', old: 'x\ny\n', new: 'x\nz\nw\n' })).toMatchObject({ added: 2, removed: 1 })
    expect(diffChange({ path: 'a', old: null, new: 'x\n' })).toMatchObject({ added: 1, removed: 0 })
  })

  it('names the target of a tool, including patches', () => {
    expect(toolTarget('{"command":"ls\\n-a"}')).toBe('ls')
    expect(toolTarget('{"patch":"*** Update File: a.rs\\n*** Add File: b.rs"}')).toBe('a.rs, b.rs')
    expect(toolTarget('not json')).toBe('')
  })

  it('requires an answer to every question and keeps one choice when single', () => {
    const one = toggle(toggle(emptySelection, 'a', false), 'b', false)
    expect(one.chosen).toEqual(['b'])
    expect(answersOf([one, emptySelection])).toBeNull()
    expect(answersOf([one, { chosen: [], other: true, text: ' x ' }])).toEqual([['b'], ['x']])
  })
})
