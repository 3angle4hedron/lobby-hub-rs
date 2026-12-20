/**
 * Hermes Lobby — native desktop plugin (in-app, no iframe, no external URL).
 * Form + result presentation only: every action calls ctx.rest('/…') to
 * /api/plugins/lobby/*, which runs the installed lobby binary via argv.
 */

import {
  PALETTE_AREA,
  ROUTES_AREA,
  SIDEBAR_NAV_AREA,
  STATUSBAR_AREAS,
  Tip,
  haptic,
  host
} from '@hermes/plugin-sdk'
import { createElement as h, useEffect, useState } from 'react'

const ID = 'lobby'
const WRAP = 'h-full overflow-auto p-3 flex flex-col gap-3 text-sm'
const CARD = 'rounded-lg border border-(--ui-stroke-secondary) p-3 flex flex-col gap-2'
const BTN = 'min-h-[40px] rounded-md border border-(--ui-stroke-secondary) px-3 py-1.5 text-sm hover:bg-(--chrome-action-hover) disabled:opacity-50'
const BTN_PRIMARY = 'min-h-[48px] rounded-md px-5 py-2 text-base font-semibold text-white disabled:opacity-50'
const INPUT = 'min-h-[42px] w-full rounded-md border border-(--ui-stroke-secondary) bg-transparent px-2 py-1.5 text-sm text-foreground'
const MUTED = 'text-xs text-(--ui-text-tertiary)'
const MONO = 'font-mono text-xs break-all'

function errText(e) {
  if (!e) return ''
  if (typeof e === 'string') return e
  if (typeof e === 'number' || typeof e === 'boolean') return String(e)
  if (typeof e === 'object') return e.message || e.error || JSON.stringify(e)
  return String(e)
}

function Panel({ title, children }) {
  return h('div', { className: CARD },
    title ? h('div', { className: 'text-sm font-semibold' }, title) : null,
    children
  )
}

function Btn({ children, onClick, disabled, primary }) {
  return h('button', {
    type: 'button',
    disabled,
    onClick,
    className: primary ? BTN_PRIMARY : BTN,
    style: primary ? { background: 'var(--ui-accent)' } : undefined,
    children
  })
}

function Pre({ children }) {
  return h('pre', {
    className: 'whitespace-pre-wrap break-words rounded-md border border-(--ui-stroke-secondary) p-2 text-xs',
    style: { fontFamily: 'ui-monospace, monospace', maxHeight: 380, overflow: 'auto' },
    children
  })
}

function Pill({ ok, children }) {
  return h('span', {
    className: 'inline-flex items-center rounded px-1.5 py-0.5 text-[0.7rem] ' + (ok ? 'bg-emerald-500/15 text-emerald-300' : 'bg-red-500/15 text-red-300'),
    children
  })
}

function first(obj, keys) {
  if (!obj || typeof obj !== 'object') return undefined
  for (const key of keys) {
    if (obj[key] !== undefined && obj[key] !== null && obj[key] !== '') return obj[key]
  }
  return undefined
}

function textOf(v) {
  if (v == null) return ''
  if (typeof v === 'string') return v
  if (typeof v === 'number' || typeof v === 'boolean') return String(v)
  if (Array.isArray(v)) return v.map(textOf).join(', ')
  return JSON.stringify(v, null, 2)
}

function ResultView({ res }) {
  if (!res || !res.ok) return null
  const result = res.result && typeof res.result === 'object' ? res.result : null
  if (!result) return h(Panel, { title: 'Result' }, h(Pre, { children: res.result_text || JSON.stringify(res, null, 2) }))
  const plan = first(result, ['effort_plan', 'plan', 'planning']) || result
  const selected = first(result, ['selected', 'answers', 'responses', 'replies'])
  const answers = Array.isArray(selected) ? selected : []
  const peerAsks = first(result, ['peer_asks', 'peerAsks', 'peer_questions', 'peerQuestions']) || []
  const chair = first(result, ['chair', 'chair_verdict', 'chairVerdict', 'verdict', 'final'])
  const stopReason = first(result, ['stop_reason', 'stopReason', 'stopped_reason', 'reason']) || (result.errors && result.errors.length ? result.errors.join(' · ') : '')
  const receipt = res.receipt || first(result, ['receipt', 'receipt_path', 'receiptPath']) || ''
  const selectedProfiles = Array.isArray(plan.selected) ? plan.selected : (Array.isArray(plan.profiles) ? plan.profiles : [])
  const planEffort = first(plan, ['global_effort', 'effort'])
  const requested = first(plan, ['requested_effort'])
  return h('div', { className: 'flex flex-col gap-3' },
    h(Panel, { title: 'Plan' },
      h('div', { className: 'flex flex-wrap gap-2 items-center' },
        h(Pill, { ok: true, children: 'effort ' + textOf(planEffort || 'auto') + (requested && requested !== planEffort ? ' (asked ' + textOf(requested) + ')' : '') }),
        result.dry_run ? h(Pill, { ok: true, children: 'dry run' }) : null,
        plan.users != null ? h(Pill, { ok: true, children: 'users ' + textOf(plan.users) }) : null,
        result.users != null ? h(Pill, { ok: true, children: 'users ' + textOf(result.users) }) : null
      ),
      selectedProfiles.length ? selectedProfiles.map((p, i) => {
        const name = first(p, ['profile', 'name']) || textOf(p)
        return h('div', { key: i },
          h('b', null, textOf(name)),
          p && p.score != null ? ' · score ' + textOf(p.score) : '',
          p && p.effort ? ' · ' + textOf(p.effort) : '',
          p && p.role ? h('div', { className: MUTED }, textOf(p.role)) : null
        )
      }) : h('div', { className: MUTED }, 'No profiles selected.')
    ),
    answers.length ? h(Panel, { title: 'Answers (' + answers.length + ')' },
      answers.map((a, i) => {
        const profile = first(a, ['profile', 'agent', 'name', 'id']) || '?'
        const body = first(a, ['answer', 'full', 'text', 'content', 'response', 'reply', 'answer_excerpt', 'excerpt', 'error']) || (result.dry_run ? '(dry run — no answer)' : '(empty answer)')
        return h('div', { key: i, className: 'rounded-md border border-(--ui-stroke-secondary) p-2 flex flex-col gap-1' },
          h('div', { className: 'flex flex-wrap items-center gap-2' },
            h('b', null, textOf(profile)),
            a && a.effort ? h(Pill, { ok: true, children: textOf(a.effort) }) : null,
            a && a.ms ? h('span', { className: MUTED }, (Number(a.ms) / 1000).toFixed(1) + 's') : null,
            a && a.ok === false ? h(Pill, { ok: false, children: 'failed' }) : null
          ),
          h('div', { className: 'whitespace-pre-wrap break-words text-sm' }, textOf(body))
        )
      })
    ) : null,
    Array.isArray(peerAsks) && peerAsks.length ? h(Panel, { title: 'Peer asks (' + peerAsks.length + ')' },
      peerAsks.map((p, i) => {
        const from = first(p, ['from', 'asker', 'profile_from', 'source', 'profile']) || '?'
        const to = first(p, ['to', 'target', 'profile_to', 'dest', 'recipient']) || '?'
        const q = first(p, ['question', 'prompt', 'ask', 'text']) || ''
        const ans = first(p, ['answer', 'excerpt', 'reply', 'response', 'answer_text', 'error']) || ''
        return h('div', { key: i, className: 'rounded-md border border-(--ui-stroke-secondary) p-2 flex flex-col gap-1' },
          h('div', { className: 'font-semibold' }, textOf(from) + ' → ' + textOf(to)),
          h('div', { className: 'whitespace-pre-wrap break-words' }, textOf(q)),
          ans ? h('div', { className: MUTED + ' whitespace-pre-wrap break-words' }, 'Answer: ' + textOf(ans)) : null
        )
      })
    ) : null,
    chair ? h(Panel, { title: 'Chair verdict' + (chair && typeof chair === 'object' && chair.profile ? ' (' + textOf(chair.profile) + ')' : '') },
      h('div', { className: 'whitespace-pre-wrap break-words' },
        typeof chair === 'string' ? chair : textOf(first(chair, ['verdict', 'answer', 'text', 'summary', 'content', 'response', 'decision', 'error']) || chair)
      )
    ) : null,
    stopReason ? h(Panel, { title: 'Stop reason' }, h('div', { className: 'whitespace-pre-wrap break-words' }, textOf(stopReason))) : null,
    result.errors && result.errors.length ? h(Panel, { title: 'Errors' }, h(Pre, { children: result.errors.map(textOf).join('\n') })) : null,
    receipt ? h(Panel, { title: 'Receipt' }, h('div', { className: MONO }, textOf(receipt))) : null,
    h('details', null,
      h('summary', { className: 'cursor-pointer text-xs py-1 text-(--ui-text-tertiary)' }, 'Raw JSON result'),
      h(Pre, { children: JSON.stringify(result, null, 2) })
    )
  )
}

function LobbyPage({ rest }) {
  const [question, setQuestion] = useState('')
  const [users, setUsers] = useState('1')
  const [effort, setEffort] = useState('auto')
  const [profiles, setProfiles] = useState('')
  const [untilDone, setUntilDone] = useState(false)
  const [health, setHealth] = useState(null)
  const [healthErr, setHealthErr] = useState('')
  const [busy, setBusy] = useState(false)
  const [err, setErr] = useState('')
  const [res, setRes] = useState(null)
  const [receipts, setReceipts] = useState(null)
  const [receiptsErr, setReceiptsErr] = useState('')

  function loadHealth() {
    setHealthErr('')
    rest('/health').then(setHealth).catch(e => setHealthErr(errText(e)))
  }
  function loadReceipts() {
    setReceiptsErr('')
    rest('/receipts').then(setReceipts).catch(e => setReceiptsErr(errText(e)))
  }
  useEffect(() => {
    loadHealth()
    loadReceipts()
    const t = setInterval(loadHealth, 30000)
    return () => clearInterval(t)
  }, [])

  function ask() {
    const q = question.trim()
    if (!q) { setErr('Question is required.'); return }
    const n = parseInt(users, 10)
    if (!(n >= 1 && n <= 64)) { setErr('Users must be 1–64.'); return }
    if (untilDone && health && health.until_done === false) { setErr('This lobby build does not support --until-done. Uncheck it or update lobby-multiplayer-rs.'); return }
    setBusy(true); setErr(''); setRes(null)
    rest('/ask', { method: 'POST', body: { question: q, users: n, effort, profiles: profiles.trim(), until_done: !!untilDone } }).then(d => {
      setRes(d)
      if (d && !d.ok) setErr(errText(d.error) || 'Ask failed')
      loadReceipts()
    }).catch(e => setErr(errText(e))).finally(() => setBusy(false))
  }

  const supportsUntil = !health || health.until_done !== false
  const receiptList = receipts && Array.isArray(receipts.receipts) ? receipts.receipts : []
  return h('div', { className: WRAP },
    h('div', { className: 'flex flex-col gap-1' },
      h('div', { className: 'text-base font-semibold' }, 'Lobby Group'),
      h('div', { className: MUTED }, 'Ask a group of Hermes profiles — plan, answers, peer asks, chair verdict and receipt.')
    ),
    h(Panel, { title: 'Group health' },
      healthErr ? h('div', { className: 'text-xs text-red-300' }, healthErr) : null,
      health ? h('div', { className: 'flex flex-wrap gap-2 items-center' },
        h(Pill, { ok: !!health.ok, children: health.ok ? 'ready' : 'unavailable' }),
        h('span', { className: MONO }, health.version || ''),
        h('span', { className: MUTED }, (health.profiles || []).length + ' profiles'),
        h(Pill, { ok: supportsUntil, children: supportsUntil ? 'until-done supported' : 'until-done not in this build' })
      ) : h('div', { className: MUTED }, 'Checking lobby binary…')
    ),
    h(Panel, { title: 'Ask the group' },
      h('div', { className: 'flex flex-col gap-1' },
        h('label', { className: MUTED }, 'Question'),
        h('textarea', {
          rows: 4,
          value: question,
          onChange: e => setQuestion(e.target.value),
          placeholder: 'What should the group decide?',
          className: INPUT,
          style: { lineHeight: 1.45 }
        })
      ),
      h('div', { className: 'flex flex-wrap gap-3 items-end' },
        h('div', { className: 'flex flex-col gap-1 w-24' },
          h('label', { className: MUTED }, 'Users'),
          h('input', { type: 'number', min: 1, max: 64, value: users, onChange: e => setUsers(e.target.value), className: INPUT })
        ),
        h('div', { className: 'flex flex-col gap-1 w-32' },
          h('label', { className: MUTED }, 'Effort'),
          h('select', { value: effort, onChange: e => setEffort(e.target.value), className: INPUT },
            h('option', { value: 'auto' }, 'Auto'),
            h('option', { value: 'low' }, 'Low'),
            h('option', { value: 'medium' }, 'Medium'),
            h('option', { value: 'high' }, 'High')
          )
        ),
        h('div', { className: 'flex flex-col gap-1 flex-1 min-w-[160px]' },
          h('label', { className: MUTED }, "Profiles (blank = auto, or 'all', or a,b)"),
          h('input', { value: profiles, onChange: e => setProfiles(e.target.value), placeholder: 'auto', className: INPUT })
        ),
        h('label', { className: 'flex items-center gap-2 min-h-[42px]' },
          h('input', { type: 'checkbox', checked: untilDone, disabled: !supportsUntil, onChange: e => setUntilDone(e.target.checked), style: { width: 20, height: 20 } }),
          'Until done'
        )
      ),
      h('div', { className: 'flex flex-wrap gap-2 items-center' },
        h(Btn, { onClick: ask, disabled: busy || (health && !health.ok), primary: true, children: busy ? 'Asking the group…' : 'Ask the group' }),
        busy ? h('span', { className: MUTED }, 'Profiles answer in real time; this can take a minute.') : null,
        res ? h(Btn, { onClick: () => setRes(null), children: 'Clear result' }) : null
      ),
      err ? h('div', { className: 'rounded-md px-2 py-1.5 text-xs bg-red-500/10 text-red-200' }, err) : null
    ),
    h(ResultView, { res }),
    h(Panel, { title: 'Recent receipts' },
      h('div', { className: 'flex gap-2' }, h(Btn, { onClick: loadReceipts, children: 'Refresh receipts' })),
      receiptsErr ? h('div', { className: 'text-xs text-red-300' }, receiptsErr) : null,
      receiptList.length ? receiptList.map(r => {
        const d = r.data && typeof r.data === 'object' ? r.data : null
        const q = d ? first(d, ['question']) : ''
        const chair = d ? first(d, ['chair', 'chair_verdict', 'verdict']) : null
        const verdict = chair && typeof chair === 'object' ? first(chair, ['verdict', 'answer', 'text', 'summary', 'content', 'response', 'decision']) : chair
        return h('details', { key: r.name, className: 'border-b border-(--ui-stroke-secondary) pb-1' },
          h('summary', { className: 'cursor-pointer py-1' },
            h('b', null, r.name),
            r.modified ? h('span', { className: MUTED }, ' · ' + new Date(r.modified * 1000).toLocaleString()) : null
          ),
          q ? h('div', { className: 'opacity-80' }, 'Q: ' + textOf(q)) : null,
          verdict ? h('div', { className: 'opacity-80' }, 'Verdict: ' + textOf(verdict)) : null,
          h(Pre, { children: d ? JSON.stringify(d, null, 2) : (r.preview || '(unreadable receipt)') })
        )
      }) : h('div', { className: MUTED }, 'No receipts yet.')
    )
  )
}

function GuildPage({ rest }) {
  const [st, setSt] = useState(null)
  const [err, setErr] = useState('')
  const [busy, setBusy] = useState(false)
  const [note, setNote] = useState('')
  const [showDone, setShowDone] = useState(false)

  function load() {
    rest('/guild').then(d => {
      if (d && d.ok === false) { setErr(errText(d.error) || 'Guild status failed'); setSt(null) } else { setErr(''); setSt(d) }
    }).catch(e => { setErr(errText(e)); setSt(null) })
  }
  useEffect(() => {
    load()
    const t = setInterval(load, 15000)
    return () => clearInterval(t)
  }, [])

  function dispatch() {
    setBusy(true); setNote('')
    rest('/guild/dispatch', { method: 'POST', body: {} }).then(d => {
      if (d && d.ok) setNote('Loop started. Next: ' + (d.next ? d.next.id + ' ' + d.next.title : 'none'))
      else setNote(errText(d && d.error) || 'Dispatch failed')
      load()
    }).catch(e => setNote(errText(e))).finally(() => setBusy(false))
  }

  const items = st && Array.isArray(st.items) ? st.items : []
  const open = items.filter(i => !i.done)
  const shown = showDone ? items : open
  const running = st && (st.loop_state === 'active' || st.loop_state === 'activating')
  const last = (st && st.last_round) || {}
  return h('div', { className: WRAP },
    h('div', { className: 'flex flex-col gap-1' },
      h('div', { className: 'text-base font-semibold' }, 'Guild'),
      h('div', { className: MUTED }, 'Live guild queue, loop service and last round. Owner items are report-only.')
    ),
    err ? h('div', { className: 'rounded-md px-2 py-1.5 text-xs bg-red-500/10 text-red-200' }, err) : null,
    h(Panel, { title: 'Loop' },
      st ? h('div', { className: 'flex flex-wrap gap-2 items-center' },
        h(Pill, { ok: !!running, children: (st.unit || 'guild-loop.service') + ' · ' + st.loop_state }),
        h('span', { className: MUTED }, st.done + '/' + st.total + ' done · ' + st.workable_open + ' workable · ' + st.owner_open + ' owner')
      ) : h('div', { className: MUTED }, err ? 'Unavailable.' : 'Checking…'),
      st && st.next ? h('div', null, h('b', null, 'Next: '), st.next.id + '. ' + st.next.title) : h('div', { className: MUTED }, 'No workable item left.'),
      h('div', { className: 'flex flex-wrap gap-2 items-center' },
        h(Btn, { onClick: dispatch, disabled: busy || !st || !st.next || running, primary: true, children: busy ? 'Dispatching…' : (running ? 'Loop running' : 'Dispatch next item') }),
        h(Btn, { onClick: load, children: 'Refresh' })
      ),
      note ? h('div', { className: 'text-xs' }, note) : null
    ),
    h(Panel, { title: 'Last round' },
      last.cycle ? h('div', { className: MONO }, last.cycle) : h('div', { className: MUTED }, 'No round logged yet.'),
      last.metrics ? h('div', { className: MONO }, last.metrics) : null,
      last.receipt ? h('div', { className: MUTED }, 'Receipt: ' + last.receipt) : null
    ),
    h(Panel, { title: 'Queue (' + open.length + ' open)' },
      h('label', { className: 'flex items-center gap-2 text-xs' },
        h('input', { type: 'checkbox', checked: showDone, onChange: e => setShowDone(e.target.checked) }), 'Show done items'),
      shown.length ? shown.map(i => h('div', {
        key: i.id + (i.sub ? 's' : ''),
        className: 'flex gap-2 items-start' + (i.sub ? ' pl-5' : ''),
      },
        h(Pill, { ok: i.done, children: i.done ? 'done' : (i.owner ? 'owner' : 'open') }),
        h('span', null, h('b', null, i.id + (i.sub ? ' ' : '. ')), i.title)
      )) : h('div', { className: MUTED }, 'Nothing open.')
    )
  )
}

function LobbyChip() {
  return h(Tip, { label: 'Lobby — ask a group of Hermes profiles' },
    h('button', {
      type: 'button',
      className: 'inline-flex h-full items-center gap-1 px-1.5 text-[0.6875rem] transition-colors text-(--ui-text-tertiary) hover:bg-(--chrome-action-hover) hover:text-foreground',
      onClick: () => { haptic('tap'); host.navigate('/lobby') },
      children: 'Lobby'
    })
  )
}

export default {
  id: ID,
  name: 'Lobby Group',
  register(ctx) {
    ctx.register({
      id: 'page',
      area: ROUTES_AREA,
      title: 'Lobby',
      data: { path: '/lobby' },
      render: () => h(LobbyPage, { rest: ctx.rest })
    })
    ctx.register({
      id: 'guild-page',
      area: ROUTES_AREA,
      title: 'Guild',
      data: { path: '/guild' },
      render: () => h(GuildPage, { rest: ctx.rest })
    })
    ctx.register({
      id: 'guild-nav',
      area: SIDEBAR_NAV_AREA,
      data: { path: '/guild', label: 'Guild', codicon: 'tasklist' }
    })
    ctx.register({
      id: 'nav',
      area: SIDEBAR_NAV_AREA,
      data: { path: '/lobby', label: 'Lobby', codicon: 'organization' }
    })
    ctx.register({
      id: 'chip',
      area: STATUSBAR_AREAS.right,
      order: 6,
      render: () => h(LobbyChip, {})
    })
    ctx.register({
      id: 'palette',
      area: PALETTE_AREA,
      data: {
        id: 'lobby.open',
        label: 'Lobby: Open group',
        keywords: ['lobby', 'group', 'ask', 'profiles', 'peers', 'chair'],
        run: () => host.navigate('/lobby')
      }
    })
    ctx.register({
      id: 'guild-palette',
      area: PALETTE_AREA,
      data: {
        id: 'guild.open',
        label: 'Guild: Open queue',
        keywords: ['guild', 'queue', 'loop', 'dispatch'],
        run: () => host.navigate('/guild')
      }
    })
  }
}
