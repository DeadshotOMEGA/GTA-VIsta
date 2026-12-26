import { test } from 'node:test'
import assert from 'node:assert/strict'
import { dueSources, RetryQueue, SingleFlight } from '../src/refresh.ts'

const host = 'api.github.com'
const limited = (retry_at, service = host) => ({
  kind: 'rate_limited', resource: 'core', host: service, status: 403, retry_at, detail: '',
})
const problem = { source_id: 'shop', source_name: 'iMex6K/ExtendedShops', network: limited(25) }

test('a cached failure survives restart, but disabling the source cancels the check', async () => {
  const queue = new RetryQueue()
  queue.reconcile({ problems: [problem] })
  queue.reconcile({ problems: [problem] })
  assert.equal(queue.snapshot().length, 1)
  assert.equal(queue.snapshot()[0].source_id, 'shop')
  const replay = []
  await queue.drain(24, [], async job => replay.push(job))
  queue.reconcile({ problems: [] })
  await queue.drain(30, [], async job => replay.push(job))
  assert.deepEqual(replay, [])
})

test('ignore forbidden, network, search and responses with no deadline', () => {
  const queue = new RetryQueue()
  const check = { type: 'project', url: 'https://github.com/example/one' }
  for (const update of [{ kind: 'forbidden' }, { resource: 'search' }, { kind: 'network' }, { retry_at: null }]) {
    queue.record(check, { ...limited(10), ...update })
    assert.deepEqual(queue.snapshot(), [])
  }
})

test('later cooldown on core postpones GitHub only, with one check per project on wake', async () => {
  const queue = new RetryQueue()
  queue.reconcile({ problems: [problem] })
  const project = { type: 'project', url: 'https://git.gtahub.st/seven/homestead' }
  queue.record(project, limited(20, 'git.gtahub.st'))
  queue.record(project, limited(20, 'git.gtahub.st'))
  const usage = [{ host, resource: 'core', retry_at: 45 }]
  const seen = []
  const run = async task => { seen.push(task.type); await Promise.resolve() }
  await Promise.all([queue.drain(28, usage, run), queue.drain(28, usage, run)])
  assert.deepEqual(seen, ['project'])
  assert.equal(queue.snapshot()[0].retry_at, 45)
  await queue.drain(100, usage, run)
  assert.deepEqual(seen, ['project', 'source'])
  assert.deepEqual(queue.snapshot(), [])
})

test('repeated throttling stops after three automatic attempts until a manual refresh', async () => {
  const queue = new RetryQueue()
  const job = { type: 'framework', installId: 'example', id: 'vise' }
  queue.record(job, limited(1))
  let checks = 0
  for (let clock = 1; clock <= 8; clock++) {
    await queue.drain(clock, [], async check => {
      checks++
      queue.record(check, limited(clock + 1))
    })
  }
  assert.equal(checks, 3)
  assert.deepEqual(queue.snapshot(), [])
  queue.record(job, limited(20), true)
  assert.equal(queue.snapshot().length, 1)
  queue.record(job, null)
  assert.deepEqual(queue.snapshot(), [])
})

test('only expired sources become due, and a concurrent wake reuses the same work', async () => {
  const source_status = [undefined, 0, 99, 100, 101, null].map(next_due_at => ({ next_due_at }))
  assert.deepEqual(dueSources({ source_status }, 100).map(s => s.next_due_at), [0, 99, 100])
  const runner = new SingleFlight()
  let calls = 0
  const work = () => runner.run('maintenance', async () => { calls++ })
  await Promise.all([work(), work(), work()])
  assert.equal(calls, 1)
  await work()
  assert.equal(calls, 2)
})

test('requirements and releases on the same project recover independently', async () => {
  const queue = new RetryQueue()
  const url = 'https://github.com/org/repo'
  for (const type of ['project', 'requirements']) queue.record({ type, url }, limited(20))
  const requests = []
  await queue.drain(29, [], async check => {
    requests.push(check.type)
    if (check.type === 'project') throw Error('offline')
    queue.record(check)
  })
  assert.deepEqual(requests, ['project', 'requirements'])
  assert.equal(queue.snapshot().length, 0)
})
