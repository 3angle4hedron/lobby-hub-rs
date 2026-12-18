/**
 * Hermes Lobby desktop plugin — thin UI glue only.
 * All group logic lives in the Rust server `lobby-hub` (port 8790).
 *
 * Adds:
 *  - sidebar nav row + full page "Lobby" embedding http://127.0.0.1:8790/
 *  - status-bar chip "Lobby" (one click opens the page)
 *  - ⌘K command "Lobby: Open group"
 */

import {
  PALETTE_AREA,
  ROUTES_AREA,
  SIDEBAR_NAV_AREA,
  STATUSBAR_AREAS,
  SandboxedFrame,
  Tip,
  haptic,
  host
} from '@hermes/plugin-sdk'
import { jsx, jsxs } from 'react/jsx-runtime'

const ID = 'lobby'
const HUB_URL = 'http://127.0.0.1:8790/'

function LobbyPage({ openExternal }) {
  return jsxs('div', {
    className: 'flex h-full flex-col gap-2 p-3',
    children: [
      jsxs('div', {
        className: 'flex items-center justify-between gap-2',
        children: [
          jsxs('div', {
            className: 'flex flex-col',
            children: [
              jsx('div', { className: 'text-sm font-medium', children: 'Lobby Group' }),
              jsx('div', {
                className: 'text-[0.7rem] text-(--ui-text-tertiary)',
                children: 'Ask a group of Hermes profiles — served by the Rust lobby-hub on 127.0.0.1:8790'
              })
            ]
          }),
          jsx('button', {
            type: 'button',
            className: 'rounded-md border px-2 py-1 text-xs text-(--ui-text-secondary) hover:text-foreground',
            onClick: () => openExternal(HUB_URL),
            children: 'Open in browser'
          })
        ]
      }),
      jsx(SandboxedFrame, {
        src: HUB_URL,
        title: 'Lobby Group',
        sandbox: 'allow-scripts allow-forms',
        className: 'min-h-0 w-full flex-1',
        style: {
          width: '100%',
          height: '100%',
          minHeight: '440px',
          border: '1px solid var(--ui-stroke-secondary)',
          borderRadius: '10px'
        }
      })
    ]
  })
}

function LobbyChip() {
  return jsx(Tip, {
    label: 'Lobby — ask a group of Hermes profiles',
    children: jsx('button', {
      type: 'button',
      className:
        'inline-flex h-full items-center gap-1 px-1.5 text-[0.6875rem] transition-colors text-(--ui-text-tertiary) hover:bg-(--chrome-action-hover) hover:text-foreground',
      onClick: () => {
        haptic('tap')
        host.navigate('/lobby')
      },
      children: 'Lobby'
    })
  })
}

export default {
  id: ID,
  name: 'Lobby Group',
  register(ctx) {
    const openExternal = url => {
      const os = ctx.os
      if (os && typeof os.openExternal === 'function') {
        os.openExternal(url)
      } else {
        host.notify({ kind: 'info', message: `Lobby hub: ${url}` })
      }
    }

    ctx.register({
      id: 'page',
      area: ROUTES_AREA,
      title: 'Lobby',
      data: { path: '/lobby' },
      render: () => jsx(LobbyPage, { openExternal })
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
      render: () => jsx(LobbyChip, {})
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
  }
}
