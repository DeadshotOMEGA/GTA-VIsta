import test from 'node:test'
import assert from 'node:assert/strict'
import { manageAppearances, matchesAppearance } from '../src/screens/manageAppearance.ts'
import { fileCard, projectCards } from '../src/screens/manageProjects.ts'

const primary = 'https://github.com/example/gta6-real-car-logos'
const fallback = 'https://git.gtahub.st/author/Logos'
const installer = fallback + '-installer'
const links = [{ primary_url: primary, fallback_url: fallback, installer_url: installer }]
const key = 'gh-example-gta6-real-car-logos/gta6-real-car-logos'
const mod = { key, entry: { name: 'gta6-real-car-logos', homepage: primary, versions: [] } }
const preferences = { [key]: { name: 'Real Car Logos', image_revision: 'image1' } }
const expected = { key, original: mod.entry.name, alias: 'Real Car Logos', revision: 'image1' }

function linked(name, url) {
  return fileCard({
    name, path: '{mods}/' + name, sha256: 'digest', enabled: true, candidates: [],
    installed_version: '1.6', link: { url, version: '1.6' },
  })
}

test('a display name follows a linked multi-file project across hosts without rewriting it', () => {
  const main = linked('real.asi', primary)
  const helper = linked('logos.dll', fallback.toLowerCase() + '/releases')
  const cards = projectCards([main, helper], { links, mods: [mod] })
  const original = structuredClone({ cards, mod, links })
  assert.equal(cards.length, 1)
  const appearance = manageAppearances(cards, [mod], links, preferences).get(cards[0])
  assert.deepEqual(appearance, expected)
  assert(matchesAppearance(appearance, 'car logos'))
  assert(matchesAppearance(appearance, 'gta6-real'))
  assert.deepEqual({ cards, mod, links }, original)
  assert.deepEqual(manageAppearances([helper], [mod], links, preferences).get(helper), expected)
})

test('a saved download retains its exact appearance across versions, even when offline', () => {
  const card = { key, packages: [{ key, version: 'v1' }, { key, version: 'v2' }] }
  const file = { ...linked('main.dll', primary), packages: card.packages }
  const results = manageAppearances([card, file], [], undefined, preferences)
  for (const row of [card, file]) assert.deepEqual(results.get(row), { ...expected, original: undefined })
})

test('ambiguous repositories, name hints, stale files and installer URLs never transfer a display name', () => {
  const file = linked('main.dll', primary)
  const duplicate = { ...mod, key: 'registry/another-id' }
  assert.equal(manageAppearances([file], [mod, duplicate], links, preferences).size, 0)
  const exact = { ...file, packages: [{ key }] }
  assert.deepEqual(manageAppearances([exact], [mod, duplicate], links, preferences).get(exact), expected)
  const ambiguous = { ...file, packages: [{ key }, { key: duplicate.key }] }
  const hint = fileCard({ ...file.item, link: null, candidates: [{ reason: 'file', url: primary }] })
  const changed = fileCard({ ...file.item, changed: true })
  const unrelated = linked('gta6-real-car-logos.asi', installer)
  const other = linked('gta6-real-car-logos.asi', primary.replace('example', 'other'))
  assert.equal(manageAppearances([ambiguous, hint, changed, unrelated, other], [mod], links, preferences).size, 0)
})
