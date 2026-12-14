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
        if let Ok(Event::Key(key)) = event::read() { match key.code {
            KeyCode::Char('j') | KeyCode::Down => {
                if selected < items.len() - 1 {
                    selected += 1;
                }
            }
            KeyCode::Char('k') | KeyCode::Up => {
                selected = selected.saturating_sub(1);
            }
            KeyCode::Enter => break Some(items.into_iter().nth(selected).unwrap()),
            KeyCode::Esc => break None,
            _ => {}
        } }
    };
    ratatui::restore();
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
    let out = jq(&["-r", r#"(.providers // {}) | keys[]"#]);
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
    let has_keys = ["felo", "chutes", "google", "groq"].iter().any(|id| {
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
fn cmd_doctor() {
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
        for id in ["felo", "chutes", "google", "groq", "kdx"] {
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
    if !ok_all {
        std::process::exit(1);
    }
    println!("doctor: all checks passed");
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
    println!("  kd_ai install     install binary to ~/.local/bin, then setup + check");
    println!("  kd_ai doctor      diagnose deps, keys, config and provider health");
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
        "install" => cmd_install(),
        "doctor" => cmd_doctor(),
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
        "install".to_string(),
        "doctor".to_string(),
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
            "install" => cmd_install(),
            "doctor" => cmd_doctor(),
            _ => {}
        }
    }
}
