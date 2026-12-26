import test from 'node:test'
import assert from 'node:assert/strict'
import { scriptRows, withDiagnostics, filterFindings, groupFindings, sourceSpan } from '../src/diagnostics.ts'
import { checksEn } from '../src/i18n/diagnostics.ts'

const path = '{exe}/scripts/Test.luau'
const scan = { install_id:'A', build:'1.0.2.1', issues:[{ id:'load-failed', path, severity:'error' }] }
const finding = (id, severity, category = 'runtime') => ({
  id, path, severity, category, title: 'Trigger', detail: '', action: 'Check settings', evidence: ['vise.log · setup'],
  component: 'vise', line: 14, column: 7, count: 1, excerpt: 'call(x)',
})
const script = { path, status:'error', findings: [finding('error:1', 'error', 'scripts')] }
const data = {
  install_id: 'A', build: '1.0.2.1', unavailable: null, eligible: [path], scripts: [script],
  doctor: { stale: false, findings: [
    finding('load-failed','error'), finding('OK','ok'), finding('log.warn:interface','info'),
    finding('check-time','review'), finding('plugin.bad','warning','plugins'),
  ] },
}

test('the sidebar only gains distinct confirmed issues and never a source snippet', () => {
  const merged = withDiagnostics(scan, data)
  assert.deepEqual(merged.issues.map(i=>i.id),['load-failed','plugin.bad','error:1'])
  assert.equal(merged.issues[0], scan.issues[0])
  assert.equal(merged.issues[2].excerpt, undefined)
  assert.equal(scan.issues.length,1)
  assert.equal(withDiagnostics(merged,data), merged)
})

test('a game, build or availability change cannot leak a previous report into the count', () => {
  for (const overrides of [
    { install_id: 'B' }, { build: '1.0.2.2' }, { unavailable: 'no resources' },
    { doctor: {...data.doctor,stale:true}, scripts: [{...script,stale:true}] },
    { doctor: null, eligible: [] }, { doctor: null, scripts: [{ ...script, status:'unavailable' }] },
  ]) assert.equal(withDiagnostics(scan,{...data,...overrides}),scan)
})

test('only current inventory entries get a validation action, with independent per-file states', () => {
  const eligible = [path,'{exe}/scripts/B.luau','{exe}/scripts/C.luau','{exe}/scripts/D.luau']
  const scripts = [
    { ...script, path: '{EXE}\\scripts\\test.luau', stale: true },
    { ...script, path: eligible[1], status:'review' },
    { ...script, path: eligible[2], status:'passed' },
    { ...script, path: '{exe}/scripts/examples/demo.luau' },
    { ...script, path: '{exe}/scripts/old.luau.off' },
  ]
  assert.deepEqual(scriptRows({ ...data, eligible, scripts }).map(r=>r.status),['stale','review','passed','unchecked'])
  assert.deepEqual(scriptRows({ ...data, eligible, scripts:[], unavailable:'missing' }).map(r=>r.status),Array(4).fill('unavailable'))
  assert.deepEqual(scriptRows(), [])
})

test('filtering matches evidence, script text, localized labels and severity without losing categories', () => {
  const rows = data.doctor.findings
  assert.equal(filterFindings(rows,'VISE.LOG','review',()=> '').length,1)
  assert.equal(filterFindings(rows,'CALL(','all',()=> '').length,5)
  assert.equal(filterFindings(rows,'PLUGINS','all',f=>checksEn.group[f.category]).length,1)
  const groups = groupFindings(rows)
  assert.deepEqual(groups.map(g=>g.category),['runtime','plugins'])
  assert.deepEqual(groups[0].rows.map(r=>r.severity),['error','review','info','ok'])
})

test('diagnostics include the core finding groups', () => {
  const keys = o => Object.entries(o).flatMap(([key,val]) => typeof val === 'string' ? key : keys(val).map(k=>key+'.'+k)).sort()
  for(const id of ['plugins','scripts','runtime','integrity'])assert(keys(checksEn).includes('group.'+id))
})

test('duplicate VISE core findings do not hide a separate proxy failure', () => {
  const snapshot = { ...scan, issues: [{id:'missing:vise:' + path}], components:[{id:'vise',status:'missing'}] }
  const report = { ...data, scripts:[], doctor: { stale:false, findings:[
    finding('core.runtime:vise','error'), finding('core.xinput_proxy:vise','error'),
  ] } }
  assert.deepEqual(withDiagnostics(snapshot,report).issues.map(i=>i.id),['missing:vise:' + path,'core.xinput_proxy:vise'])
})

test('source marking uses Python character positions, including after supplementary characters', () => {
  assert.deepEqual(sourceSpan('🐦 os.clock()',3),{start:'🐦 ',focus:'os.clock',end:'()'})
  assert.equal(sourceSpan('return',120).focus,'return')
})
