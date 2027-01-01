export type Selection = { chosen: string[]; other: boolean; text: string }

export const emptySelection: Selection = { chosen: [], other: false, text: '' }

export function answersOf(selections: Selection[]): string[][] | null {
  const answers = selections.map((s) => [...s.chosen, ...(s.other && s.text.trim() ? [s.text.trim()] : [])])
  return answers.every((a) => a.length > 0) ? answers : null
}

export function toggle(selection: Selection, label: string, multi: boolean): Selection {
  if (!multi) return { ...selection, chosen: [label], other: false }
  const chosen = selection.chosen.includes(label)
    ? selection.chosen.filter((c) => c !== label)
    : [...selection.chosen, label]
  return { ...selection, chosen }
}
