import assert from 'node:assert/strict'
import test from 'node:test'
import { centered, decode, frame, HEIGHT, pan, pastedImage, readClipboardImage, WIDTH } from '../src/components/modCrop.ts'

test('Fill covers the card and Fit preserves the whole image at any zoom', () => {
  assert.equal(WIDTH / HEIGHT, 16 / 9)
  for (const [width, height] of [[600, 1200], [2400, 400], [215, 100], [520, 520], [1, 5000]]) {
    const image = { width, height }
    const fill = frame(image, 100, false)
    assert.ok(fill.width >= WIDTH && fill.height >= HEIGHT)
    assert.ok(fill.width === WIDTH || fill.height === HEIGHT)
    const fit = frame(image, 300, true)
    assert.deepEqual(fit, frame(image, 100, true))
    assert.ok(fit.width <= WIDTH && fit.height <= HEIGHT && fit.width >= 1 && fit.height >= 1)
    assert.ok(fit.width === WIDTH || fit.height === HEIGHT)
  }
})

test('panning stops at the image edges and locks axes without overflow', () => {
  const portrait = frame({ width: 500, height: 1000 }, 100, false)
  assert.deepEqual(pan(portrait, centered, 30, 5000), { x: 0.5, y: 0 })
  assert.deepEqual(pan(portrait, centered, -30, -5000), { x: 0.5, y: 1 })
  const zoomed = frame({ width: WIDTH, height: HEIGHT }, 200, false)
  assert.deepEqual(pan(zoomed, centered, WIDTH / 4, -HEIGHT / 4), { x: 0.25, y: 0.75 })
  assert.deepEqual(pan(zoomed, centered, -3000, 3000), { x: 1, y: 0 })
})

test('the button and Ctrl+V accept only image files and never read URLs or HTML', async t => {
  const clipboard = {}
  Object.defineProperty(navigator, 'clipboard', { value: clipboard, configurable: true })
  t.after(() => { delete navigator.clipboard })
  assert.equal(await readClipboardImage(), 'denied')
  clipboard.read = async () => [{ types: ['text/html', 'text/plain', 'image/svg+xml'] }]
  assert.equal(await readClipboardImage(), 'noImage')
  const png = new Blob(['example'], { type: 'image/png' })
  const typesRead = []
  clipboard.read = async () => [{
    types: ['text/html', 'image/png'],
    getType(type) { typesRead.push(type); return png },
  }]
  assert.equal(await readClipboardImage(), png)
  assert.deepEqual(typesRead, ['image/png'])
  assert.equal(pastedImage({ clipboardData: { files: [new Blob(), png] } }), png)
  assert.equal(pastedImage({ clipboardData: { files: [] } }), 'noImage')
})

test('large inputs and decode failures leave no pending image to save', async t => {
  let decoded = 0, released = 0
  globalThis.createImageBitmap = async () => {
    decoded++
    return { width: 8100, height: 4000, close() { released++ } }
  }
  t.after(() => { delete globalThis.createImageBitmap })
  assert.equal(await decode({ size: 32 * 1024 * 1024 + 1 }), 'tooBig')
  assert.equal(decoded, 0)
  assert.equal(await decode(new Blob()), 'tooBig')
  assert.equal(released, 1)
  globalThis.createImageBitmap = async () => { throw new Error() }
  assert.equal(await decode(new Blob()), 'invalidImage')
})
