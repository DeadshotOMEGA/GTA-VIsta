import test from 'node:test'
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { createInstance } from 'i18next'
import { countdown, networkMessage, quotaStatus, unixNow } from '../src/network.ts'

const github = { host: 'api.github.com', resource: 'core', observed_at: 1, last_success: 1, limit: 60, reset_at: 90 }

test('API usage shows only observed quota and honors the inclusive low threshold', () => {
  assert.equal(quotaStatus({}, 20), 'unknown')
  assert.equal(quotaStatus({ last_success: 1, host: 'git.gtahub.st' }, 20), 'available')
  assert.equal(quotaStatus({ ...github, remaining: 16 }, 20), 'healthy')
  assert.equal(quotaStatus({ ...github, remaining: 15 }, 20), 'low')
  assert.equal(quotaStatus({ ...github, remaining: 0 }, 20), 'limited')
  assert.equal(quotaStatus({ ...github, remaining: 0 }, 90), 'unknown')
  assert.equal(quotaStatus({ remaining: 0, retry_at: 20 }, 21), 'unknown')
  assert.equal(quotaStatus({ ...github, remaining: 42, last_error: 'timeout' }, 20), 'unavailable')
  assert.equal(quotaStatus({ ...github, remaining: 42, last_error: 'forbidden' }, 20), 'healthy')
})

test('secondary limits pause a provider even when its core quota is high', () => {
  const row = { ...github, remaining: 43, last_error: 'rate_limited', retry_at: 80 }
  assert.equal(quotaStatus(row, 70), 'limited')
  assert.equal(quotaStatus(row, 80), 'healthy')
  assert.equal(countdown(3601), '1:00:01')
  assert.equal(countdown(59), '00:59')
  assert.equal(countdown(-1), '00:00')
})

for (const lang of ['en', 'nl']) {
  test(lang + ' network messages distinguish access, throttling and connection errors without echoing URL details', async () => {
    const translation = JSON.parse(readFileSync(new URL('../src/i18n/' + lang + '.json', import.meta.url), 'utf8'))
    const t = await createInstance().init({ lng: lang, fallbackLng: false, resources: { [lang]: { translation } } })
    const error = { ...github, resource: 'search', status: 403, detail: 'https://example.com/mod?token=secret' }
    const messages = ['forbidden', 'rate_limited', 'not_found', 'timeout', 'server', 'network', 'invalid_response']
      .map(kind => networkMessage(t, { network: { ...error, kind } }, lang))
    assert.equal(new Set(messages).size, messages.length)
    for (const msg of messages) {
      assert.match(msg, /GitHub .*HTTP 403/)
      assert.doesNotMatch(msg, /secret|https:|usage\./)
    }
    const limited = { ...error, host: 'git.gtahub.st', kind: 'rate_limited', status: 429 }
    assert.match(networkMessage(t, { ...limited, retry_at: unixNow() + 60 }, lang), /GTA Hub .*HTTP 429.*\d:\d\d/)
    assert.ok(networkMessage(t, { ...limited, retry_at: 1 }, lang).endsWith(t('usage.canRetry')))
    assert.equal(networkMessage(t, { kind: 'not_found' }), undefined)
    assert.equal(networkMessage(t, { kind: 'bad_signature' }), undefined)
  })
}
