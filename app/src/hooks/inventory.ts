import { canonicalProject, repositoryRoot } from '../manage'
import { useCatalog, useGameScan, useRepositories } from './data'

export function useInventoryIncomplete() {
  const scan = useGameScan()
  return scan.isError || !!scan.data?.inventory?.warnings.length
}

export function useProjectFiles(key: string, path?: string) {
  const scan = useGameScan()
  const inventory = scan.data?.inventory
  const mods = useCatalog().data?.mods
  const aliases = useRepositories().data
  const url = mods?.find(m => m.key === key)?.entry.homepage ?? repositoryRoot(key)
  const id = canonicalProject(url ?? '', aliases)
  const files = inventory?.files.filter(f => f.path === path || f.owner === key ||
    (id && f.project && canonicalProject(f.project, aliases) === id)) ?? []
  const paths = new Set(files.map(f => f.path))
  const conflicts = inventory?.conflicts.filter(c => paths.has(c.a) || paths.has(c.b)) ?? []
  return { files, conflicts, inventory, url, launch: scan.data?.launch }
}

export function useProjectConflicts(key: string) {
  return useProjectFiles(key).conflicts.filter(c => !c.reviewed)
}

export function useProjectKey() {
  const catalog = useCatalog().data
  const links = useRepositories().data
  return (project: string) => {
    const id = canonicalProject(project, links)
    const candidates = catalog?.mods.filter(m => id && canonicalProject(m.entry.homepage ?? '', links) === id)
    return candidates?.length === 1 ? candidates[0].key : project
  }
}
