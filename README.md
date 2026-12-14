# kd_ai

🌐 **Website:** https://sudu-mahaththaya.github.io/kd_ai/

CLI tool to manage free AI provider API keys and bind them into OpenCode.

- Keys are stored in `~/.kd_ai/keys.env` (as `KEY=value` lines). The file is
  loaded automatically by the tool; you can also export the vars yourself.
- Provider bindings are written into the OpenCode global config
  `~/.config/opencode/opencode.jsonc` (merged with `jq`).

## Easy install & use (start here)

One command installs everything (CLI + desktop GUI), then:

```sh
./install.sh            # build + install kd_ai and the GUI, setup + check
```

Then, in under a minute:

1. **Get a free key** (no credit card): run `kd_ai guide` for signup links —
   Groq, Google AI Studio, OpenRouter and Felo are the fastest to start.
   Paste keys into `~/.kd_ai/keys.env` (one `KEY=value` per line), or open
   the GUI (`kd_ai gui` → **API Keys** tab) and paste them there.
2. **Easy setup**: run `kd_ai easy` (or click **Easy setup** in the GUI /
   dashboard). This binds every free provider and syncs all free models
   into OpenCode automatically.
3. **Use models**: run `opencode`, press `/models`, pick any free model.
   No restart needed — config changes apply live.

`kd_ai` with no arguments opens the dashboard menu (Easy setup is the
first item); first run lands straight on the Add-provider screen.

```sh
./install.sh --no-gui   # CLI only, skip the desktop app
./install.sh --uninstall
./install.sh --update   # git pull (clean tree) + rebuild + reinstall CLI and GUI
```

Requires `cargo`, `jq`, `curl` (the installer prints how to install missing
ones). Overrides: `KD_AI_INSTALL_DIR=/path ./install.sh`.
The installer creates `~/.kd_ai/keys.env` (mode 600) from `keys.env.example`
if missing, and never overwrites existing keys.

## Commands

- `kd_ai` (no args) — open the **dashboard**: current model, per-provider
  status (OK/FAIL), OpenRouter usage/limits, and menus for **Easy setup**,
  choosing a provider + model, adding providers, check/doctor/install/monitor.
  On first run (nothing configured) it opens the Add-provider screen.
- `kd_ai easy` — the easy path: bind every free provider whose key is
  available, sync all free models into OpenCode, run a health check, and
  print the next step. (Same as dashboard → Easy setup.)
- `kd_ai add [id]` — add a provider (ids: `felo`, `google`, `groq`, `openrouter`, `cerebras`, `mistral`, `nvidia`, `sambanova`, `huggingface`, `cloudflare`, `pollinations`, `kdx`). Without an id the dashboard add screen is shown.
  Known providers get a default base URL. For `kdx` a base URL is prompted.
  The API key is read from the env var (e.g. `GROQ_API_KEY`), from
  `~/.kd_ai/keys.env`, or prompted.
- `kd_ai setup` — add all known providers whose keys are available **and
  sync every provider's real model list into the OpenCode config**
  (`providers.<id>.models`), so all models show up in OpenCode's `/models`
  picker. Sets a sane active model only if none (or a broken placeholder)
  is configured.
- `kd_ai sync [id]` — refresh the model lists in the OpenCode config from
  the providers (all of them, or one). Run this when a provider adds models
  or when OpenCode says "Model unavailable".
- `kd_ai check` — probe each configured provider's `{base}/models` endpoint
  using its stored key; prints `OK`/`FAIL` per provider, plus a summary.
- `kd_ai list` — list configured provider ids.
- `kd_ai use [id] [model] | <provider>/<model>` — set the active model.
  Without an id it opens the dashboard model picker.
- `kd_ai recent` — list recently installed models (shared with the GUI).
- `kd_ai models [id]` — list models per provider, or all models of one provider.
- `kd_ai limits [id]` — probe live rate-limit headers with one tiny request
  per provider (e.g. Groq remaining requests/tokens + reset times).
- `kd_ai keys` — list stored key env var names.
- `kd_ai guide [id]` — print free signup links + steps for getting API keys
  (all providers, or one).
- `kd_ai monitor [seconds]` — loop: check all providers, and when the
  currently active provider fails, switch to the first healthy one
  (default interval 30s).
- `kd_ai install` — copy the running binary to `~/.local/bin/kd_ai`
  (or `$KD_AI_INSTALL_DIR`), tighten key-file permissions, then setup + check.
- `kd_ai gui` — launch the kd Free AI desktop app (installed by default with `./install.sh`).
- `kd_ai update` — update in place: `git pull --ff-only` + rebuild + reinstall
  CLI and GUI (via `install.sh --update`; install metadata in `~/.kd_ai/install.json`).
- `kd_ai version` — print kd_ai and kd Free AI versions.
- `kd_ai doctor` — diagnose: `jq`/`curl`/`opencode` presence, keys file
  (presence + 600 permissions + which keys found), OpenCode config JSON
  validity, configured providers and their health. Exits non-zero on FAIL.

## Dashboard (TUI)

Just run `kd_ai`. The dashboard loads in the background and shows:

- a tab bar (Dashboard / Providers / Models / Add provider)
- current active model
- each configured provider with a green/red `[OK]` / `[FAIL]` availability dot
- OpenRouter usage and limits (from `/auth/key` + `/credits`): spent amount,
  a gauge progress bar when a cap exists, or "free tier"
- in the model list: a details pane for the highlighted model (context
  window, max output, reported price, owner — whatever the provider exposes)
- in Add provider: a guide pane with the free signup link + steps + env var
  for the highlighted provider (also via `kd_ai guide`)

Keys:

- `j` / `↓`, `k` / `↑`, `PgUp`/`PgDn`, `Home`/`End` — navigate (lists scroll)
- `Enter` — open / select (in the model list: set it as the active model)
- `/` in the model list — type to filter hundreds of models, `Enter` done, `Esc` clear
- `Esc` — back, `q` — quit

## kd Free AI desktop app (GUI)

Native egui app implementing the **Frosted Glacier** design system
(midnight-slate glass, glacier-blue `#8ED5FF` accents, pill buttons, bundled
Plus Jakarta Sans / Inter / JetBrains Mono fonts). Installed by default with
`./install.sh`; launch **kd Free AI** from the app menu or `kd_ai gui`. The
Home tab's **Easy setup** button runs the full bind + model-sync in one click.

![kd Free AI — guided home](gui/tests/snapshots/home_1220.png)

![kd Free AI — models](gui/tests/snapshots/workspace_1220.png)

- **Home** (3 tabs total: Home / Models / API Keys): guided 3 steps —
  1) Add a free key, 2) Easy setup, 3) Pick a model — each with one big
  button and a live status (✓ done / ○ next); active-model strip, recent
  chips, glanceable status line (providers connected · models · keys),
  connected providers + copyable OpenCode profile
- **Models**: big provider chips (status dot per provider) + **All
  providers** global search, large model rows (● marks the active one),
  details pane (limits, max output/price/owner), **Set Active in
  OpenCode**, Copy Model ID, **Check live limits** (real rate-limit
  response headers from a tiny probe request)
- **API Keys**: one card per provider — free signup link, masked current
  key, one big **Add free key** button expanding inline (paste → Test
  Connection → Save/Remove; stored in `~/.kd_ai/keys.env`, mode 600)
- **Update** button in the top bar; fully responsive down to phone widths
  (480px: stacked steps, short nav labels, no sidebar)

UI tests (click-through workflow + responsive sizes, headless):
`cd gui && cargo test` — simulates real clicks: navigation, provider/model
selection, copy, install-to-OpenCode, typing + saving a key, guide links,
at desktop and small window sizes.

## Provider defaults

| id      | base URL                                    | opencode package                                | key env var     |
| ------- | ------------------------------------------- | ----------------------------------------------- | --------------- |
| felo    | `https://openapi.felo.ai/api/v1`           | `@opencode/ai/providers/openai-compatible` | `FELOTOKEN`     |
| google  | `https://generativelanguage.googleapis.com/v1beta` | `@opencode/ai/providers/google` (native; the `google` id collides with OpenCode's catalog provider, so the OpenAI-compatible base would double-prefix request paths) | `GOOGLE_API_KEY`|
| groq    | `https://api.groq.com/openai/v1`           | `@opencode/ai/providers/openai-compatible`     | `GROQ_API_KEY` |
| openrouter | `https://openrouter.ai/api/v1`          | `@opencode/ai/providers/openrouter`            | `OPENROUTER_API_KEY` |
| cerebras  | `https://api.cerebras.ai/v1`               | `@opencode/ai/providers/openai-compatible`          | `CEREBRAS_API_KEY`   |
| mistral   | `https://api.mistral.ai/v1`                | `@opencode/ai/providers/openai-compatible`          | `MISTRAL_API_KEY`    |
| nvidia    | `https://integrate.api.nvidia.com/v1`      | `@opencode/ai/providers/openai-compatible`          | `NVIDIA_API_KEY`     |
| sambanova | `https://api.sambanova.ai/v1`              | `@opencode/ai/providers/openai-compatible`          | `SAMBANOVA_API_KEY`  |
| huggingface | `https://router.huggingface.co/v1`       | `@opencode/ai/providers/openai-compatible`          | `HF_TOKEN`           |
| cloudflare | `https://api.cloudflare.com/client/v4/accounts/${CF_ACCOUNT_ID}/ai/v1` | `@opencode/ai/providers/openai-compatible` | `CF_API_TOKEN` (+ `CF_ACCOUNT_ID`) |
| pollinations | `https://text.pollinations.ai/openai`   | `@opencode/ai/providers/openai-compatible`          | *(none — free, no key)* |
| kdx     | *(prompted)*                               | `@opencode/ai/providers/openai-compatible`     | `KDX_API_KEY`  |

Free-only policy: only providers/models that are completely free to use are configured. Providers that require a prepaid balance before any use (e.g. Chutes) are not supported and any stale config entries are removed by `kd_ai setup`/`sync`. For OpenRouter and Felo, only `:free` (zero-price) models are synced into OpenCode.

Notes on limits: OpenRouter reports real usage/limits (shown in the
dashboard gauge). Other providers do not expose a simple usage endpoint, so
kd_ai shows live availability + model lists/details for them.

Getting free keys: run `kd_ai guide` (or open Add provider in the dashboard)
for signup links and steps per provider. Most listed providers offer a free
tier with no credit card; Pollinations needs no key at all.

## Quick start

See **Easy install & use** at the top — in short: `./install.sh`, paste free
keys, `kd_ai easy`, then `opencode` → `/models`. Optional extras:
`kd_ai monitor 30` in the background auto-switches when a provider fails;
`kd_ai doctor` diagnoses anything that looks off.

Note: keys and model lists are written straight into the OpenCode config
(mode 600), so just start OpenCode normally and pick a model with
`/models`. If a provider later shows "Model unavailable", run
`kd_ai sync` to refresh its model list in the config.
