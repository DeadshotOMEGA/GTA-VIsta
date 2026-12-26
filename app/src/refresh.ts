import type { ApiUsage, NetworkError, PendingRefresh } from './network'
import type { Catalog } from './api'

// Only idempotent metadata checks belong here. The queue cannot carry search
// terms, download destinations, installers, or functions supplied by the UI.
export type Check =
  | { type: 'source'; id: string; name: string }
  | { type: 'framework'; id: string; installId: string }
  | { type: 'project' | 'requirements'; url: string }

export function jobKey(task: Check) {
  switch (task.type) {
    case 'source': return 'source:' + task.id
    case 'framework': return JSON.stringify([task.type, task.installId, task.id])
    default: return task.type + ':' + task.url.toLowerCase()
  }
}

interface Job extends PendingRefresh {
  check: Check
  attempts: number
}

export const unixNow = () => Math.floor(Date.now() / 1000)
const maxAttempts = 3

export class RetryQueue {
  private jobs = new Map<string, Job>()
  private listeners = new Set<() => void>()
  private pending: Job[] = []
  private running = new Set<string>()

  subscribe = (listener: () => void) => {
    this.listeners.add(listener)
    return () => { this.listeners.delete(listener) }
  }
  snapshot = () => this.pending
  private emit() {
    this.pending = [...this.jobs.entries()]
      .filter(([key, job]) => job.attempts < maxAttempts && !this.running.has(key))
      .map(([, job]) => job).sort((a, b) => a.retry_at - b.retry_at)
    this.listeners.forEach(listener => listener())
  }

  record(check: Check, error?: NetworkError | null, explicit = false) {
    const key = jobKey(check)
    const prior = this.jobs.get(key)
    if (error?.kind !== 'rate_limited' || !error.retry_at || error.resource === 'search') {
      if (this.jobs.delete(key)) this.emit()
      return
    }
    const attempts = explicit ? 0 : prior?.attempts ?? 0
    const { host, resource, retry_at } = error
    if (prior && prior.attempts === attempts && prior.retry_at === retry_at &&
      prior.host === host && prior.resource === resource) return
    const label = check.type === 'source' ? check.name.split(/[?#]/, 1)[0]
      : check.type === 'framework' ? check.id : new URL(check.url).pathname.slice(1)
    this.jobs.set(key, { check, attempts, label, host, resource, retry_at,
      source_id: check.type === 'source' ? check.id : undefined })
    this.emit()
  }

  // Restore blocked sources from the validated profile snapshot at launch.
  // Disabling or removing a source also removes its scheduled check.
  reconcile(catalog: Catalog, explicit?: string | true) {
    const failures = new Map(catalog.problems.map(p => [p.source_id, p]))
    for (const job of this.jobs.values()) {
      if (job.check.type === 'source' && !failures.has(job.check.id)) this.record(job.check)
    }
    for (const p of failures.values()) {
      this.record({ type: 'source', id: p.source_id, name: p.source_name }, p.network,
        explicit === true || explicit === p.source_id)
    }
  }

  // A later response can extend an earlier cooldown. Never wake the same
  // provider early, but allow unrelated hosts and resources to proceed.
  async drain(now: number, usage: ApiUsage[], run: (check: Check) => Promise<void>) {
    for (const job of this.snapshot()) {
      const key = jobKey(job.check)
      if (job.retry_at > now || this.running.has(key) || this.jobs.get(key) !== job) continue
      const gate = usage.find(row => row.host === job.host && row.resource === job.resource)
      if (gate?.retry_at && gate.retry_at > now) {
        this.jobs.set(key, { ...job, retry_at: gate.retry_at })
        this.emit()
        continue
      }
      this.running.add(key)
      const attempt = { ...job, attempts: job.attempts + 1 }
      this.jobs.set(key, attempt)
      this.emit()
      try {
        await run(job.check)
      } catch {
        // The caller displays the error. Only a new rate-limit response may requeue it.
      } finally {
        if (this.jobs.get(key) === attempt) this.jobs.delete(key)
        this.running.delete(key)
        this.emit()
      }
    }
  }
}

export function dueSources(catalog: Catalog, now: number) {
  return (catalog.source_status ?? []).filter(s => s.next_due_at != null && s.next_due_at <= now)
}

export class SingleFlight {
  private running = new Map<string, Promise<void>>()
  run(key: string, action: () => Promise<void>) {
    const previous = this.running.get(key)
    if (previous) return previous
    const promise = Promise.resolve().then(action).finally(() => { this.running.delete(key) })
    this.running.set(key, promise)
    return promise
  }
}
