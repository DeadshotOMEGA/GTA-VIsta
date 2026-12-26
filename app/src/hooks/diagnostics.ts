import { useEffect, useState } from 'react'
import { useMutation, useQueryClient } from '@tanstack/react-query'
import { listen } from '@tauri-apps/api/event'
import { api, sourceDisplay, toUiError } from '../api'
import { pathKey, scriptRows, type Progress, type Run } from '../diagnostics'
import { diagnosticsKey, useDiagnosticResults } from './data'

export function useChecks(installId: string | null) {
  const client = useQueryClient()
  const saved = useDiagnosticResults()
  const data = saved.data?.install_id === installId ? saved.data : undefined
  const [progress, setProgress] = useState<Progress>()
  const [stopping, setStopping] = useState(false)
  const [stopError, setStopError] = useState('')
  const operation = useMutation({
    mutationFn: async (task: Run) => {
      if (!installId) throw new Error('No game selected')
      const result = task.kind === 'script' ? await api.validateScript(installId, task.path)
        : task.kind === 'batch' ? await api.validateScripts(installId)
          : await api.runDiagnostics(installId)
      if (result.install_id !== installId) throw new Error('Game selection changed')
      return result
    },
    onSuccess: async result => {
      const queryKey = diagnosticsKey(result.install_id)
      await client.cancelQueries({ queryKey })
      client.setQueryData(queryKey, result)
    },
    onError: () => {
      // A failed rerun can indicate changed files. Refresh fingerprints without running anything.
      void client.invalidateQueries({ queryKey: diagnosticsKey(installId) })
    },
  })

  const task = operation.isPending ? operation.variables : undefined
  useEffect(() => {
    if (task?.kind !== 'batch') return
    const listener = listen<Progress>('diagnostic-progress', ({ payload }) => {
      if (payload.install_id === installId && payload.total > 0) setProgress(payload)
    })
    return () => void listener.then(unlisten => unlisten()).catch(() => {})
  }, [installId, task])

  const run = (next: Run, done?: () => void) => {
    if (!installId || operation.isPending) return
    setStopping(false)
    setStopError('')
    setProgress(undefined)
    operation.mutate(next, { onSuccess: done })
  }
  async function cancel() {
    if (!installId || stopping) return
    setStopping(true)
    try {
      await api.cancelDiagnostics(installId)
    } catch (e) {
      setStopping(false)
      setStopError(sourceDisplay(toUiError(e).detail))
    }
  }
  const error = operation.isError ? operation.error : saved.error
  const raw = error ? sourceDisplay(toUiError(error).detail) : data?.unavailable
  const message = raw
  return {
    data, message, task, run, cancel, progress, stopping, stopError,
    loading: saved.isPending,
    disabled: !data || saved.isError || !!data.unavailable || !!task,
    retry: () => { operation.reset(); void saved.refetch() },
  }
}
export type Checks = ReturnType<typeof useChecks>

type Selection = { path?: string; fromBatch?: boolean }

export function useScripts(installId: string | null) {
  const job = useChecks(installId)
  const [selection, setSelection] = useState<Selection | null>(null)
  const rows = scriptRows(job.data)
  const byPath = new Map(rows.map(row => [pathKey(row.path), row]))
  const close = () => setSelection(null)
  function validate(next: Selection) {
    close()
    job.run(next.path ? { kind: 'script', path: next.path } : { kind: 'batch' }, () => setSelection(next))
  }
  return { job, rows, byPath, selection, close, view: setSelection, validate }
}
export type Scripts = ReturnType<typeof useScripts>
