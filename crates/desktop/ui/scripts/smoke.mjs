import { homedir } from 'node:os'
import { join } from 'node:path'
import assert from 'node:assert/strict'
import { chromium } from 'playwright-core'

const base = process.env.PLIF_UI_URL ?? 'http://localhost:1420'
const out = process.env.PLIF_SHOTS ?? join(homedir(), '.cache/plif-desktop/shots')
const browser = await chromium.launch({ executablePath: process.env.PLIF_CHROMIUM })
const problems = []
const open = async (query, options) => {
  const page = await browser.newPage(options)
  page.on('pageerror', (e) => problems.push(e.message))
  page.on('console', (m) => m.type() === 'error' && problems.push(m.text()))
  await page.goto(`${base}/${query}`)
  return page
}
const page = await open('', { viewport: { width: 800, height: 560 } })

const box = page.getByRole('textbox', { name: 'Mensagem' })
const step = async (name, run) => {
  await run()
  console.log(`ok ${name}`)
}

await step('first message opens the recent project', async () => {
  await box.fill('rode algo demorado')
  await page.keyboard.press('Enter')
  await page.getByRole('button', { name: 'Parar' }).waitFor()
})

await step('escape interrupts', async () => {
  await page.waitForTimeout(600)
  await page.keyboard.press('Escape')
  await page.getByText('Turno interrompido.').waitFor()
})

await step('mention is picked with tab', async () => {
  await box.fill('')
  await box.pressSequentially('veja @lib')
  await page.getByRole('option', { name: /src\/lib\.rs/ }).waitFor()
  await page.keyboard.press('Tab')
  assert.equal(await box.inputValue(), 'veja @src/lib.rs ')
})

await step('model command opens the menu and keeps the conversation', async () => {
  await box.fill('/model')
  await page.keyboard.press('Enter')
  await page.getByRole('menuitemradio', { name: 'deepseek-v4-pro' }).click()
  await page.getByText('Modelo trocado para deepseek-v4-pro.').waitFor()
  await page.getByText('Turno interrompido.').waitFor()
})

await step('permission cycles from the keyboard', async () => {
  await page.keyboard.press('Control+Shift+M')
  await page.getByRole('button', { name: 'Permissão: Plano' }).waitFor()
})

await step('pasted image becomes a removable thumbnail', async () => {
  await box.evaluate((element) => {
    const data = new DataTransfer()
    data.items.add(new File([new Uint8Array([137, 80, 78, 71])], 'a.png', { type: 'image/png' }))
    element.dispatchEvent(new ClipboardEvent('paste', { clipboardData: data, bubbles: true, cancelable: true }))
  })
  await page.getByRole('button', { name: 'Remover imagem' }).click()
  assert.equal(await page.getByRole('button', { name: 'Remover imagem' }).count(), 0)
})

await step('panel, sidebar and settings shortcuts', async () => {
  await page.keyboard.press('Control+Shift+B')
  await page.getByRole('complementary', { name: 'Diferenças' }).waitFor()
  await page.keyboard.press('Control+Shift+B')
  await page.getByRole('complementary', { name: 'Diferenças' }).waitFor({ state: 'hidden' })
  await page.keyboard.press('Control+b')
  await page.getByRole('button', { name: 'Recolher barra lateral' }).click()
  await page.getByRole('button', { name: 'Mostrar barra lateral' }).waitFor()
  await page.keyboard.press('Control+,')
  await page.getByRole('radio', { name: 'Maior' }).check({ force: true })
  await page.keyboard.press('Escape')
  await page.screenshot({ path: join(out, 'larger-text-min.png') })
})

await step('questions can be answered at the minimum size', async () => {
  await box.fill('tenho uma pergunta')
  await page.keyboard.press('Enter')
  await page.getByRole('radio', { name: /No config/ }).waitFor()
  await page.screenshot({ path: join(out, 'larger-questions-min.png') })
  await page.getByRole('radio', { name: /No config/ }).check()
  await page.getByRole('checkbox', { name: /Limite/ }).check()
  await page.getByRole('button', { name: 'Responder' }).click()
  await page.getByText('Certo, sigo com essas escolhas.').waitFor()
})

await step('keyboard can deny a permission', async () => {
  await box.fill('faça a mudança')
  await page.keyboard.press('Enter')
  const card = page.getByRole('region', { name: 'A Plif pede permissão' })
  await card.waitFor()
  await card.focus()
  await page.keyboard.press('n')
  await page.getByText('Tudo bem, não rodei os testes.').waitFor()
})

await step('wordmark settles crisp on the home screen', async () => {
  await page.getByRole('button', { name: 'Nova conversa' }).click()
  await page.waitForTimeout(2200)
  await page.screenshot({ path: join(out, 'wordmark-final.png') })
})

const wide = { viewport: { width: 1280, height: 800 } }
const icon = (view, name) => view.getByRole('button', { name, exact: true })
const panel = (view, name = 'Diferenças') => view.getByRole('complementary', { name })
const settled = async (view) => {
  await view.waitForFunction(() => document.querySelector('.panel').getAnimations().length === 0)
  return view.locator('.panel').evaluate((element) => element.offsetWidth)
}
const morph = (view) =>
  view.locator('.panel').evaluate((element) => {
    const width = element.getAnimations().find((animation) => animation.transitionProperty === 'width')
    return width ? width.effect.getTiming().duration : 0
  })
const ask = async (view) => {
  await view.getByRole('textbox', { name: 'Mensagem' }).fill('faça a mudança')
  await view.keyboard.press('Enter')
  await view.getByRole('button', { name: 'Permitir' }).click()
  await view.getByRole('button', { name: 'Enviar' }).waitFor()
}

const work = await open('?branches', wide)

await step('the first change opens the differences, and a closed panel stays closed', async () => {
  await work.getByRole('textbox', { name: 'Mensagem' }).waitFor()
  assert.equal(await panel(work).count(), 0)
  await ask(work)
  await panel(work).waitFor()
  assert.equal(await settled(work), 360)
  assert.equal(await icon(work, 'Diferenças').getAttribute('aria-pressed'), 'true')
  await icon(work, 'Diferenças').click()
  assert.equal(await morph(work), 240)
  assert.equal(await settled(work), 0)
  await ask(work)
  assert.equal(await panel(work).count(), 0)
})

await step('the edited line opens the differences at the file that was clicked', async () => {
  const line = work.getByRole('button', { name: 'Editou client.rs e retry.rs' }).last()
  const shown = () => work.locator('.file-row[aria-current="true"]').getAttribute('title')
  await line.getByText('retry.rs').click()
  await panel(work).waitFor()
  assert.equal(await shown(), 'tests/retry.rs')
  await line.getByText('Editou').click()
  assert.equal(await shown(), 'src/client.rs')
  await line.focus()
  await icon(work, 'Diferenças').click()
  await line.press('Enter')
  await panel(work).waitFor()
})

await step('long lines of the difference wrap instead of being cut', async () => {
  const scroll = work.locator('.pane .diff-scroll')
  assert.ok(await scroll.evaluate((element) => element.scrollWidth <= element.clientWidth))
})

await step('the conversation keeps its end while the panel moves', async () => {
  await work.setViewportSize({ width: 1280, height: 620 })
  const gap = () =>
    work.locator('.conversation').evaluate((e) => Math.round(e.scrollHeight - e.scrollTop - e.clientHeight))
  for (const name of ['Editor de código', 'Navegador', 'Navegador', 'Editor de código', 'Diferenças']) {
    await icon(work, name).click()
    await settled(work)
    await work.waitForTimeout(80)
    assert.ok((await gap()) < 2, `${name}: ${await gap()}`)
  }
  await work.setViewportSize(wide.viewport)
})

await step('the editor takes 640 px in 320 ms and the icon closes it', async () => {
  await work.getByRole('button', { name: 'Abrir no editor' }).click()
  assert.equal(await morph(work), 320)
  assert.equal(await settled(work), 640)
  await panel(work, 'Editor de código').getByText('etapa 4').waitFor()
  await icon(work, 'Navegador').click()
  assert.equal(await settled(work), 360)
  await panel(work, 'Navegador').getByText('etapa 2').waitFor()
  await work.keyboard.press('Control+Shift+B')
  assert.equal(await settled(work), 0)
  await work.keyboard.press('Control+Shift+B')
  await panel(work, 'Navegador').waitFor()
})

await step('the branches of the agents are only read', async () => {
  await icon(work, 'Diferenças').click()
  const branches = work.getByRole('combobox', { name: 'Branch' })
  await branches.selectOption('plif/espera-crescente/a3-calculo')
  await panel(work).getByText('espera_fixa.rs').click()
  await panel(work).getByText('pub const ESPERA').waitFor()
  await branches.selectOption('plif/espera-crescente/a4-testes')
  await panel(work).getByText('Esta branch não tem mudanças').waitFor()
  await branches.selectOption('')
  await panel(work).getByText('retry.rs').waitFor()
  const buttons = await panel(work).getByRole('button').allInnerTexts()
  assert.ok(buttons.every((text) => !/merge|juntar|mesclar/i.test(text)), buttons.join(', '))
})

await step('a request is never covered by the panel at the minimum size', async () => {
  const small = await open('', { viewport: { width: 720, height: 480 } })
  await small.keyboard.press('Control+b')
  await small.getByRole('textbox', { name: 'Mensagem' }).fill('faça a mudança')
  await small.keyboard.press('Enter')
  await small.getByRole('button', { name: 'Recusar' }).click()
  await small.getByText('Tudo bem, não rodei os testes.').waitFor()
  await panel(small).waitFor()
  await small.close()
})

await step('reduced motion opens the panel without a transition', async () => {
  const calm = await open('', { ...wide, reducedMotion: 'reduce' })
  await calm.getByRole('textbox', { name: 'Mensagem' }).fill('rode algo demorado')
  await calm.keyboard.press('Enter')
  await icon(calm, 'Editor de código').click()
  assert.equal(await morph(calm), 0)
  assert.equal(await calm.locator('.panel').evaluate((element) => element.offsetWidth), 640)
  await calm.close()
})

await browser.close()
assert.deepEqual(problems, [])
