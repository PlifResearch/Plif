import { mkdirSync } from 'node:fs'
import { homedir } from 'node:os'
import { join } from 'node:path'
import { chromium } from 'playwright-core'

const base = process.env.PLIF_UI_URL ?? 'http://localhost:1420'
const out = process.env.PLIF_SHOTS ?? join(homedir(), '.cache/plif-desktop/plif')
const only = process.env.PLIF_ONLY?.split(',')
const webgl = ['--use-angle=swiftshader', '--enable-unsafe-swiftshader', '--ignore-gpu-blocklist']

mkdirSync(out, { recursive: true })
const browser = await chromium.launch({ executablePath: process.env.PLIF_CHROMIUM, args: webgl })
const problems = new Set()

const say = async (page, text) => {
  await page.getByRole('textbox', { name: 'Mensagem' }).fill(text)
  await page.keyboard.press('Enter')
}

async function screen(name, { palette = 'graphite', width = 1280, height = 800, effort = 'plif', sidebar = true }, run) {
  if (only && !only.some((part) => name.startsWith(part))) return
  const context = await browser.newContext({ viewport: { width, height } })
  const page = await context.newPage()
  page.setDefaultTimeout(60000)
  page.on('console', (m) => ['error', 'warning'].includes(m.type()) && problems.add(m.text()))
  page.on('pageerror', (e) => problems.add(e.message))
  await page.addInitScript(
    (value) => localStorage.setItem('plif-desktop-preferences', JSON.stringify(value)),
    { palette, sidebar_open: sidebar, expanded_projects: ['/home/pessoa/projetos/cliente-http'], permission: 'auto' },
  )
  const shot = async (label = name) => {
    await page.screenshot({ path: join(out, `${label}_${palette}_${width}x${height}.png`) })
    const wide = await page.evaluate(() => document.documentElement.scrollWidth > innerWidth)
    if (wide) problems.add(`${label}: horizontal overflow`)
  }
  try {
    await page.goto(`${base}/?effort=${effort}`)
    await page.waitForTimeout(900)
    await run(page, shot)
  } catch (error) {
    problems.add(`${name}: ${error.message.slice(0, 300)}`)
    await shot(`${name}-failed`)
  }
  await context.close()
}

async function unlock(page, shot) {
  await page.getByRole('button', { name: /^Esforço/ }).click()
  await page.waitForTimeout(700)
  await shot('1-before')
  const box = await page.getByRole('slider').boundingBox()
  const y = box.y + box.height / 2
  const end = box.x + box.width - 56
  await page.mouse.move(end - 40, y)
  await page.mouse.down()
  await page.mouse.move(end, y, { steps: 3 })
  await page.mouse.move(end + 70, y, { steps: 3 })
  await page.waitForTimeout(250)
  await shot('2-resistance')
  await page.mouse.move(end + 140, y, { steps: 2 })
  await page.waitForTimeout(280)
  await shot('3-cracking')
  await page.waitForSelector('.wave', { state: 'attached' })
  await page.mouse.up()
  await page.waitForTimeout(260)
  await shot('4-wave')
  await page.waitForTimeout(2200)
  await shot('5-after')
}

for (const [palette, width, height] of [['graphite', 1280, 800], ['paper', 800, 560]]) {
  await screen('unlock', { palette, width, height, effort: 'max' }, unlock)
}
await screen('slider-low', { effort: 'low' }, async (page, shot) => {
  await page.getByRole('button', { name: /^Esforço/ }).click()
  await page.waitForTimeout(700)
  await shot()
})

for (const [palette, width, height] of [['graphite', 1280, 800], ['paper', 1280, 800], ['graphite', 800, 560]]) {
  const size = { palette, width, height }
  await screen('world-home', size, async (page, shot) => {
    await page.waitForTimeout(1500)
    await shot()
  })
  await screen('world-conversation', size, async (page, shot) => {
    await say(page, 'Faça a espera entre tentativas crescer a cada falha, com um workflow')
    await page.waitForTimeout(9000)
    await shot()
  })
}

for (const [label, text] of [['flow-1', 'workflow solo'], ['flow-4', 'workflow curto'], ['flow-16', 'workflow grande']]) {
  for (const [palette, width, height] of [['graphite', 1280, 800], ['graphite', 800, 560]]) {
    await screen(label, { palette, width, height, effort: label === 'flow-4' ? 'high' : 'plif' }, async (page, shot) => {
      await say(page, text)
      await page.getByRole('button', { name: 'Acompanhar' }).click()
      await page.waitForTimeout(label === 'flow-16' ? 10500 : 6000)
      await shot()
      if (label !== 'flow-4') return
      await page.getByRole('button', { name: /cálculo|documentação/ }).first().click()
      await page.waitForTimeout(8000)
      await shot(`${label}-detail`)
    })
  }
}

await browser.close()
console.log(problems.size ? [...problems].join('\n') : 'no console problems, no horizontal overflow')
console.log(out)
