# kd_ai

CLI tool to manage free AI provider API keys and bind them into OpenCode.

- Keys are stored in `~/.kd_ai/keys.env` (as `KEY=value` lines). The file is
  loaded automatically by the tool; you can also export the vars yourself.
- Provider bindings are written into the OpenCode global config
  `~/.config/opencode/opencode.jsonc` (merged with `jq`).

## Install

```sh
./install.sh            # build + install to ~/.local/bin/kd_ai, then setup + check
./install.sh --gui      # also build the kd Free AI desktop app (egui) + app-menu entry
./install.sh --uninstall
./install.sh --update   # git pull (clean tree) + rebuild + reinstall CLI and GUI
```

Requires `cargo`, `jq`, `curl`. Overrides: `KD_AI_INSTALL_DIR=/path ./install.sh`.
The installer creates `~/.kd_ai/keys.env` (mode 600) from `keys.env.example`
if missing, and never overwrites existing keys.

## Commands

- `kd_ai` (no args) — open the **dashboard**: current model, per-provider
  status (OK/FAIL), OpenRouter usage/limits, and menus for choosing a
  provider + model, adding providers, check/doctor/install/monitor.
- `kd_ai add [id]` — add a provider (ids: `felo`, `chutes`, `google`, `groq`, `openrouter`, `cerebras`, `mistral`, `nvidia`, `sambanova`, `huggingface`, `cloudflare`, `pollinations`, `kdx`). Without an id the dashboard add screen is shown.
  Known providers get a default base URL. For `kdx` a base URL is prompted.
  The API key is read from the env var (e.g. `CHUTES_API_KEY`), from
  `~/.kd_ai/keys.env`, or prompted.
- `kd_ai setup` — add all known providers whose keys are available.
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
- `kd_ai gui` — launch the kd Free AI desktop app (needs `./install.sh --gui`).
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
  a gauge progress bar when a cap exists, or "free tier • no spending limit"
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
Plus Jakarta Sans / Inter / JetBrains Mono fonts). Build/install with
`./install.sh --gui`, then launch **kd Free AI** from the app menu or `kd_ai gui`.

- **Home**: active OpenCode model hero card, telemetry cards (providers
  healthy, OpenRouter limit gauge, monthly spend), connected providers list,
  OpenCode profile card with copy-config; first-time setup banner when no keys
- **Sidebar**: every provider with live status, model count, OpenRouter usage
- **Providers & Models**: limits mini-cards (usage/models/max context),
  search/filter, model details (incl. max output/price/owner),
  **Set Active in OpenCode**, Copy Model ID, **Check live limits**
  (real rate-limit response headers from a tiny probe request)
- **Search**: one query across every loaded provider's models, grouped
  results, click to open that provider/model
- **Recent** chips on Home + **Update** button in the top bar
- **Add API Key**: provider picker, masked key field with show/hide,
  Test Connection, Save/Remove (stored in `~/.kd_ai/keys.env`, mode 600)
- **Guide**: free signup link + steps + env var per provider, with copy button

UI tests (click-through workflow + responsive sizes, headless):
`cd gui && cargo test` — simulates real clicks: navigation, provider/model
selection, copy, install-to-OpenCode, typing + saving a key, guide links,
at desktop and small window sizes.

## Provider defaults

| id      | base URL                                    | opencode package                                | key env var     |
| ------- | ------------------------------------------- | ----------------------------------------------- | --------------- |
| felo    | `https://openapi.felo.ai`                  | `@opencode/ai/providers/anthropic-compatible` | `FELOTOKEN`     |
| chutes  | `https://llm.chutes.ai/v1`                 | `@opencode/ai/providers/openai-compatible`     | `CHUTES_API_KEY`|
| google  | `https://generativelanguage.googleapis.com/v1beta/openai` | `@opencode/ai/providers/openai-compatible` | `GOOGLE_API_KEY`|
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

Notes on limits: OpenRouter reports real usage/limits (shown in the
dashboard gauge). Other providers do not expose a simple usage endpoint, so
kd_ai shows live availability + model lists/details for them.

Getting free keys: run `kd_ai guide` (or open Add provider in the dashboard)
for signup links and steps per provider. Most listed providers offer a free
tier with no credit card; Pollinations needs no key at all.

## Quick start

1. Install: `./install.sh` (see above), or put keys manually:
   ```sh
   cp keys.env.example ~/.kd_ai/keys.env   # then fill in your keys
   ```
2. Run `kd_ai setup` to bind every known provider whose key is available.
3. Run `kd_ai check` (or `kd_ai doctor`) to verify the providers.
4. Run `kd_ai` (or `kd_ai use`) to pick a provider/model via the menu.
5. Run `kd_ai monitor 30` in the background to auto-switch when a provider fails.

Note: OpenCode reads keys from its server environment — start it with
`set -a; source ~/.kd_ai/keys.env; set +a; opencode` (or export the vars in
your shell profile).
