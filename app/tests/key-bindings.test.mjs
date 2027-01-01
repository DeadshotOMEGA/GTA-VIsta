import test from 'node:test'
import assert from 'node:assert/strict'
import { functionKeys, scanIssueSummary, status, selectBindings, filters, suggestions, keyLabel, chordKey, capturedKey, keyboardGroups } from '../src/keyBindings.ts'

const action = (key, id, active = true) => ({
  id,
  key,
  chord: 'F' + key,
  provider: id,
  name: 'Toggle ' + id,
  active,
  configurable: id === 'tracker',
  evidence: [{ path: id + '.luau', selector: 'L20', source: 'script' }],
})
const actions = [
  action(10, 'tracker'),
  action(10, 'hub'),
  action(10, 'runner'),
  action(1, 'camera'),
  action(2, 'hud', false),
]
const report = {
  complete: true,
  actions,
  groups: [{ key: 10, kind: 'possible', participants: ['tracker', 'hub', 'runner'] }],
}
const list = (filter, query = '', selected = null, inactive = false, r = report) =>
  selectBindings(
    r,
    filter,
    selected,
    query,
    inactive,
    (a) => (a.id === 'tracker' ? 'LootGoblin' : a.provider),
    (a) => a.name,
  )
test('F1 search is distinct from F10 and sorting is numeric then project', () => {
  assert.deepEqual(
    list('all', 'F1').rows.map((a) => a.key),
    [1],
  )
  assert.deepEqual(
    list('all').rows.map((a) => a.id),
    ['camera', 'hub', 'tracker', 'runner'],
  )
  assert.deepEqual(list('all', 'LootGoblin toggle tracker.luau', 10).rows, [actions[0]])
  assert.equal(list('configure', 'toggle', 1).rows.length, 0)
})
test('partial scans and credible defaults never recommend a free key', () => {
  assert.equal(functionKeys.length, 12)
  const partial = { ...report, complete: false }
  assert.equal(status(partial, 2), 'incomplete')
  assert.deepEqual(list('available', '', null, true, partial).available, [])
  assert.equal(list('available').available.length, 10)
  assert.equal(list('all', '', 2, true).rows.length, 1)
  assert.equal(status(report, 2, actions[4]), 'inactive')
})
test('unresolved groups take priority over reviewed, contextual and system colours', () => {
  const extra = { key: 10, kind: 'conflict', participants: ['other', 'mod'], reviewed: true }
  const mixed = { ...report, groups: [...report.groups, extra] }
  assert.equal(status(mixed, 10), 'possible')
  assert.equal(list('conflicts', '', null, false, mixed).rows.length, 3)
  assert.equal(status({ ...report, groups: [extra] }, 10), 'reviewed')
  assert.equal(status({ ...report, groups: [{ ...extra, kind: 'contextual', reviewed: false }] }, 10), 'contextual')
})
test('a changed display name does not change a reviewed participant', () => {
  const reviewed = { ...report, groups: [{ ...report.groups[0], reviewed: true }] }
  assert.equal(list('reviewed', 'LootGoblin', 10, false, reviewed).rows[0].id, 'tracker')
  assert.equal(list('conflicts', '', 10, false, reviewed).rows.length, 0)
})

test('a discrepancy reserves two keys with one action and makes either one searchable', () => {
  const disputed = {
    ...action(4, 'hud'),
    edit: { key: 'F4', modifiers: false },
    alternate: 'F3',
    issue: 'discrepancy',
    evidence: [{ source: 'observed' }],
  }
  const fixture = {
    complete: true,
    actions: [disputed, action(3, 'other')],
    groups: [{ key: 3, participants: ['hud', 'other'], kind: 'possible' }],
  }
  const run = (filter, query = '') => list(filter, query, null, false, fixture)
  assert.deepEqual(
    filters.map((f) => run(f).rows.length),
    [2, 2, 0, 1, 0, 1, 1, 1, 0],
  )
  assert.deepEqual(run('attention', 'F3').rows, [disputed])
  assert.deepEqual(run('observed', 'F4').rows, [disputed])
  assert.deepEqual(run('available').available, [1, 2, 5, 6, 7, 8, 9, 10, 11, 12])
  assert.equal(status(fixture, 3), 'possible')
  assert.equal(status(fixture, 4), 'mod')
})
test('suggestions rank unused, compatible modifiers, then context and exclude uncertain keys', () => {
  const mine = { ...action(4, 'camera'), context: 'menu', edit: { key: 'F4', modifiers: true } }
  const r = {
    complete: true,
    actions: [
      mine,
      { ...action(3, 'hud'), context: 'gameplay' },
      { ...action(2, 'other'), chord: 'Alt+F2' },
      action(5, 'global'),
      action(1, 'off', false),
    ],
  }
  const picks = suggestions(r, mine)
  assert.equal(picks[0].key, 'F1')
  assert.ok(picks.some((p) => p.key === 'Ctrl+F2' && p.rank === 1))
  assert.ok(picks.some((p) => p.key === 'F3' && p.rank === 2))
  assert.ok(picks.every((p, i) => !i || p.rank >= picks[i - 1].rank))
  assert.ok(!picks.some((p) => p.key === 'F4' || p.key.endsWith('F5')))
  assert.deepEqual(suggestions({ ...r, complete: false }, mine), [])
})

test('expanded keys have stable IDs and keypad capture stays distinct', () => {
  const capture = (key, code) => capturedKey({ key, code, isComposing: false })
  assert.equal(capture('F24', 'F24'), 24)
  assert.equal(keyLabel(capture('a', 'KeyQ')), 'A')
  assert.equal(keyLabel(capture('PageUp', 'PageUp')), 'PageUp')
  assert.equal(keyLabel(capture('+', 'NumpadAdd')), 'NumpadAdd')
  assert.equal(keyLabel(capture('+', 'Equal')), 'Equal')
  assert.equal(capture('!', 'Digit1'), chordKey('1'))
  assert.equal(capture(')', 'Digit0'), chordKey('0'))
  assert.notEqual(capture('1', 'Digit1'), capture('1', 'Numpad1'))
  assert.notEqual(capture('Enter', 'Enter'), capture('Enter', 'NumpadEnter'))
  assert.equal(capture('Dead', 'Quote'), undefined)
})
test('alternate expanded bindings reserve the key in their keyboard group', () => {
  const pageUp = chordKey('Ctrl+PageUp')
  const one = chordKey('1')
  const padOne = chordKey('Numpad1')
  const main = { ...action(one, 'first'), chord: '1', alternate: 'PageUp' }
  const keypad = { ...action(padOne, 'second'), chord: 'Numpad1' }
  const r = { ...report, actions: [main, keypad], groups: [] }
  const select = (chosen, visible) => selectBindings(r, 'all', chosen, '', false, (a) => a.provider, (a) => a.name, visible)
  assert.deepEqual(select(pageUp, keyboardGroups.navigation).rows, [main])
  assert.equal(select(null, keyboardGroups.navigation).available.includes(pageUp), false)
  assert.deepEqual(select(padOne, keyboardGroups.keypad).rows, [keypad])
})

test('skip summaries require identified files and distinguish same counts with different issues', () => {
  const syntax = (path) => ({ reason: 'syntax', scope: 'file', source: '{scripts}', path, count: 1 })
  const issues = [syntax('bad.ini'), syntax('bad.json')]
  const summarize = (scan_issues) => scanIssueSummary({ skipped: 2, scan_issues })
  assert.equal(summarize(issues).count, 2)
  assert.equal(summarize(issues).signature, summarize([...issues].reverse()).signature)
  assert.notEqual(summarize(issues).signature, summarize([issues[0], syntax('other.json')]).signature)
  assert.notEqual(summarize(issues).signature, summarize([issues[0], { ...issues[1], reason: 'changed' }]).signature)
  assert.equal(summarize(undefined), null)
  assert.equal(summarize([issues[0], { ...issues[1], scope: 'scan', source: null, path: null }]), null)
})
