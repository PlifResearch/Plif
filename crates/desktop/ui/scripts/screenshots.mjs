import { mkdirSync } from 'node:fs'
import { homedir } from 'node:os'
import { join } from 'node:path'
import { chromium } from 'playwright-core'

const base = process.env.PLIF_UI_URL ?? 'http://localhost:1420'
const out = process.env.PLIF_SHOTS ?? join(homedir(), '.cache/plif-desktop/shots')
const only = process.env.PLIF_ONLY?.split(',')
const combos = [
  ['graphite', 1280, 800],
  ['paper', 1280, 800],
  ['graphite', 800, 560],
]
const expanded = ['/home/pessoa/projetos/cliente-http']

const say = async (page, text, wait) => {
  await page.getByRole('textbox', { name: 'Mensagem' }).fill(text)
  await page.keyboard.press('Enter')
  await page.waitForTimeout(wait)
}
const answered = async (page) => {
  await say(page, 'Faça a espera entre tentativas crescer a cada falha', 1700)
  await page.getByRole('button', { name: 'Permitir' }).click()
  await page.waitForTimeout(4200)
}

const screens = {
  'first-run': { sidebar: null, run: async () => {} },
  home: { run: async () => {} },
  empty: { query: '?fresh', run: async () => {} },
  picker: { run: async (page) => page.locator('.shelf .chip').click() },
  sidebar: {
    run: async (page) => {
      await page.getByRole('button', { name: 'site-da-feira', exact: true }).click()
      await page.getByRole('button', { name: /Atualizar o README/ }).first().hover()
    },
  },
  history: {
    run: async (page) => {
      await page.getByRole('button', { name: /Revisar o tratamento de erros 26/ }).click()
      await page.waitForTimeout(300)
      await page.getByRole('button', { name: /leu 1 arquivo/ }).click()
    },
  },
  running: {
    run: async (page) => {
      await say(page, 'rode algo demorado', 900)
      await say(page, 'depois atualize o README', 300)
    },
  },
  approval: { run: (page) => say(page, 'Faça a espera crescer', 1800) },
  answer: { run: answered },
  diff: { query: '?branches', run: answered },
  branch: {
    query: '?branches',
    run: async (page) => {
      await answered(page)
      await page.getByRole('combobox', { name: 'Branch' }).selectOption({ index: 1 })
    },
  },
  browser: {
    run: async (page) => {
      await answered(page)
      await page.getByRole('button', { name: 'Navegador', exact: true }).click()
    },
  },
  editor: {
    run: async (page) => {
      await answered(page)
      await page.getByRole('button', { name: 'Abrir no editor' }).click()
    },
  },
  closed: {
    run: async (page) => {
      await answered(page)
      await page.keyboard.press('Control+Shift+B')
    },
  },
  collapsed: { sidebar: false, run: answered },
  plan: { run: (page) => say(page, 'faça um plano', 900) },
  questions: { run: (page) => say(page, 'tenho uma pergunta', 900) },
  failure: { run: (page) => say(page, 'simule uma falha', 2000) },
  commands: { run: (page) => page.getByRole('textbox', { name: 'Mensagem' }).fill('/') },
  permissions: {
    run: async (page) => {
      await say(page, 'rode algo demorado', 500)
      await page.keyboard.press('Escape')
      await page.waitForTimeout(300)
      await page.getByRole('button', { name: /^Permissão/ }).click()
    },
  },
  plugins: { run: (page) => page.getByRole('button', { name: 'Plugins' }).click() },
  settings: { run: (page) => page.keyboard.press('Control+,') },
  setup: { query: '?setup', run: async () => {} },
}

mkdirSync(out, { recursive: true })
const browser = await chromium.launch({ executablePath: process.env.PLIF_CHROMIUM })
const problems = new Set()

for (const [palette, width, height] of combos) {
  for (const [name, { query = '', sidebar = true, run }] of Object.entries(screens)) {
    if (only && !only.includes(name)) continue
    const label = `${name}_${palette}_${width}x${height}`
    const context = await browser.newContext({ viewport: { width, height } })
    const page = await context.newPage()
    page.setDefaultTimeout(60000)
    page.on('console', (m) => ['error', 'warning'].includes(m.type()) && problems.add(m.text()))
    page.on('pageerror', (e) => problems.add(e.message))
    await page.addInitScript(
      (value) => localStorage.setItem('plif-desktop-preferences', JSON.stringify(value)),
      { palette, sidebar_open: sidebar, expanded_projects: expanded, permission: 'auto' },
    )
    try {
      await page.goto(`${base}/${query}`)
      await page.waitForTimeout(600)
      await run(page)
      await page.waitForTimeout(600)
      const overflow = await page.evaluate(() =>
        [...document.querySelectorAll('body *')]
          .filter((e) => {
            if (!e.checkVisibility({ visibilityProperty: true })) return false
            const box = e.getBoundingClientRect()
            return box.width > 1 && box.right > innerWidth + 1 && !e.closest('pre, .diff-scroll, .table-scroll')
          })
          .map((e) => String(e.getAttribute('class') ?? e.tagName))
          .slice(0, 5),
      )
      if (overflow.length) problems.add(`${label} overflow: ${overflow.join(', ')}`)
    } catch (error) {
      problems.add(`${label}: ${error.message.slice(0, 300)}`)
    }
    await page.screenshot({ path: join(out, `${label}.png`) })
    await context.close()
  }
}

await browser.close()
console.log(problems.size ? [...problems].join('\n') : 'no console problems, no horizontal overflow')
console.log(out)
