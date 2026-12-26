import { useState } from 'react'
import { useTranslation } from 'react-i18next'
import { api, type CatalogMod } from '../api'
import { installedMatch, canonicalProject } from '../manage'
import type { DownloadState } from '../hooks/downloads'
import { useBoot, useFrameworks, useInstalled, useManagedFiles, useRefresh, useRepositories, useRules } from '../hooks/data'
import { fileCard, projectCards, type ProjectDetails } from '../screens/manageProjects'
import { MatchDialog } from './MatchDialog'
import { VersionDialog } from './PackageDetails'

/** Reuse Installations' reviewed group instead of applying a project version to one component. */
export function VersionEditor({ mod, download }: { mod: CatalogMod; download: DownloadState }) {
  const { t } = useTranslation()
  const id = useBoot().data?.active
  const installed = useInstalled()
  const files = useManagedFiles()
  const report = useFrameworks().data
  const links = useRepositories().data
  const rules = useRules().data
  const refresh = useRefresh()
  const [group, setGroup] = useState<ProjectDetails>()
  const [edit, setEdit] = useState(false)
  if (!id || !download.hasGame || files.isError || !files.data || installed.data?.state.mods[mod.key]) return null
  const file = installedMatch(mod, files.data, links)
  const project = canonicalProject(mod.entry.homepage ?? '', links)
  const grouped = file && project && projectCards(files.data.map(f => fileCard(f, undefined, links)), { report, rules, links, mods: [mod] })
    .find(c => c.details && canonicalProject(c.details.url, links) === project)?.details
  if (grouped && grouped.files.length && !grouped.changed) return <>
    <button type="button" className="btn-link small" disabled={download.locked}
      onClick={() => setGroup(grouped)}>{t('manage.editProject')}</button>
    {group && <MatchDialog group={group} onClose={() => setGroup(undefined)} onChecked={() => {}}
      onSave={async link => {
        await api.saveProjectMatch(id, group.url, group.files, link)
        refresh()
      }} />}
  </>
  if (file?.project_link || file?.evidence === 'hash' || file?.evidence === 'manifest' ||
    (!file && !download.saved.length && !installed.data?.package_versions?.[mod.key])) return null
  const version = file?.installed_version ?? installed.data?.package_versions?.[mod.key] ?? null
  return <>
    <button type="button" className="btn-link small version-entry" disabled={download.locked}
      onClick={() => setEdit(true)}>{t(version ? 'packages.editVersion' : 'packages.setVersion')}</button>
    {edit && <VersionDialog name={mod.entry.name} version={version} onClose={() => setEdit(false)} onSave={async value => {
      if (file) await api.saveVersion(id, file, value)
      else await api.savePackageVersion(id, mod.key, value)
      refresh()
    }} />}
  </>
}
