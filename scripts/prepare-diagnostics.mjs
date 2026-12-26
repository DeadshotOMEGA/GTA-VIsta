// Build-time only. Package reviewed resources without relying on PATH Python, pip or mods.
import { execFileSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import { lstatSync, mkdirSync, readFileSync, readdirSync, writeFileSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { fileURLToPath } from 'node:url'

const root = fileURLToPath(new URL('../', import.meta.url))
const runtime = join(root, 'app/src-tauri/resources/diagnostics')
const pythonName = 'python-3.14.11-embed-amd64.zip'
const pythonZipHash = '52b9775fe08eb7344068fb2ea161482cd78fdccbbe921603271cd60aaaec5964'
const vise = {
  'tools/vise-manage.py': 'v0.9.0/scripts/vise-manage.py',
  'profiles/natives.1.0.2.1.json': 'v0.9.0/profiles/natives.1.0.2.1.json',
  'tools/ragetools-pr-patches.json': 'v0.9.0/docs/ragetools-pr-patches.json',
}
for (const version of ['0.9.0', '0.9.1']) {
  vise[version + '/tools/validate-luau-scripts.py'] = 'v' + version + '/scripts/validate-luau-scripts.py'
  vise[version + '/sdk/luau/vise.d.luau'] = 'v' + version + '/sdk/luau/vise.d.luau'
}

// The same per-file SHA-256 pins are compiled into the Rust service. Keep license files
// out of its runtime check, but insist on both notices before packaging.
const pins = JSON.parse(readFileSync(join(root, 'crates/core/data/diagnostic-hashes.json')))
pins['python/LICENSE.txt'] = '935cf13e19f8c31b497d20b05d73623431a226b230c3599bc30fa3348979bc68'
pins['VISE-LICENSE.txt'] = '7d03172fe49e3f60466badac47b3ddf015c3b3c5bca7afbdf55921f21c030c3d'

function verify(bytes, hash, name) {
  if (createHash('sha256').update(bytes).digest('hex') !== hash) {
    throw new Error('SHA-256 mismatch for ' + name + '. Inspect the file before rebuilding.')
  }
  return bytes
}

function download(url) {
  return execFileSync('curl.exe', [
    '--disable', '--fail', '--silent', '--show-error', '--location', '--proto', '=https',
    '--max-time', '90', '--retry', '2', url,
  ], { windowsHide: true, maxBuffer: 20 * 1024 * 1024 })
}

function pythonArchive() {
  const path = join(root, 'target', 'p8-runtime-cache', pythonName)
  const stat = lstatSync(path, { throwIfNoEntry: false })
  if (!stat) {
    const bytes = download('https://www.python.org/ftp/python/3.14.11/' + pythonName)
    mkdirSync(dirname(path), { recursive: true })
    writeFileSync(path, verify(bytes, pythonZipHash, pythonName), { flag: 'wx' })
  } else {
    if (!stat.isFile()) throw new Error('Expected a regular archive at ' + path)
    verify(readFileSync(path), pythonZipHash, pythonName)
  }
  return path
}

// Tauri packages this whole directory. Reject unreviewed files, junctions and symlinks.
export function verifyRuntime(dir, prepare = false) {
  const missing = new Set(Object.keys(pins))
  function visit(prefix) {
    const path = join(dir, prefix)
    if (!lstatSync(path).isDirectory()) throw new Error('Expected a real directory at ' + path)
    for (const entry of readdirSync(path, { withFileTypes: true })) {
      const name = prefix + entry.name
      if (entry.isDirectory()) {
        visit(name + '/')
      } else {
        if (!entry.isFile() || !missing.delete(name)) throw new Error('Unexpected runtime file ' + name)
        verify(readFileSync(join(dir, name)), pins[name], name)
      }
    }
  }
  visit('')
  let zip
  for (const name of missing) {
    if (!prepare) throw new Error('Missing runtime resource ' + name)
    let bytes
    if (/^python\/[\w.-]+$/.test(name)) {
      zip ??= pythonArchive()
      bytes = execFileSync('tar.exe', ['-xOf', zip, name.slice('python/'.length)], {
        windowsHide: true, maxBuffer: 20 * 1024 * 1024,
      })
    } else if (Object.hasOwn(vise, name)) {
      bytes = download('https://raw.githubusercontent.com/letilav0/VISE/' + vise[name])
    } else {
      throw new Error('Missing tracked notice or unknown runtime file ' + name)
    }
    const path = join(dir, name)
    mkdirSync(dirname(path), { recursive: true })
    writeFileSync(path, verify(bytes, pins[name], name), { flag: 'wx' })
  }
  return Object.keys(pins)
}

if (import.meta.main) {
  const files = verifyRuntime(runtime, true)
  console.log('Verified ' + files.length + ' diagnostic resources for Windows x64.')
}
