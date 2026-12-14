# kd Free AI — design system (machine-readable)

Plain-text spec for humans and coding agents. Source of truth in code:
`gui/src/main.rs` (palette consts `C_*`, `glass_card`, `pill_*`, layout code)
and `src/main.rs` (TUI). Keep this file in sync when tokens change.

## Identity

- **Name/style**: Frosted Glacier — midnight-slate glass over a soft
  glacier-blue glow. Dark-only, calm, technical.
- **Rule (2027 “glass grows up”)**: glass/gradient only in window margins
  and floating chrome (top bar). Text-bearing surfaces (panels, cards)
  are **solid opaque** so labels never sit on busy art.
- **Navigation (v0.8)**: exactly 3 tabs — Home (guided 3-step setup) /
  Models (provider chips + search) / API Keys (one card per provider).
  No sidebar, no separate Search/Guide tabs: search lives on Models
  (“All providers” chip = global search), signup links live on Keys cards.

## Color tokens (hex)

| Token | Hex | Use |
|---|---|---|
| `primary` | `#8ED5FF` | primary actions, selection, active tab |
| `on_primary` | `#00354A` | text on primary |
| `green` | `#34D399` | OK / success text |
| `amber` | `#FFC176` | usage / masked-key highlights |
| `warn` | `#FBBF24` | loading / caution |
| `red` | `#FFB4AB` | FAIL / errors |
| `text` | `#DEE3E8` | primary text |
| `muted` | `#BDC8D1` | secondary text |
| `outline` | `#87929A` | hairlines, disabled badges |
| `outline_var` | `#3E484F` | borders, empty bar tracks (`#2E3A42`) |
| `success_container` | `#064E3B` / text `#A7F3D0` | “Online · Free Tier” badge |
| `error_container` | `#93000A` / text `#FFDAD6` | offline badge |
| surface (panel) | `#13191E` solid | chrome/text surface |
| surface (central) | `#151C21` solid | reading surface |
| card fill | `#252B2E` (selected) / translucent slate | cards |
| background | vertical gradient `#0F1418 → #171C20 → #0A0F12` + soft blobs | margins only |

## Typography

- Headlines: Plus Jakarta Sans (bundled), strong.
- Body/UI: Inter (bundled).
- IDs, keys, numbers: JetBrains Mono.
- Sizes: page title 18–20, card title 15, body 12–13, labels/badges 11.

## Shape & spacing

- Cards: radius 16–20, padding 14–24, 1px outline, specular top hairline.
- Pills/buttons: radius 20 (full-round 255 for chips), min height 38.
- Progress bars: height 10, radius 5, track `#2E3A42`, fill primary,
  amber >70% (primary only), red >90%.
- Corner radius scale: 5 (bars) / 10 (rows) / 16–20 (cards) / 255 (chips).

## Responsive breakpoints (GUI)

| Width | Layout |
|---|---|
| ≥1380 | top bar single row (title + nav + actions) |
| 1000–1379 | top bar two rows (title/actions, then nav) |
| any | no sidebar: Models uses a horizontal provider-chip row (40px pills + status dot, scrolls sideways) |
| <640 | nav labels shorten (Keys), top-bar model chip hidden |
| ≥900 | Models: list + details side-by-side columns |
| <900 | Models: list above details (stacked) |
| ≥780 | Keys grid 2 columns; Home steps 3 columns |
| <780 | Keys single column; Home steps stack |
| >760 | Home hero: text left, actions right |
| ≤760 | Home hero stacked, actions below |
| <900 | top-bar model chip drops the `path:` prefix |

Verify with: `cd gui && UPDATE_SNAPSHOTS=true cargo test --release grab_snapshots -- --ignored`
(snapshots in `gui/tests/snapshots/`, sizes 1220×780 / 760×600 / 480×640).

## Interaction rules

- Every action has one unambiguous label an agent can confirm
  (“Easy setup”, “Set Active in OpenCode”, “Copy Model ID”).
- Keyboard: `Ctrl/Cmd+1..3` = Home/Models/API Keys tabs.
  TUI: `j/k/arrows`, `Enter`, `/` filter, `Esc` back, `q` quit everywhere.
- “Showing your work”: long operations (Easy setup, Update, limits probe)
  show a running state (spinner + plain-language status) and end with a
  one-line summary of what changed (providers/models/active model).
- Empty states always offer the next action (Configure key / Refresh /
  Easy setup) — never a dead end.
- Free-only policy: only completely-free providers/models are bound;
  paid catalog models are written `disabled:true` so they never appear.

## TUI (kd_ai CLI)

- Ratatui dashboard: tabs (Dashboard/Providers/Models/Add), header box
  13 rows (6 on Add/Models), details pane 5 rows, footer key hints.
- Chat models sort before TTS/embedding/etc. in the picker.
- Machine-readable output: `kd_ai status --json`, `kd_ai doctor` exits
  non-zero on FAIL.
