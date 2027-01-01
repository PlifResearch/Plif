import assert from 'node:assert/strict'
import { readFileSync, readdirSync } from 'node:fs'
import { homedir } from 'node:os'
import { join } from 'node:path'
import { chromium } from 'playwright-core'

const base = process.env.PLIF_UI_URL ?? 'http://localhost:1420'
const out = process.env.PLIF_SHOTS ?? join(homedir(), '.cache/plif-desktop/plif')
const executablePath = process.env.PLIF_CHROMIUM
const webgl = ['--use-angle=swiftshader', '--enable-unsafe-swiftshader', '--ignore-gpu-blocklist']
const problems = []

const step = async (name, run) => {
  await run()
  console.log(`ok ${name}`)
}

async function open(browser, query, options = {}) {
  const context = await browser.newContext({ viewport: { width: 1280, height: 800 }, ...options })
  const page = await context.newPage()
  page.setDefaultTimeout(60000)
  page.on('pageerror', (e) => problems.push(e.message))
  page.on('console', (m) => m.type() === 'error' && problems.push(m.text()))
  await page.goto(`${base}/${query}`)
  await page.waitForTimeout(900)
  return page
}

const chip = (page) => page.getByRole('button', { name: /^Esforço:/ })
const world = (page) => page.evaluate(() => document.documentElement.dataset.world ?? 'calm')
const openSlider = async (page) => {
  await chip(page).click()
  await page.getByRole('slider').waitFor()
  await page.waitForTimeout(400)
}

function cpu() {
  return readdirSync('/proc')
    .filter((pid) => /^\d+$/.test(pid))
    .reduce((sum, pid) => {
      try {
        if (!readFileSync(`/proc/${pid}/cmdline`, 'utf8').includes('chrome-linux64')) return sum
        const fields = readFileSync(`/proc/${pid}/stat`, 'utf8').split(') ')[1].split(' ')
        return sum + Number(fields[11]) + Number(fields[12])
      } catch {
        return sum
      }
    }, 0)
}

const load = async (page, seconds = 8) => {
  await page.waitForTimeout(2500)
  const before = cpu()
  await page.waitForTimeout(seconds * 1000)
  return `${Math.round((cpu() - before) / seconds)}% of one core`
}

const browser = await chromium.launch({ executablePath, args: webgl })

await step('arrows walk the levels and one press past the end does not unlock', async () => {
  const page = await open(browser, '?effort=high')
  await openSlider(page)
  const slider = page.getByRole('slider')
  await page.keyboard.press('ArrowRight')
  assert.equal(await slider.getAttribute('aria-valuetext'), 'Máximo')
  await page.keyboard.press('ArrowRight')
  await page.waitForTimeout(900)
  assert.equal(await slider.getAttribute('aria-valuetext'), 'Máximo')
  assert.equal(await world(page), 'calm')
  await page.context().close()
})

await step('a short hold returns to max', async () => {
  const page = await open(browser, '?effort=max')
  await openSlider(page)
  await page.keyboard.down('ArrowRight')
  await page.waitForTimeout(350)
  await page.keyboard.up('ArrowRight')
  await page.waitForTimeout(1200)
  assert.equal(await world(page), 'calm')
  assert.equal(await page.getByRole('slider').getAttribute('aria-valuetext'), 'Máximo')
  await page.context().close()
})

await step('holding the arrow breaks the limiter, reload keeps plif, lower level undoes it', async () => {
  const page = await open(browser, '')
  await openSlider(page)
  await page.keyboard.press('End')
  await page.keyboard.press('End')
  await page.keyboard.down('ArrowRight')
  await page.waitForFunction(() => document.documentElement.dataset.world === 'plif')
  await page.keyboard.up('ArrowRight')
  await page.waitForSelector('.wave', { state: 'detached' })
  await page.reload()
  await page.waitForFunction(() => document.documentElement.dataset.world === 'plif')
  assert.equal(await page.locator('.wave').count(), 0)
  await openSlider(page)
  await page.keyboard.press('ArrowLeft')
  await page.waitForTimeout(250)
  await page.screenshot({ path: join(out, '6-undo_graphite_1280x800.png') })
  await page.waitForFunction(() => document.documentElement.dataset.world === 'calm')
  await page.waitForSelector('.wave', { state: 'detached' })
  await page.context().close()
})

await step('reduced motion swaps without the wave', async () => {
  const page = await open(browser, '?effort=max', { reducedMotion: 'reduce' })
  await openSlider(page)
  await page.keyboard.down('ArrowRight')
  await page.waitForFunction(() => document.documentElement.dataset.world === 'plif')
  await page.keyboard.up('ArrowRight')
  assert.equal(await page.locator('.wave').count(), 0)
  await page.screenshot({ path: join(out, '7-reduced_graphite_1280x800.png') })
  await page.context().close()
})

await step('stop one agent and then the whole workflow', async () => {
  const page = await open(browser, '?effort=plif')
  await page.getByRole('textbox', { name: 'Mensagem' }).fill('workflow curto')
  await page.keyboard.press('Enter')
  await page.getByRole('button', { name: 'Acompanhar' }).click()
  await page.waitForTimeout(1500)
  await page.getByRole('button', { name: /mapa/ }).first().click()
  await page.getByRole('button', { name: 'Parar este agente' }).click()
  await page.getByRole('complementary', { name: 'Detalhes do agente' }).getByText('Parado').waitFor()
  await page.getByRole('button', { name: 'Parar workflow' }).click()
  await page.getByRole('status').getByText('Parado').waitFor()
  await page.keyboard.press('Escape')
  await page.getByRole('log').waitFor()
  await page.context().close()
})

await step('cost on software rendering', async () => {
  for (const [name, query] of [['calm home', '?effort=max'], ['plif home', '?effort=plif']]) {
    const page = await open(browser, query)
    console.log(`   ${name}: ${await load(page)}`)
    await page.context().close()
  }
})

await browser.close()

await step('css fallback without webgl', async () => {
  const flat = await chromium.launch({ executablePath, args: ['--disable-webgl', '--disable-3d-apis'] })
  const page = await open(flat, '?effort=plif')
  await page.screenshot({ path: join(out, '8-nogl-home_graphite_1280x800.png') })
  await openSlider(page)
  await page.screenshot({ path: join(out, '9-nogl-slider_graphite_1280x800.png') })
  await flat.close()
})

assert.deepEqual(problems.filter((p) => !/webgl|3D|context/i.test(p)), [])
console.log('done')
