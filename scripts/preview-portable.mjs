// Only synthetic data and simulated desktop commands enter the offline browser.
export const portablePages = [
  'Portable-App',
  'Portable-Data',
  'Portable-Switch',
  'Portable-Tray-NL',
  'Portable-Plugins',
  'Portable-Double',
  'Portable-Clean',
  'Portable-Play',
  'Portable-PlaySafe',
  'Portable-Manage',
]
export function portableFixture({ boot, page, examples, find, all, component, stages, scanned }) {
  boot.preview_23 = true
  const item = examples[2],
    project = item.entry.homepage
  const pkg = scanned(
    2,
    ['LootGoblinTracker.exe'],
    ['plugin/auto_tracker.asi', 'plugin/ScriptHookVI.dll', 'scripts/auto_tracker.luau'],
  )
  stages.splice(0, stages.length, pkg)
  const root = 'D:\\VIsta\\Applications\\LootGoblin'
  const next = root + '-v1.6.2'
  const active = { root, exe: 'LootGoblinTracker.exe', working: '', sha256: 'f'.repeat(64), observed: '1.6.1' }
  const app = {
    id: 'linked',
    project,
    revision: 'one',
    active,
    method: 'portable_plugins',
    owner: 'assisted',
    games: { example: false },
    status: page.endsWith('NL') ? 'running' : 'stopped',
    version: '1.6.1',
    evidence: 'observed',
    token: 'abc',
    bundle: { 'plugin/auto_tracker.asi': 'v2', 'plugin/ScriptHookVI.dll': 's', 'scripts/auto_tracker.luau': 'l' },
  }
  const top = '{exe}/plugins/auto_tracker.asi',
    nested = '{mods}/shvi/plugins/auto_tracker.asi'
  const files = [
    ['shvi', nested, 'v1', 'plugin'],
    ['native', '{mods}/ScriptHookVI.dll', 's', 'runtime'],
    ['vise', '{exe}/scripts/auto_tracker.luau', 'l', 'script'],
  ].map(([loader, path, sha256, role]) => ({
    path,
    location: path.replace('{mods}', 'D:\\VODKA\\mods').replace('{exe}', 'D:\\VODKA').replaceAll('/', '\\'),
    name: path.split('/').pop(),
    loader,
    role,
    eligible: true,
    enabled: true,
    version: role === 'plugin' ? '1.6.1' : null,
    project,
    evidence: [],
    sha256,
  }))
  const run = {
    at: '2026-12-21T16:30:00Z',
    complete: true,
    doubled: [top, nested],
    events: [
      { path: top, loader: 'vise', source: 'vise.log', kind: 'started', verified: true },
      { path: nested, loader: 'shvi', source: 'shvi.log', kind: 'started', verified: true },
      { path: nested, loader: 'shvi', source: 'shvi.log', kind: 'port', verified: true },
    ],
  }
  const launch = { state: 'observed', events: [], last: run }
  if (page === 'Portable-Clean') {
    launch.previous = run
    launch.last = { ...run, at: '2026-12-21T16:44:00Z', doubled: [], events: [run.events[1]] }
  }
  const send = (value) => ({ value: structuredClone(value) })
  const check = (v, m) => {
    if (!v) throw Error(m)
  }
  const click = async (b) => {
    check(b && !b.disabled, 'Missing control')
    b.click()
    await new Promise((resolve) => setTimeout(resolve, 160))
  }
  const button = (text) => all('button').find((b) => b.textContent.trim() === text && b.getClientRects().length)
  const scroll = (b) => b.scrollIntoView({ block: 'center', behavior: 'instant' })
  let played = false
  return {
    invoke(cmd, args) {
      if (cmd === 'portable_list') return send([app])
      if (cmd === 'safe_mode') return send(null)
      if (cmd === 'play') {
        played = args.normal ? 'normal' : 'safe'
        return send([true, []])
      }
      if (cmd === 'portable_change') {
        const r = args.request
        check(r.project === project && r.game === 'example', 'Wrong game or project')
        if (r.action === 'inspect')
          return send({
            root,
            destination: next,
            token: 'review',
            executables: [active.exe],
            versions: { [active.exe]: '1.6.2' },
            data: ['settings.json', 'profiles/progress.db'],
            collisions: ['settings.json'],
            other: ['server/index.js'],
            count: 1890,
            bytes: 117000000,
            release: '1.6.2',
          })
        if (r.action === 'prepare') {
          check(r.token === 'review' && r.data.length === 1 && r.exe === active.exe, 'Unreviewed application')
          app.pending = { ready: true, copy: { ...active, root: next, release: '1.6.2' }, data: r.data }
          app.revision = 'two'
        } else if (r.action === 'associate') {
          app.games.example = r.alongside
          app.revision = 'a2'
        } else throw Error('Unexpected change ' + r.action)
        return send(null)
      }
      if (cmd === 'framework_scan')
        return send({
          install_id: 'example',
          runner: 'VODKA',
          components: [component],
          mods: [],
          issues: [],
          launch,
          scanned_at: new Date().toISOString(),
          rules_origin: 'bundled',
          inventory: {
            roots: {
              mods: 'D:\\VODKA\\mods',
              plugins: 'D:\\VODKA\\plugins',
              scripts: 'D:\\VODKA\\scripts',
              shvi: true,
              vise: true,
              native: ['D:\\VODKA\\mods'],
            },
            files,
            conflicts: [],
            warnings: [],
            managed: [],
          },
        })
    },
    async run() {
      if (page.startsWith('Portable-Play')) {
        const normal = page === 'Portable-Play'
        await click(find(normal ? '.btn-play' : '.play-alt'))
        check(played === (normal ? 'normal' : 'safe'), 'Incorrect Play mode')
        return
      }
      if (page === 'Portable-Manage') {
        await click(all('.sidebar ul .nav-item')[2])
        check(find('.managed-card .pa-entry'), 'App missing from Installations')
        check(find('.managed-card .launch-summary'), 'Launch summary missing from Installations')
        const versions = find('.managed-card .managed-versions')?.innerText ?? ''
        check(versions.includes('1.6.1') && !versions.includes('Not detected'), 'Missing linked app version')
        check(!find('.managed-card .version-entry'), 'Package version editor cannot edit an app')
        return
      }
      if (['Portable-Double', 'Portable-Clean'].includes(page)) {
        await click(all('.sidebar ul .nav-item')[1])
        check(find('.fw-environment h2')?.innerText.includes('On disk'), 'Missing disk scan label')
        const report = find('.launch-summary')
        check(
          report?.innerText.includes(page === 'Portable-Double' ? 'Loaded twice' : 'Previous launch'),
          'Missing session evidence',
        )
        scroll(report)
        return
      }
      await click(find('[data-key="' + item.key + '"] .link-title'))
      const panel = find('[data-portable]')
      check(panel, 'Missing application panel')
      if (page === 'Portable-Tray-NL') {
        check(panel.querySelector('.btn-primary').disabled, 'Duplicate start allowed')
        scroll(panel.querySelector('h3'))
        return
      }
      if (page === 'Portable-Plugins') {
        check(
          panel.innerText.includes('Different') && panel.innerText.includes('Matches bundle'),
          'Wrong plugin comparison',
        )
        scroll(button('Check game plugins'))
        return
      }
      if (page === 'Portable-App') {
        await click(find('[data-portable] input[type=checkbox]'))
        check(app.games.example, 'Preference not saved')
        scroll(find('[data-portable] h3'))
        return
      }
      await click(button('Set up from Staging'))
      await click(find('.pa-review-list input'))
      await click(find('.pa-review > .pa-check input'))
      if (page === 'Portable-Switch') {
        await click(button('Prepare copy'))
        check(button('Switch to this copy'), 'Missing switch review')
      }
      scroll(find('.pa-review'))
    },
  }
}
