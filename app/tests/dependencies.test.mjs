import test from 'node:test'
import assert from 'node:assert/strict'
import { dependenciesFor, resolveNeed } from '../src/dependencies.ts'
import { readFileSync } from 'node:fs'
import { frameworksEn } from '../src/i18n/frameworks.ts'

const rules = JSON.parse(readFileSync(new URL('../../crates/core/data/frameworks/index.json',import.meta.url))).framework_rules
const report = {
  components: [
    { id:'vise', provides:[], status:'detected', version:'0.9.0' },
    { id:'vise-vicehook', provides:['vicehook'], status:'loaded', version:'0.17.0', parent:'vise' },
    { id:'uikit', provides:[], status:'loaded', version:'1.1.1' },
  ], mods: [], issues: [],
}
const assess = (project, scan=report) => dependenciesFor(scan, rules, [], undefined, 'https://github.com/' + project)

test('reviewed requirements work independently of Discover aliases and subscriptions', () => {
  assert.equal(assess('iMex6K/ExtendedShops').status, 'satisfied')
  assert.equal(assess('properrrr/VanIty').status, 'satisfied')
  assert.equal(assess('sjackp/Too-Much-Baggage').dependencies[0].provider, 'vise-vicehook')
  assert.equal(assess('SirReborn/wardrobe-studio').status, 'warning')
  assert.equal(assess('another/wardrobe-studio').status, 'unknown')
  assert.equal(assess('iMex6K/ExtendedShops', { ...report, components:[] }).status, 'missing')
  const withoutGame = dependenciesFor(undefined, rules, [], undefined, 'https://github.com/properrrr/VanIty')
  assert.equal(withoutGame.status, 'noGame')
  assert.equal(withoutGame.dependencies[0].status, 'unknown')
})

test('alternatives accept one compatible provider and do not count disabled or outdated copies', () => {
  assert.equal(resolveNeed({any_of:['other','vise'],min:'0.7.1'},report).status,'satisfied')
  assert.equal(resolveNeed({any_of:['vicehook'],min:'0.20.0'},report).status,'conflict')
  const disabled = {components: [{id:'vise', status:'disabled', provides:[]}]}
  assert.equal(resolveNeed({any_of:['vise']},disabled).status,'missing')
  const bridgeWithoutHost = {components: [report.components[1]]}
  assert.equal(resolveNeed({any_of:['vicehook']},bridgeWithoutHost).status,'missing')
  const unidentified = {components: [{id:'vise', status:'detected', provides:[], version:null}]}
  assert.equal(resolveNeed({any_of:['vise'],min:'0.7.1'},unidentified).status,'unconfirmed')
})

test('a missing provider stays labeled missing when the diagnostics include an error', () => {
  const path = '{mods}/StashBag.asi'
  const file = { path, name: 'Stash Bag', dependencies:[{id:'vicehook',status:'missing'}] }
  const scan = {components:[], mods:[file], issues:[{path,severity:'error',id:'missing'}]}
  assert.equal(dependenciesFor(scan,rules,[],path).status, 'missing')
})

test('UiKit keeps its own empty requirements when its file is linked to Wardrobe Studio', () => {
  const path = '{mods}/UiKit.dll'
  const project = 'https://github.com/SirReborn/wardrobe-studio'
  const uikit = { ...report.components[2], path, dependencies: [], version: '1.1.2' }
  const scan = { ...report, components: [...report.components.slice(0, 2), uikit], mods: [uikit] }
  const file = dependenciesFor(scan, rules, [], path, project)
  assert.equal(file.rule.id, 'uikit')
  assert.deepEqual(file.dependencies, [])
  assert.equal(file.conflict, undefined)
  const main = dependenciesFor(scan, rules, [], '{exe}/plugins/WardrobeStudio.asi', project)
  assert.equal(main.dependencies.find(d => d.id === 'uikit').status, 'satisfied')
  assert.equal(main.conflict.code, 'wardrobe_vise_090')
})

test('matching uses the exact file and distinguishes its warnings from unrelated projects', () => {
  const path = '{mods}/StashBag.asi'
  const mod = { path, name:'Stash Bag', dependencies:[resolveNeed({any_of:['vicehook']}, report)] }
  const scan = {...report,mods:[mod], issues:[{path,severity:'warning',id:'input'}]}
  assert.equal(dependenciesFor(scan,rules,[],path.toLowerCase()).status,'warning')
  assert.equal(dependenciesFor(scan,rules,[],'{exe}/plugins/StashBag.asi').status,'unknown')
  assert.equal(assess('properrrr/VanIty',scan).status,'satisfied')
})

test('Frameworks labels include the navigation and search controls', () => {
  function keys(o) {
    return Object.entries(o).flatMap(([k,v]) => typeof v === 'string' ? k : keys(v).map(n => k+'.'+n)).sort()
  }
  for(const name of ['label','search','diagnostics']) assert(keys(frameworksEn).includes(name))
})
