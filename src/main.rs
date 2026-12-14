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
    cmd.arg(&opencode_config_path());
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
    std::fs::write(&opencode_config_path(), format!("{}\n", trimmed)).unwrap();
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
fn jq_stdin(filter: &str, input: &str) -> String {
    use std::io::Write;
    use std::process::{Command, Stdio};
    let mut cmd = Command::new("jq");
    cmd.args(["-r", filter]);
    cmd.stdin(Stdio::piped());
    cmd.stdout(Stdio::piped());
    let mut child = cmd.spawn().expect("spawn jq");
    if let Some(mut stdin) = child.stdin.take() {
        stdin.write_all(input.as_bytes()).unwrap();
    }
    let out = child.wait_with_output().expect("wait jq");
    if !out.status.success() {
        panic!("jq failed: {}", String::from_utf8_lossy(&out.stderr));
    }
    String::from_utf8_lossy(&out.stdout).to_string()
}

// ---------- provider info from opencode config ----------

fn provider_entries() -> Vec<(String, String, String)> {
    ensure_opencode_config();
    let out = jq(&["-r", r#".providers | to_entries[] | [.key, .value.settings.baseURL, .value.env[0]] | @tsv"#]);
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
        let s1 = curl_status(&url, &[("Authorization", format!("Bearer {}", key))]);
        let status = if s1 == 401 || s1 == 403 {
            let s2 = curl_status(&url, &[("x-api-key", key.clone())]);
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
    provider_entries()
        .into_iter()
        .map(|(id, _, _)| {
            let ok = check_provider(&id);
            (id, ok)
        })
        .collect()
}

/// First model id advertised by a provider's /models endpoint.
fn first_model_id(id: &str) -> Option<String> {
    for (pid, base, envn) in provider_entries() {
        if pid != id {
            continue;
        }
        let key = match load_key(&envn) {
            Some(k) => k,
            None => return None,
        };
        let url = format!("{}/models", base.trim_end_matches('/'));
        let body = match curl_get(&url, &key) {
            Some(b) => b,
            None => return None,
        };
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

/// Arrow-key selectable list UI. Returns the selected item, or None on Esc.
fn tui_select(items: Vec<String>) -> Option<String> {
    use crossterm::event::{self, Event, KeyCode};
    use ratatui::widgets::Paragraph;

    if items.is_empty() {
        return None;
    }
    let mut terminal = ratatui::init();
    let mut selected: usize = 0;
    let result = loop {
        terminal
            .draw(|f| {
                let text = items
                    .iter()
                    .enumerate()
                    .map(|(i, item)| if i == selected { format!("› {}", item) } else { format!("  {}", item) })
                    .collect::<Vec<_>>()
                    .join("\n");
                let p = Paragraph::new(text);
                f.render_widget(p, f.area());
            })
            .expect("draw failed");
        match event::read() {
            Ok(Event::Key(key)) => match key.code {
                KeyCode::Char('j') | KeyCode::Down => {
                    if selected < items.len() - 1 {
                        selected += 1;
                    }
                }
                KeyCode::Char('k') | KeyCode::Up => {
                    if selected > 0 {
                        selected -= 1;
                    }
                }
                KeyCode::Enter => break Some(items.into_iter().nth(selected).unwrap()),
                KeyCode::Esc => break None,
                _ => {}
            },
            _ => {}
        }
    };
    let _ = ratatui::restore();
    result
}

fn known_provider_ids() -> Vec<String> {
    ["felo", "chutes", "google", "groq", "kdx"]
        .iter()
        .map(|s| s.to_string())
        .collect()
}

fn configured_provider_ids() -> Vec<String> {
    provider_entries()
        .into_iter()
        .map(|(id, _, _)| id)
        .collect()
}

// ---------- commands ----------

fn cmd_add(id: &str) {
    let def = match provider_def(id) {
        Some(d) => d,
        None => {
            eprintln!("unknown provider: {}", id);
            eprintln!("known providers: felo chutes google groq kdx");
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
        let key = prompt_read();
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
    let ids = ["felo", "chutes", "google", "groq", "kdx"];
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
    let out = jq(&["-r", r#".providers | keys[]"#]);
    print!("{}", out);
}

fn cmd_use(id: &str) {
    ensure_opencode_config();
    let exists = jq(&["-r", "--arg", "id", id, r#".providers[$id] != null"#]);
    if !exists.trim().eq("true") {
        eprintln!("unknown provider: {}", id);
        std::process::exit(1);
    }
    let mid = first_model_id(id).unwrap_or_else(|| "default".to_string());
    let m = format!("{}/{}", id, mid);
    let mut args: Vec<&str> = vec!["--arg", "m", &m];
    args.push(r#".model = $m"#);
    let out = jq(&args);
    write_opencode_config(&out);
    println!("active model set to {}", m);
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

fn help() {
    println!("kd_ai - manage free AI provider keys and OpenCode bindings");
    println!("commands:");
    println!("  kd_ai            open a menu (add, check, list, use, keys, monitor, setup)");
    println!("  kd_ai add [id]  add provider (ids: felo chutes google groq kdx; arrow-key menu if omitted)");
    println!("  kd_ai setup     add all known providers whose keys are available");
    println!("  kd_ai check     test each configured provider");
    println!("  kd_ai list      list configured providers");
    println!("  kd_ai use [id] set active model to <id>/<first model id> (arrow-key menu if omitted)");
    println!("  kd_ai keys      list stored API key env var names");
    println!("  kd_ai monitor [s]  loop: check providers and switch when current fails (default 30s)");
}

fn main() {
    // Load stored keys into the process environment.
    load_stored_keys();

    let args: Vec<String> = env::args().collect();
    if args.len() < 2 {
        cmd_menu();
        return;
    }
    match args[1].as_str() {
        "add" => {
            if args.len() < 3 {
                if let Some(id) = tui_select(known_provider_ids()) {
                    cmd_add(&id);
                }
                return;
            }
            cmd_add(&args[2]);
        }
        "check" => cmd_check(),
        "list" => cmd_list(),
        "use" => {
            if args.len() < 3 {
                if let Some(id) = tui_select(configured_provider_ids()) {
                    cmd_use(&id);
                }
                return;
            }
            cmd_use(&args[2]);
        }
        "keys" => cmd_keys(),
        "setup" => cmd_setup(),
        "monitor" => {
            let interval: u64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(30);
            cmd_monitor(interval);
        }
        _ => help(),
    }
}

/// Main menu (shown when kd_ai is run with no arguments).
fn cmd_menu() {
    let items = vec![
        "add".to_string(),
        "check".to_string(),
        "list".to_string(),
        "use".to_string(),
        "keys".to_string(),
        "monitor".to_string(),
        "setup".to_string(),
    ];
    if let Some(choice) = tui_select(items) {
        match choice.as_str() {
            "add" => {
                if let Some(id) = tui_select(known_provider_ids()) {
                    cmd_add(&id);
                }
            }
            "check" => cmd_check(),
            "list" => cmd_list(),
            "use" => {
                if let Some(id) = tui_select(configured_provider_ids()) {
                    cmd_use(&id);
                }
            }
            "keys" => cmd_keys(),
            "monitor" => cmd_monitor(30),
            "setup" => cmd_setup(),
            _ => {}
        }
    }
}
