import { useEffectEvent, useEffect, useRef, useState } from 'react'
import { invoke } from '@tauri-apps/api/core'
import { useQueryClient } from '@tanstack/react-query'
import { api, type Catalog } from '../api'
import { keys, useRefreshCatalog } from '../hooks/data'

type Connection = { login?: string; method?: string; user_code?: string; wait: number; client_id?: string }
const connect = (action: string, input = '') => invoke<Connection>('github_connection', { action, input })
const device = 'https://github.com/login/device'

export function GithubConnection() {
  const client = useQueryClient()
  const refresh = useRefreshCatalog()
  const [state, setState] = useState<Connection>()
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState('')
  const [mode, setMode] = useState<'token' | 'oauth'>()
  const field = useRef<HTMLInputElement>(null)
  const failed = 'Could not connect. Check your credentials, network and Windows Credential Manager.'
  useEffect(() => {
    let active = true
    connect('status')
      .then((s) => {
        if (active) setState(s)
      })
      .catch(() => {
        if (active) setError(failed)
      })
    return () => {
      active = false
    }
  }, [failed])
  async function run(action: string, input = '') {
    setBusy(true)
    setError('')
    try {
      const next = await connect(action, input)
      setState(next)
      setMode(undefined)
      if (action === 'start') await api.openLink(device)
      if (next.login || action === 'disconnect') await client.invalidateQueries({ queryKey: ['api-usage'] })
      if (next.login && action !== 'cancel') {
        // Retry only the sources stalled on the anonymous GitHub quota.
        const stalled =
          client
            .getQueryData<Catalog>(keys.catalog)
            ?.problems.filter((p) => p.network?.host === 'api.github.com' && p.network.kind === 'rate_limited') ?? []
        for (const p of stalled) await refresh(p.source_id).catch(() => undefined)
      }
    } catch {
      setError(failed)
      if (action === 'poll') setState((previous) => previous && { ...previous, user_code: undefined })
    } finally {
      setBusy(false)
    }
  }
  const poll = useEffectEvent(() => void run('poll'))
  useEffect(() => {
    if (!state?.user_code || busy) return
    const timer = window.setTimeout(() => poll(), state.wait * 1000)
    return () => window.clearTimeout(timer)
  }, [busy, state])
  return (
    <div className="github-connection">
      <strong>
        GitHub{' '}
        {state?.login && ' · @' + state.login + ' · ' + (state.method === 'oauth' ? 'OAuth' : 'Personal Access Token')}
      </strong>
      <p className="small muted">
        {'Sign in for a higher GitHub API limit. VIsta saves the credential in Windows Credential Manager. GTA Hub stays separate.'}
      </p>
      {state?.user_code ? (
        <div className="row">
          <span>
            {'Enter this code on GitHub'}{' '}
            <code className="selectable">{state.user_code}</code>
          </span>
          <button className="btn-link" onClick={() => void api.openLink(device)}>
            github.com/login/device
          </button>
          <button className="btn-secondary small" disabled={busy} onClick={() => void run('cancel')}>
            {'Cancel'}
          </button>
        </div>
      ) : state?.login ? (
        <button className="btn-secondary small" disabled={busy} onClick={() => void run('disconnect')}>
          {'Disconnect GitHub'}
        </button>
      ) : (
        <div className="row">
          <button
            className="btn-secondary small"
            disabled={busy || !state}
            onClick={() => (state?.client_id ? void run('start', state.client_id) : setMode('oauth'))}
          >
            {'Sign in with GitHub'}
          </button>
          <button className="btn-link small" disabled={busy || !state} onClick={() => setMode('token')}>
            {'Use personal access token'}
          </button>
        </div>
      )}
      {mode && (
        <form
          key={mode}
          onSubmit={(e) => {
            e.preventDefault()
            const value = field.current!.value.trim()
            field.current!.value = ''
            void run(mode === 'token' ? 'token' : 'start', value)
          }}
        >
          <p className="small">
            {mode === 'token'
              ? 'Use a fine-grained token with public repositories only and no extra permissions.'
              : 'Enter your GitHub OAuth app’s public client ID with Device Flow enabled. Never enter a client secret.'}
          </p>
          {mode === 'token' && (
            <button
              type="button"
              className="btn-link small"
              onClick={() => void api.openLink('https://github.com/settings/personal-access-tokens/new')}
            >
              {'Create token on GitHub'}
            </button>
          )}
          <div className="row">
            <input
              ref={field}
              className="search"
              type={mode === 'token' ? 'password' : 'text'}
              autoComplete="off"
              spellCheck={false}
              required
              maxLength={mode === 'token' ? 1024 : 80}
              aria-label={mode === 'token' ? 'Personal access token' : 'Client ID'}
              placeholder={mode === 'token' ? 'github_pat_…' : 'Client ID'}
            />
            <button className="btn-secondary small" disabled={busy}>
              {'Connect'}
            </button>
            <button type="button" className="btn-link small" disabled={busy} onClick={() => setMode(undefined)}>
              {'Cancel'}
            </button>
          </div>
        </form>
      )}
      {error && (
        <p className="warn-text small" role="alert">
          {error}
        </p>
      )}
    </div>
  )
}
