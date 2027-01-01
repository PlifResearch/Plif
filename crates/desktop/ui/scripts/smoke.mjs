import { homedir } from 'node:os'
import { join } from 'node:path'
import assert from 'node:assert/strict'
import { chromium } from 'playwright-core'

const base = process.env.PLIF_UI_URL ?? 'http://localhost:1420'
const out = process.env.PLIF_SHOTS ?? join(homedir(), '.cache/plif-desktop/shots')
const browser = await chromium.launch({ executablePath: process.env.PLIF_CHROMIUM })
const page = await browser.newPage({ viewport: { width: 800, height: 560 } })
const problems = []
page.on('pageerror', (e) => problems.push(e.message))
page.on('console', (m) => m.type() === 'error' && problems.push(m.text()))
await page.goto(base)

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
  await page.getByRole('complementary', { name: 'Arquivos mudados' }).waitFor()
  await page.keyboard.press('Control+Shift+B')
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

await browser.close()
assert.deepEqual(problems, [])
