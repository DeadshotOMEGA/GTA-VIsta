import { useState } from 'react'
import { useTranslation } from 'react-i18next'
import { BookOpen, ExternalLink, FileSearch, TriangleAlert } from 'lucide-react'
import { api, sourceDisplay, toUiError } from '../api'
import type { useAuthorNotes } from '../hooks/refresh'
import { networkMessage } from '../network'
import { branch, migrationMatch, preferredBranch, type GuidanceSource, type Part, type Task } from '../details'
import { Bounded } from './ProjectOverview'
import { useWords } from '../hooks/projectText'

function Directions({
  source,
  task,
  runner,
  filename,
  installed,
}: {
  source: GuidanceSource
  task: Task
  runner: string
  filename: string
  installed?: string | null
}) {
  const w = useWords()
  const [chosen, choose] = useState<string>()
  const parts = source.guide.parts.filter((p) => p.task === task)
  const bilingual = parts.some((p) => /^installer$|^mettre [aà] jour$/i.test(p.label))
  const scoped = (label: string) => branch(label) || (bilingual && /^(install|update)$/i.test(label))
  const labels = [...new Set(parts.map((p) => p.label).filter(scoped))]
  const selected = chosen ?? preferredBranch(labels, runner, filename)
  const visible = parts.filter(
    (p) => !selected || p.label === selected || selected.startsWith(p.label + ' · ') || !scoped(p.label),
  )
  const preferred = (p: Part) => task === 'update' && migrationMatch(p.label, installed)
  const ordered = visible.toSorted((a, b) => Number(preferred(b)) - Number(preferred(a)))
  return (
    <>
      {labels.length > 0 && (
        <select
          className="select pd-scope"
          aria-label={w('Platform or method', 'Platform of methode')}
          value={selected}
          onChange={(e) => choose(e.target.value)}
        >
          <option value="">{w('All instructions', 'Alle instructies')}</option>
          {labels.map((label) => (
            <option key={label} value={label}>
              {label}
            </option>
          ))}
        </select>
      )}
      <Bounded height={300} key={selected}>
        <div className="guide-excerpt" dir="auto">
          {ordered.map((p, i) => (
            <div className="pd-part" key={i} data-match={preferred(p)}>
              {p.label && (
                <b>
                  {p.label}
                  {preferred(p) && ' · ' + w('Your version', 'Jouw versie')}
                </b>
              )}
              {p.text.split('\n').map((line, n) => (
                <div
                  key={n}
                  className={/^!(?:WARNING|CAUTION|IMPORTANT|NOTE)|^(?:back up|warning)/i.test(line) ? 'pd-note' : ''}
                >
                  {line}
                </div>
              ))}
            </div>
          ))}
          {source.guide.clipped && (
            <small>
              {w(
                'Excerpt · check the original for the remaining steps.',
                'Fragment · raadpleeg het origineel voor de overige stappen.',
              )}
            </small>
          )}
        </div>
      </Bounded>
    </>
  )
}

export function ProjectInstructions({
  project,
  saved,
  sources,
  update,
  runner,
  filename,
  installed,
  fallback,
}: {
  project: string | null
  saved: ReturnType<typeof useAuthorNotes>
  sources: GuidanceSource[]
  update: boolean
  runner: string
  filename: string
  installed?: string | null
  fallback: string
}) {
  const { t, i18n } = useTranslation()
  const w = useWords()
  const [error, setError] = useState('')
  const [picked, setTask] = useState<Task>()
  const data = saved.data
  const tasks: Task[] = ['install', 'update']
  const available = (task: Task) => sources.filter((s) => s.guide.parts.some((p) => p.task === task))
  const defaultTask = (update || !available('install').length) && available('update').length ? 'update' : 'install'
  const task = picked ?? defaultTask
  const choices = available(task)
  const names = {
    install: w('Install', 'Installeren'),
    update: w('Update', 'Bijwerken'),
    prerequisites: w('Requirements', 'Vereisten'),
  }
  return (
    <section className="guide-author">
      <h3>
        <BookOpen size={16} />
        {t('guide.instructions')}
      </h3>
      {sources.some((s) => s.guide.parts.some((p) => p.task !== 'prerequisites')) && (
        <div className="pd-tabs">
          {tasks.map((k) => (
            <button
              type="button"
              key={k}
              aria-pressed={task === k}
              disabled={!available(k).length && k !== 'install'}
              onClick={() => setTask(k)}
            >
              {names[k]}
            </button>
          ))}
        </div>
      )}
      {update && !available('update').length && (
        <small>{w('No separate update steps found.', 'Geen aparte stappen voor bijwerken gevonden.')}</small>
      )}
      {task !== 'prerequisites' && available('prerequisites').length > 0 && (
        <details className="pd-compare" open>
          <summary>{w('Before you start', 'Voordat je begint')}</summary>
          {available('prerequisites').map((s) => (
            <div key={s.label}>
              <small>{s.label}</small>
              <Directions source={s} task="prerequisites" {...{ runner, filename, installed }} />
            </div>
          ))}
        </details>
      )}
      {choices.map((source, i) => {
        const key = source.label + task
        const body = <Directions key={key} {...{ source, task, runner, filename, installed }} />
        const referral = source.guide.parts
          .filter((p) => p.task === task)
          .every((p) => p.text.length < 210 && /(?:see|refer to|visit|check|on the).{0,48}release/i.test(p.text))
        return i === 0 ? (
          <div className="pd-stack" key={key}>
            <small>
              {source.label}
              {referral && ' · ' + w('See the release page', 'Zie de versiepagina')}
            </small>
            {body}
          </div>
        ) : (
          <details key={key} className="pd-compare">
            <summary>
              {w('Compare', 'Vergelijken')} · {source.label}
            </summary>
            {body}
          </details>
        )
      })}
      {!choices.length && (
        <div className="pd-stack">
          <p>{t(data?.install_checked ? 'guide.noSection' : 'guide.readme')}</p>
          {fallback && <small>VIsta · {fallback}</small>}
        </div>
      )}
      {project && (
        <>
          <button
            type="button"
            className="btn-link small guide-project"
            onClick={() => void api.openLink(project).catch((e) => setError(sourceDisplay(toUiError(e).detail)))}
          >
            <span>{project.slice(8)}</span>
            <ExternalLink size={13} />
          </button>
          {data?.install_checked && (
            <small>{t('guide.checked', { date: new Date(data.checked_at).toLocaleString(i18n.language) })}</small>
          )}
          {(saved.isError || error) && (
            <p role="alert">{error || networkMessage(t, saved.error) || t('guide.failed')}</p>
          )}
          <button
            type="button"
            className="btn-link small guide-fetch"
            disabled={saved.isFetching || saved.blocked}
            onClick={() => void saved.check()}
          >
            <FileSearch size={14} />
            {t(saved.isFetching ? 'deps.checking' : data?.install_checked ? 'guide.recheck' : 'guide.fetch')}
          </button>
        </>
      )}
    </section>
  )
}

export function SafetyWarning({ warning, project }: { warning: string; project?: string | null }) {
  const w = useWords()
  const [error, setError] = useState('')
  return (
    <div className="pd-safety" role="alert">
      <strong>
        <TriangleAlert size={16} /> {w('Author safety warning', 'Veiligheidswaarschuwing van de maker')}
      </strong>
      <p>{warning}</p>
      {project && (
        <button
          type="button"
          className="btn-link small"
          onClick={() => void api.openLink(project).catch((e) => setError(sourceDisplay(toUiError(e).detail)))}
        >
          {w('View source', 'Bron bekijken')} <ExternalLink size={13} />
        </button>
      )}
      {error && <small>{error}</small>}
    </div>
  )
}
