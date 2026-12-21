import { test, type TestContext } from 'node:test'
import assert from 'node:assert/strict'
import { mkdtempSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { chromium } from 'playwright'
import { Studio } from '../server/studio.ts'
import { listen } from '../server/http.ts'

async function openEditor(t: TestContext) {
  const dir = mkdtempSync(join(tmpdir(), 'timeline-'))
  const studio = new Studio(dir)
  const { server, url } = await listen(studio, 0)
  const browser = await chromium.launch()
  t.after(async () => {
    await browser.close()
    server.close()
    rmSync(dir, { recursive: true, force: true })
  })
  const page = await browser.newPage({ reducedMotion: 'reduce' })
  page.setDefaultTimeout(3000)
  await page.goto(url)
  const button = (name: string) => page.getByRole('button', { name, exact: true })
  await button('Eksportuj').waitFor()
  return { page, button, studio }
}

test('white action labels keep at least 4.5:1 contrast in all export states and selected clips', async (t) => {
  const { page, button } = await openEditor(t)
  const check = async (target: ReturnType<typeof button>) => {
    const { color, background } = await target.evaluate((el) => ({
      color: getComputedStyle(el).color,
      background: getComputedStyle(el).backgroundColor,
    }))
    assert.equal(color, 'rgb(255, 255, 255)')
    const channels = background.match(/\d+/g)!.map((n) => Number(n) / 255)
    const luminance = channels.reduce(
      (total, x, i) =>
        total + [0.2126, 0.7152, 0.0722][i] * (x <= 0.04045 ? x / 12.92 : ((x + 0.055) / 1.055) ** 2.4),
      0
    )
    assert.ok(1.05 / (luminance + 0.05) >= 4.5, background)
  }
  await check(page.locator('.clip[data-active=true] .strip'))
  await check(page.locator('.version[aria-pressed=true] .badge'))
  await check(button('Eksportuj'))
  await button('Eksportuj').hover()
  await check(button('Eksportuj'))
  await page.mouse.down()
  await check(button('Eksportuj'))
  await page.mouse.up()
  await check(button('Eksportuj MP4'))
})

test('cut navigation, zoom and drag all address the same film frames as the note markers', async (t) => {
  const { page, button } = await openEditor(t)
  const cursor = page.getByRole('slider', { name: 'Pozycja filmu' })
  await button('Poprzednie cięcie').click()
  assert.equal(await cursor.inputValue(), '72')
  await button('Następne cięcie').click()
  assert.equal(await cursor.inputValue(), '168')
  await button('Dodaj adnotację').click()
  await page.getByRole('textbox').fill('Sprawdź przejście')
  await button('Zapisz adnotację').click()
  const marker = button('Adnotacja 1')
  await marker.waitFor()
  const original = await cursor.boundingBox()
  await button('Powiększ oś czasu').click()
  const zoomed = await cursor.boundingBox()
  assert.ok(original && zoomed && Math.abs(zoomed.width / original.width - 2) < 0.01)
  assert.equal(await cursor.inputValue(), '168')
  const box = await marker.boundingBox()
  assert.ok(box && Math.abs(box.x + box.width / 2 - (zoomed.x + zoomed.width * 0.7)) < 1)
  await page.mouse.move(zoomed.x + zoomed.width * 0.64, zoomed.y + 60)
  await page.mouse.down()
  await page.mouse.move(zoomed.x + zoomed.width * 0.51, zoomed.y + 70)
  await page.mouse.up()
  assert.equal(await cursor.inputValue(), '122')
  await marker.click()
  assert.equal(await cursor.inputValue(), '168')
  await button('Dopasuj cały film').click()
  assert.equal((await cursor.boundingBox())?.width, original.width)
  await button('Wycisz ścieżkę A1').click()
  await button('Włącz dźwięk').waitFor()
})

test('timecodes remain inside the ruler without touching neighbouring labels at the first and last frame', async (t) => {
  const { page, button } = await openEditor(t)
  const slider = page.getByRole('slider', { name: 'Pozycja filmu' })
  for (const width of [1440, 390, 1280]) {
    await page.setViewportSize({ width, height: 900 })
    await button('Dopasuj cały film').click()
    for (const key of ['Home', 'End']) {
      await slider.press(key)
      const geometry = await page.locator('.track-window').evaluate((el) => {
        const { left, right } = el.getBoundingClientRect()
        const labels = Array.from(el.querySelectorAll('.ruler span, .play-stamp'))
          .map((x) => x.getBoundingClientRect())
          .sort((a, b) => a.left - b.left)
        return {
          left,
          right,
          first: labels[0].left,
          last: labels.at(-1)!.right,
          space: Math.min(...labels.slice(1).map((x, i) => x.left - labels[i].right)),
        }
      })
      assert.ok(
        geometry.first >= geometry.left - 0.5 && geometry.last <= geometry.right + 0.5,
        JSON.stringify(geometry)
      )
      assert.ok(geometry.space >= 4, JSON.stringify(geometry))
    }
  }
})

test('filmstrip endpoint samples only rendered shots, with one thumbnail per frame', async (t) => {
  const dir = mkdtempSync(join(tmpdir(), 'frames-'))
  const studio = new Studio(dir)
  studio.project.shots[0].duration = 0.5
  const { server, url } = await listen(studio, 0)
  t.after(() => {
    server.close()
    rmSync(dir, { recursive: true, force: true })
  })
  const sheet = url + '/timeline/approach-v1.jpg'
  assert.equal((await fetch(sheet)).status, 404)
  const job = studio.preview('approach')
  while (['queued', 'running'].includes(job.status)) await new Promise((r) => setTimeout(r, 80))
  assert.equal(job.status, 'done', job.error)
  const result = await fetch(sheet)
  assert.equal(result.status, 200)
  assert.equal(result.headers.get('content-type'), 'image/jpeg')
  const { execFileSync } = await import('node:child_process')
  const size = execFileSync(
    'ffprobe',
    ['-v', 'error', '-show_entries', 'stream=width,height', '-of', 'csv=p=0', 'pipe:0'],
    { input: Buffer.from(await result.arrayBuffer()) }
  )
  assert.equal(size.toString().trim(), '1920,90')
  assert.equal((await fetch(url + '/timeline/approach-v1.wav')).status, 404)
})

test('zoomed ruler shows complete labels when centered across cuts', async (t) => {
  const { page, button } = await openEditor(t)
  await page.setViewportSize({ width: 1440, height: 900 })
  for (const zoom of [2, 4, 8]) {
    await button('Powiększ oś czasu').click()
    await button('Wybierz Boczna fala').click()
    const cutOff = await page.locator('.track-window').evaluate((el) => {
      const view = el.getBoundingClientRect()
      return Array.from(el.querySelectorAll('.ruler span, .play-stamp'))
        .filter((e) => {
          const r = e.getBoundingClientRect()
          return (
            r.right > view.left && r.left < view.right && (r.left < view.left - 1 || r.right > view.right + 1)
          )
        })
        .map((e) => e.textContent)
    })
    assert.deepEqual(cutOff, [], zoom + '×')
  }
})

test('language switch keeps the playhead, zoom and Polish note, then persists across reload', async (t) => {
  const { page, button } = await openEditor(t)
  assert.equal(await page.title(), 'Między bojami · Take Foundry')
  assert.equal(
    await page
      .locator('.brand')
      .innerText()
      .then((name) => name.toLowerCase()),
    'take foundry'
  )
  const icon = await page.locator('link[rel="icon"]').getAttribute('href')
  assert.match(icon ?? '', /take-foundry.*\.png$/)
  assert.equal(await page.locator('.brand img').getAttribute('src'), icon)
  assert.equal(await page.locator('html').getAttribute('lang'), 'pl')
  await button('Następna klatka').click()
  await button('Powiększ oś czasu').click()
  await button('Dodaj adnotację').click()
  const note = 'Za późno widać falę'
  await page.getByRole('textbox').fill(note)
  await button('English').click()
  assert.equal(await page.locator('html').getAttribute('lang'), 'en')
  assert.equal(await page.title(), 'Between the Buoys · Take Foundry')
  assert.equal(await page.getByRole('slider', { name: 'Film position' }).inputValue(), '121')
  assert.equal(await page.getByRole('slider', { name: 'Timeline zoom' }).inputValue(), '1')
  assert.equal(await page.getByRole('textbox', { name: 'Note for AI' }).inputValue(), note)
  await button('Save note').click()
  await button('Note 1').waitFor()
  await page.reload()
  await button('Render preview').waitFor()
  await button('Select Wave impact').waitFor()
  await page.getByText(note, { exact: false }).first().waitFor()
  await page.getByRole('heading', { name: 'Scenes and shots' }).waitFor()
  await button('Export').click()
  await button('Export MP4').waitFor()
  await button('Close').click()
  await button('Render queue').click()
  await page.getByText('No jobs yet.').waitFor()
  await button('Close').click()
  const state = await page.evaluate(async () => (await (await fetch('/api/state')).json()).project)
  assert.equal(state.title, 'Między bojami')
  assert.equal(state.notes[0].text, note)
  assert.equal(state.notes[0].frame, 121)
  await button('Polski').click()
  await button('Eksportuj').waitFor()
  assert.equal(await page.locator('html').getAttribute('lang'), 'pl')
})

test('both language choices are identifiable and clear of the project and export controls on narrow screens', async (t) => {
  const { page, button } = await openEditor(t)
  for (const name of ['English', 'Polski']) {
    await button(name).click()
    for (const width of [320, 390, 760, 768, 1024, 1440]) {
      await page.setViewportSize({ width, height: 820 })
      const { selected, other, gap } = await page.locator('header').evaluate((el) => {
        const current = el.querySelector('.languages [aria-pressed=true]')!
        const other = el.querySelector('.languages [aria-pressed=false]')!
        return {
          selected: getComputedStyle(current).backgroundColor,
          other: getComputedStyle(other).backgroundColor,
          gap:
            el.querySelector('.languages')!.getBoundingClientRect().left -
            el.querySelector('.project')!.getBoundingClientRect().right,
        }
      })
      assert.ok(gap >= 3, name + ' ' + width + 'px gap ' + gap)
      assert.notEqual(selected, other)
    }
  }
})

test('clicking a saved note edits only that text, with cancel, duplicate frames and a preserved draft', async (t) => {
  const { page, button } = await openEditor(t)
  const input = page.getByRole('textbox')
  for (const text of ['Pierwszy wpis', 'Drugi wpis']) {
    await button('Dodaj adnotację').click()
    await input.fill(text)
    await button('Zapisz adnotację').click()
    await page.locator('.note').filter({ hasText: text }).waitFor()
  }
  await button('Następna klatka').click()
  await button('Dodaj adnotację').click()
  await input.fill('Szkic')
  await page.locator('.note').filter({ hasText: 'Pierwszy wpis' }).click()
  assert.equal(await input.inputValue(), 'Pierwszy wpis')
  assert.equal(await page.getByRole('slider', { name: 'Pozycja filmu' }).inputValue(), '120')
  await input.fill('Nie zapisuj')
  await button('Anuluj').click()
  assert.equal(await input.inputValue(), 'Szkic')
  await button('Adnotacje: 2').click()
  await page.locator('footer').getByText('Drugi wpis').click()
  assert.equal(await input.inputValue(), 'Drugi wpis')
  await input.fill('Korekta drugiego')
  await button('Następna klatka').click()
  await button('Zapisz zmiany').click()
  await page.locator('.note').filter({ hasText: 'Korekta drugiego' }).waitFor()
  assert.equal(await input.inputValue(), 'Szkic')
  await page.reload()
  await page.locator('.note').first().waitFor()
  const notes = await page.evaluate(async () => (await (await fetch('/api/state')).json()).project.notes)
  assert.deepEqual(
    notes.map((n: { frame: number; text: string }) => [n.frame, n.text]),
    [
      [120, 'Pierwszy wpis'],
      [120, 'Korekta drugiego'],
    ]
  )
  await button('English').click()
  await page.locator('.note').filter({ hasText: 'Pierwszy wpis' }).click()
  await input.fill('After reload')
  await input.press('Control+Enter')
  await page.locator('.note').filter({ hasText: 'After reload' }).waitFor()
})

test('switching take length keeps the playhead inside the shot and follows downstream note anchors', async (t) => {
  const { page, button, studio } = await openEditor(t)
  studio.note('exit', 1, 12, 'Koniec')
  studio.update('wave', { duration: 10, escort: true, reason: 'Drugie ujęcie' })
  await page.reload()
  const slider = page.getByRole('slider', { name: 'Pozycja filmu' })
  await button('Adnotacja 1').click()
  assert.equal(await slider.inputValue(), '324')
  await button('Anuluj').click()
  await button('Poprzednie cięcie').click()
  await button('Poprzednia klatka').click()
  assert.equal(await slider.inputValue(), '311')
  await page.getByText('Pierwsza wersja').click()
  assert.equal(await slider.inputValue(), '167')
  assert.equal(await slider.getAttribute('max'), '239')
  await button('Adnotacja 1').click()
  assert.equal(await slider.inputValue(), '180')
})

test('editing a note in a short desktop window keeps Save and Cancel in view', async (t) => {
  const { page, button, studio } = await openEditor(t)
  studio.note('wave', 1, 4, 'Uwaga')
  studio.update('wave', { roll: 21, reason: 'Mocniejszy przechył i więcej miejsca nad masztem' })
  studio.update('wave', { duration: 10, reason: 'Drugi holownik podpływa do burty · 10 s' })
  await page.setViewportSize({ width: 1280, height: 720 })
  await page.reload()
  await button('Wszystkie').click()
  await button('Adnotacja 1').click()
  const inspector = await page.locator('.inspector').boundingBox()
  const save = await button('Zapisz zmiany').boundingBox()
  assert.ok(inspector && save && save.y + save.height <= inspector.y + inspector.height)
})

test('current notes follow each selected shot version on both tracks and in the inspector', async (t) => {
  const { page, button, studio } = await openEditor(t)
  studio.note('wave', 1, 4, 'Historia')
  studio.update('wave', { duration: 10, reason: 'Wydłużenie' })
  studio.note('wave', 2, 4, 'Teraz')
  studio.note('exit', 1, 12, 'Dalej')
  await page.reload()
  const notes = page.locator('.note')
  await notes.first().waitFor()
  assert.equal(await notes.count(), 1)
  assert.match(await notes.innerText(), /Teraz/)
  assert.equal(await page.locator('.marker').count(), 2)
  assert.equal(await button('Adnotacje: 2').count(), 0)
  assert.match(await button('Wszystkie').innerText(), /2/)
  await button('Wszystkie').click()
  assert.equal(await notes.count(), 2)
  const box = await notes.first().boundingBox()
  const aside = await page.locator('.inspector').boundingBox()
  assert.ok(box && aside && box.y + box.height <= aside.y + aside.height)
  await button('Adnotacje: 2').click()
  await page.locator('footer').getByText('Historia').click()
  assert.equal(await page.getByRole('textbox').inputValue(), 'Historia')
  await button('Anuluj').click()
  await button('Bieżąca wersja').click()
  assert.match(await notes.innerText(), /Historia/)
  assert.equal(await button('Adnotacje: 2').count(), 0)
  await button('Wybierz Przejście').click()
  assert.match(await notes.innerText(), /Dalej/)
  await button('English').click()
  assert.equal(await button('Current version').getAttribute('aria-pressed'), 'true')
  await button('All').click()
  assert.equal(await button('Notes: 2').count(), 1)
})

test('switching versions clears stale edits and protects unsaved changes', async (t) => {
  const { page, studio } = await openEditor(t)
  studio.update('wave', { reason: 'Wariant' })
  studio.note('wave', 2, 4, 'Uwagi v2')
  await page.reload()
  await page.locator('.note').click()
  const input = page.getByRole('textbox')
  await input.fill('Piszę')
  await page.getByText('Pierwsza wersja').click()
  assert.equal(await page.locator('.version[aria-pressed=true] .badge').innerText(), 'v2')
  assert.equal(await input.inputValue(), 'Piszę')
  await input.fill('Uwagi v2')
  await page.getByText('Pierwsza wersja').click()
  assert.equal(await input.inputValue(), '')
  assert.equal(await page.locator('.note').count(), 0)
})

test('long version history keeps the filter and note composer visible on a laptop', async (t) => {
  const { page, studio } = await openEditor(t)
  for (let i = 0; i < 10; i++)
    studio.update('wave', { reason: 'Wspólny kurs do boi i zmiana ustawienia kamery' })
  await page.reload()
  await page.locator('.version').first().waitFor()
  for (const [width, height] of [
    [1051, 720],
    [1280, 720],
    [1440, 900],
    [1920, 1080],
  ]) {
    await page.setViewportSize({ width, height })
    const panel = await page.locator('.inspector').boundingBox()
    const editor = await page.locator('.composer').boundingBox()
    assert.ok(panel && editor && editor.y + editor.height <= panel.y + panel.height, String(width))
    assert.equal(await page.locator('.inspector').evaluate((el) => el.scrollWidth - el.clientWidth), 0)
  }
  await page.locator('.version').last().click()
  assert.equal(await page.locator('.version[aria-pressed=true] .badge').innerText(), 'v1')
})

test('queue explains renders and export selection without internal job numbers', async (t) => {
  const { studio, button, page } = await openEditor(t)
  studio.project.shots[1].duration = 0.25
  const job = studio.preview('wave')
  const { setTimeout: wait } = await import('node:timers/promises')
  while (['running', 'queued'].includes(job.status)) await wait(50)
  assert.equal(job.status, 'done', job.error)
  await page.reload()
  assert.match(await page.locator('.approval').innerText(), /Ujęcia do eksportu.*0 z 3/s)
  await button('Kolejka renderów').click()
  const queue = await page.getByRole('dialog').innerText()
  assert.doesNotMatch(queue, /\bj\d+\b/)
  assert.match(queue, /Boczna fala · v1/)
  assert.match(queue, /Gotowe/)
  assert.match(queue, /Pobierz MP4/)
})
