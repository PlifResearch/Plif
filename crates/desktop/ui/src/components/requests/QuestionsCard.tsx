import { useRef, useState } from 'react'
import type { QuestionSpec } from '../../bridge/contract'
import { t } from '../../strings'
import { useClaimFocus } from '../common/focus'
import { useStore } from '../context'
import { answersOf, emptySelection, toggle, type Selection } from './answers'

export function QuestionsCard({ id, questions }: { id: number; questions: QuestionSpec[] }) {
  const store = useStore()
  const [selections, setSelections] = useState<Selection[]>(() => questions.map(() => emptySelection))
  const answers = answersOf(selections)
  const root = useRef<HTMLFormElement>(null)
  useClaimFocus(root, id, 'input')
  const change = (index: number, next: Selection) =>
    setSelections((current) => current.map((s, i) => (i === index ? next : s)))

  return (
    <form
      ref={root}
      className="request"
      aria-label={t.questions.title}
      onSubmit={(event) => {
        event.preventDefault()
        if (answers) void store.answerInteraction(id, { type: 'answers', answers })
      }}
    >
      <h2>{t.questions.title}</h2>
      <div className="request-scroll">
        {questions.map((question, index) => {
          const selection = selections[index] ?? emptySelection
          const type = question.multi_select ? 'checkbox' : 'radio'
          return (
            <fieldset key={index}>
              <legend>{question.question}</legend>
              <p className="quiet">{question.multi_select ? t.questions.many : t.questions.one}</p>
              {question.options.map((option) => (
                <label key={option.label} className="choice">
                  <input
                    type={type}
                    name={`question-${id}-${index}`}
                    checked={selection.chosen.includes(option.label)}
                    onChange={() => change(index, toggle(selection, option.label, question.multi_select))}
                  />
                  <span>
                    <span className="choice-label">{option.label}</span>
                    <span className="quiet">{option.description}</span>
                  </span>
                </label>
              ))}
              <label className="choice">
                <input
                  type={type}
                  name={`question-${id}-${index}`}
                  checked={selection.other}
                  onChange={() =>
                    change(
                      index,
                      question.multi_select
                        ? { ...selection, other: !selection.other }
                        : { ...selection, other: true, chosen: [] },
                    )
                  }
                />
                <span className="choice-label">{t.questions.other}</span>
              </label>
              {selection.other && (
                <input
                  type="text"
                  className="field"
                  autoFocus
                  aria-label={t.questions.other}
                  placeholder={t.questions.otherPlaceholder}
                  value={selection.text}
                  onChange={(event) => change(index, { ...selection, text: event.target.value })}
                />
              )}
            </fieldset>
          )
        })}
      </div>
      <div className="request-actions">
        <button type="submit" className="button primary" disabled={!answers}>
          {t.questions.submit}
        </button>
        <button type="button" className="button" onClick={() => void store.answerInteraction(id, { type: 'cancel' })}>
          {t.cancel}
        </button>
        {!answers && <span className="quiet">{t.questions.incomplete}</span>}
      </div>
    </form>
  )
}
