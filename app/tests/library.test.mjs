import assert from 'node:assert/strict'
import test from 'node:test'
import { releaseFilename, zipFilename, installationMethod, librarySort, librarySorts, matchesAsset, releaseSteps, sortLibrary } from '../src/library.ts'
import { libraryEn } from '../src/i18n/library.ts'

test('local ZIP import uses the selected release filename and never shows query parameters', () => {
  assert.equal(zipFilename('https://example.org/v1/Real%20Car%20Logos.ZIP?token=hidden#id'), 'Real Car Logos.ZIP')
  assert.equal(zipFilename('https://example.org/v1/installer.exe?name=mod.zip'), undefined)
  assert.equal(zipFilename('https://example.org/v1/mod.zip.exe'), undefined)
  assert.equal(releaseFilename('https://example.org/v1/installer.exe'), 'installer.exe')
})

const version = 'v1.6.3'
const asset = { url: 'https://example.org/tracker.zip', size: 67, sha256: 'a34b' }
const pkg = { key: 'tracker', status: 'downloaded', downloads: true, version, url: asset.url, size: 67, digest: 'A34B' }
const staged = { ...pkg, status: 'staged' }

test('the exact project, publisher tag, asset URL, advertised size and digest determine completion', () => {
  const hit = changes => matchesAsset({ ...pkg, ...changes }, pkg.key, { version, asset })
  assert.ok(hit({}))
  for (const changes of [
    { key: 'tracker-app' }, { version: '1.6.3' }, { url: 'https://example.org/tracker-linux.zip' },
    { digest: '00' }, { size: 74 }, { size: undefined },
  ]) assert.equal(hit(changes), false)
  assert.ok(matchesAsset(pkg, pkg.key, { version, asset: { url: asset.url, size: 0, sha256: '' } }))
})

const steps = (changes, fit = 'works', compact = true) => releaseSteps({ version, hasGame: true, ...changes }, fit, compact)

test('three positions follow the selected release across installation, staging, and missing originals', () => {
  for (const [current, downloaded, ready] of [[undefined, false, false], [pkg, true, false], [staged, true, true],
    [{ ...staged, downloads: false }, false, true]]) {
    for (const [installed, final] of [[undefined, 'install'], ['1.6.3', 'reinstall'], ['1.6.2', 'update']]) {
      const result = steps({ installed, current })
      assert.equal(result.downloaded, downloaded)
      assert.equal(result.staged, ready)
      assert.equal(result.final, final)
      assert.equal(result.reason, ready ? undefined : 'stageFirst')
    }
  }
  assert.equal(steps({ saved: [{ ...staged, version: '1.4' }] }).reason, 'stageFirst')
})

test('the final action stays disabled without a game, release, or active installation support', () => {
  for (const [changes, reason] of [[{ hasGame: false }, 'noGame'], [{ version: undefined }, 'noRelease'],
    [{ locked: true }, 'tracking'], [{ requirementBlocked: true }, 'requirements']]) {
    assert.equal(steps({ current: staged, ...changes }).reason, reason)
    assert.equal(steps({ current: staged, ...changes }, 'works', false).reason, reason)
  }
  for (const fit of ['broken', 'impossible', 'made_for']) {
    assert.equal(steps({ current: staged }, fit).reason, 'requirements')
  }
  assert.equal(steps({ current: staged }, 'untested').reason, undefined)
})

test('ambiguous, older, cached and pinned targets require inspection in the drawer', () => {
  for (const values of [{ installed: '2.0' }, { installed: 'alpha' }, { installed: null },
    { installed: '1', pinned: true }, { installed: '1', stale: true }, { stale: true }]) {
    const selected = { ...values, current: staged }
    assert.equal(steps(selected).reason, 'review')
    const drawer = steps(selected, 'works', false)
    assert.equal(drawer.review, true)
    assert.equal(drawer.reason, undefined)
    assert.equal(drawer.final, values.installed === '2.0' ? 'downgrade' : values.installed === '1' ? 'update'
      : values.installed === undefined ? 'install' : 'inspect')
  }
})

test('installation type uses a known project method, verified installation evidence, then staged inspection', () => {
  const saved = [pkg, { ...staged, inspection: { installers: ['Install.bat'], preferred: 'Install.bat', payloads: ['UiKit.dll'] } }]
  assert.equal(installationMethod(saved, 'ps1', 'exe'), 'ps1')
  assert.equal(installationMethod(saved, 'unknown', 'exe'), 'exe')
  assert.equal(installationMethod(saved, 'unknown'), 'bat')
  assert.equal(installationMethod([{ ...staged, inspection: { incomplete: true } }]), undefined)
  assert.equal(installationMethod([{ ...staged, inspection: { installers: ['a.exe', 'b.exe'], payloads: [] } }]), 'mixed')
  assert.equal(installationMethod([{ ...staged, inspection: { installers: [], payloads: ['b.asi'] } }]), 'manual')
  assert.equal(installationMethod([pkg]), undefined)
})

const rows = [
  { mod: { key: 'tracker', source_id: 'c', entry: {
    name: 'aaa', author: 'Matotoru', homepage: 'https://github.com/Matotoru/LootGoblinTracker', category: ['tools'],
    versions: [{ version, released: '2026-09-02' }, { version: 'v1', released: '2026-02-01' }],
    downloads: 450, stars: 150,
  } }, name: 'Tracker', release: { status: 'updateStaged', state: 'updateStaged', download: {
    method: 'bat', installedAt: '2026-04-02', saved: [{ downloaded_at: '2026-11-03' }] } } },
  { mod: { key: 'home', source_id: 'a', entry: {
    name: 'zzz', author: 'seven', homepage: 'https://git.gtahub.st/seven/homestead', category: ['gameplay'],
    repo_created: '2026-03-01', versions: [{ version: 'v4', released: '2026-08-02' }], external_stats: { downloads: 640 },
  } }, name: 'Homestead', release: { status: 'installed', state: 'installed', download: {
    method: 'exe', installedAt: '2026-05-03', saved: [{ downloaded_at: '2026-08-03' }] } } },
  { mod: { key: 'legacy', source_id: 'b', entry: { versions: [], category: [], author: '', name: 'dummy' } }, name: 'A legacy project',
    release: { status: 'source', state: undefined, download: { saved: [] } } },
]
const dates = new Map([['a', '2026-01-09T20:00:00Z'], ['c', '2026-01-10T10:00:00Z']])

test('all fourteen sort orders honor local evidence, aliases, actual downloads and unknown dates', () => {
  const expected = {
    name_asc: 'lht', name_desc: 'thl', updates: 'tlh', added: 'thl',
    downloaded: 'thl', installed: 'htl', updated: 'thl', new: 'htl', author: 'thl', status: 'lht',
    method: 'thl', source: 'htl', popular: 'htl', category: 'htl',
  }
  for (const key of librarySorts) {
    const sorted = sortLibrary(rows, key, 'en', dates)
    assert.equal(sorted.map(r => r.mod.key[0]).join(''), expected[key], key)
    assert.equal(librarySort(key), key)
  }
  assert.equal(librarySorts.length, 14)
  assert.equal(librarySort('retired'), 'name_asc')
  assert.equal(librarySort(), 'name_asc')
})

test('sort ties are stable by displayed name then project key', () => {
  const tied = rows.map(r => ({ ...r, name: 'Alias', release: rows[0].release }))
  for (const sort of ['name_asc', 'name_desc', 'installed', 'status', 'updates']) {
    assert.deepEqual(sortLibrary(tied, sort, 'nl', dates).map(r => r.mod.key), ['home', 'legacy', 'tracker'])
  }
})

test('library includes every sort label and action message', () => {
  assert.deepEqual(Object.keys(libraryEn.sort).sort(), [...librarySorts].sort())
})
