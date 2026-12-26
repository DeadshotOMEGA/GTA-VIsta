import { usePortWatch, useWatchImage } from './portwatch'
import { lookup } from '../preview22'
import { useQuery, useQueryClient } from '@tanstack/react-query'
import { api, type CatalogMod, type ModAppearance } from '../api'
import { keys } from './keys'

export function useAppearances() {
  return useQuery({ queryKey: keys.appearances, queryFn: api.modAppearances, staleTime: Infinity })
}

// Keep full image data out of the catalog and its search index. An edit to
// one cover won't reload any other mod's image.
export function useModImage(key?: string, revision?: string | null) {
  return useQuery({
    queryKey: keys.modImage(key ?? '', revision ?? ''),
    queryFn: () => api.modImage(key!),
    enabled: !!key && !!revision,
    staleTime: Infinity,
    gcTime: 60_000,
  }).data ?? undefined
}

type Edit = { name?: string | null; image?: string | null }

export function useAppearance(mod?: CatalogMod) {
  const client = useQueryClient()
  const list = useAppearances()
  const key = mod?.key
  const current = key ? list.data?.[key] : undefined
  const alias = current?.name ?? undefined
  const watch = lookup(usePortWatch(), mod?.entry.homepage)
  const local = useModImage(key, current?.image_revision)
  const remote = useWatchImage(!current?.image_revision ? watch?.banner || watch?.icon : undefined)
  const image = local || remote
  async function save(edit: Edit) {
    if (!key) throw new Error('Missing catalog entry')
    const patch = {
      ...(edit.name !== undefined && { name: edit.name ?? '' }),
      ...(edit.image !== undefined && { image: edit.image ?? '' }),
    }
    const updated = await api.saveModAppearance(key, patch)
    if (edit.image && updated.image_revision) {
      client.setQueryData(keys.modImage(key, updated.image_revision), edit.image)
    }
    // Publish only confirmed writes. A reset drops the override without
    // changing the original name, artwork or any repository information.
    await client.cancelQueries({ queryKey: keys.appearances })
    client.setQueryData<Record<string, ModAppearance>>(keys.appearances, previous => {
      const next = { ...previous }
      if (updated.name || updated.image_revision) next[key] = updated
      else delete next[key]
      return next
    })
  }
  return {
    name: alias || watch?.name || mod?.entry.name || '', watch,
    alias, image, hasImage: !!current?.image_revision, save, ready: !list.isPending,
  }
}
