use std::env;
use std::io;
use std::path::PathBuf;
use std::process::{Command, Output};
use std::thread;
use std::time::Duration;

// ---------- paths ----------

fn home() -> String {
    env::var("HOME").expect("HOME is not set")
}

fn config_dir() -> PathBuf {
    PathBuf::from(home()).join(".kd_ai")
}

fn keys_path() -> PathBuf {
    config_dir().join("keys.env")
}

fn opencode_config_path() -> PathBuf {
    PathBuf::from(home())
        .join(".config")
        .join("opencode")
        .join("opencode.json(c)")
}

// ---------- key storage (keys.env) ----------

fn load_keys_file() -> Vec<(String, String)> {
    let path = keys_path();
    let mut out = Vec::new();
    if let Ok(content) = std::fs::read_to_string(&path) {
        for line in content.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if let Some(eq) = line.find('=') {
                out.push((line[..eq].trim().to_string(), line[eq + 1..].trim().to_string()));
            }
        }
    }
    out
}

fn load_stored_keys() -> Vec<(String, String)> {
    let keys = load_keys_file();
    for (k, v) in &keys {
        env::set_var(k, v);
    }
    keys
}

fn load_key(env_name: &str) -> Option<String> {
    if let Ok(v) = env::var(env_name) {
        if !v.is_empty() {
            return Some(v);
        }
    }
    load_stored_keys()
        .into_iter()
        .find(|(k, _)| k == env_name)
        .map(|(_, v)| v)
}

fn store_key(env_name: &str, value: &str) -> bool {
    let path = keys_path();
    let mut content = String::new();
    if path.exists() {
        if let Ok(c) = std::fs::read_to_string(&path) {
            content = c;
        }
    }
    for line in content.lines() {
        if line.starts_with(&format!("{}=", env_name)) {
            return false;
        }
    }
    content.push_str(&format!("{}={}\n", env_name, value));
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    std::fs::write(&path, content).unwrap();
    true
}

// ---------- process helpers ----------

fn run(cmd: &mut Command) -> Output {
    cmd.output().expect("failed to spawn process")
}

fn jq(args: &[&str]) -> String {
    ensure_opencode_config();
    let mut cmd = Command::new("jq");
    cmd.args(args);
    cmd.arg(opencode_config_path());
    let out = run(&mut cmd);
    if !out.status.success() {
        panic!("jq failed: {}", String::from_utf8_lossy(&out.stderr));
    }
    String::from_utf8_lossy(&out.stdout).to_string()
}

// ---------- opencode config handling ----------

fn write_opencode_config(content: &str) {
    if let Some(dir) = opencode_config_path().parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let trimmed = content.trim_end().to_string();
    std::fs::write(opencode_config_path(), format!("{}\n", trimmed)).unwrap();
}

fn ensure_opencode_config() {
    if !opencode_config_path().exists() {
        write_opencode_config("{\n  \"$schema\": \"https://opencode.ai/config.json\"\n}\n");
    }
}

// ---------- provider definitions ----------

struct Def {
    base: String,
    pkg: String,
    env: &'static str,
}

fn provider_def(id: &str) -> Option<Def> {
    match id {
        "felo" => Some(Def {
            base: "https://openapi.felo.ai".to_string(),
            pkg: "@opencode/ai/providers/anthropic-compatible".to_string(),
            env: "FELOTOKEN",
        }),
        "chutes" => Some(Def {
            base: "https://llm.chutes.ai/v1".to_string(),
            pkg: "@opencode/ai/providers/openai-compatible".to_string(),
            env: "CHUTES_API_KEY",
        }),
        "google" => Some(Def {
            base: "https://generativelanguage.googleapis.com/v1beta/openai".to_string(),
            pkg: "@opencode/ai/providers/openai-compatible".to_string(),
            env: "GOOGLE_API_KEY",
        }),
        "groq" => Some(Def {
            base: "https://api.groq.com/openai/v1".to_string(),
            pkg: "@opencode/ai/providers/openai-compatible".to_string(),
            env: "GROQ_API_KEY",
        }),
        "openrouter" => Some(Def {
            base: "https://openrouter.ai/api/v1".to_string(),
            pkg: "@opencode/ai/providers/openrouter".to_string(),
            env: "OPENROUTER_API_KEY",
        }),
        "kdx" => Some(Def {
            base: String::new(),
            pkg: "@opencode/ai/providers/openai-compatible".to_string(),
            env: "KDX_API_KEY",
        }),
        _ => None,
    }
}

// ---------- small utilities ----------

fn prompt_read() -> String {
    let mut s = String::new();
    io::stdin().read_line(&mut s).unwrap();
    s.trim().to_string()
}

/// Read a line without echoing it (for API keys).
fn prompt_secret() -> String {
    #[cfg(unix)]
    {
        let _ = Command::new("stty").arg("-echo").status();
        let v = prompt_read();
        let _ = Command::new("stty").arg("echo").status();
        println!();
        v
    }
    #[cfg(not(unix))]
    {
        prompt_read()
    }
}

fn curl_status_method(url: &str, headers: &[(&str, String)], head: bool) -> u16 {
    let mut cmd = Command::new("curl");
    cmd.arg("-s").arg("-m").arg("10").arg("-o").arg("/dev/null").arg("-w").arg("%{http_code}");
    if head {
        cmd.arg("-I");
    }
    for (k, v) in headers {
        cmd.arg("-H").arg(format!("{}: {}", k, v));
    }
    cmd.arg(url);
    let out = run(&mut cmd);
    String::from_utf8_lossy(&out.stdout).trim().parse().unwrap_or(0)
}

fn curl_status(url: &str, headers: &[(&str, String)]) -> u16 {
    let mut cmd = Command::new("curl");
    cmd.arg("-s").arg("-m").arg("10").arg("-o").arg("/dev/null").arg("-w").arg("%{http_code}");
    for (k, v) in headers {
        cmd.arg("-H").arg(format!("{}: {}", k, v));
    }
    cmd.arg(url);
    let out = run(&mut cmd);
    String::from_utf8_lossy(&out.stdout).trim().parse().unwrap_or(0)
}

/// GET a URL with the provider's key and return the response body.
fn curl_get(url: &str, key: &str) -> Option<String> {
    let mut cmd = Command::new("curl");
    cmd.arg("-s").arg("-m").arg("10").arg("-H").arg(format!("Authorization: Bearer {}", key)).arg(url);
    let out = run(&mut cmd);
    let s = String::from_utf8_lossy(&out.stdout).to_string();
    if s.trim().is_empty() {
        None
    } else {
        Some(s)
    }
}

/// Run jq with the given filter, feeding it `input` on stdin.
/// Returns an empty string on any jq error (non-JSON input, broken pipe, ...).
fn jq_stdin(filter: &str, input: &str) -> String {
    use std::io::Write;
    use std::process::{Command, Stdio};
    let mut cmd = Command::new("jq");
    cmd.args(["-r", filter]);
    cmd.stdin(Stdio::piped());
    cmd.stdout(Stdio::piped());
    cmd.stderr(Stdio::null());
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(_) => return String::new(),
    };
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(input.as_bytes());
    }
    match child.wait_with_output() {
        Ok(out) if out.status.success() => String::from_utf8_lossy(&out.stdout).to_string(),
        _ => String::new(),
    }
}

// ---------- provider info from opencode config ----------

fn provider_entries() -> Vec<(String, String, String)> {
    ensure_opencode_config();
    let out = jq(&["-r", r#"(.providers // {}) | to_entries[] | [.key, (.value.settings.baseURL // ""), (.value.env[0] // "")] | @tsv"#]);
    let mut v = Vec::new();
    for line in out.lines() {
        let p: Vec<&str> = line.split('\t').collect();
        if p.len() >= 3 {
            v.push((p[0].to_string(), p[1].to_string(), p[2].to_string()));
        }
    }
    v
}

fn check_provider(id: &str) -> bool {
    for (pid, base, envn) in provider_entries() {
        if pid != id {
            continue;
        }
        let key = match load_key(&envn) {
            Some(k) => k,
            None => return false,
        };
        let url = format!("{}/models", base.trim_end_matches('/'));
        let bearer = [("Authorization", format!("Bearer {}", key))];
        let apikey = [("x-api-key", key.clone())];
        // Fast path: HEAD (avoids downloading large model lists).
        let hs = curl_status_method(&url, &bearer, true);
        if hs / 100 == 2 {
            return true;
        }
        if hs == 401 || hs == 403 {
            let hs2 = curl_status_method(&url, &apikey, true);
            if hs2 / 100 == 2 {
                return true;
            }
        }
        // Fallback: GET (covers providers without HEAD support).
        let s1 = curl_status(&url, &bearer);
        let status = if s1 == 401 || s1 == 403 {
            let s2 = curl_status(&url, &apikey);
            if s2 != 401 && s2 != 403 {
                s2
            } else {
                s1
            }
        } else {
            s1
        };
        return status / 100 == 2;
    }
    false
}

fn collect_statuses() -> Vec<(String, bool)> {
    let entries = provider_entries();
    std::thread::scope(|scope| {
        let handles: Vec<_> = entries
            .iter()
            .map(|(id, _, _)| {
                let id = id.clone();
                scope.spawn(move || {
                    let ok = check_provider(&id);
                    (id, ok)
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|h| h.join().unwrap_or_else(|_| ("?".to_string(), false)))
            .collect()
    })
}

/// First model id advertised by a provider's /models endpoint.
fn first_model_id(id: &str) -> Option<String> {
    for (pid, base, envn) in provider_entries() {
        if pid != id {
            continue;
        }
        let key = load_key(&envn)?;
        let url = format!("{}/models", base.trim_end_matches('/'));
        let body = curl_get(&url, &key)?;
        // Only parse if the response is JSON (some providers return HTML).
        if !body.trim_start().starts_with('{') {
            continue;
        }
        let mid = jq_stdin(r#".data[0].id // empty"#, &body);
        let mid = mid.trim().to_string();
        if !mid.is_empty() {
            return Some(mid);
        }
    }
    None
}

/// All model ids advertised by a provider's /models endpoint (may be empty).
fn fetch_models(id: &str) -> Vec<String> {
    for (pid, base, envn) in provider_entries() {
        if pid != id {
            continue;
        }
        let key = match load_key(&envn) {
            Some(k) => k,
            None => return Vec::new(),
        };
        let url = format!("{}/models", base.trim_end_matches('/'));
        let body = match curl_get(&url, &key) {
            Some(b) => b,
            None => return Vec::new(),
        };
        if !body.trim_start().starts_with('{') {
            return Vec::new();
        }
        let out = jq_stdin(r#".data[]?.id // empty"#, &body);
        return out.lines().map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
    }
    Vec::new()
}

/// First line of `jq -r <filter>` on `body`, split on tabs.
fn jq_tsv_first(filter: &str, body: &str) -> Vec<String> {
    let out = jq_stdin(filter, body);
    match out.lines().next() {
        Some(line) => line.split('\t').map(|s| s.trim().to_string()).collect(),
        None => Vec::new(),
    }
}

/// OpenRouter usage line + progress fraction (None fraction = no hard limit).
fn openrouter_usage() -> Option<(String, Option<f64>)> {
    let key = load_key("OPENROUTER_API_KEY")?;
    let auth_body = curl_get("https://openrouter.ai/api/v1/auth/key", &key)?;
    let a = jq_tsv_first(r#".data | [.usage, (.limit // ""), .is_free_tier] | @tsv"#, &auth_body);
    let credits_body = curl_get("https://openrouter.ai/api/v1/credits", &key).unwrap_or_default();
    let c = jq_tsv_first(r#".data | [.total_usage, .total_credits] | @tsv"#, &credits_body);
    let usage: f64 = c.first().and_then(|s| s.parse().ok()).unwrap_or(0.0);
    let total: f64 = c.get(1).and_then(|s| s.parse().ok()).unwrap_or(0.0);
    let limit: f64 = a.get(1).and_then(|s| s.parse().ok()).unwrap_or(0.0);
    let free = a.get(2).map(|s| s == "true").unwrap_or(false);
    let cap = if limit > 0.0 { limit } else { total };
    if cap > 0.0 {
        let frac = (usage / cap).clamp(0.0, 1.0);
        Some((format!("${:.4} / ${:.2}{}", usage, cap, if free { " (free tier)" } else { "" }), Some(frac)))
    } else if free {
        Some((format!("${:.4} used • free tier • no spending limit", usage), None))
    } else {
        Some((format!("${:.4} used", usage), None))
    }
}

fn progress_bar(frac: f64, width: usize) -> String {
    let f = frac.clamp(0.0, 1.0);
    let filled = (f * width as f64).round() as usize;
    let filled = filled.min(width);
    format!("{}{}", "█".repeat(filled), "░".repeat(width - filled))
}

// ---------- TUI dashboard ----------

#[derive(Clone, PartialEq)]
enum Screen {
    Main,
    Providers,
    Models(String),
    Add,
}

enum UiMsg {
    Data(String, Vec<(String, bool)>, Option<(String, Option<f64>)>),
    Key(crossterm::event::KeyEvent),
}

enum DashAction {
    Quit,
    Add(String),
    Check,
    Doctor,
    Install,
    Monitor,
}

fn current_model_name() -> String {
    ensure_opencode_config();
    let m = jq(&["-r", r#".model // "none""#]);
    let m = m.trim().to_string();
    if m.is_empty() { "none".to_string() } else { m }
}

type DashData = (String, Vec<(String, bool)>, Option<(String, Option<f64>)>);

fn refresh_dashboard_data() -> DashData {
    let cur = current_model_name();
    let statuses = collect_statuses();
    let usage = if load_key("OPENROUTER_API_KEY").is_some() {
        openrouter_usage()
    } else {
        None
    };
    (cur, statuses, usage)
}

/// Run the TUI until an action that needs the plain terminal. Model selection
/// happens inside the TUI; Add/Check/Doctor/Install/Monitor exit the TUI.
fn tui_run(initial: Screen) -> DashAction {
    use crossterm::event::{self, Event, KeyCode, KeyEventKind};
    use ratatui::layout::{Constraint, Direction, Layout};
    use ratatui::style::{Modifier, Style};
    use ratatui::widgets::{Block, Borders, List, ListItem, ListState, Paragraph};

    let main_items: Vec<String> = [
        "Use provider / choose model…",
        "Add provider…",
        "Refresh status (check providers)",
        "Doctor (diagnose)",
        "Install (copy binary to ~/.local/bin)",
        "Monitor (auto-switch when a provider fails)",
        "Quit",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();

    let mut screen = initial;
    let mut sel_main: usize = 0;
    let mut sel_prov: usize = 0;
    let mut sel_model: usize = 0;
    let mut sel_add: usize = 0;
    let mut models_cache: Vec<String> = Vec::new();
    let mut filter = String::new();
    let mut filtering = false;
    let mut cur_model = "…".to_string();
    let mut statuses: Vec<(String, bool)> = Vec::new();
    let mut or_usage: Option<(String, Option<f64>)> = None;
    let mut data_loaded = false;
    let (tx, rx) = std::sync::mpsc::channel::<UiMsg>();
    {
        let tx_data = tx.clone();
        std::thread::spawn(move || {
            let d = refresh_dashboard_data();
            let _ = tx_data.send(UiMsg::Data(d.0, d.1, d.2));
        });
        let tx_input = tx.clone();
        std::thread::spawn(move || loop {
            match event::read() {
                Ok(Event::Key(k)) if k.kind == KeyEventKind::Press => {
                    if tx_input.send(UiMsg::Key(k)).is_err() {
                        break;
                    }
                }
                Ok(_) => continue,
                Err(_) => break,
            }
        });
    }

    let mut terminal = ratatui::init();
    let action = loop {
        terminal
            .draw(|f| {
                let chunks = Layout::default()
                    .direction(Direction::Vertical)
                    .constraints([
                        Constraint::Length(13),
                        Constraint::Min(0),
                        Constraint::Length(1),
                    ])
                    .split(f.area());

                // ----- header -----
                let mut header = String::from("kd_ai — free AI providers for OpenCode\n");
                header.push_str(&format!("current model: {}\n\n", cur_model));
                match &screen {
                    Screen::Models(pid) => {
                        let n = models_cache.len();
                        header.push_str(&format!("provider: {}\n", pid));
                        header.push_str(&format!("models: {} (/)", n));
                        if !filter.is_empty() {
                            header.push_str(&format!("  filter: \"{}\"", filter));
                        }
                        if filtering {
                            header.push_str("  [typing filter — Enter done, Esc clear]");
                        }
                        header.push('\n');
                    }
                    _ => {
                        if !data_loaded {
                            header.push_str("checking providers… (loading status + limits)\n");
                        } else if statuses.is_empty() {
                            header.push_str("providers: none configured (Add provider…)\n");
                        } else {
                            for (id, ok) in &statuses {
                                header.push_str(&format!(
                                    "  {} {}\n",
                                    id,
                                    if *ok { "[OK]     available" } else { "[FAIL]   unavailable" }
                                ));
                            }
                        }
                        if let Some((line, frac)) = &or_usage {
                            header.push_str(&format!("openrouter usage: {}\n", line));
                            if let Some(fr) = frac {
                                header.push_str(&format!(
                                    "  [{}] {:.0}%\n",
                                    progress_bar(*fr, 30),
                                    fr * 100.0
                                ));
                            }
                        }
                    }
                }
                let title = match &screen {
                    Screen::Main => " kd_ai dashboard ",
                    Screen::Providers => " choose provider ",
                    Screen::Models(pid) => pid.as_str(),
                    Screen::Add => " add provider ",
                };
                let block = Block::default().borders(Borders::ALL).title(title.to_string());
                f.render_widget(Paragraph::new(header).block(block), chunks[0]);

                // ----- list -----
                let (items, sel): (Vec<String>, usize) = match &screen {
                    Screen::Main => (main_items.clone(), sel_main),
                    Screen::Providers => {
                        if statuses.is_empty() {
                            (vec!["(none configured — Add provider first)".to_string()], 0)
                        } else {
                            (
                                statuses
                                    .iter()
                                    .map(|(id, ok)| {
                                        format!("{}  [{}]", id, if *ok { "OK" } else { "FAIL" })
                                    })
                                    .collect(),
                                sel_prov,
                            )
                        }
                    }
                    Screen::Models(_) => {
                        let flt = filter.to_lowercase();
                        let v: Vec<String> = models_cache
                            .iter()
                            .filter(|m| flt.is_empty() || m.to_lowercase().contains(&flt))
                            .cloned()
                            .collect();
                        if v.is_empty() {
                            (vec!["(no models)".to_string()], 0)
                        } else {
                            let sel = sel_model.min(v.len() - 1);
                            (v, sel)
                        }
                    }
                    Screen::Add => {
                        let v: Vec<String> = known_provider_ids()
                            .iter()
                            .map(|id| match provider_def(id) {
                                Some(d) => {
                                    let base = if d.base.is_empty() { "prompted".to_string() } else { d.base.clone() };
                                    format!("{} — {} ({})", id, base, d.env)
                                }
                                None => id.clone(),
                            })
                            .collect();
                        (v, sel_add)
                    }
                };
                let mut state = ListState::default();
                if !items.is_empty() {
                    state.select(Some(sel.min(items.len() - 1)));
                }
                let list = List::new(
                    items
                        .iter()
                        .map(|s| ListItem::new(s.clone()))
                        .collect::<Vec<_>>(),
                )
                .block(Block::default().borders(Borders::ALL))
                .highlight_symbol("› ")
                .highlight_style(Style::default().add_modifier(Modifier::BOLD));
                f.render_stateful_widget(list, chunks[1], &mut state);

                // ----- footer -----
                let footer = match &screen {
                    Screen::Models(_) if filtering => {
                        "type to filter • Enter done • Esc clear filter".to_string()
                    }
                    _ => "↑/k up • ↓/j down • PgUp/PgDn • Enter select • Esc back • q quit"
                        .to_string(),
                };
                f.render_widget(Paragraph::new(footer), chunks[2]);
            })
            .expect("draw failed");

        let key = match rx.recv_timeout(Duration::from_millis(200)) {
            Ok(UiMsg::Data(m, st, ou)) => {
                cur_model = m;
                statuses = st;
                or_usage = ou;
                data_loaded = true;
                continue;
            }
            Ok(UiMsg::Key(k)) => k,
            Err(_) => continue,
        };

        // ----- filter typing (models screen) -----
        if filtering {
            match key.code {
                KeyCode::Char(c) => {
                    filter.push(c);
                    sel_model = 0;
                }
                KeyCode::Backspace => {
                    filter.pop();
                    sel_model = 0;
                }
                KeyCode::Enter => filtering = false,
                KeyCode::Esc => {
                    filter.clear();
                    filtering = false;
                    sel_model = 0;
                }
                _ => {}
            }
            continue;
        }

        match &screen {
            Screen::Main => match key.code {
                KeyCode::Char('q') | KeyCode::Esc => break DashAction::Quit,
                KeyCode::Char('j') | KeyCode::Down => {
                    if sel_main + 1 < main_items.len() {
                        sel_main += 1;
                    }
                }
                KeyCode::Char('k') | KeyCode::Up => sel_main = sel_main.saturating_sub(1),
                KeyCode::PageDown => {
                    sel_main = (sel_main + 5).min(main_items.len() - 1);
                }
                KeyCode::PageUp => sel_main = sel_main.saturating_sub(5),
                KeyCode::Enter => match sel_main {
                    0 => screen = Screen::Providers,
                    1 => screen = Screen::Add,
                    2 => break DashAction::Check,
                    3 => break DashAction::Doctor,
                    4 => break DashAction::Install,
                    5 => break DashAction::Monitor,
                    _ => break DashAction::Quit,
                },
                _ => {}
            },
            Screen::Providers => match key.code {
                KeyCode::Esc => screen = Screen::Main,
                KeyCode::Char('j') | KeyCode::Down => {
                    if sel_prov + 1 < statuses.len() {
                        sel_prov += 1;
                    }
                }
                KeyCode::Char('k') | KeyCode::Up => sel_prov = sel_prov.saturating_sub(1),
                KeyCode::PageDown => {
                    if !statuses.is_empty() {
                        sel_prov = (sel_prov + 10).min(statuses.len() - 1);
                    }
                }
                KeyCode::PageUp => sel_prov = sel_prov.saturating_sub(10),
                KeyCode::Enter => {
                    if let Some((id, _)) = statuses.get(sel_prov).cloned() {
                        models_cache = fetch_models(&id);
                        filter.clear();
                        sel_model = 0;
                        screen = Screen::Models(id);
                    }
                }
                _ => {}
            },
            Screen::Models(pid) => {
                let flt = filter.to_lowercase();
                let filtered: Vec<String> = models_cache
                    .iter()
                    .filter(|m| flt.is_empty() || m.to_lowercase().contains(&flt))
                    .cloned()
                    .collect();
                match key.code {
                    KeyCode::Esc => screen = Screen::Providers,
                    KeyCode::Char('/') => filtering = true,
                    KeyCode::Char('j') | KeyCode::Down => {
                        if sel_model + 1 < filtered.len() {
                            sel_model += 1;
                        }
                    }
                    KeyCode::Char('k') | KeyCode::Up => {
                        sel_model = sel_model.saturating_sub(1);
                    }
                    KeyCode::PageDown => {
                        if !filtered.is_empty() {
                            sel_model = (sel_model + 15).min(filtered.len() - 1);
                        }
                    }
                    KeyCode::PageUp => sel_model = sel_model.saturating_sub(15),
                    KeyCode::Home => sel_model = 0,
                    KeyCode::End => {
                        if !filtered.is_empty() {
                            sel_model = filtered.len() - 1;
                        }
                    }
                    KeyCode::Enter => {
                        if let Some(mid) = filtered.get(sel_model).cloned() {
                            cur_model = set_model(pid, &mid);
                            screen = Screen::Main;
                        }
                    }
                    _ => {}
                }
            }
            Screen::Add => {
                let ids = known_provider_ids();
                match key.code {
                    KeyCode::Esc => screen = Screen::Main,
                    KeyCode::Char('j') | KeyCode::Down => {
                        if sel_add + 1 < ids.len() {
                            sel_add += 1;
                        }
                    }
                    KeyCode::Char('k') | KeyCode::Up => sel_add = sel_add.saturating_sub(1),
                    KeyCode::Enter => {
                        if let Some(id) = ids.get(sel_add).cloned() {
                            break DashAction::Add(id);
                        }
                    }
                    _ => {}
                }
            }
        }
    };
    ratatui::restore();
    action
}

/// Dashboard entry point: re-enter the TUI after each terminal action.
fn cmd_dashboard(initial: Screen) {
    let mut screen = initial;
    loop {
        match tui_run(screen) {
            DashAction::Quit => break,
            DashAction::Add(id) => cmd_add(&id),
            DashAction::Check => cmd_check(),
            DashAction::Doctor => {
                let _ = cmd_doctor();
            }
            DashAction::Install => cmd_install(),
            DashAction::Monitor => cmd_monitor(30),
        }
        screen = Screen::Main;
    }
}

fn known_provider_ids() -> Vec<String> {
    ["felo", "chutes", "google", "groq", "openrouter", "kdx"]
        .iter()
        .map(|s| s.to_string())
        .collect()
}

// ---------- commands ----------

fn cmd_add(id: &str) {
    let def = match provider_def(id) {
        Some(d) => d,
        None => {
            eprintln!("unknown provider: {}", id);
            eprintln!("known providers: felo chutes google groq openrouter kdx");
            std::process::exit(1);
        }
    };
    let base = if def.base.is_empty() {
        let b = prompt_read();
        if b.is_empty() {
            eprintln!("base URL is required for provider '{}'", id);
            std::process::exit(1);
        }
        b
    } else {
        def.base.clone()
    };
    if load_key(def.env).is_none() {
        print!("{}: ", def.env);
        let key = prompt_secret();
        store_key(def.env, &key);
    }
    ensure_opencode_config();
    let mut args: Vec<&str> = vec![
        "--arg", "id", id,
        "--arg", "envv", def.env,
        "--arg", "pkg", &def.pkg,
        "--arg", "base", &base,
    ];
    args.push(r#".providers[$id] = {name: $id, env: [$envv], package: $pkg, settings: {baseURL: $base}, models: {default: {}}}"#);
    let out = jq(&args);
    write_opencode_config(&out);
    cmd_use(id);
    println!("added provider '{}'", id);
}

/// Add every known provider whose API key is already available.
fn cmd_setup() {
    let ids = ["felo", "chutes", "google", "groq", "openrouter", "kdx"];
    for id in ids {
        if let Some(def) = provider_def(id) {
            if !def.base.is_empty() && load_key(def.env).is_some() {
                cmd_add(id);
            }
        }
    }
}

fn cmd_check() {
    let entries = provider_entries();
    if entries.is_empty() {
        println!("no providers configured");
        return;
    }
    let mut all_ok = true;
    for (id, _, _) in entries {
        let ok = check_provider(&id);
        if !ok {
            all_ok = false;
        }
        println!("{}: {}", id, if ok { "OK" } else { "FAIL" });
    }
    if all_ok {
        println!("all providers OK");
    }
}

fn cmd_list() {
    let out = jq(&["-r", r#"(.providers // {}) | keys[]"#]);
    print!("{}", out);
}

/// Set active model in the OpenCode config. Returns the model ref.
fn set_model(id: &str, mid: &str) -> String {
    ensure_opencode_config();
    let m = format!("{}/{}", id, mid);
    let args: Vec<&str> = vec!["--arg", "m", &m, r#".model = $m"#];
    let out = jq(&args);
    write_opencode_config(&out);
    m
}

fn cmd_use(id: &str) {
    ensure_opencode_config();
    let exists = jq(&["-r", "--arg", "id", id, r#".providers[$id] != null"#]);
    if !exists.trim().eq("true") {
        eprintln!("unknown provider: {}", id);
        std::process::exit(1);
    }
    let mid = first_model_id(id).unwrap_or_else(|| "default".to_string());
    println!("active model set to {}", set_model(id, &mid));
}

fn cmd_use_model(id: &str, mid: &str) {
    ensure_opencode_config();
    let exists = jq(&["-r", "--arg", "id", id, r#".providers[$id] != null"#]);
    if !exists.trim().eq("true") {
        eprintln!("unknown provider: {}", id);
        std::process::exit(1);
    }
    println!("active model set to {}", set_model(id, mid));
}

fn cmd_models(id: Option<&str>) {
    match id {
        Some(pid) => {
            for m in fetch_models(pid) {
                println!("{}/{}", pid, m);
            }
        }
        None => {
            for (pid, _, _) in provider_entries() {
                let ms = fetch_models(&pid);
                println!("{}: {} models", pid, ms.len());
                for m in ms.iter().take(5) {
                    println!("    {}/{}", pid, m);
                }
            }
        }
    }
}

fn cmd_keys() {
    for (k, _) in load_keys_file() {
        println!("{}", k);
    }
}

fn cmd_monitor(interval: u64) {
    loop {
        let statuses = collect_statuses();
        let model_out = jq(&["-r", r#".model // """#]);
        let model = model_out.trim().to_string();
        let cur = model.split('/').next().unwrap_or("").to_string();
        let cur_ok = statuses
            .iter()
            .find(|(id, _)| *id == cur)
            .map(|(_, ok)| *ok)
            .unwrap_or(false);
        if !cur_ok {
            if let Some((id, true)) = statuses.iter().find(|(_, ok)| *ok) {
                cmd_use(id);
                println!("switched active model to {}", id);
            }
        }
        thread::sleep(Duration::from_secs(interval));
    }
}

fn which(cmd: &str) -> bool {
    if let Ok(path) = env::var("PATH") {
        for dir in path.split(':') {
            if PathBuf::from(dir).join(cmd).exists() {
                return true;
            }
        }
    }
    false
}

fn install_dir() -> PathBuf {
    match env::var("KD_AI_INSTALL_DIR") {
        Ok(d) if !d.is_empty() => PathBuf::from(d),
        _ => PathBuf::from(home()).join(".local").join("bin"),
    }
}

/// Install (copy) the running binary into ~/.local/bin, tighten key-file
/// permissions, then bind + check providers whose keys are available.
fn cmd_install() {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(config_dir(), std::fs::Permissions::from_mode(0o700));
        if keys_path().exists() {
            let _ = std::fs::set_permissions(keys_path(), std::fs::Permissions::from_mode(0o600));
        }
    }
    let src = env::current_exe().expect("current exe");
    let dest = install_dir().join("kd_ai");
    if let Err(e) = std::fs::create_dir_all(install_dir()) {
        eprintln!("cannot create {}: {}", install_dir().display(), e);
        std::process::exit(1);
    }
    let same = match (std::fs::canonicalize(&src), std::fs::canonicalize(&dest)) {
        (Ok(a), Ok(b)) => a == b,
        _ => src == dest,
    };
    if same {
        println!("already installed at {}", dest.display());
    } else {
        match std::fs::copy(&src, &dest) {
            Ok(_) => println!("installed {}", dest.display()),
            Err(e) => {
                eprintln!("copy failed: {}", e);
                std::process::exit(1);
            }
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&dest, std::fs::Permissions::from_mode(0o755));
        }
    }
    for dep in ["jq", "curl", "opencode"] {
        println!("  {}: {}", dep, if which(dep) { "found" } else { "NOT FOUND" });
    }
    let has_keys = ["felo", "chutes", "google", "groq", "openrouter"].iter().any(|id| {
        provider_def(id).map(|d| load_key(d.env).is_some()).unwrap_or(false)
    });
    if has_keys {
        cmd_setup();
        cmd_check();
    } else {
        println!("no known provider keys found in {} yet", keys_path().display());
        println!("add keys there (see keys.env.example), then run: kd_ai setup");
    }
    println!("note: OpenCode reads keys from its server environment, e.g.:");
    println!("  set -a; source ~/.kd_ai/keys.env; set +a; opencode");
}

/// Diagnose dependencies, key storage, config validity and provider health.
fn cmd_doctor() -> bool {
    ensure_opencode_config();
    let mut ok_all = true;
    let mut check = |label: &str, ok: bool, hint: &str| {
        println!("[{}] {} {}", if ok { "PASS" } else { "FAIL" }, label, hint);
        if !ok {
            ok_all = false;
        }
    };
    check("jq", which("jq"), if which("jq") { "" } else { "(install: sudo pacman -S jq)" });
    check("curl", which("curl"), "");
    check("opencode", which("opencode"), if which("opencode") { "" } else { "(not in PATH)" });
    let keys_exist = keys_path().exists();
    check("keys file", keys_exist, &format!("({})", keys_path().display()));
    if keys_exist {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(keys_path()).map(|m| m.permissions().mode() & 0o777).unwrap_or(0);
            check("keys file permissions 600", mode == 0o600, &format!("(mode {:o})", mode));
        }
        let names: Vec<String> = load_keys_file().into_iter().map(|(k, _)| k).collect();
        for id in ["felo", "chutes", "google", "groq", "openrouter", "kdx"] {
            if let Some(def) = provider_def(id) {
                let has = names.iter().any(|n| n == def.env) || env::var(def.env).is_ok();
                println!("[{}] key {} ({})", if has { "PASS" } else { "WARN" }, def.env, id);
            }
        }
    }
    let cfg_ok = {
        let mut c = Command::new("jq");
        c.arg("empty").arg(opencode_config_path());
        c.output().map(|o| o.status.success()).unwrap_or(false)
    };
    check("opencode config valid JSON", cfg_ok, &format!("({})", opencode_config_path().display()));
    let entries = provider_entries();
    println!("configured providers: {}", if entries.is_empty() { "none (run kd_ai setup)".into() } else { entries.iter().map(|(id, _, _)| id.clone()).collect::<Vec<_>>().join(", ") });
    if !entries.is_empty() {
        cmd_check();
    }
    if ok_all {
        println!("doctor: all checks passed");
    }
    ok_all
}

fn help() {
    println!("kd_ai - manage free AI provider keys and OpenCode bindings");
    println!("commands:");
    println!("  kd_ai             open the dashboard (status, limits, menus)");
    println!("  kd_ai add [id]   add provider (ids: felo chutes google groq openrouter kdx)");
    println!("  kd_ai setup      add all known providers whose keys are available");
    println!("  kd_ai check      test each configured provider");
    println!("  kd_ai list       list configured providers");
    println!("  kd_ai models [id] list models (all providers, or one provider)");
    println!("  kd_ai use [id] [model]  pick provider + model in the dashboard, or set directly");
    println!("  kd_ai keys       list stored API key env var names");
    println!("  kd_ai monitor [s] loop: check providers and switch when current fails (default 30s)");
    println!("  kd_ai install    install binary to ~/.local/bin, then setup + check");
    println!("  kd_ai doctor     diagnose deps, keys, config and provider health");
}

fn main() {
    // Load stored keys into the process environment.
    load_stored_keys();

    let args: Vec<String> = env::args().collect();
    if args.len() < 2 {
        cmd_dashboard(Screen::Main);
        return;
    }
    match args[1].as_str() {
        "add" => {
            if args.len() < 3 {
                cmd_dashboard(Screen::Add);
                return;
            }
            cmd_add(&args[2]);
        }
        "check" => cmd_check(),
        "list" => cmd_list(),
        "models" => cmd_models(args.get(2).map(|s| s.as_str())),
        "use" => {
            if args.len() < 3 {
                cmd_dashboard(Screen::Providers);
                return;
            }
            match args.get(3) {
                Some(model) => cmd_use_model(&args[2], model),
                None => cmd_use(&args[2]),
            }
        }
        "keys" => cmd_keys(),
        "setup" => cmd_setup(),
        "install" => cmd_install(),
        "doctor" => {
            if !cmd_doctor() {
                std::process::exit(1);
            }
        }
        "monitor" => {
            let interval: u64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(30);
            cmd_monitor(interval);
        }
        _ => help(),
    }
}
