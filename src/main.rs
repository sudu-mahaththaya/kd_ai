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
    let dir = PathBuf::from(home()).join(".config").join("opencode");
    for name in ["opencode.jsonc", "opencode.json", "opencode.json(c)"] {
        let p = dir.join(name);
        if p.exists() {
            return p;
        }
    }
    dir.join("opencode.jsonc")
}

/// Primary config file plus any other existing config filenames (mirrored
/// with identical content so every OpenCode version finds the providers).
fn opencode_config_paths() -> Vec<PathBuf> {
    let dir = PathBuf::from(home()).join(".config").join("opencode");
    let mut v = vec![opencode_config_path()];
    for name in ["opencode.jsonc", "opencode.json", "opencode.json(c)"] {
        let p = dir.join(name);
        if p.exists() && !v.contains(&p) {
            v.push(p);
        }
    }
    v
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
    let trimmed = content.trim_end().to_string();
    let text = format!("{}\n", trimmed);
    for path in opencode_config_paths() {
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        std::fs::write(&path, &text).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
        }
    }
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
        "cerebras" => Some(Def {
            base: "https://api.cerebras.ai/v1".to_string(),
            pkg: "@opencode/ai/providers/openai-compatible".to_string(),
            env: "CEREBRAS_API_KEY",
        }),
        "mistral" => Some(Def {
            base: "https://api.mistral.ai/v1".to_string(),
            pkg: "@opencode/ai/providers/openai-compatible".to_string(),
            env: "MISTRAL_API_KEY",
        }),
        "nvidia" => Some(Def {
            base: "https://integrate.api.nvidia.com/v1".to_string(),
            pkg: "@opencode/ai/providers/openai-compatible".to_string(),
            env: "NVIDIA_API_KEY",
        }),
        "sambanova" => Some(Def {
            base: "https://api.sambanova.ai/v1".to_string(),
            pkg: "@opencode/ai/providers/openai-compatible".to_string(),
            env: "SAMBANOVA_API_KEY",
        }),
        "huggingface" => Some(Def {
            base: "https://router.huggingface.co/v1".to_string(),
            pkg: "@opencode/ai/providers/openai-compatible".to_string(),
            env: "HF_TOKEN",
        }),
        "cloudflare" => Some(Def {
            base: "https://api.cloudflare.com/client/v4/accounts/${CF_ACCOUNT_ID}/ai/v1".to_string(),
            pkg: "@opencode/ai/providers/openai-compatible".to_string(),
            env: "CF_API_TOKEN",
        }),
        "pollinations" => Some(Def {
            base: "https://text.pollinations.ai/openai".to_string(),
            pkg: "@opencode/ai/providers/openai-compatible".to_string(),
            env: "",
        }),
        "kdx" => Some(Def {
            base: String::new(),
            pkg: "@opencode/ai/providers/openai-compatible".to_string(),
            env: "KDX_API_KEY",
        }),
        _ => None,
    }
}

// ---------- provider signup guides ----------

struct Guide {
    signup: &'static str,
    steps: &'static str,
}

fn provider_guide(id: &str) -> Option<Guide> {
    let g = match id {
        "felo" => Guide { signup: "https://openapi.felo.ai", steps: "Sign in, open API settings, create a key. Put it in FELOTOKEN." },
        "chutes" => Guide { signup: "https://chutes.ai/account/access/", steps: "Sign up, open Access, create an API key (CHUTES_API_KEY)." },
        "google" => Guide { signup: "https://aistudio.google.com/app/apikey", steps: "AI Studio: Create API key (GOOGLE_API_KEY). Free tier, no card." },
        "groq" => Guide { signup: "https://console.groq.com/keys", steps: "Groq Console: API Keys, create key (GROQ_API_KEY). Free tier, no card." },
        "openrouter" => Guide { signup: "https://openrouter.ai/settings/keys", steps: "Sign up (:free models need no card), create key (OPENROUTER_API_KEY)." },
        "cerebras" => Guide { signup: "https://cloud.cerebras.ai", steps: "Sign up, API Keys, create key (CEREBRAS_API_KEY). Fast free inference." },
        "mistral" => Guide { signup: "https://console.mistral.ai/api-keys", steps: "Create workspace, free/Experiment tier, create key (MISTRAL_API_KEY)." },
        "nvidia" => Guide { signup: "https://build.nvidia.com/settings/api-keys", steps: "NGC account (free), Generate API Key (NVIDIA_API_KEY)." },
        "sambanova" => Guide { signup: "https://cloud.sambanova.ai/apis", steps: "Sign up, API keys section, create key (SAMBANOVA_API_KEY)." },
        "huggingface" => Guide { signup: "https://huggingface.co/settings/tokens", steps: "Create a token with Inference permission (HF_TOKEN)." },
        "cloudflare" => Guide { signup: "https://dash.cloudflare.com/profile/api-tokens", steps: "Create token with Workers AI permission (CF_API_TOKEN); also set CF_ACCOUNT_ID from any account URL in the dashboard." },
        "pollinations" => Guide { signup: "(none)", steps: "Free anonymous API — no sign-up, no key needed." },
        "kdx" => Guide { signup: "(your own kdx service)", steps: "Set KDX_API_KEY and provide the base URL when adding." },
        _ => return None,
    };
    Some(g)
}

fn cmd_guide(id: Option<&str>) {
    let ids: Vec<String> = match id {
        Some(i) => vec![i.to_string()],
        None => known_provider_ids(),
    };
    for pid in &ids {
        match (provider_def(pid), provider_guide(pid)) {
            (Some(d), Some(g)) => {
                println!("== {} ==", pid);
                println!("  base:   {}", if d.base.is_empty() { "(prompted)" } else { &d.base });
                println!("  env:    {}", if d.env.is_empty() { "(no key needed)" } else { d.env });
                println!("  signup: {}", g.signup);
                println!("  steps:  {}", g.steps);
            }
            _ => eprintln!("unknown provider: {}", pid),
        }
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
    cmd.arg("-s").arg("-m").arg("10");
    if !key.is_empty() {
        cmd.arg("-H").arg(format!("Authorization: Bearer {}", key));
    }
    cmd.arg(url);
    let out = run(&mut cmd);
    let s = String::from_utf8_lossy(&out.stdout).to_string();
    if s.trim().is_empty() {
        None
    } else {
        Some(s)
    }
}

/// POST JSON and return full response (headers + body, curl -i).
fn curl_post_headers(url: &str, key: &str, body: &str) -> Option<String> {
    let mut cmd = Command::new("curl");
    cmd.arg("-s").arg("-i").arg("-m").arg("20").arg("-X").arg("POST");
    if !key.is_empty() {
        cmd.arg("-H").arg(format!("Authorization: Bearer {}", key));
    }
    cmd.arg("-H").arg("Content-Type: application/json").arg("-d").arg(body).arg(url);
    let out = run(&mut cmd);
    let text = String::from_utf8_lossy(&out.stdout).to_string();
    if text.trim().is_empty() {
        None
    } else {
        Some(text)
    }
}

fn json_escape(x: &str) -> String {
    x.replace('\\', "\\\\").replace('"', "\\\"")
}

/// First chat-suitable model of a provider (skips audio/embedding/tts).
fn first_chat_model(id: &str) -> Option<String> {
    let bad = ["whisper", "tts", "embed", "audio", "image", "guard"];
    fetch_models(id)
        .into_iter()
        .find(|m| !bad.iter().any(|b| m.to_lowercase().contains(b)))
}

/// Probe live rate-limit headers with one tiny completion request.
fn cmd_limits(id: Option<&str>) {
    let entries = provider_entries();
    let targets: Vec<(String, String, String)> = match id {
        Some(pid) => entries
            .into_iter()
            .filter(|(p, _, _)| p == pid)
            .collect(),
        None => entries,
    };
    if targets.is_empty() {
        println!("no providers configured (run kd_ai setup)");
        return;
    }
    for (pid, base, envn) in &targets {
        let Some(model) = first_chat_model(pid) else {
            println!("{}: no chat model available", pid);
            continue;
        };
        let key = if envn.is_empty() {
            String::new()
        } else {
            match load_key(envn) {
                Some(k) => k,
                None => {
                    println!("{}: no key", pid);
                    continue;
                }
            }
        };
        bump_usage(pid);
        let url = sub_env(&format!("{}/chat/completions", base.trim_end_matches('/')));
        let body = format!(
            "{{\"model\":\"{}\",\"messages\":[{{\"role\":\"user\",\"content\":\"hi\"}}],\"max_tokens\":1,\"stream\":false}}",
            json_escape(&model)
        );
        println!("== {} ({}) ==", pid, model);
        match curl_post_headers(&url, &key, &body) {
            Some(text) => {
                let head = text.split("\r\n\r\n").next().unwrap_or("");
                let mut printed = false;
                for line in head.lines() {
                    let Some((k, v)) = line.split_once(':') else { continue };
                    let lk = k.trim().to_lowercase();
                    if lk.contains("ratelimit") || lk.contains("rate-limit") || lk == "retry-after" {
                        println!("  {}: {}", k.trim(), v.trim());
                        printed = true;
                    }
                }
                if !printed {
                    let status = head.lines().next().unwrap_or("");
                    println!("  (no rate-limit headers; {})", status);
                }
            }
            None => println!("  (request failed)"),
        }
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

fn now_epoch() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn today_str(epoch: i64) -> String {
    let z = epoch.div_euclid(86_400) + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{:04}-{:02}-{:02}", y, m, d)
}

fn usage_local_path() -> PathBuf {
    config_dir().join("usage_local.json")
}

/// Count one provider API call in the shared local-usage file (GUI reads it too).
fn bump_usage(provider: &str) {
    let path = usage_local_path();
    let input = std::fs::read_to_string(&path).unwrap_or_else(|_| "{}".to_string());
    let today = today_str(now_epoch());
    let now = now_epoch();
    let filter = ".days = (.days // {}) | .recent = (.recent // {}) | .days[$d][$p] = ((.days[$d][$p] // 0) + 1) | .recent[$p] = (((.recent[$p] // []) + [$t]) | map(select(. > ($t - 120))))";
    let out = jq_stdin_args(filter, &input, &[("d", &today), ("p", provider)], &[("t", now)]);
    if out.trim().is_empty() {
        return;
    }
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(&path, out);
}

fn recents_path() -> PathBuf {
    config_dir().join("recents.json")
}

fn push_recent(model_ref: &str) {
    let mut recents: Vec<String> = Vec::new();
    if let Ok(content) = std::fs::read_to_string(recents_path()) {
        let out = jq_stdin(".[]? // empty", &content);
        recents = out.lines().map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
    }
    recents.retain(|r| r != model_ref);
    recents.insert(0, model_ref.to_string());
    recents.truncate(8);
    let esc = |x: &str| x.replace('\\', "\\\\").replace('"', "\\\"");
    let txt = format!("[{}]\n", recents.iter().map(|r| format!("\"{}\"", esc(r))).collect::<Vec<_>>().join(", "));
    if let Some(dir) = recents_path().parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(recents_path(), txt);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(recents_path(), std::fs::Permissions::from_mode(0o600));
    }
}

fn cmd_recent() {
    if let Ok(content) = std::fs::read_to_string(recents_path()) {
        let out = jq_stdin(".[]? // empty", &content);
        print!("{}", out);
        if !out.is_empty() && !out.ends_with('\n') {
            println!();
        }
    }
}

/// Run jq with --arg/--argjson pairs, feeding `input` on stdin.
fn jq_stdin_args(filter: &str, input: &str, str_args: &[(&str, &str)], num_args: &[(&str, i64)]) -> String {
    use std::io::Write;
    use std::process::{Command, Stdio};
    let mut cmd = Command::new("jq");
    for (k, v) in str_args {
        cmd.arg("--arg").arg(*k).arg(*v);
    }
    for (k, v) in num_args {
        cmd.arg("--argjson").arg(*k).arg(v.to_string());
    }
    cmd.arg("-c").arg(filter);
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
        let key = if envn.is_empty() {
            String::new()
        } else {
            match load_key(&envn) {
                Some(k) => k,
                None => return false,
            }
        };
        bump_usage(&pid);
        let url = sub_env(&format!("{}/models", base.trim_end_matches('/')));
        let bearer: Vec<(&str, String)> = if key.is_empty() {
            Vec::new()
        } else {
            vec![("Authorization", format!("Bearer {}", key))]
        };
        let apikey: Vec<(&str, String)> = if key.is_empty() {
            Vec::new()
        } else {
            vec![("x-api-key", key.clone())]
        };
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

/// Replace ${VAR} placeholders using stored keys / environment.
fn sub_env(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find("${") {
        out.push_str(&rest[..i]);
        let after = &rest[i + 2..];
        match after.find('}') {
            Some(j) => {
                let name = &after[..j];
                let val = load_key(name).unwrap_or_default();
                out.push_str(&val);
                rest = &after[j + 1..];
            }
            None => {
                out.push_str(&rest[i..]);
                rest = "";
            }
        }
    }
    out.push_str(rest);
    out
}

/// First model id advertised by a provider's /models endpoint.
fn first_model_id(id: &str) -> Option<String> {
    for (pid, base, envn) in provider_entries() {
        if pid != id {
            continue;
        }
        let key = load_key(&envn)?;
        let url = sub_env(&format!("{}/models", base.trim_end_matches('/')));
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
        bump_usage(&pid);
        let key = if envn.is_empty() {
            String::new()
        } else {
            match load_key(&envn) {
                Some(k) => k,
                None => return Vec::new(),
            }
        };
        let url = sub_env(&format!("{}/models", base.trim_end_matches('/')));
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

#[derive(Clone, Default)]
struct ModelInfo {
    id: String,
    context: Option<u64>,
    max_out: Option<u64>,
    price_in: String,
    price_out: String,
    owned_by: String,
}

fn fmt_num(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// Model ids + whatever details the provider reports (context, limits, price).
fn fetch_model_details(id: &str) -> Vec<ModelInfo> {
    for (pid, base, envn) in provider_entries() {
        if pid != id {
            continue;
        }
        let key = if envn.is_empty() {
            String::new()
        } else {
            match load_key(&envn) {
                Some(k) => k,
                None => return Vec::new(),
            }
        };
        let url = sub_env(&format!("{}/models", base.trim_end_matches('/')));
        let body = match curl_get(&url, &key) {
            Some(b) => b,
            None => return Vec::new(),
        };
        if !body.trim_start().starts_with('{') {
            return Vec::new();
        }
        let filter = r#".data[]? | [(.id // ""), (.context_length // .context_window // ""), (.max_completion_tokens // ""), (.pricing.prompt // .price.input.usd // ""), (.pricing.completion // .price.output.usd // ""), (.owned_by // "")] | @tsv"#;
        let out = jq_stdin(filter, &body);
        let mut v = Vec::new();
        for line in out.lines() {
            let f: Vec<&str> = line.split('\t').collect();
            let get = |i: usize| f.get(i).copied().unwrap_or("").trim().to_string();
            let mid = get(0);
            if mid.is_empty() {
                continue;
            }
            v.push(ModelInfo {
                id: mid,
                context: get(1).parse().ok(),
                max_out: get(2).parse().ok(),
                price_in: get(3),
                price_out: get(4),
                owned_by: get(5),
            });
        }
        return v;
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
    Gui,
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
    use ratatui::style::{Color, Modifier, Style};
    use ratatui::widgets::{
        Block, Borders, Gauge, List, ListItem, ListState, Paragraph, Scrollbar,
        ScrollbarOrientation, ScrollbarState, Tabs, Wrap,
    };

    let main_items: Vec<String> = [
        "Use provider / choose model…",
        "Add provider…",
        "Refresh status (check providers)",
        "Doctor (diagnose)",
        "Install (copy binary to ~/.local/bin)",
        "GUI app (kd Free AI)",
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
    let mut models_cache: Vec<ModelInfo> = Vec::new();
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
                let show_details = matches!(screen, Screen::Models(_) | Screen::Add);
                let gauge_frac: Option<f64> = if matches!(screen, Screen::Main) {
                    match &or_usage {
                        Some((_, Some(fr))) => Some(*fr),
                        _ => None,
                    }
                } else {
                    None
                };
                let mut constraints = vec![
                    Constraint::Length(1),
                    Constraint::Length(13),
                    Constraint::Min(0),
                ];
                if gauge_frac.is_some() {
                    constraints.push(Constraint::Length(3));
                }
                if show_details {
                    constraints.push(Constraint::Length(5));
                }
                constraints.push(Constraint::Length(1));
                let chunks = Layout::default()
                    .direction(Direction::Vertical)
                    .constraints(constraints)
                    .split(f.area());
                let mut idx = 0usize;
                let tabs_a = chunks[idx];
                idx += 1;
                let header_a = chunks[idx];
                idx += 1;
                let list_a = chunks[idx];
                idx += 1;
                let gauge_a = if gauge_frac.is_some() {
                    let a = chunks[idx];
                    idx += 1;
                    Some(a)
                } else {
                    None
                };
                let details_a = if show_details {
                    let a = chunks[idx];
                    idx += 1;
                    Some(a)
                } else {
                    None
                };
                let footer_a = chunks[idx];

                // ----- tabs -----
                let tab_sel = match &screen {
                    Screen::Main => 0,
                    Screen::Providers => 1,
                    Screen::Models(_) => 2,
                    Screen::Add => 3,
                };
                let tabs = Tabs::new(vec!["Dashboard", "Providers", "Models", "Add provider"])
                    .select(tab_sel)
                    .highlight_style(Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD))
                    .divider(" │ ");
                f.render_widget(tabs, tabs_a);

                // ----- header -----
                use ratatui::text::{Line, Span};
                let gray = Style::default().fg(Color::Gray);
                let cyan_b = Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD);
                let mut lines: Vec<Line> = Vec::new();
                match &screen {
                    Screen::Models(pid) => {
                        lines.push(Line::from(vec![
                            Span::styled("provider: ", gray),
                            Span::styled(pid.clone(), cyan_b),
                        ]));
                        lines.push(Line::from(Span::styled(
                            format!("models: {}  (press / to filter)", models_cache.len()),
                            gray,
                        )));
                        if !filter.is_empty() {
                            lines.push(Line::from(vec![
                                Span::styled("filter: ", gray),
                                Span::styled(
                                    format!("\"{}\"", filter),
                                    Style::default().fg(Color::Yellow),
                                ),
                            ]));
                        }
                        if filtering {
                            lines.push(Line::from(Span::styled(
                                "typing filter — Enter done, Esc clear",
                                Style::default().fg(Color::Yellow),
                            )));
                        }
                    }
                    _ => {
                        lines.push(Line::from(vec![
                            Span::styled("kd_ai", cyan_b),
                            Span::styled(" — free AI providers for OpenCode", gray),
                        ]));
                        lines.push(Line::from(vec![
                            Span::styled("current model: ", gray),
                            Span::styled(
                                cur_model.clone(),
                                Style::default().fg(Color::Yellow).add_modifier(Modifier::BOLD),
                            ),
                        ]));
                        lines.push(Line::from(""));
                        if !data_loaded {
                            lines.push(Line::from(Span::styled(
                                "checking providers… (loading status + limits)",
                                Style::default().fg(Color::Yellow),
                            )));
                        } else if statuses.is_empty() {
                            lines.push(Line::from(Span::styled(
                                "providers: none configured (Add provider…)",
                                gray,
                            )));
                        } else {
                            for (id, ok) in &statuses {
                                let (sym, style, note) = if *ok {
                                    ("● [OK]", Style::default().fg(Color::Green), "available")
                                } else {
                                    ("● [FAIL]", Style::default().fg(Color::Red), "unavailable")
                                };
                                lines.push(Line::from(vec![
                                    Span::raw("  "),
                                    Span::styled(id.clone(), Style::default().add_modifier(Modifier::BOLD)),
                                    Span::raw(" "),
                                    Span::styled(sym, style.add_modifier(Modifier::BOLD)),
                                    Span::styled(format!("  {}", note), gray),
                                ]));
                            }
                        }
                        if let Some((line, _)) = &or_usage {
                            lines.push(Line::from(vec![
                                Span::styled("openrouter usage: ", gray),
                                Span::styled(line.clone(), Style::default().fg(Color::Yellow)),
                            ]));
                        }
                    }
                }
                let title = match &screen {
                    Screen::Main => " kd_ai dashboard ",
                    Screen::Providers => " choose provider ",
                    Screen::Models(pid) => pid.as_str(),
                    Screen::Add => " add provider ",
                };
                let block = Block::default()
                    .borders(Borders::ALL)
                    .title(title.to_string())
                    .border_style(Style::default().fg(Color::Cyan));
                f.render_widget(Paragraph::new(lines).block(block), header_a);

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
                            .filter(|m| flt.is_empty() || m.id.to_lowercase().contains(&flt))
                            .map(|m| match m.context {
                                Some(c) => format!("{}  ({} ctx)", m.id, fmt_num(c)),
                                None => m.id.clone(),
                            })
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
                .highlight_style(
                    Style::default()
                        .fg(Color::Black)
                        .bg(Color::Cyan)
                        .add_modifier(Modifier::BOLD),
                );
                f.render_stateful_widget(list, list_a, &mut state);
                if items.len() > list_a.height as usize && list_a.height > 0 {
                    let mut sb_state = ScrollbarState::new(items.len())
                        .position(sel.min(items.len() - 1));
                    f.render_stateful_widget(
                        Scrollbar::new(ScrollbarOrientation::VerticalRight),
                        list_a,
                        &mut sb_state,
                    );
                }

                // ----- gauge (openrouter limit progress) -----
                if let (Some(area), Some(fr)) = (gauge_a, gauge_frac) {
                    let pct = (fr * 100.0).round() as u16;
                    let label = match &or_usage {
                        Some((l, _)) => format!("{:.0}%  {}", fr * 100.0, l),
                        None => format!("{:.0}%", fr * 100.0),
                    };
                    let g = Gauge::default()
                        .percent(pct.min(100))
                        .label(label)
                        .gauge_style(Style::default().fg(Color::Green).bg(Color::Gray))
                        .block(Block::default().borders(Borders::ALL).title(" openrouter limits "));
                    f.render_widget(g, area);
                }

                // ----- details pane (model info / provider guide) -----
                if let Some(area) = details_a {
                    let text: Vec<Line> = match &screen {
                        Screen::Models(_) => {
                            let flt = filter.to_lowercase();
                            let filtered: Vec<&ModelInfo> = models_cache
                                .iter()
                                .filter(|m| flt.is_empty() || m.id.to_lowercase().contains(&flt))
                                .collect();
                            let pick = if filtered.is_empty() {
                                None
                            } else {
                                filtered.get(sel_model.min(filtered.len() - 1)).copied()
                            };
                            match pick {
                                Some(m) => {
                                    let mut v = vec![Line::from(vec![
                                        Span::styled("model: ", gray),
                                        Span::styled(m.id.clone(), cyan_b),
                                    ])];
                                    v.push(Line::from(format!(
                                        "context: {}   max output: {}",
                                        m.context.map(fmt_num).unwrap_or_else(|| "?".to_string()),
                                        m.max_out.map(fmt_num).unwrap_or_else(|| "?".to_string())
                                    )));
                                    if !m.price_in.is_empty() || !m.price_out.is_empty() {
                                        v.push(Line::from(format!(
                                            "price (as reported): in {}  out {}",
                                            if m.price_in.is_empty() { "-" } else { &m.price_in },
                                            if m.price_out.is_empty() { "-" } else { &m.price_out }
                                        )));
                                    }
                                    if !m.owned_by.is_empty() {
                                        v.push(Line::from(format!("owned by: {}", m.owned_by)));
                                    }
                                    v
                                }
                                None => vec![Line::from("no model selected")],
                            }
                        }
                        Screen::Add => {
                            let ids = known_provider_ids();
                            match ids
                                .get(sel_add)
                                .and_then(|id| provider_guide(id).map(|g| (id.clone(), g)))
                            {
                                Some((id, g)) => {
                                    let d = provider_def(&id);
                                    vec![
                                        Line::from(vec![
                                            Span::styled("guide: ", gray),
                                            Span::styled(id.clone(), cyan_b),
                                        ]),
                                        Line::from(format!("signup: {}", g.signup)),
                                        Line::from(g.steps.to_string()),
                                        Line::from(format!(
                                            "env: {}   base: {}",
                                            d.as_ref()
                                                .map(|x| if x.env.is_empty() { "(no key needed)" } else { x.env })
                                                .unwrap_or("?"),
                                            d.as_ref().map(|x| x.base.clone()).unwrap_or_default()
                                        )),
                                    ]
                                }
                                None => vec![Line::from("")],
                            }
                        }
                        _ => vec![Line::from("")],
                    };
                    let p = Paragraph::new(text)
                        .block(Block::default().borders(Borders::ALL).title(" details "))
                        .wrap(Wrap { trim: false });
                    f.render_widget(p, area);
                }

                // ----- footer -----
                let footer = match &screen {
                    Screen::Models(_) if filtering => {
                        "type to filter • Enter done • Esc clear filter".to_string()
                    }
                    _ => "↑/k up • ↓/j down • PgUp/PgDn • Enter select • Esc back • q quit"
                        .to_string(),
                };
                f.render_widget(Paragraph::new(footer), footer_a);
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
                    5 => break DashAction::Gui,
                    6 => break DashAction::Monitor,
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
                        models_cache = fetch_model_details(&id);
                        filter.clear();
                        sel_model = 0;
                        screen = Screen::Models(id);
                    }
                }
                _ => {}
            },
            Screen::Models(pid) => {
                let flt = filter.to_lowercase();
                let filtered: Vec<ModelInfo> = models_cache
                    .iter()
                    .filter(|m| flt.is_empty() || m.id.to_lowercase().contains(&flt))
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
                            cur_model = set_model(pid, &mid.id);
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

/// Launch the kd Free AI GUI app (built with ./install.sh --gui).
fn launch_gui() {
    let mut candidates = vec![install_dir().join("kd_free_ai")];
    if let Ok(d) = env::var("KD_AI_INSTALL_DIR") {
        candidates.push(PathBuf::from(d).join("kd_free_ai"));
    }
    candidates.push(PathBuf::from("kd_free_ai"));
    for c in &candidates {
        let exists = if c.components().count() > 1 { c.exists() } else { which(&c.to_string_lossy()) };
        if exists {
            match Command::new(c).spawn() {
                Ok(_) => {
                    println!("launched {}", c.display());
                    return;
                }
                Err(e) => eprintln!("failed to launch {}: {}", c.display(), e),
            }
        }
    }
    eprintln!("kd_free_ai GUI not found. Build it with: ./install.sh --gui");
}

/// Dashboard entry point: re-enter the TUI after each terminal action.
fn cmd_dashboard(initial: Screen) {
    let mut screen = initial;
    loop {
        match tui_run(screen) {
            DashAction::Gui => launch_gui(),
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
    ["felo", "chutes", "google", "groq", "openrouter", "cerebras", "mistral", "nvidia", "sambanova", "huggingface", "cloudflare", "pollinations", "kdx"]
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
            eprintln!("known providers: felo chutes google groq openrouter cerebras mistral nvidia sambanova huggingface cloudflare pollinations kdx");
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
    if !def.env.is_empty() && load_key(def.env).is_none() {
        print!("{}: ", def.env);
        let key = prompt_secret();
        store_key(def.env, &key);
    }
    ensure_opencode_config();
    let apikey = if def.env.is_empty() {
        String::new()
    } else {
        load_key(def.env).unwrap_or_else(|| format!("{{env:{}}}", def.env))
    };
    let mut args: Vec<&str> = vec![
        "--arg", "id", id,
        "--arg", "envv", def.env,
        "--arg", "pkg", &def.pkg,
        "--arg", "base", &base,
        "--arg", "apikey", &apikey,
    ];
    args.push(r#".providers[$id] = {name: $id, env: (if $envv == "" then [] else [$envv] end), package: $pkg, settings: ({baseURL: $base} + (if $apikey == "" then {} else {apiKey: $apikey} end)), models: {default: {}}}"#);
    let out = jq(&args);
    write_opencode_config(&out);
    cmd_use(id);
    println!("added provider '{}'", id);
}

/// Add every known provider whose API key is already available.
fn cmd_setup() {
    let ids = ["felo", "chutes", "google", "groq", "openrouter", "cerebras", "mistral", "nvidia", "sambanova", "huggingface", "cloudflare", "pollinations", "kdx"];
    for id in ids {
        if let Some(def) = provider_def(id) {
            if !def.base.is_empty() && (def.env.is_empty() || load_key(def.env).is_some()) {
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
    push_recent(&m);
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
    let has_keys = ["felo", "chutes", "google", "groq", "openrouter", "cerebras", "mistral", "nvidia", "sambanova", "huggingface", "cloudflare"].iter().any(|id| {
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
        for id in ["felo", "chutes", "google", "groq", "openrouter", "cerebras", "mistral", "nvidia", "sambanova", "huggingface", "cloudflare", "pollinations", "kdx"] {
            if let Some(def) = provider_def(id) {
                if def.env.is_empty() {
                    println!("[PASS] key (none needed) ({})", id);
                } else {
                    let has = names.iter().any(|n| n == def.env) || env::var(def.env).is_ok();
                    println!("[{}] key {} ({})", if has { "PASS" } else { "WARN" }, def.env, id);
                }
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

fn cmd_version() {
    println!("kd_ai {}", env!("CARGO_PKG_VERSION"));
    let gui = install_dir().join("kd_free_ai");
    if gui.exists() {
        if let Ok(out) = Command::new(&gui).arg("--version").output() {
            print!("{}", String::from_utf8_lossy(&out.stdout));
        }
    }
}

/// Update via the repo's install.sh --update (single source of truth).
fn cmd_update() {
    // locate repo: metadata from installer, else default clone location
    let mut repo_dir: Option<PathBuf> = None;
    let meta = config_dir().join("install.json");
    if let Ok(content) = std::fs::read_to_string(&meta) {
        let d = jq_stdin(".repo_dir // empty", &content);
        let d = d.trim().to_string();
        if !d.is_empty() {
            repo_dir = Some(PathBuf::from(d));
        }
    }
    if repo_dir.is_none() {
        let cand = PathBuf::from(home()).join("Project").join("kd_ai");
        if cand.join("install.sh").exists() {
            repo_dir = Some(cand);
        }
    }
    let Some(repo) = repo_dir else {
        eprintln!("kd_ai repo not found. Clone it and run ./install.sh --update:");
        eprintln!("  git clone https://github.com/sudu-mahaththaya/kd_ai.git ~/Project/kd_ai");
        eprintln!("  cd ~/Project/kd_ai && ./install.sh");
        std::process::exit(1);
    };
    let script = repo.join("install.sh");
    if !script.exists() {
        eprintln!("install.sh not found in {}", repo.display());
        std::process::exit(1);
    }
    println!("updating from {} ...", repo.display());
    let status = Command::new("bash")
        .arg(&script)
        .arg("--update")
        .current_dir(&repo)
        .status()
        .expect("failed to run install.sh --update");
    std::process::exit(status.code().unwrap_or(1));
}

fn help() {
    println!("kd_ai - manage free AI provider keys and OpenCode bindings");
    println!("commands:");
    println!("  kd_ai             open the dashboard (status, limits, menus)");
    println!("  kd_ai add [id]   add provider (ids: felo chutes google groq openrouter cerebras mistral nvidia sambanova huggingface cloudflare pollinations kdx)");
    println!("  kd_ai setup      add all known providers whose keys are available");
    println!("  kd_ai check      test each configured provider");
    println!("  kd_ai list       list configured providers");
    println!("  kd_ai models [id] list models (all providers, or one provider)");
    println!("  kd_ai use [id] [model]  pick provider + model in the dashboard, or set directly");
    println!("  kd_ai keys       list stored API key env var names");
    println!("  kd_ai guide [id] show free signup links + steps to get API keys");
    println!("  kd_ai monitor [s] loop: check providers and switch when current fails (default 30s)");
    println!("  kd_ai install    install binary to ~/.local/bin, then setup + check");
    println!("  kd_ai doctor     diagnose deps, keys, config and provider health");
    println!("  kd_ai gui        open the kd Free AI desktop app (./install.sh --gui)");
    println!("  kd_ai update     git pull + rebuild + reinstall (via install.sh --update)");
    println!("  kd_ai version    print kd_ai and kd Free AI versions");
    println!("  kd_ai recent     list recently installed models");
    println!("  kd_ai limits [id] probe live rate-limit headers (tiny request per provider)");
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
            if args[2].contains('/') {
                // full ref: kd_ai use <provider>/<model...>
                let full = args[2..].join("/");
                match full.split_once('/') {
                    Some((pid, mid)) => cmd_use_model(pid, mid),
                    None => cmd_use(&full),
                }
            } else {
                match args.get(3) {
                    Some(model) => cmd_use_model(&args[2], model),
                    None => cmd_use(&args[2]),
                }
            }
        }
        "recent" => cmd_recent(),
        "limits" => cmd_limits(args.get(2).map(|s| s.as_str())),
        "keys" => cmd_keys(),
        "guide" => cmd_guide(args.get(2).map(|s| s.as_str())),
        "setup" => cmd_setup(),
        "install" => cmd_install(),
        "gui" => launch_gui(),
        "update" => cmd_update(),
        "version" | "--version" | "-V" => cmd_version(),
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
