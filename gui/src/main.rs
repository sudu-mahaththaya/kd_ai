// kd Free AI — native desktop app (egui + glassmorphism) to manage free AI
// provider API keys, browse models, see limits, and install models into
// OpenCode. Shares storage with the kd_ai CLI:
//   keys:        ~/.kd_ai/keys.env          (KEY=value lines, mode 600)
//   opencodecfg: ~/.config/opencode/opencode.jsonc

use eframe::egui::{
    self, Align, Color32, Context, CornerRadius, Frame, Layout, Margin, RichText,
    ScrollArea, Sense, Stroke, Ui, Vec2,
};
use std::collections::HashMap;
use std::path::PathBuf;
use std::process::Command;
use std::sync::mpsc::{channel, Receiver, Sender};

// ---------------------------------------------------------------- providers

struct Def {
    id: &'static str,
    name: &'static str,
    base: &'static str,
    pkg: &'static str,
    env: &'static str,
    signup: &'static str,
    steps: &'static str,
}

const DEFS: &[Def] = &[
    Def { id: "felo", name: "Felo", base: "https://openapi.felo.ai/api/v1", pkg: "@opencode/ai/providers/openai-compatible", env: "FELOTOKEN", signup: "https://openapi.felo.ai", steps: "Sign in, open API settings, create a key. Put it in FELOTOKEN." },
    Def { id: "google", name: "Google AI Studio", base: "https://generativelanguage.googleapis.com/v1beta", pkg: "@opencode/ai/providers/google", env: "GOOGLE_API_KEY", signup: "https://aistudio.google.com/app/apikey", steps: "AI Studio: Create API key (GOOGLE_API_KEY). Free tier, no card." },
    Def { id: "groq", name: "Groq", base: "https://api.groq.com/openai/v1", pkg: "@opencode/ai/providers/openai-compatible", env: "GROQ_API_KEY", signup: "https://console.groq.com/keys", steps: "Groq Console: API Keys, create key (GROQ_API_KEY). Free tier, no card." },
    Def { id: "openrouter", name: "OpenRouter", base: "https://openrouter.ai/api/v1", pkg: "@opencode/ai/providers/openrouter", env: "OPENROUTER_API_KEY", signup: "https://openrouter.ai/settings/keys", steps: "Sign up (:free models need no card), create key (OPENROUTER_API_KEY)." },
    Def { id: "cerebras", name: "Cerebras", base: "https://api.cerebras.ai/v1", pkg: "@opencode/ai/providers/openai-compatible", env: "CEREBRAS_API_KEY", signup: "https://cloud.cerebras.ai", steps: "Sign up, API Keys, create key (CEREBRAS_API_KEY). Fast free inference." },
    Def { id: "mistral", name: "Mistral", base: "https://api.mistral.ai/v1", pkg: "@opencode/ai/providers/openai-compatible", env: "MISTRAL_API_KEY", signup: "https://console.mistral.ai/api-keys", steps: "Create workspace, free/Experiment tier, create key (MISTRAL_API_KEY)." },
    Def { id: "nvidia", name: "NVIDIA NIM", base: "https://integrate.api.nvidia.com/v1", pkg: "@opencode/ai/providers/openai-compatible", env: "NVIDIA_API_KEY", signup: "https://build.nvidia.com/settings/api-keys", steps: "NGC account (free), Generate API Key (NVIDIA_API_KEY)." },
    Def { id: "sambanova", name: "SambaNova", base: "https://api.sambanova.ai/v1", pkg: "@opencode/ai/providers/openai-compatible", env: "SAMBANOVA_API_KEY", signup: "https://cloud.sambanova.ai/apis", steps: "Sign up, API keys section, create key (SAMBANOVA_API_KEY)." },
    Def { id: "huggingface", name: "HuggingFace", base: "https://router.huggingface.co/v1", pkg: "@opencode/ai/providers/openai-compatible", env: "HF_TOKEN", signup: "https://huggingface.co/settings/tokens", steps: "Create a token with Inference permission (HF_TOKEN)." },
    Def { id: "cloudflare", name: "Cloudflare Workers AI", base: "https://api.cloudflare.com/client/v4/accounts/${CF_ACCOUNT_ID}/ai/v1", pkg: "@opencode/ai/providers/openai-compatible", env: "CF_API_TOKEN", signup: "https://dash.cloudflare.com/profile/api-tokens", steps: "Create token with Workers AI permission (CF_API_TOKEN); also set CF_ACCOUNT_ID from any account URL in the dashboard." },
    Def { id: "pollinations", name: "Pollinations", base: "https://text.pollinations.ai/openai", pkg: "@opencode/ai/providers/openai-compatible", env: "", signup: "https://pollinations.ai", steps: "Free anonymous API — no sign-up, no key needed." },
    Def { id: "kdx", name: "kdx", base: "", pkg: "@opencode/ai/providers/openai-compatible", env: "KDX_API_KEY", signup: "(your own kdx service)", steps: "Set KDX_API_KEY and provide the base URL (CLI: kd_ai add kdx)." },
];

// ---------------------------------------------------------------- data types

#[derive(Clone, Default)]
struct ModelInfo {
    id: String,
    context: Option<u64>,
    max_out: Option<u64>,
    price_in: String,
    price_out: String,
    owned_by: String,
    /// True when the model clearly is not a chat model (TTS/embedding/...).
    non_chat: bool,
}

/// Providers where only completely-free models may be installed
/// (paid models are never synced into OpenCode).
fn free_only_provider(id: &str) -> bool {
    matches!(id, "openrouter" | "felo")
}

/// Completely free: `:free` id suffix or zero reported input+output price.
fn is_free_model(m: &ModelInfo) -> bool {
    if m.id.ends_with(":free") {
        return true;
    }
    let zero = |s: &str| !s.is_empty() && s.parse::<f64>().map(|v| v == 0.0).unwrap_or(false);
    zero(&m.price_in) && zero(&m.price_out)
}

/// Ids that are never chat-completion models, whatever the API claims.
fn is_nonchat_id(id: &str) -> bool {
    let bad = ["whisper", "tts", "embed", "audio", "speech", "guard", "rerank", "transcription", "moderation", "image", "orpheus"];
    let l = id.to_lowercase();
    bad.iter().any(|b| l.contains(b))
}

#[derive(Clone, Debug, PartialEq)]
enum Tab {
    Home,
    Models,
    Keys,
}

enum Msg {
    ProviderData(String, bool, Vec<ModelInfo>, u64),
    Usage(Option<(String, Option<f64>)>),
    UpdateDone(bool, String),
    EasySetupDone(bool, String),
    LiveLimits(String, Vec<(String, String)>),
}

struct ProviderState {
    status: Option<bool>,
    models: Vec<ModelInfo>,
    latency_ms: Option<u64>,
    live: Vec<(String, String)>,
}

// ---------------------------------------------------------------- storage

fn home() -> String {
    std::env::var("HOME").expect("HOME is not set")
}

fn keys_path() -> PathBuf {
    PathBuf::from(home()).join(".kd_ai").join("keys.env")
}

fn opencode_cfg_dir() -> PathBuf {
    PathBuf::from(home()).join(".config").join("opencode")
}

fn opencode_cfg_path() -> PathBuf {
    let dir = opencode_cfg_dir();
    for name in ["opencode.jsonc", "opencode.json", "opencode.json(c)"] {
        let p = dir.join(name);
        if p.exists() {
            return p;
        }
    }
    dir.join("opencode.jsonc")
}

/// Primary config plus any other existing config filenames (mirrored).
fn opencode_cfg_paths() -> Vec<PathBuf> {
    let dir = opencode_cfg_dir();
    let mut v = vec![opencode_cfg_path()];
    for name in ["opencode.jsonc", "opencode.json", "opencode.json(c)"] {
        let p = dir.join(name);
        if p.exists() && !v.contains(&p) {
            v.push(p);
        }
    }
    v
}

/// Persisted UI zoom factor (bigger text = bigger click targets).
fn load_zoom() -> f32 {
    std::fs::read_to_string(PathBuf::from(home()).join(".kd_ai").join("zoom.txt"))
        .ok()
        .and_then(|s| s.trim().parse::<f32>().ok())
        .map(|z| z.clamp(0.8, 1.6))
        .unwrap_or(1.0)
}

fn save_zoom(z: f32) {
    let path = PathBuf::from(home()).join(".kd_ai").join("zoom.txt");
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(&path, format!("{:.2}\n", z));
}

fn load_keys() -> Vec<(String, String)> {
    let mut out = Vec::new();
    if let Ok(content) = std::fs::read_to_string(keys_path()) {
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

fn key_for(keys: &[(String, String)], name: &str) -> Option<String> {
    keys.iter().find(|(k, _)| k == name).map(|(_, v)| v.clone())
}

fn recents_path() -> PathBuf {
    PathBuf::from(home()).join(".kd_ai").join("recents.json")
}

fn load_recents() -> Vec<String> {
    if let Ok(content) = std::fs::read_to_string(recents_path()) {
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(&content) {
            if let Some(arr) = v.as_array() {
                return arr.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect();
            }
        }
    }
    Vec::new()
}

fn push_recent(model_ref: &str) {
    let mut recents = load_recents();
    recents.retain(|r| r != model_ref);
    recents.insert(0, model_ref.to_string());
    recents.truncate(8);
    if let Some(dir) = recents_path().parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let val = serde_json::Value::Array(
        recents.into_iter().map(serde_json::Value::String).collect(),
    );
    if let Ok(txt) = serde_json::to_string(&val) {
        let _ = std::fs::write(recents_path(), txt);
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(recents_path(), std::fs::Permissions::from_mode(0o600));
    }
}

fn save_keys(keys: &[(String, String)]) {
    let path = keys_path();
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700));
        }
    }
    let mut content = String::from("# kd_ai stored API keys (KEY=value)\n");
    for (k, v) in keys {
        content.push_str(&format!("{}={}\n", k, v));
    }
    std::fs::write(&path, content).expect("write keys.env");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
    }
}

fn sub_env(s: &str, keys: &[(String, String)]) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find("${") {
        out.push_str(&rest[..i]);
        let after = &rest[i + 2..];
        match after.find('}') {
            Some(j) => {
                out.push_str(&key_for(keys, &after[..j]).unwrap_or_default());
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

fn current_model() -> String {
    if let Ok(content) = std::fs::read_to_string(opencode_cfg_path()) {
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(&content) {
            if let Some(m) = v.get("model").and_then(|x| x.as_str()) {
                return m.to_string();
            }
        }
    }
    "none".to_string()
}

/// One `providers.<id>.models` entry for a fetched model. Google-style
/// `models/<id>` ids become bare keys. No `modelID` override is written
/// (OpenCode's native Google package would double-prefix the path).
fn oc_model_entry(m: &ModelInfo) -> (String, serde_json::Value) {
    let key = m.id.strip_prefix("models/").unwrap_or(&m.id).to_string();
    let mut entry = serde_json::Map::new();
    let mut limit = serde_json::Map::new();
    if let Some(c) = m.context {
        limit.insert("context".to_string(), serde_json::json!(c));
    }
    if let Some(o) = m.max_out {
        limit.insert("output".to_string(), serde_json::json!(o));
    }
    if !limit.is_empty() {
        entry.insert("limit".to_string(), serde_json::Value::Object(limit));
    }
    (key, serde_json::Value::Object(entry))
}

/// Install a model into the OpenCode config (same format as the kd_ai CLI).
/// Every loaded chat model of the provider is written into the provider's
/// `models` map (not just the chosen one), so OpenCode's `/models` picker
/// shows them all; the chosen model always has an entry.
fn install_to_opencode(def: &Def, model_id: &str, all_models: &[ModelInfo]) -> Result<String, String> {
    // read the richest existing config (prefer one that already has providers)
    let mut cfg: Option<serde_json::Value> = None;
    for cand in opencode_cfg_paths() {
        if let Ok(content) = std::fs::read_to_string(&cand) {
            if content.trim().is_empty() {
                continue;
            }
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(&content) {
                let has_providers = v.get("providers").and_then(|x| x.as_object()).is_some();
                if has_providers || cfg.is_none() {
                    cfg = Some(v);
                    if has_providers {
                        break;
                    }
                }
            }
        }
    }
    let mut cfg = cfg.unwrap_or_else(|| serde_json::json!({ "$schema": "https://opencode.ai/config.json" }));
    let obj = cfg.as_object_mut().ok_or("config is not a JSON object")?;
    if !obj.contains_key("$schema") {
        obj.insert("$schema".to_string(), serde_json::json!("https://opencode.ai/config.json"));
    }
    let providers = obj.entry("providers").or_insert_with(|| serde_json::json!({}));
    let keys = load_keys();
    let mut settings = serde_json::json!({ "baseURL": def.base });
    if !def.env.is_empty() {
        let apikey = key_for(&keys, def.env)
            .unwrap_or_else(|| format!("{{env:{}}}", def.env));
        settings["apiKey"] = serde_json::Value::String(apikey);
    }
    // models map: keep existing custom entries (dropping the legacy empty
    // `default` placeholder), then merge every loaded chat model.
    let existing_models = providers
        .as_object()
        .and_then(|p| p.get(def.id))
        .and_then(|e| e.get("models"))
        .and_then(|m| m.as_object().cloned())
        .unwrap_or_default();
    let free_only_early = free_only_provider(def.id);
    let mut models_obj = serde_json::Map::new();
    for (k, mut v) in existing_models {
        let is_placeholder = k == "default" && v.as_object().map(|o| o.is_empty()).unwrap_or(false);
        // free-only providers: drop previously synced plain entries for
        // paid models (keep hand-customized entries with modelID etc.)
        let plain_paid = free_only_early
            && !k.ends_with(":free")
            && v.as_object()
                .map(|o| o.keys().all(|x| x == "limit"))
                .unwrap_or(false);
        if plain_paid {
            continue;
        }
        // drop stale modelID=models/... overrides written by older kd_ai
        if let Some(obj) = v.as_object_mut() {
            let bad = obj
                .get("modelID")
                .and_then(|x| x.as_str())
                .map(|s| s.starts_with("models/"))
                .unwrap_or(false);
            if bad {
                obj.remove("modelID");
            }
        }
        if !is_placeholder {
            models_obj.insert(k, v);
        }
    }
    let free_only = free_only_provider(def.id);
    for m in all_models.iter() {
        let (k, v) = oc_model_entry(m);
        let enabled = !m.non_chat && (!free_only || is_free_model(m));
        if !enabled && m.id != model_id {
            // hide paid/non-chat catalog models from OpenCode's picker
            models_obj.insert(k, serde_json::json!({ "disabled": true }));
        } else {
            models_obj.insert(k, v);
        }
    }
    // the chosen model must always be present, even if not loaded above
    let chosen = ModelInfo { id: model_id.to_string(), ..ModelInfo::default() };
    let (chosen_key, chosen_entry) = oc_model_entry(&chosen);
    models_obj.entry(chosen_key.clone()).or_insert(chosen_entry);
    let entry = serde_json::json!({
        "name": def.id,
        "env": if def.env.is_empty() { serde_json::json!([]) } else { serde_json::json!([def.env]) },
        "package": def.pkg,
        "settings": settings,
        "models": serde_json::Value::Object(models_obj)
    });
    providers
        .as_object_mut()
        .ok_or("providers is not an object")?
        .insert(def.id.to_string(), entry);
    let model_ref = format!("{}/{}", def.id, chosen_key);
    obj.insert("model".to_string(), serde_json::Value::String(model_ref.clone()));
    let pretty = serde_json::to_string_pretty(&cfg).map_err(|e| e.to_string())?;
    let text = pretty + "\n";
    for path in opencode_cfg_paths() {
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        std::fs::write(&path, &text).map_err(|e| e.to_string())?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
        }
    }
    Ok(model_ref)
}

// ---------------------------------------------------------------- fetching

fn curl_get(url: &str, key: &str) -> Option<String> {
    let mut cmd = Command::new("curl");
    cmd.arg("-s").arg("-m").arg("20").arg("-w").arg("\n%{http_code}");
    if !key.is_empty() {
        // Gemini's native API wants x-goog-api-key, not a Bearer token
        if url.contains("generativelanguage.googleapis.com") {
            cmd.arg("-H").arg(format!("x-goog-api-key: {}", key));
        } else {
            cmd.arg("-H").arg(format!("Authorization: Bearer {}", key));
        }
    }
    cmd.arg(url);
    let out = cmd.output().ok()?;
    let text = String::from_utf8_lossy(&out.stdout).to_string();
    Some(text)
}

fn parse_models(text: &str) -> (bool, Vec<ModelInfo>) {
    let (body, code) = match text.rsplit_once('\n') {
        Some((b, c)) => (b, c.trim().parse::<u32>().unwrap_or(0)),
        None => (text, 0),
    };
    let ok = (200..300).contains(&code);
    let mut models = Vec::new();
    if body.trim_start().starts_with('{') {
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(body) {
            if let Some(arr) = v.get("data").and_then(|d| d.as_array()) {
                for m in arr {
                    let id = m.get("id").and_then(|x| x.as_str()).unwrap_or("").to_string();
                    if id.is_empty() {
                        continue;
                    }
                    let num = |keys: &[&str]| -> Option<u64> {
                        for k in keys {
                            if let Some(n) = m.get(*k).and_then(|x| x.as_u64()) {
                                return Some(n);
                            }
                        }
                        None
                    };
                    let price = |path: &[&str]| -> String {
                        let mut cur = m;
                        for p in path {
                            match cur.get(*p) {
                                Some(v) => cur = v,
                                None => return String::new(),
                            }
                        }
                        match cur {
                            serde_json::Value::String(s) => s.clone(),
                            serde_json::Value::Number(n) => n.to_string(),
                            _ => String::new(),
                        }
                    };
                    let modalities: Vec<String> = m
                        .get("output_modalities")
                        .and_then(|v| v.as_array())
                        .map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect())
                        .unwrap_or_default();
                    // Felo-style model_kind ("chat" vs "audio_speech"/...)
                    let kind = m.get("model_kind").and_then(|x| x.as_str()).unwrap_or("");
                    let non_chat = is_nonchat_id(&id)
                        || (!kind.is_empty() && kind != "chat")
                        || (!modalities.is_empty() && !modalities.iter().any(|x| x == "text"));
                    models.push(ModelInfo {
                        id,
                        context: num(&["context_length", "context_window", "max_model_len"]),
                        max_out: num(&["max_completion_tokens", "max_output_tokens"]),
                        price_in: {
                            let p = price(&["pricing", "prompt"]);
                            if p.is_empty() { price(&["price", "input", "usd"]) } else { p }
                        },
                        price_out: {
                            let p = price(&["pricing", "completion"]);
                            if p.is_empty() { price(&["price", "output", "usd"]) } else { p }
                        },
                        owned_by: m.get("owned_by").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                        non_chat,
                    });
                }
            } else if let Some(arr) = v.get("models").and_then(|d| d.as_array()) {
                // Gemini native shape: {models: [{name: "models/...", ...}]}
                for m in arr {
                    let id = m.get("name").and_then(|x| x.as_str()).unwrap_or("").to_string();
                    if id.is_empty() {
                        continue;
                    }
                    let methods: Vec<String> = m
                        .get("supportedGenerationMethods")
                        .and_then(|x| x.as_array())
                        .map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect())
                        .unwrap_or_default();
                    let non_chat = is_nonchat_id(&id)
                        || (!methods.is_empty() && !methods.iter().any(|x| x == "generateContent"));
                    models.push(ModelInfo {
                        id,
                        context: m.get("inputTokenLimit").and_then(|x| x.as_u64()),
                        max_out: m.get("outputTokenLimit").and_then(|x| x.as_u64()),
                        price_in: String::new(),
                        price_out: String::new(),
                        owned_by: String::new(),
                        non_chat,
                    });
                }
            }
        }
    }
    (ok, models)
}

fn fetch_openrouter_usage(key: &str) -> Option<(String, Option<f64>)> {
    let get = |url: &str| -> Option<serde_json::Value> {
        let text = curl_get(url, key)?;
        let (body, _) = text.rsplit_once('\n')?;
        serde_json::from_str(body).ok()
    };
    let auth = get("https://openrouter.ai/api/v1/auth/key")?;
    let credits = get("https://openrouter.ai/api/v1/credits")?;
    let data = auth.get("data")?;
    let usage = credits
        .get("data")
        .and_then(|d| d.get("total_usage"))
        .and_then(|x| x.as_f64())
        .unwrap_or(0.0);
    let total = credits
        .get("data")
        .and_then(|d| d.get("total_credits"))
        .and_then(|x| x.as_f64())
        .unwrap_or(0.0);
    let limit = data.get("limit").and_then(|x| x.as_f64()).unwrap_or(0.0);
    let free = data.get("is_free_tier").and_then(|x| x.as_bool()).unwrap_or(false);
    let cap = if limit > 0.0 { limit } else { total };
    if cap > 0.0 {
        let frac = (usage / cap).clamp(0.0, 1.0);
        Some((format!("${:.4} / ${:.2}{}", usage, cap, if free { " (free tier)" } else { "" }), Some(frac)))
    } else if free {
        Some((format!("${:.4} used · free tier", usage), None))
    } else {
        Some((format!("${:.4} used", usage), None))
    }
}

fn spawn_provider_fetch(def: &'static Def, key: String, keys: Vec<(String, String)>, tx: Sender<Msg>) {
    let url = sub_env(&format!("{}/models", def.base.trim_end_matches('/')), &keys);
    let id = def.id.to_string();
    std::thread::spawn(move || {
        bump_usage(&id);
        let t0 = std::time::Instant::now();
        let (ok, models) = match curl_get(&url, &key) {
            Some(text) => parse_models(&text),
            None => (false, Vec::new()),
        };
        let _ = tx.send(Msg::ProviderData(id, ok, models, t0.elapsed().as_millis() as u64));
    });
}

/// Tiny real chat request to surface provider rate-limit response headers.
fn spawn_live_limits(def: &'static Def, model: String, key: String, keys: Vec<(String, String)>, tx: Sender<Msg>) {
    let url = sub_env(&format!("{}/chat/completions", def.base.trim_end_matches('/')), &keys);
    let id = def.id.to_string();
    std::thread::spawn(move || {
        bump_usage(&id);
        let body = serde_json::json!({
            "model": model,
            "messages": [{"role": "user", "content": "hi"}],
            "max_tokens": 1,
            "stream": false
        })
        .to_string();
        let mut cmd = Command::new("curl");
        cmd.arg("-s").arg("-i").arg("-m").arg("20").arg("-X").arg("POST");
        if !key.is_empty() {
            cmd.arg("-H").arg(format!("Authorization: Bearer {}", key));
        }
        cmd.arg("-H").arg("Content-Type: application/json").arg("-d").arg(&body).arg(&url);
        let headers: Vec<(String, String)> = match cmd.output() {
            Ok(out) => {
                let text = String::from_utf8_lossy(&out.stdout);
                let head = text.split("\r\n\r\n").next().unwrap_or("");
                head.lines()
                    .filter_map(|line| {
                        let (k, v) = line.split_once(':')?;
                        let lk = k.trim().to_lowercase();
                        if lk.contains("ratelimit") || lk.contains("rate-limit") || lk == "retry-after" {
                            Some((k.trim().to_string(), v.trim().to_string()))
                        } else {
                            None
                        }
                    })
                    .collect()
            }
            Err(_) => Vec::new(),
        };
        let _ = tx.send(Msg::LiveLimits(id, headers));
    });
}

fn refresh_all(keys: Vec<(String, String)>, tx: Sender<Msg>) {
    for def in DEFS {
        if def.base.is_empty() {
            continue;
        }
        let key = if def.env.is_empty() {
            String::new()
        } else {
            match key_for(&keys, def.env) {
                Some(k) => k,
                None => continue,
            }
        };
        if def.id == "openrouter" {
            let k2 = key.clone();
            let txu = tx.clone();
            std::thread::spawn(move || {
                let _ = txu.send(Msg::Usage(fetch_openrouter_usage(&k2)));
            });
        }
        spawn_provider_fetch(def, key, keys.clone(), tx.clone());
    }
}

// ---------------------------------------------------------------- glass UI

const C_PRIMARY: Color32 = Color32::from_rgb(0x8E, 0xD5, 0xFF);
const C_ON_PRIMARY: Color32 = Color32::from_rgb(0x00, 0x35, 0x4A);
const C_GREEN: Color32 = Color32::from_rgb(0x34, 0xD3, 0x99);
const C_AMBER: Color32 = Color32::from_rgb(0xFF, 0xC1, 0x76);
const C_WARN: Color32 = Color32::from_rgb(0xFB, 0xBF, 0x24);
const C_RED: Color32 = Color32::from_rgb(0xFF, 0xB4, 0xAB);
const C_TEXT: Color32 = Color32::from_rgb(0xDE, 0xE3, 0xE8);
const C_MUTED: Color32 = Color32::from_rgb(0xBD, 0xC8, 0xD1);
const C_OUTLINE: Color32 = Color32::from_rgb(0x87, 0x92, 0x9A);
const C_OUTLINE_VAR: Color32 = Color32::from_rgb(0x3E, 0x48, 0x4F);
const C_SUCCESS_CONTAINER: Color32 = Color32::from_rgb(0x06, 0x4E, 0x3B);
const C_ON_SUCCESS_CONTAINER: Color32 = Color32::from_rgb(0xA7, 0xF3, 0xD0);
const C_ERROR_CONTAINER: Color32 = Color32::from_rgb(0x93, 0x00, 0x0A);
const C_ON_ERROR_CONTAINER: Color32 = Color32::from_rgb(0xFF, 0xDA, 0xD6);

fn rgba(c: Color32, a: u8) -> Color32 {
    Color32::from_rgba_premultiplied(c.r(), c.g(), c.b(), a)
}

fn glass_frame() -> Frame {
    Frame::new()
        .fill(Color32::from_rgba_premultiplied(23, 28, 32, 178))
        .stroke(Stroke::new(1.0_f32, Color32::from_rgba_premultiplied(62, 72, 79, 150)))
        .corner_radius(CornerRadius::same(20))
        .inner_margin(Margin::same(16))
        .shadow(egui::epaint::Shadow {
            offset: [0, 6],
            blur: 18,
            spread: 0,
            color: Color32::from_rgba_premultiplied(0, 0, 0, 110),
        })
}

/// Frosted card with a specular top hairline (Frosted Glacier).
fn glass_card<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    glass_card_pad(ui, 16.0, add)
}

fn glass_card_pad<R>(ui: &mut Ui, pad: f32, add: impl FnOnce(&mut Ui) -> R) -> R {
    let inner = glass_frame().inner_margin(Margin::same(pad as i8)).show(ui, add);
    let rect = inner.response.rect;
    let x0 = rect.left() + 18.0;
    let x1 = rect.right() - 18.0;
    if x1 > x0 {
        ui.painter().rect_filled(
            egui::Rect::from_min_size(egui::Pos2::new(x0, rect.top() + 1.0), Vec2::new(x1 - x0, 1.0)),
            CornerRadius::ZERO,
            Color32::from_rgba_premultiplied(255, 255, 255, 34),
        );
    }
    inner.inner
}


fn head(t: impl Into<String>, size: f32, c: Color32) -> RichText {
    RichText::new(t.into())
        .font(egui::FontId::new(size, egui::FontFamily::Name("headline".into())))
        .strong()
        .color(c)
}

fn mono(t: impl Into<String>, size: f32, c: Color32) -> RichText {
    RichText::new(t.into())
        .font(egui::FontId::new(size, egui::FontFamily::Monospace))
        .color(c)
}

fn pill_primary(ui: &mut Ui, text: impl Into<String>) -> bool {
    ui.add(
        egui::Button::new(RichText::new(text).strong().color(C_ON_PRIMARY))
            .fill(C_PRIMARY)
            .corner_radius(CornerRadius::same(20))
            .min_size(Vec2::new(150.0, 38.0)),
    )
    .clicked()
}

/// Big tappable provider selector chip (Models page).
fn provider_chip(ui: &mut Ui, label: &str, selected: bool) -> bool {
    let txt = RichText::new(label)
        .size(13.0)
        .strong()
        .color(if selected { C_ON_PRIMARY } else { C_TEXT });
    ui.add(
        egui::Button::new(txt)
            .fill(if selected { C_PRIMARY } else { Color32::from_rgba_premultiplied(37, 43, 46, 220) })
            .stroke(Stroke::new(1.0_f32, C_OUTLINE_VAR))
            .corner_radius(CornerRadius::same(20))
            .min_size(Vec2::new(0.0, 40.0)),
    )
    .clicked()
}

fn pill_secondary(ui: &mut Ui, text: impl Into<String>) -> bool {
    ui.add(
        egui::Button::new(RichText::new(text).color(C_TEXT))
            .fill(Color32::from_rgba_premultiplied(37, 43, 46, 220))
            .stroke(Stroke::new(1.0_f32, C_OUTLINE_VAR))
            .corner_radius(CornerRadius::same(20)),
    )
    .clicked()
}

fn draw_background(ctx: &Context) {
    let rect = ctx.input(|i| i.screen_rect);
    let painter = ctx.layer_painter(egui::LayerId::background());
    let top = Color32::from_rgb(0x0F, 0x14, 0x18);
    let mid = Color32::from_rgb(0x17, 0x1C, 0x20);
    let bottom = Color32::from_rgb(0x0A, 0x0F, 0x12);
    let bands = 48;
    let bh = rect.height() / bands as f32 + 1.0;
    for i in 0..bands {
        let t = i as f32 / bands as f32;
        let c = if t < 0.5 {
            lerp_color(top, mid, t * 2.0)
        } else {
            lerp_color(mid, bottom, (t - 0.5) * 2.0)
        };
        painter.rect_filled(
            egui::Rect::from_min_size(
                egui::Pos2::new(rect.left(), rect.top() + i as f32 * bh),
                Vec2::new(rect.width(), bh),
            ),
            CornerRadius::ZERO,
            c,
        );
    }
    // soft frosted blobs (concentric falloff fakes backdrop blur)
    let blob = |center: egui::Pos2, radius: f32, base: Color32, peak_alpha: u8| {
        let steps = 20u16;
        for i in (0..steps).rev() {
            let r = radius + i as f32 * radius * 0.07;
            let a = (peak_alpha as u16 * (steps - i) / steps) as u8;
            painter.circle_filled(center, r, rgba(base, a));
        }
    };
    blob(egui::Pos2::new(rect.right() + 60.0, rect.top() - 30.0), 150.0, C_PRIMARY, 12);
    blob(egui::Pos2::new(rect.left() - 40.0, rect.bottom() + 30.0), 190.0, Color32::from_rgb(0x21, 0x4B, 0x61), 34);
    blob(egui::Pos2::new(rect.right() - 80.0, rect.bottom() + 60.0), 110.0, C_GREEN, 6);
}

fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let f = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(f(a.r(), b.r()), f(a.g(), b.g()), f(a.b(), b.b()))
}

fn rate_for(id: &str) -> (Option<u32>, Option<u32>, &'static str) {
    match id {
        "openrouter" => (Some(20), Some(200), "20 RPM · 200 RPD"),
        "google" => (Some(15), Some(1500), "15 RPM · 1,500 RPD"),
        "groq" => (Some(30), Some(14400), "30 RPM · 14,400 RPD"),
        "cerebras" => (Some(30), None, "30 RPM · 1M TPD"),
        "mistral" => (Some(60), None, "1 RPS · 1B TPM/mo"),
        "nvidia" => (Some(40), None, "40 RPM · 1,000 credits"),
        "sambanova" => (Some(20), None, "20 RPM · Free tier"),
        "huggingface" => (None, None, "Serverless free tier"),
        "cloudflare" => (None, None, "10,000 neurons/day"),
        "pollinations" => (Some(10), Some(200), "Unmetered community"),
        "kdx" => (None, None, "Local router"),
        _ => (None, None, "see provider console"),
    }
}

fn pretty_model_name(id: &str) -> String {
    let last = id.rsplit('/').next().unwrap_or(id);
    let last = last.split(':').next().unwrap_or(last);
    last.split(['-', '_'])
        .map(|w| {
            if w.is_empty() {
                return String::new();
            }
            let mut chars = w.chars();
            let first = chars.next().unwrap().to_uppercase().collect::<String>();
            let mut rest: String = chars.collect();
            // size suffix like 70b -> 70B
            if rest.ends_with('b') && w.chars().take(w.len() - 1).all(|c| c.is_ascii_digit() || c == '.') {
                rest.pop();
                rest.push('B');
            }
            first + &rest
        })
        .collect::<Vec<_>>()
        .join(" ")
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

#[derive(Default, Clone)]
struct LocalUsage {
    days: std::collections::HashMap<String, std::collections::HashMap<String, u64>>,
    recent: std::collections::HashMap<String, Vec<i64>>,
}

fn usage_path() -> PathBuf {
    PathBuf::from(home()).join(".kd_ai").join("usage_local.json")
}

fn load_usage() -> LocalUsage {
    let mut u = LocalUsage::default();
    if let Ok(content) = std::fs::read_to_string(usage_path()) {
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(&content) {
            if let Some(days) = v.get("days").and_then(|d| d.as_object()) {
                for (day, provs) in days {
                    if let Some(po) = provs.as_object() {
                        let mut m = std::collections::HashMap::new();
                        for (pid, n) in po {
                            if let Some(n) = n.as_u64() {
                                m.insert(pid.clone(), n);
                            }
                        }
                        u.days.insert(day.clone(), m);
                    }
                }
            }
            if let Some(rec) = v.get("recent").and_then(|d| d.as_object()) {
                for (pid, arr) in rec {
                    if let Some(a) = arr.as_array() {
                        u.recent.insert(
                            pid.clone(),
                            a.iter().filter_map(|x| x.as_i64()).collect(),
                        );
                    }
                }
            }
        }
    }
    u
}

fn bump_usage(provider: &str) {
    let mut u = load_usage();
    let now = now_epoch();
    let today = today_str(now);
    *u.days.entry(today).or_default().entry(provider.to_string()).or_insert(0) += 1;
    let v = u.recent.entry(provider.to_string()).or_default();
    v.push(now);
    v.retain(|&t| t > now - 120);
    let val = serde_json::json!({
        "days": u.days.iter().map(|(d, m)| (d.as_str(), serde_json::to_value(m).unwrap_or(serde_json::json!({})))).collect::<std::collections::HashMap<_, _>>(),
        "recent": u.recent,
    });
    if let Some(dir) = usage_path().parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Ok(txt) = serde_json::to_string(&val) {
        let _ = std::fs::write(usage_path(), txt);
    }
}

fn limit_row(ui: &mut Ui, label: &str, value: String, frac: Option<f64>, color: Color32) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).size(12.0).color(C_MUTED));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(mono(value, 11.0, C_TEXT));
        });
    });
    usage_bar(ui, frac.unwrap_or(0.0), ui.available_width(), color);
    ui.add_space(2.0);
}

fn usage_bar(ui: &mut Ui, frac: f64, width: f32, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 10.0), Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::same(5), Color32::from_rgb(0x2E, 0x3A, 0x42));
    let color = if frac > 0.9 { C_RED } else if frac > 0.7 && color == C_PRIMARY { C_AMBER } else { color };
    let filled = egui::Rect::from_min_size(rect.min, Vec2::new(rect.width() * (frac as f32).clamp(0.0, 1.0), rect.height()));
    if filled.width() > 2.0 {
        p.rect_filled(filled, CornerRadius::same(5), color);
    }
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

fn mask_key(v: &str) -> String {
    if v.chars().count() <= 8 {
        "••••••••".to_string()
    } else {
        let first: String = v.chars().take(4).collect();
        let last: String = v.chars().rev().take(3).collect::<Vec<_>>().into_iter().rev().collect();
        format!("{}…{}", first, last)
    }
}

// ---------------------------------------------------------------- app

struct KdApp {
    states: HashMap<String, ProviderState>,
    selected: usize,
    tab: Tab,
    search: String,
    selected_model: Option<String>,
    keys: Vec<(String, String)>,
    key_input: String,
    message: Option<(String, bool)>,
    current_model: String,
    or_usage: Option<(String, Option<f64>)>,
    rx: Receiver<Msg>,
    tx: Sender<Msg>,
    started: bool,
    show_key: bool,
    copied_at: Option<std::time::Instant>,
    test_pending: Option<String>,
    zoom: f32,
    easy_running: bool,
    easy_summary: Option<String>,
    all_providers: bool,
    selected_provider: Option<String>,
    key_expanded: bool,
    fonts_set: bool,
    usage_local: LocalUsage,
    recents: Vec<String>,
    search_all: String,
}

impl Default for KdApp {
    fn default() -> Self {
        let (tx, rx) = channel::<Msg>();
        let keys = load_keys();
        let app = KdApp {
            states: HashMap::new(),
            selected: 0,
            tab: Tab::Home,
            search: String::new(),
            selected_model: None,
            keys: keys.clone(),
            key_input: String::new(),
            message: None,
            current_model: current_model(),
            or_usage: None,
            rx,
            tx,
            started: false,
            show_key: false,
            copied_at: None,
            test_pending: None,
            zoom: load_zoom(),
            easy_running: false,
            easy_summary: None,
            all_providers: false,
            selected_provider: None,
            key_expanded: false,
            fonts_set: false,
            usage_local: load_usage(),
            recents: load_recents(),
            search_all: String::new(),
        };
        refresh_all(keys, app.tx.clone());
        app
    }
}

impl KdApp {
    fn def(&self) -> &'static Def {
        &DEFS[self.selected.min(DEFS.len() - 1)]
    }

    fn state(&self, id: &str) -> Option<&ProviderState> {
        self.states.get(id)
    }

    /// Provider of the currently selected model (falls back to the
    /// Models-page provider). Lets global-search selections install
    /// against the right provider.
    fn selected_def(&self) -> &'static Def {
        self.selected_provider
            .as_ref()
            .and_then(|pid| DEFS.iter().find(|d| d.id == pid.as_str()))
            .unwrap_or_else(|| self.def())
    }

    fn do_install(&mut self) {
        let def = self.selected_def();
        let Some(model) = self.selected_model.clone() else { return };
        let all_models = self.state(def.id).map(|s| s.models.clone()).unwrap_or_default();
        match install_to_opencode(def, &model, &all_models) {
            Ok(mref) => {
                push_recent(&mref);
                self.recents = load_recents();
                self.current_model = mref.clone();
                self.message = Some((format!("Installed to OpenCode: {} — press /models in OpenCode", mref), true));
            }
            Err(e) => self.message = Some((format!("Install failed: {}", e), false)),
        }
    }

    /// One-click easy setup: run the kd_ai CLI's `setup` (binds every free
    /// provider with a stored key and syncs all free models into OpenCode).
    fn start_easy_setup(&mut self) {
        if self.easy_running {
            return;
        }
        self.easy_running = true;
        self.easy_summary = None;
        self.message = Some(("Easy setup running — binding free providers & syncing models into OpenCode…".to_string(), true));
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let mut candidates: Vec<PathBuf> = Vec::new();
            if let Ok(exe) = std::env::current_exe() {
                if let Some(dir) = exe.parent() {
                    candidates.push(dir.join("kd_ai"));
                }
            }
            candidates.push(PathBuf::from(home()).join(".local").join("bin").join("kd_ai"));
            candidates.push(PathBuf::from("kd_ai"));
            for cand in &candidates {
                let located = if cand.components().count() > 1 {
                    cand.exists()
                } else {
                    std::env::var("PATH")
                        .map(|p| p.split(':').any(|d| PathBuf::from(d).join("kd_ai").exists()))
                        .unwrap_or(false)
                };
                if !located {
                    continue;
                }
                match Command::new(cand).arg("setup").output() {
                    Ok(out) => {
                        let text = String::from_utf8_lossy(&out.stdout).to_string();
                        // plain-language summary of what setup actually did
                        let done_line = text
                            .lines()
                            .find(|l| l.contains("setup done"))
                            .map(|l| l.trim().to_string())
                            .unwrap_or_else(|| "providers synced".to_string());
                        let active_line = text
                            .lines()
                            .find(|l| l.contains("active model:"))
                            .map(|l| l.trim().to_string())
                            .unwrap_or_default();
                        let tail = if active_line.is_empty() {
                            done_line
                        } else {
                            format!("{} · {}", done_line, active_line)
                        };
                        let _ = tx.send(Msg::EasySetupDone(out.status.success(), tail));
                        return;
                    }
                    Err(e) => {
                        let _ = tx.send(Msg::EasySetupDone(false, e.to_string()));
                        return;
                    }
                }
            }
            let _ = tx.send(Msg::EasySetupDone(
                false,
                "kd_ai CLI not found next to this app — run ./install.sh once, then try again".to_string(),
            ));
        });
    }

    fn save_key(&mut self) {
        let def = self.def();
        if def.env.is_empty() {
            self.message = Some(("This provider needs no key.".to_string(), false));
            return;
        }
        let val = self.key_input.trim().to_string();
        if val.is_empty() {
            self.message = Some(("Paste a key first.".to_string(), false));
            return;
        }
        if let Some(slot) = self.keys.iter_mut().find(|(k, _)| k == def.env) {
            slot.1 = val;
        } else {
            self.keys.push((def.env.to_string(), val));
        }
        save_keys(&self.keys);
        self.key_input.clear();
        self.message = Some((format!("Saved {} ✓ — click Easy setup on Home to bind it to OpenCode", def.env), true));
        self.refresh();
    }

    fn remove_key(&mut self) {
        let def = self.def();
        self.keys.retain(|(k, _)| k != def.env);
        save_keys(&self.keys);
        self.states.remove(def.id);
        self.message = Some((format!("Removed {}", def.env), true));
        self.refresh();
    }

    fn start_update(&mut self) {
        self.message = Some(("Updating… (git pull + rebuild can take a minute)".to_string(), true));
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let mut repo: Option<PathBuf> = None;
            let meta = PathBuf::from(home()).join(".kd_ai").join("install.json");
            if let Ok(content) = std::fs::read_to_string(&meta) {
                if let Ok(v) = serde_json::from_str::<serde_json::Value>(&content) {
                    if let Some(d) = v.get("repo_dir").and_then(|x| x.as_str()) {
                        repo = Some(PathBuf::from(d));
                    }
                }
            }
            let repo = repo.unwrap_or_else(|| PathBuf::from(home()).join("Project").join("kd_ai"));
            let script = repo.join("install.sh");
            if !script.exists() {
                let _ = tx.send(Msg::UpdateDone(false, format!("install.sh not found in {}", repo.display())));
                return;
            }
            match Command::new("bash").arg(&script).arg("--update").current_dir(&repo).output() {
                Ok(out) => {
                    let tail = String::from_utf8_lossy(&out.stdout).lines().rev().take(3).collect::<Vec<_>>().join(" | ");
                    let _ = tx.send(Msg::UpdateDone(out.status.success(), tail));
                }
                Err(e) => {
                    let _ = tx.send(Msg::UpdateDone(false, e.to_string()));
                }
            }
        });
    }

    fn start_live_limits(&mut self) {
        let def = self.selected_def();
        let model = self
            .selected_model
            .clone()
            .or_else(|| self.state(def.id).and_then(|st| st.models.first().map(|m| m.id.clone())));
        let Some(model) = model else {
            self.message = Some(("Load models first (Refresh), then check live limits.".to_string(), false));
            return;
        };
        if def.base.is_empty() {
            self.message = Some(("This provider has no base URL yet (set one in API Keys).".to_string(), false));
            return;
        }
        let key = if def.env.is_empty() {
            String::new()
        } else {
            match key_for(&self.keys, def.env) {
                Some(k) => k,
                None => {
                    self.message = Some(("Add an API key first (API Keys tab).".to_string(), false));
                    return;
                }
            }
        };
        self.message = Some((format!("Checking live limits via {}…", model), true));
        spawn_live_limits(def, model, key, self.keys.clone(), self.tx.clone());
    }

    fn test_connection(&mut self, candidate: String) {
        let def = self.def();
        if candidate.is_empty() {
            self.message = Some(("Paste a key first, or save a key below.".to_string(), false));
            return;
        }
        self.test_pending = Some(def.id.to_string());
        self.message = Some(("Testing connection…".to_string(), true));
        spawn_provider_fetch(def, candidate, self.keys.clone(), self.tx.clone());
    }

    fn refresh(&mut self) {
        self.states.clear();
        self.or_usage = None;
        refresh_all(self.keys.clone(), self.tx.clone());
    }
}

impl eframe::App for KdApp {
    fn update(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        if !self.fonts_set {
            setup_fonts(ctx);
            self.fonts_set = true;
        }
        ctx.set_zoom_factor(self.zoom);
        // drain background results
        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                Msg::LiveLimits(id, headers) => {
                    let n = headers.len();
                    if let Some(st) = self.states.get_mut(&id) {
                        st.live = headers;
                    }
                    self.usage_local = load_usage();
                    self.message = Some((
                        if n > 0 {
                            format!("Live limits updated ({} headers)", n)
                        } else {
                            "No rate-limit headers returned by this provider".to_string()
                        },
                        n > 0,
                    ));
                }
                Msg::ProviderData(id, ok, models, latency) => {
                    let n = models.len();
                    if self.test_pending.as_deref() == Some(id.as_str()) {
                        self.test_pending = None;
                        self.message = Some((
                            if ok {
                                format!("Connection OK ✓ ({} models)", n)
                            } else {
                                "Connection failed — check the key".to_string()
                            },
                            ok,
                        ));
                    }
                    self.usage_local = load_usage();
                    let old_live = self.states.get(&id).map(|st| st.live.clone()).unwrap_or_default();
                    self.states.insert(id, ProviderState { status: Some(ok), models, latency_ms: Some(latency), live: old_live });
                }
                Msg::Usage(u) => self.or_usage = u,
                Msg::UpdateDone(ok, tail) => {
                    self.message = Some((
                        if ok {
                            "Updated ✓ — restart kd Free AI to load the new version".to_string()
                        } else {
                            format!("Update failed: {}", tail)
                        },
                        ok,
                    ));
                }
                Msg::EasySetupDone(ok, tail) => {
                    self.easy_running = false;
                    if ok {
                        self.easy_summary = Some(tail.clone());
                    }
                    self.current_model = current_model();
                    self.message = Some((
                        if ok {
                            format!("Easy setup done ✓ {} — open OpenCode and press /models", tail)
                        } else {
                            format!("Easy setup failed: {}", tail)
                        },
                        ok,
                    ));
                    self.refresh();
                }
            }
        }
        if !self.started {
            self.started = true;
        }
        // keyboard shortcuts: Ctrl/Cmd+1..3 switch tabs (accessibility)
        let (t1, t2, t3) = ctx.input(|i| {
            let m = i.modifiers.ctrl || i.modifiers.command;
            (
                m && i.key_pressed(egui::Key::Num1),
                m && i.key_pressed(egui::Key::Num2),
                m && i.key_pressed(egui::Key::Num3),
            )
        });
        if t1 {
            self.tab = Tab::Home;
        } else if t2 {
            self.tab = Tab::Models;
        } else if t3 {
            self.tab = Tab::Keys;
        }
        draw_background(ctx);
        let screen_w = ctx.input(|i| i.screen_rect.width());

        // ---- top bar (Frosted Glacier) ----
        egui::TopBottomPanel::top("top")
            .frame(
                Frame::new()
                    .fill(Color32::from_rgba_premultiplied(23, 28, 32, 190))
                    .stroke(Stroke::new(1.0_f32, Color32::from_rgba_premultiplied(62, 72, 79, 140)))
                    .inner_margin(Margin::symmetric(24, 10)),
            )
            .show(ctx, |ui| {
                let avail = ui.available_width();
                let wide = avail > 1380.0;
                let nav = |ui: &mut Ui, current: &Tab| -> Option<Tab> {
                    let mut clicked = None;
                    Frame::new()
                        .fill(Color32::from_rgba_premultiplied(27, 32, 36, 170))
                        .stroke(Stroke::new(1.0_f32, Color32::from_rgba_premultiplied(62, 72, 79, 140)))
                        .corner_radius(CornerRadius::same(255))
                        .inner_margin(Margin::symmetric(4, 4))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                let items = if screen_w < 640.0 {
                                    [
                                        ("Home", Tab::Home),
                                        ("Models", Tab::Models),
                                        ("Keys", Tab::Keys),
                                    ]
                                } else {
                                    [
                                        ("Home", Tab::Home),
                                        ("Models", Tab::Models),
                                        ("API Keys", Tab::Keys),
                                    ]
                                };
                                for (label, tab) in items {
                                    let active = *current == tab;
                                    let txt = RichText::new(label).size(13.0)
                                        .color(if active { C_ON_PRIMARY } else { C_MUTED });
                                    let btn = egui::Button::new(txt)
                                        .fill(if active { C_PRIMARY } else { Color32::TRANSPARENT })
                                        .corner_radius(CornerRadius::same(20));
                                    if ui.add(btn).clicked() {
                                        clicked = Some(tab);
                                    }
                                }
                            });
                        });
                    clicked
                };
                let right_group = |ui: &mut Ui, current: &str| -> (bool, bool, bool, i32) {
                    let mut refresh = false;
                    let mut copied = false;
                    let mut update = false;
                    let mut zoom_delta: i32 = 0;
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if pill_secondary(ui, "⟳ Refresh") {
                            refresh = true;
                        }
                        if pill_secondary(ui, "Update") {
                            update = true;
                        }
                        // text-size zoom (bigger text = bigger click targets)
                        if avail >= 900.0 {
                            if pill_secondary(ui, "A+") {
                                zoom_delta = 1;
                            }
                            if pill_secondary(ui, "A−") {
                                zoom_delta = -1;
                            }
                        }
                        // phone widths: hide the model chip (it crowds out
                        // the title; the active model is on the Home hero)
                        if screen_w >= 640.0 {
                            let chip_text = if avail < 900.0 { current.to_string() } else { format!("path: {}", current) };
                            let chip = egui::Button::new(mono(chip_text, 12.0, C_PRIMARY))
                                .fill(Color32::from_rgba_premultiplied(27, 32, 36, 180))
                                .stroke(Stroke::new(1.0_f32, Color32::from_rgba_premultiplied(62, 72, 79, 140)))
                                .corner_radius(CornerRadius::same(255));
                            if ui.add(chip).clicked() {
                                copied = true;
                            }
                        }
                    });
                    (refresh, copied, update, zoom_delta)
                };
                if wide {
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.label(head("kd Free AI", 19.0, C_TEXT));
                            ui.label(
                                RichText::new("free AI providers · keys · models · limits · OpenCode")
                                    .size(12.0)
                                    .color(C_MUTED),
                            );
                        });
                        ui.add_space(28.0);
                        if let Some(t) = nav(ui, &self.tab) {
                            self.tab = t;
                        }
                        let (refresh, copied, update, zoom_delta) = right_group(ui, &self.current_model.clone());
                        if update {
                            self.start_update();
                        }
                        if copied {
                            ui.ctx().copy_text(self.current_model.clone());
                            self.message = Some((format!("Copied {}", self.current_model), true));
                        }
                        if refresh {
                            self.refresh();
                        }
                        if zoom_delta != 0 {
                            self.zoom = (self.zoom + 0.1 * zoom_delta as f32).clamp(0.8, 1.6);
                            save_zoom(self.zoom);
                            self.message = Some((format!("Zoom {:.0}%", self.zoom * 100.0), true));
                        }
                    });
                } else {
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.label(head("kd Free AI", 19.0, C_TEXT));
                            if avail > 900.0 {
                                ui.label(
                                    RichText::new("free AI providers · keys · models · limits · OpenCode")
                                        .size(12.0)
                                        .color(C_MUTED),
                                );
                            }
                        });
                        let (refresh, copied, update, zoom_delta) = right_group(ui, &self.current_model.clone());
                        if update {
                            self.start_update();
                        }
                        if copied {
                            ui.ctx().copy_text(self.current_model.clone());
                            self.message = Some((format!("Copied {}", self.current_model), true));
                        }
                        if refresh {
                            self.refresh();
                        }
                        if zoom_delta != 0 {
                            self.zoom = (self.zoom + 0.1 * zoom_delta as f32).clamp(0.8, 1.6);
                            save_zoom(self.zoom);
                            self.message = Some((format!("Zoom {:.0}%", self.zoom * 100.0), true));
                        }
                    });
                    ui.add_space(8.0);
                    if let Some(t) = nav(ui, &self.tab) {
                        self.tab = t;
                    }
                }
            });

        // ---- center ----
        egui::CentralPanel::default()
            .frame(
                Frame::new()
                    .fill(Color32::from_rgb(0x15, 0x1C, 0x21))
                    .corner_radius(CornerRadius::same(20))
                    .inner_margin(Margin::same(14))
                    .stroke(Stroke::new(1.0_f32, Color32::from_rgba_premultiplied(62, 72, 79, 160))),
            )
            .show(ctx, |ui| {
                if let Some((msg, ok)) = &self.message {
                    ui.label(RichText::new(msg).size(13.0).color(if *ok { C_GREEN } else { C_RED }));
                    ui.add_space(6.0);
                }

                match self.tab.clone() {
                    Tab::Home => self.ui_home(ui),
                    Tab::Models => self.ui_models(ui),
                    Tab::Keys => self.ui_keys(ui),
                }
            });

        ctx.request_repaint_after(std::time::Duration::from_millis(300));
    }
}

impl KdApp {
    fn ui_home(&mut self, ui: &mut Ui) {
        // ---- state for the guided steps ----
        let healthy_count = DEFS
            .iter()
            .filter(|d| matches!(self.state(d.id).and_then(|s| s.status), Some(true)))
            .count();
        let total_models: usize = DEFS
            .iter()
            .map(|d| self.state(d.id).map(|s| s.models.len()).unwrap_or(0))
            .sum();
        let cur = self.current_model.clone();
        let (cur_provider, cur_model_id) = match cur.split_once('/') {
            Some((p, m)) => (p.to_string(), m.to_string()),
            None => (String::new(), cur.clone()),
        };
        let cur_ctx = DEFS
            .iter()
            .find(|d| d.id == cur_provider)
            .and_then(|d| self.state(d.id))
            .and_then(|st| st.models.iter().find(|m| m.id == cur_model_id))
            .and_then(|m| m.context);
        let has_keys = !self.keys.is_empty();
        let n_keys = self.keys.len();
        let configured_ok = cur.contains('/') && !cur.ends_with("/default") && cur != "none";
        let loaded_ids: Vec<&'static Def> = DEFS
            .iter()
            .filter(|d| self.state(d.id).map(|s| s.status.is_some()).unwrap_or(false))
            .collect();
        let usage_amt = self
            .or_usage
            .as_ref()
            .map(|(l, _)| l.split(" used").next().unwrap_or("").trim().to_string())
            .unwrap_or_default();
        let easy_summary = self.easy_summary.clone();
        let easy_running = self.easy_running;

        ScrollArea::vertical().id_salt("home_page").show(ui, |ui| {
            ui.label(head("Free AI models for OpenCode", 22.0, C_TEXT));
            ui.label(
                RichText::new("Three steps: add a free key → Easy setup → pick a model. No credit card, nothing to pay for.")
                    .size(13.0)
                    .color(C_MUTED),
            );
            ui.add_space(14.0);

            // active model strip
            glass_card(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(RichText::new("ACTIVE MODEL IN OPENCODE").size(11.0).strong().color(C_PRIMARY));
                        if configured_ok {
                            ui.label(head(pretty_model_name(&cur_model_id), 17.0, C_TEXT));
                            let sub = format!(
                                "{}{}",
                                cur,
                                cur_ctx.map(|c| format!(" · {} tok", fmt_num(c))).unwrap_or_default()
                            );
                            ui.add(egui::Label::new(mono(sub, 12.0, C_MUTED)).truncate());
                        } else {
                            ui.label(head("Not set yet", 17.0, C_TEXT));
                            ui.label(
                                RichText::new("Finish step 2 (Easy setup) and a free model becomes active automatically.")
                                    .size(12.0)
                                    .color(C_MUTED),
                            );
                        }
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if configured_ok && pill_secondary(ui, "Copy model ID") {
                            ui.ctx().copy_text(cur.clone());
                            self.message = Some((format!("Copied {}", cur), true));
                        }
                    });
                });
            });
            ui.add_space(14.0);

            // ---- the 3 steps (one obvious action each) ----
            let render_step = |ui: &mut Ui, num: &str, title: &str, done: bool, body: &str, btn: &str, running: bool| -> Option<u8> {
                let mut act: Option<u8> = None;
                glass_card(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.label(mono(num, 20.0, if done { C_GREEN } else { C_PRIMARY }));
                        ui.label(head(title, 15.0, C_TEXT));
                    });
                    ui.add_space(4.0);
                    ui.label(RichText::new(body.to_string()).size(12.0).color(C_MUTED));
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if running {
                                ui.horizontal(|ui| {
                                    ui.spinner();
                                    ui.label(RichText::new("running…").color(C_MUTED));
                                });
                            } else if pill_primary(ui, btn) {
                                act = Some(1);
                            }
                        });
                    });
                });
                act
            };
            let step1_body = if has_keys {
                format!("✓ {} key(s) saved on this device.", n_keys)
            } else {
                "Free signup, no credit card. Groq, Google, OpenRouter and Felo are fastest to start.".to_string()
            };
            let step2_body = easy_summary
                .clone()
                .unwrap_or_else(|| "One click: binds every free provider and syncs all free models into OpenCode.".to_string());
            let step3_body = if configured_ok {
                "Open OpenCode and press /models — or switch models here anytime."
            } else {
                "After step 2, browse free models and click “Set Active” on any of them."
            };
            let mut action: Option<u8> = None;
            if ui.available_width() < 900.0 {
                if let Some(a) = render_step(ui, "1", "Add a free key", has_keys, &step1_body, if has_keys { "Manage keys" } else { "Add free keys" }, false) {
                    action = Some(a);
                }
                ui.add_space(10.0);
                if let Some(a) = render_step(ui, "2", "Easy setup", configured_ok, &step2_body, "Easy setup", easy_running) {
                    action = Some(a + 10);
                }
                ui.add_space(10.0);
                if let Some(a) = render_step(ui, "3", "Pick a model", configured_ok, step3_body, "Browse models", false) {
                    action = Some(a + 20);
                }
            } else {
                ui.columns(3, |cols| {
                    if let Some(a) = render_step(&mut cols[0], "1", "Add a free key", has_keys, &step1_body, if has_keys { "Manage keys" } else { "Add free keys" }, false) {
                        action = Some(a);
                    }
                    if let Some(a) = render_step(&mut cols[1], "2", "Easy setup", configured_ok, &step2_body, "Easy setup", easy_running) {
                        action = Some(a + 10);
                    }
                    if let Some(a) = render_step(&mut cols[2], "3", "Pick a model", configured_ok, step3_body, "Browse models", false) {
                        action = Some(a + 20);
                    }
                });
            }
            match action {
                Some(1) => self.tab = Tab::Keys,
                Some(11) => self.start_easy_setup(),
                Some(21) => {
                    self.all_providers = false;
                    self.tab = Tab::Models;
                }
                _ => {}
            }
            ui.add_space(14.0);

            // recent models (one-click reinstall)
            if !self.recents.is_empty() {
                let recents = self.recents.clone();
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new("Recent:").size(12.0).color(C_MUTED));
                    for r in &recents {
                        let chip = egui::Button::new(mono(r.clone(), 11.0, C_PRIMARY))
                            .fill(Color32::from_rgba_premultiplied(27, 32, 36, 200))
                            .stroke(Stroke::new(1.0_f32, C_OUTLINE_VAR))
                            .corner_radius(CornerRadius::same(255));
                        if ui.add(chip).clicked() {
                            if let Some((pid, mid)) = r.split_once('/') {
                                if let Some(d) = DEFS.iter().find(|d| d.id == pid) {
                                    let all_models = self.state(d.id).map(|s| s.models.clone()).unwrap_or_default();
                                    match install_to_opencode(d, mid, &all_models) {
                                        Ok(mref) => {
                                            push_recent(&mref);
                                            self.recents = load_recents();
                                            self.current_model = mref.clone();
                                            self.message = Some((format!("Installed to OpenCode: {} — press /models in OpenCode", mref), true));
                                        }
                                        Err(e) => {
                                            self.message = Some((format!("Install failed: {}", e), false));
                                        }
                                    }
                                }
                            }
                        }
                    }
                });
                ui.add_space(12.0);
            }

            // status strip (glanceable)
            glass_card(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new("●").size(12.0).color(if healthy_count > 0 { C_GREEN } else { C_AMBER }));
                    let mut line = format!(
                        "{}/{} providers connected · {} models loaded · {} key(s) saved",
                        healthy_count,
                        DEFS.len(),
                        total_models,
                        n_keys
                    );
                    if !usage_amt.is_empty() {
                        line.push_str(&format!(" · OpenRouter {} used · free tier", usage_amt));
                    }
                    ui.label(mono(line, 11.0, C_MUTED));
                });
            });
            ui.add_space(14.0);

            // connected providers + opencode profile
            if ui.available_width() < 900.0 {
                self.connected_providers_card(ui, &loaded_ids, &usage_amt);
                ui.add_space(12.0);
                self.opencode_profile_card(ui, &cur_provider, &cur_model_id, &cur);
            } else {
                ui.columns(2, |cols| {
                    self.connected_providers_card(&mut cols[0], &loaded_ids, &usage_amt);
                    self.opencode_profile_card(&mut cols[1], &cur_provider, &cur_model_id, &cur);
                });
            }
        });
    }

    fn connected_providers_card(&mut self, ui: &mut Ui, loaded_ids: &[&'static Def], usage_amt: &str) {
        glass_card(ui, |ui| {
            ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.label(head("Connected Providers", 15.0, C_TEXT));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui.selectable_label(false, RichText::new(format!("View all {}", DEFS.len())).color(C_PRIMARY)).clicked() {
                                self.tab = Tab::Models;
                            }
                        });
                    });
                    ui.separator();
                    if loaded_ids.is_empty() {
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.label(RichText::new("Loading providers…").color(C_MUTED));
                        });
                    } else {
                        for d in loaded_ids {
                            let (ok, count) = {
                                let st = self.state(d.id).unwrap();
                                (st.status.unwrap_or(false), st.models.len())
                            };
                            let extra = if d.id == "openrouter" && !usage_amt.is_empty() {
                                format!(" · {} used", usage_amt)
                            } else {
                                String::new()
                            };
                            ui.horizontal(|ui| {
                                ui.vertical(|ui| {
                                    if ui.selectable_label(false, head(d.name, 15.0, C_TEXT)).clicked() {
                                        if let Some(i) = DEFS.iter().position(|x| x.id == d.id) {
                                            self.selected = i;
                                        }
                                        self.selected_model = None;
                                        self.key_input.clear();
                                        self.tab = Tab::Models;
                                    }
                                    ui.label(mono(format!("{} models{}", count, extra), 11.0, C_MUTED));
                                });
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    ui.label(mono(if ok { "OK" } else { "FAIL" }, 12.0, if ok { C_GREEN } else { C_RED }));
                                });
                            });
                            ui.separator();
                        }
                    }
        });
    }

    fn opencode_profile_card(&mut self, ui: &mut Ui, cur_provider: &str, cur_model_id: &str, cur: &str) {
        let json_text = format!(
            "{{\n  \"provider\": \"{}\",\n  \"model\": \"{}\",\n  \"enforce_free_tier\": true\n}}",
            cur_provider, cur_model_id
        );
        glass_card(ui, |ui| {
            ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.label(head("OpenCode Profile", 15.0, C_TEXT));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.add(egui::Label::new(mono(cur, 11.0, C_PRIMARY)).truncate());
                        });
                    });
                    ui.add_space(6.0);
                    Frame::new()
                        .fill(Color32::from_rgb(0x0A, 0x0F, 0x12))
                        .stroke(Stroke::new(1.0_f32, Color32::from_rgba_premultiplied(62, 72, 79, 120)))
                        .corner_radius(CornerRadius::same(10))
                        .inner_margin(Margin::same(12))
                        .show(ui, |ui| {
                            ui.label(mono(json_text.clone(), 12.0, C_TEXT));
                        });
                    ui.add_space(10.0);
                    let copied_recent = self
                        .copied_at
                        .map(|t| t.elapsed() < std::time::Duration::from_secs(2))
                        .unwrap_or(false);
                    let label = if copied_recent { "Copied ✓" } else { "Copy OpenCode Config" };
                    if pill_secondary(ui, label) {
                        ui.ctx().copy_text(json_text.clone());
                        self.copied_at = Some(std::time::Instant::now());
                    }
                    ui.label(RichText::new("Live values from your OpenCode config.").size(11.0).color(C_MUTED));
        });
    }

    fn model_list_widget(&mut self, ui: &mut Ui, items: &[(&'static Def, ModelInfo)], max_height: Option<f32>, show_provider: bool, has_key: bool, searching: bool) -> Option<String> {
        let mut clicked: Option<String> = None;
        glass_card(ui, |ui| {
            ui.set_width(ui.available_width());
            if items.is_empty() {
                ui.vertical_centered(|ui| {
                    ui.add_space(28.0);
                    if searching {
                        ui.label(head("No models match", 15.0, C_TEXT));
                        ui.label(RichText::new("Try a different search.").size(12.0).color(C_MUTED));
                        ui.add_space(10.0);
                        if pill_primary(ui, "Clear search") {
                            clicked = Some("\u{1}clearsearch".to_string());
                        }
                    } else {
                        ui.label(RichText::new("🔑").size(28.0).color(C_OUTLINE));
                        ui.label(head("No models loaded yet", 15.0, C_TEXT));
                        ui.label(RichText::new("Press Refresh to fetch endpoints, or add an API key for this provider.").size(12.0).color(C_MUTED));
                        ui.add_space(10.0);
                        if has_key {
                            ui.horizontal(|ui| {
                                ui.spinner();
                                ui.label(RichText::new("loading models…").color(C_MUTED));
                            });
                            ui.add_space(6.0);
                            if pill_secondary(ui, "Refresh models") {
                                clicked = Some("\u{1}refresh".to_string());
                            }
                        } else if pill_primary(ui, "Add a free API key") {
                            clicked = Some("\u{1}addkey".to_string());
                        }
                    }
                    ui.add_space(28.0);
                });
            } else {
                let mut area = ScrollArea::vertical().id_salt("models");
                if let Some(h) = max_height {
                    area = area.max_height(h);
                }
                area.show(ui, |ui| {
                    for (idx, (def, m)) in items.iter().enumerate() {
                        if idx > 0 {
                            ui.separator();
                        }
                        let is_selected = self.selected_provider.as_deref() == Some(def.id)
                            && self.selected_model.as_deref() == Some(m.id.as_str());
                        let is_active = self.current_model == format!("{}/{}", def.id, m.id);
                        let fill = if is_selected {
                            Color32::from_rgb(0x25, 0x2B, 0x2E)
                        } else {
                            Color32::TRANSPARENT
                        };
                        Frame::new()
                            .fill(fill)
                            .corner_radius(CornerRadius::same(0))
                            .inner_margin(Margin::symmetric(16, 12))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    ui.vertical(|ui| {
                                        let nm = pretty_model_name(&m.id);
                                        let t = RichText::new(nm)
                                            .size(15.0)
                                            .strong()
                                            .color(if is_selected { C_PRIMARY } else { C_TEXT });
                                        if ui.selectable_label(false, t).clicked() {
                                            clicked = Some(format!("\u{1}sel:{}\u{1}{}", def.id, m.id));
                                        }
                                        let sub = if show_provider {
                                            format!("{} · {}", m.id, def.name)
                                        } else {
                                            m.id.clone()
                                        };
                                        ui.label(mono(sub, 11.0, C_MUTED));
                                    });
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        if let Some(c) = m.context {
                                            ui.label(mono(format!("{} tok", fmt_num(c)), 11.0, C_OUTLINE));
                                        }
                                        if is_active {
                                            ui.label(mono("● in OpenCode", 11.0, C_GREEN));
                                        }
                                    });
                                });
                            });
                    }
                });
            }
        });
        clicked
    }

    fn model_details_widget(&mut self, ui: &mut Ui, models: &[ModelInfo], def: &Def, status_opt: Option<bool>, latency_ms: Option<u64>, live: &[(String, String)]) -> Option<String> {
        let mut clicked: Option<String> = None;
        glass_card(ui, |ui| {
            ui.set_width(ui.available_width());
            let sel = self
                .selected_model
                .clone()
                .and_then(|sid| models.iter().find(|m| m.id == sid).cloned());
            match sel {
                Some(m) => {
                    // header: tag + status
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(format!("{} · FREE TIER", def.id.to_uppercase()))
                                .size(11.0)
                                .strong()
                                .color(C_PRIMARY),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let (txt, col) = match status_opt {
                                Some(true) => ("Online", C_GREEN),
                                Some(false) => ("Unreachable", C_RED),
                                None => ("Loading", C_WARN),
                            };
                            ui.label(mono(txt, 11.0, col));
                        });
                    });
                    ui.label(head(pretty_model_name(&m.id), 18.0, C_TEXT));
                    ui.label(mono(m.id.clone(), 11.0, C_MUTED));
                    ui.separator();
                    // limits (local estimates + real openrouter spend)
                    let (rpm_lim, rpd_lim, summary) = rate_for(def.id);
                    let now = now_epoch();
                    let local_rpm = self
                        .usage_local
                        .recent
                        .get(def.id)
                        .map(|v| v.iter().filter(|&&t| t > now - 60).count())
                        .unwrap_or(0);
                    let today = today_str(now);
                    let local_rpd = self
                        .usage_local
                        .days
                        .get(&today)
                        .and_then(|d| d.get(def.id))
                        .copied()
                        .unwrap_or(0);
                    let rpm_frac = rpm_lim.map(|lim| local_rpm as f64 / lim.max(1) as f64);
                    let rpd_frac = rpd_lim.map(|lim| local_rpd as f64 / lim.max(1) as f64);
                    let near = [rpm_frac, rpd_frac].iter().flatten().any(|f| *f > 0.8);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("LIMITS").size(11.0).strong().color(C_OUTLINE));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if near {
                                ui.label(mono("Near limit", 11.0, C_WARN));
                            } else {
                                ui.label(mono("Headroom OK", 11.0, C_GREEN));
                            }
                        });
                    });
                    limit_row(
                        ui,
                        "Requests / min",
                        match rpm_lim {
                            Some(lim) => format!("{} / {} RPM (local)", local_rpm, lim),
                            None => summary.to_string(),
                        },
                        rpm_frac,
                        C_PRIMARY,
                    );
                    limit_row(
                        ui,
                        "Daily requests",
                        match rpd_lim {
                            Some(lim) => format!("{} / {} RPD (local)", fmt_num(local_rpd), fmt_num(lim as u64)),
                            None => summary.to_string(),
                        },
                        rpd_frac,
                        C_GREEN,
                    );
                    if def.id == "openrouter" {
                        if let Some((line, frac)) = &self.or_usage {
                            limit_row(ui, "Spend", line.clone(), *frac, C_AMBER);
                        }
                    }
                    ui.separator();
                    // specs row
                    let ctx_s = m.context.map(|c| format!("{} tok", fmt_num(c))).unwrap_or_else(|| "? tok".into());
                    let lat_s = latency_ms.map(|l| format!("{} ms", l)).unwrap_or_else(|| "— ms".into());
                    let price_s = if m.price_in.is_empty() || m.price_in.parse::<f64>().map(|v| v == 0.0).unwrap_or(false) {
                        "free tier".to_string()
                    } else {
                        format!("in {}", m.price_in)
                    };
                    ui.horizontal(|ui| {
                        ui.label(mono(ctx_s, 11.0, C_MUTED));
                        ui.label(mono(lat_s, 11.0, C_MUTED));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.label(mono(price_s, 11.0, C_GREEN));
                        });
                    });
                    let mut extra_specs: Vec<String> = Vec::new();
                    if let Some(mo) = m.max_out {
                        extra_specs.push(format!("max out {}", fmt_num(mo)));
                    }
                    if !m.price_out.is_empty() && m.price_out.parse::<f64>().map(|v| v != 0.0).unwrap_or(false) {
                        extra_specs.push(format!("out {}", m.price_out));
                    }
                    if !m.owned_by.is_empty() {
                        extra_specs.push(format!("by {}", m.owned_by));
                    }
                    if !extra_specs.is_empty() {
                        ui.label(mono(extra_specs.join(" · "), 11.0, C_MUTED));
                    }
                    if !live.is_empty() {
                        ui.separator();
                        ui.label(RichText::new("LIVE HEADERS").size(11.0).strong().color(C_OUTLINE));
                        for (k, v) in live {
                            ui.horizontal(|ui| {
                                ui.label(mono(k.clone(), 11.0, C_MUTED));
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    ui.label(mono(v.clone(), 11.0, C_TEXT));
                                });
                            });
                        }
                    }
                    if self.current_model == format!("{}/{}", def.id, m.id) {
                        ui.add_space(4.0);
                        ui.label(RichText::new("✓ active in OpenCode").color(C_GREEN).strong());
                    }
                    if def.id == "pollinations" {
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new("Note: the anonymous tier caps prompts at ~16k characters — coding-agent prompts usually exceed this. Use another provider for agent work.")
                                .size(12.0)
                                .color(C_AMBER),
                        );
                    }
                    ui.separator();
                    let bw = ui.available_width();
                    if ui
                        .add(
                            egui::Button::new(RichText::new("Set Active in OpenCode").strong().color(C_ON_PRIMARY))
                                .fill(C_PRIMARY)
                                .corner_radius(CornerRadius::same(20))
                                .min_size(Vec2::new(bw, 38.0)),
                        )
                        .clicked()
                    {
                        clicked = Some(format!("\u{1}install:{}", m.id));
                    }
                    ui.add_space(6.0);
                    if ui
                        .add(
                            egui::Button::new(RichText::new("Copy Model ID").color(C_TEXT))
                                .fill(Color32::from_rgba_premultiplied(37, 43, 46, 220))
                                .stroke(Stroke::new(1.0_f32, C_OUTLINE_VAR))
                                .corner_radius(CornerRadius::same(20))
                                .min_size(Vec2::new(bw, 38.0)),
                        )
                        .clicked()
                    {
                        clicked = Some(format!("\u{1}copy:{}", m.id));
                    }
                    ui.add_space(6.0);
                    if pill_secondary(ui, "Check live limits") {
                        clicked = Some("\u{1}live".to_string());
                    }
                }
                None => {
                    ui.vertical_centered(|ui| {
                        ui.add_space(32.0);
                        ui.label(RichText::new("☝").size(28.0).color(C_OUTLINE));
                        ui.label(RichText::new("Pick a model from the list.").color(C_MUTED));
                        ui.add_space(32.0);
                    });
                }
            }
        });
        clicked
    }

    fn ui_models(&mut self, ui: &mut Ui) {
        ScrollArea::vertical().id_salt("models_page").show(ui, |ui| {
            // provider chips (big tap targets, status dot per provider)
            ScrollArea::horizontal().id_salt("provider_chips").max_height(48.0).show(ui, |ui| {
                ui.horizontal(|ui| {
                    if provider_chip(ui, "All providers", self.all_providers) {
                        self.all_providers = true;
                    }
                    ui.add_space(6.0);
                    for (i, def) in DEFS.iter().enumerate() {
                        let chosen = !self.all_providers && self.selected == i;
                        let dot_color = match self.state(def.id).and_then(|s| s.status) {
                            Some(true) => C_GREEN,
                            Some(false) => C_RED,
                            None => {
                                if def.env.is_empty() || key_for(&self.keys, def.env).is_some() {
                                    C_WARN
                                } else {
                                    C_OUTLINE
                                }
                            }
                        };
                        ui.label(RichText::new("●").size(11.0).color(dot_color));
                        if provider_chip(ui, def.name, chosen) {
                            self.all_providers = false;
                            self.selected = i;
                            self.selected_provider = Some(def.id.to_string());
                            self.selected_model = None;
                            self.key_input.clear();
                        }
                        ui.add_space(6.0);
                    }
                });
            });
            ui.add_space(10.0);

            // search (global in All mode, filter in single-provider mode)
            let searching = if self.all_providers {
                !self.search_all.trim().is_empty()
            } else {
                !self.search.trim().is_empty()
            };
            ui.horizontal(|ui| {
                ui.label(RichText::new("🔍").size(13.0).color(C_OUTLINE));
                let fw = (ui.available_width() - 24.0).max(160.0);
                let hint = if self.all_providers {
                    "Search all providers… e.g. llama"
                } else {
                    "Filter models… e.g. llama"
                };
                let field = if self.all_providers { &mut self.search_all } else { &mut self.search };
                ui.add(
                    egui::TextEdit::singleline(field)
                        .hint_text(hint)
                        .desired_width(fw)
                        .font(egui::FontId::new(13.0, egui::FontFamily::Monospace)),
                );
            });
            ui.add_space(10.0);

            // build items + details context
            let items: Vec<(&'static Def, ModelInfo)>;
            let details_def: &'static Def;
            let details_models: Vec<ModelInfo>;
            let status_opt: Option<bool>;
            let latency_ms: Option<u64>;
            let live_snapshot: Vec<(String, String)>;
            let has_key: bool;
            if self.all_providers {
                let q = self.search_all.trim().to_lowercase();
                let mut its: Vec<(&'static Def, ModelInfo)> = Vec::new();
                let mut loaded_n = 0usize;
                for def in DEFS {
                    if let Some(st) = self.state(def.id) {
                        if matches!(st.status, Some(true)) {
                            loaded_n += 1;
                        }
                        for m in &st.models {
                            if q.is_empty()
                                || m.id.to_lowercase().contains(&q)
                                || pretty_model_name(&m.id).to_lowercase().contains(&q)
                            {
                                its.push((def, m.clone()));
                            }
                        }
                    }
                }
                ui.label(
                    RichText::new(format!(
                        "{} models matching · {} providers connected — click a model, then Set Active",
                        its.len(),
                        loaded_n
                    ))
                    .size(12.0)
                    .color(C_MUTED),
                );
                ui.add_space(8.0);
                let pick = its
                    .iter()
                    .find(|(d, m)| {
                        self.selected_provider.as_deref() == Some(d.id)
                            && self.selected_model.as_deref() == Some(m.id.as_str())
                    })
                    .or_else(|| its.first());
                match pick {
                    Some((d, _)) => {
                        let st = self.state(d.id);
                        details_def = d;
                        details_models = st.map(|s| s.models.clone()).unwrap_or_default();
                        status_opt = st.and_then(|s| s.status);
                        latency_ms = st.and_then(|s| s.latency_ms);
                        live_snapshot = st.map(|s| s.live.clone()).unwrap_or_default();
                    }
                    None => {
                        details_def = self.def();
                        details_models = Vec::new();
                        status_opt = None;
                        latency_ms = None;
                        live_snapshot = Vec::new();
                    }
                }
                items = its;
                has_key = !self.keys.is_empty();
            } else {
                let def = self.def();
                has_key = def.env.is_empty() || key_for(&self.keys, def.env).is_some();
                let (st_opt, models): (Option<bool>, Vec<ModelInfo>) = match self.state(def.id) {
                    Some(st) => (st.status, st.models.clone()),
                    None => (None, Vec::new()),
                };
                let flt = self.search.to_lowercase();
                items = models
                    .iter()
                    .filter(|m| flt.is_empty() || m.id.to_lowercase().contains(&flt))
                    .map(|m| (def, m.clone()))
                    .collect();
                ui.horizontal(|ui| {
                    ui.label(head(def.name, 18.0, C_TEXT));
                    let (badge, bg, fg) = match st_opt {
                        Some(true) => ("OK", C_SUCCESS_CONTAINER, C_ON_SUCCESS_CONTAINER),
                        Some(false) => ("FAIL", C_ERROR_CONTAINER, C_ON_ERROR_CONTAINER),
                        None => {
                            if has_key {
                                ("LOADING", Color32::from_rgb(0x45, 0x1A, 0x03), Color32::from_rgb(0xFD, 0xE6, 0x8A))
                            } else {
                                ("NO KEY", C_ERROR_CONTAINER, C_ON_ERROR_CONTAINER)
                            }
                        }
                    };
                    ui.label(mono(badge, 11.0, fg).background_color(bg));
                    let (_, _, summary) = rate_for(def.id);
                    ui.label(RichText::new(summary.to_string()).size(12.0).color(C_MUTED));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(mono(format!("{} models ({} shown)", models.len(), items.len()), 11.0, C_MUTED));
                    });
                });
                ui.add_space(8.0);
                details_def = def;
                details_models = models;
                status_opt = st_opt;
                latency_ms = self.state(def.id).and_then(|s| s.latency_ms);
                live_snapshot = self.state(def.id).map(|s| s.live.clone()).unwrap_or_default();
            }

            // sync default selection to first item
            if self.selected_model.is_none() {
                if let Some((d, m)) = items.first() {
                    self.selected_provider = Some(d.id.to_string());
                    self.selected_model = Some(m.id.clone());
                }
            }

            let show_provider = self.all_providers;
            let mut clicked: Option<String> = None;
            if ui.available_width() < 900.0 {
                clicked = self.model_list_widget(ui, &items, Some(300.0), show_provider, has_key, searching);
                ui.add_space(12.0);
                if let Some(c2) = self.model_details_widget(ui, &details_models, details_def, status_opt, latency_ms, live_snapshot.as_slice()) {
                    clicked = Some(c2);
                }
            } else {
                ui.columns(2, |cols| {
                    if let Some(c1) = self.model_list_widget(&mut cols[0], &items, None, show_provider, has_key, searching) {
                        clicked = Some(c1);
                    }
                    if let Some(c2) = self.model_details_widget(&mut cols[1], &details_models, details_def, status_opt, latency_ms, live_snapshot.as_slice()) {
                        clicked = Some(c2);
                    }
                });
            }
            if let Some(c) = clicked {
                if let Some(rest) = c.strip_prefix("\u{1}sel:") {
                    if let Some((pid, mid)) = rest.split_once('\u{1}') {
                        self.selected_provider = Some(pid.to_string());
                        if let Some(i) = DEFS.iter().position(|d| d.id == pid) {
                            self.selected = i;
                        }
                        self.selected_model = Some(mid.to_string());
                        self.key_input.clear();
                    }
                } else if let Some(mid) = c.strip_prefix("\u{1}copy:") {
                    ui.ctx().copy_text(mid.to_string());
                    self.message = Some((format!("Copied model ID: {}", mid), true));
                } else if let Some(mid) = c.strip_prefix("\u{1}install:") {
                    self.selected_provider = Some(details_def.id.to_string());
                    self.selected_model = Some(mid.to_string());
                    self.do_install();
                } else if c == "\u{1}live" {
                    self.selected_provider = Some(details_def.id.to_string());
                    self.start_live_limits();
                } else if c == "\u{1}addkey" {
                    self.tab = Tab::Keys;
                } else if c == "\u{1}refresh" {
                    self.refresh();
                } else if c == "\u{1}clearsearch" {
                    if self.all_providers {
                        self.search_all.clear();
                    } else {
                        self.search.clear();
                    }
                }
            }
        });
    }

    fn key_card(&mut self, ui: &mut Ui, idx: usize, d: &'static Def, masked: &Option<String>, status: &Option<bool>) {
        glass_card(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(head(d.name, 15.0, C_TEXT));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let (txt, col) = match status {
                        Some(true) => ("OK", C_GREEN),
                        Some(false) => ("FAIL", C_RED),
                        None => {
                            if d.env.is_empty() || masked.is_some() {
                                ("…", C_WARN)
                            } else {
                                ("no key", C_OUTLINE)
                            }
                        }
                    };
                    ui.label(mono(txt, 11.0, col));
                });
            });
            let (_, _, summary) = rate_for(d.id);
            ui.label(mono(summary, 11.0, C_MUTED));
            if d.env.is_empty() {
                ui.label(RichText::new("No key needed — this provider works out of the box.").size(12.0).color(C_GREEN));
                return;
            }
            if let Some(v) = masked {
                ui.label(mono(mask_key(v), 11.0, C_AMBER));
            } else {
                ui.label(RichText::new("No key saved yet.").size(12.0).color(C_MUTED));
            }
            if d.signup.starts_with("http") {
                ui.hyperlink_to(mono(d.signup, 11.0, C_PRIMARY), d.signup);
            }
            let expanded = self.key_expanded && self.selected == idx;
            if expanded {
                ui.add_space(6.0);
                ui.label(RichText::new(d.steps).size(11.0).color(C_MUTED));
                ui.horizontal(|ui| {
                    ui.label(RichText::new("env var:").color(C_MUTED));
                    ui.label(mono(d.env, 12.0, C_PRIMARY));
                    if ui.small_button("Copy").clicked() {
                        ui.ctx().copy_text(d.env.to_string());
                    }
                });
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    let input_w = (ui.available_width() * 0.55).clamp(160.0, 420.0);
                    ui.add(
                        egui::TextEdit::singleline(&mut self.key_input)
                            .password(!self.show_key)
                            .hint_text("paste API key…")
                            .desired_width(input_w),
                    );
                    let eye = if self.show_key { "Hide" } else { "Show" };
                    if ui.button(eye).clicked() {
                        self.show_key = !self.show_key;
                    }
                });
                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    if pill_secondary(ui, "Test Connection") {
                        let candidate = if !self.key_input.trim().is_empty() {
                            self.key_input.trim().to_string()
                        } else {
                            masked.clone().unwrap_or_default()
                        };
                        self.test_connection(candidate);
                    }
                    if pill_primary(ui, "Save API Key") {
                        let had_input = !self.key_input.trim().is_empty();
                        self.save_key();
                        if had_input {
                            self.key_expanded = false;
                        }
                    }
                    if masked.is_some() && pill_secondary(ui, "Remove key") {
                        self.remove_key();
                        self.key_expanded = false;
                    }
                    if ui.small_button("Cancel").clicked() {
                        self.key_expanded = false;
                        self.key_input.clear();
                    }
                });
            } else {
                ui.add_space(6.0);
                let clicked = if masked.is_some() {
                    pill_secondary(ui, "Replace key")
                } else {
                    pill_primary(ui, "Add free key")
                };
                if clicked {
                    self.selected = idx;
                    self.key_input.clear();
                    self.key_expanded = true;
                }
            }
        });
    }

    fn ui_keys(&mut self, ui: &mut Ui) {
        ScrollArea::vertical().id_salt("keys_page").show(ui, |ui| {
            ui.label(head("API keys", 20.0, C_TEXT));
            ui.label(
                RichText::new("Free keys only — stored on this device in ~/.kd_ai/keys.env (mode 600). Click a provider's button, paste its free key, done.")
                    .size(12.0)
                    .color(C_MUTED),
            );
            ui.add_space(12.0);
            let grid_rows: Vec<(usize, &'static Def, Option<String>, Option<bool>)> = DEFS
                .iter()
                .enumerate()
                .map(|(i, d)| {
                    (
                        i,
                        d,
                        if d.env.is_empty() { None } else { key_for(&self.keys, d.env) },
                        self.state(d.id).and_then(|s| s.status),
                    )
                })
                .collect();
            if ui.available_width() < 780.0 {
                for (i, d, masked, status) in &grid_rows {
                    self.key_card(ui, *i, d, masked, status);
                    ui.add_space(10.0);
                }
            } else {
                ui.columns(2, |cols| {
                    for (n, (i, d, masked, status)) in grid_rows.iter().enumerate() {
                        self.key_card(&mut cols[n % 2], *i, d, masked, status);
                    }
                });
            }
        });
    }

}

fn setup_fonts(ctx: &Context) {
    // Bundled design fonts: Plus Jakarta Sans (headings), Inter (body),
    // JetBrains Mono (model ids / telemetry). Falls back to defaults.
    let mut fonts = egui::FontDefinitions::default();
    let mut add = |name: &str, bytes: &'static [u8]| {
        fonts.font_data.insert(name.to_string(), egui::FontData::from_static(bytes).into());
    };
    add("jakarta-b", include_bytes!("../assets/fonts/PlusJakartaSans-Bold.ttf"));
    add("jakarta-sb", include_bytes!("../assets/fonts/PlusJakartaSans-SemiBold.ttf"));
    add("jakarta-xb", include_bytes!("../assets/fonts/PlusJakartaSans-ExtraBold.ttf"));
    add("inter", include_bytes!("../assets/fonts/Inter-Regular.ttf"));
    add("inter-sb", include_bytes!("../assets/fonts/Inter-SemiBold.ttf"));
    add("jbmono", include_bytes!("../assets/fonts/JetBrainsMono-Medium.ttf"));
    add("jbmono-b", include_bytes!("../assets/fonts/JetBrainsMono-Bold.ttf"));
    fonts.families.insert(
        egui::FontFamily::Name("headline".into()),
        vec!["jakarta-b".into(), "jakarta-sb".into(), "inter".into()],
    );
    if let Some(p) = fonts.families.get_mut(&egui::FontFamily::Proportional) {
        p.insert(0, "inter-sb".into());
        p.insert(0, "inter".into());
    }
    if let Some(m) = fonts.families.get_mut(&egui::FontFamily::Monospace) {
        m.insert(0, "jbmono-b".into());
        m.insert(0, "jbmono".into());
    }
    ctx.set_fonts(fonts);
    // Frosted Glacier global style: text styles, selection, scrollbars, widgets.
    let mut style = egui::Style::default();
    style.visuals.dark_mode = true;
    style.visuals.selection.bg_fill = C_PRIMARY;
    style.visuals.selection.stroke = Stroke::new(1.0_f32, C_ON_PRIMARY);
    style.visuals.hyperlink_color = C_PRIMARY;
    style.visuals.extreme_bg_color = Color32::from_rgb(0x0A, 0x0F, 0x12);
    style.text_styles.insert(egui::TextStyle::Body, egui::FontId::new(14.0, egui::FontFamily::Proportional));
    style.text_styles.insert(egui::TextStyle::Button, egui::FontId::new(13.0, egui::FontFamily::Proportional));
    style.text_styles.insert(egui::TextStyle::Small, egui::FontId::new(11.0, egui::FontFamily::Proportional));
    style.text_styles.insert(egui::TextStyle::Heading, egui::FontId::new(24.0, egui::FontFamily::Name("headline".into())));
    style.text_styles.insert(egui::TextStyle::Monospace, egui::FontId::new(13.0, egui::FontFamily::Monospace));
    style.spacing.item_spacing = Vec2::new(8.0, 6.0);
    style.spacing.button_padding = Vec2::new(14.0, 6.0);
    style.visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, Color32::from_rgba_premultiplied(62, 72, 79, 130));
    style.visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, Color32::from_rgba_premultiplied(62, 72, 79, 150));
    style.visuals.widgets.inactive.corner_radius = CornerRadius::same(10);
    style.visuals.widgets.hovered.corner_radius = CornerRadius::same(10);
    style.visuals.widgets.active.corner_radius = CornerRadius::same(10);
    style.visuals.widgets.open.corner_radius = CornerRadius::same(10);
    ctx.set_style(style);
}

fn main() -> eframe::Result<()> {
    if std::env::args().any(|a| a == "--version" || a == "-V" || a == "version") {
        println!("kd Free AI {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    let arg_val = |name: &str| -> Option<f32> {
        let args: Vec<String> = std::env::args().collect();
        args.windows(2)
            .find(|w| w[0] == name)
            .and_then(|w| w[1].parse().ok())
    };
    let win_w = arg_val("--width").unwrap_or(1220.0);
    let win_h = arg_val("--height").unwrap_or(780.0);
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([win_w, win_h])
            .with_min_inner_size([680.0, 520.0])
            .with_title("kd Free AI"),
        ..Default::default()
    };
    eframe::run_native(
        "kd Free AI",
        options,
        Box::new(|cc| {
            setup_fonts(&cc.egui_ctx);
            Ok(Box::new(KdApp::default()))
        }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::{kittest::Queryable, Harness};

    fn click_label(harness: &mut Harness<'_, KdApp>, label: &str) {
        harness.step(); // refresh layout/access-tree rects before querying
        let nodes: Vec<_> = harness.get_all_by_label(label).collect();
        assert!(!nodes.is_empty(), "no widget labelled {:?}", label);
        nodes[0].click();
        harness.step();
    }

    #[test]
    fn full_workflow_clicks_and_responsive() {
        // isolated HOME so the real keys/config are never touched
        let home = std::env::temp_dir().join("kdtest_home_gui");
        let _ = std::fs::remove_dir_all(&home);
        std::fs::create_dir_all(home.join(".kd_ai")).unwrap();
        std::fs::create_dir_all(home.join(".config").join("opencode")).unwrap();
        std::fs::write(home.join(".kd_ai").join("keys.env"), "# test\n").unwrap();
        std::env::set_var("HOME", &home);

        let make_harness = |w: f32, h: f32| {
            Harness::builder()
                .with_size(egui::Vec2::new(w, h))
                .with_max_steps(12)
                .build_eframe(|cc| {
                    setup_fonts(&cc.egui_ctx);
                    KdApp::default()
                })
        };

        // ---------- desktop size ----------
        let mut harness = make_harness(1220.0, 780.0);
        harness.step();
        // inject deterministic provider data (no network dependence)
        harness.state_mut().states.insert(
            "groq".to_string(),
            ProviderState {
                status: Some(true),
                latency_ms: None,
                live: Vec::new(),
                models: vec![
                    ModelInfo { id: "llama-test-70b".into(), context: Some(131_072), max_out: Some(4096), price_in: "0.01".into(), price_out: "0.02".into(), owned_by: "test".into(), non_chat: false },
                    ModelInfo { id: "mixtral-test-8x7b".into(), context: Some(32_768), max_out: None, price_in: String::new(), price_out: String::new(), owned_by: String::new(), non_chat: false },
                ],
            },
        );
        harness.step();
        assert_eq!(harness.state().tab, Tab::Home);
        assert!(harness.query_by_label("Connected Providers").is_some(), "home renders connected providers");

        // nav: Home -> Models
        click_label(&mut harness, "Models");
        assert_eq!(harness.state().tab, Tab::Models);

        // provider chip: pick Groq
        click_label(&mut harness, "Groq");
        harness.step();
        assert_eq!(harness.state().def().id, "groq");

        // model list: select the injected model
        click_label(&mut harness, "Llama Test 70B");
        assert_eq!(harness.state().selected_model.as_deref(), Some("llama-test-70b"));

        // details: copy model id
        click_label(&mut harness, "Copy Model ID");
        assert!(harness.state().message.as_ref().map(|(m, _)| m.contains("Copied")).unwrap_or(false));

        // details: install to opencode (writes temp-HOME config)
        click_label(&mut harness, "Set Active in OpenCode");
        let cfg: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(opencode_cfg_path()).unwrap()).unwrap();
        assert_eq!(cfg["model"], "groq/llama-test-70b");
        assert_eq!(harness.state().current_model, "groq/llama-test-70b");
        // every loaded chat model must be registered in the provider's
        // models map (otherwise OpenCode reports "Model unavailable"),
        // and the legacy fake `default` placeholder must be gone
        let groq_models = cfg["providers"]["groq"]["models"].as_object().expect("groq models map");
        assert!(groq_models.contains_key("llama-test-70b"), "chosen model registered: {:?}", groq_models.keys().collect::<Vec<_>>());
        assert!(groq_models.contains_key("mixtral-test-8x7b"), "all loaded models registered");
        assert!(!groq_models.contains_key("default"), "no fake default model");
        assert_eq!(groq_models["llama-test-70b"]["limit"]["context"], 131_072);

        // nav: API Keys -> expand Groq card -> type a key -> save
        click_label(&mut harness, "API Keys");
        assert_eq!(harness.state().tab, Tab::Keys);
        assert!(harness.query_by_label_contains("console.groq").is_some(), "groq signup link visible on its card");
        {
            harness.step();
            let gy = harness.query_by_label("Groq").expect("groq heading").rect().top();
            let cands: Vec<_> = harness.get_all_by_label("Add free key").collect();
            assert!(!cands.is_empty(), "an Add free key button exists");
            let btn = cands
                .iter()
                .filter(|a| a.rect().top() > gy)
                .min_by(|a, b| (a.rect().top() - gy).partial_cmp(&(b.rect().top() - gy)).unwrap())
                .unwrap();
            btn.click();
        }
        harness.step();
        harness.step();
        harness.step();
        let inputs: Vec<_> = harness.get_all_by_role(egui::accesskit::Role::PasswordInput).collect();
        assert_eq!(inputs.len(), 1, "exactly one text input on keys page");
        inputs[0].click();
        inputs[0].type_text("gsk_fake_test_key");
        harness.step();
        assert_eq!(harness.state().key_input, "gsk_fake_test_key");
        click_label(&mut harness, "Save API Key");
        let keys_file = std::fs::read_to_string(keys_path()).unwrap();
        assert!(keys_file.contains("GROQ_API_KEY=gsk_fake_test_key"), "key persisted: {}", keys_file);

        // back Home
        click_label(&mut harness, "Home");
        assert_eq!(harness.state().tab, Tab::Home);
        assert!(harness.query_by_label("OpenCode Profile").is_some());

        // re-inject groq state (the save-key refresh above replaced it with a failed fetch)
        harness.state_mut().states.insert(
            "groq".to_string(),
            ProviderState {
                status: Some(true),
                latency_ms: None,
                live: Vec::new(),
                models: vec![
                    ModelInfo { id: "llama-test-70b".into(), context: Some(131_072), max_out: Some(4096), price_in: "0.01".into(), price_out: "0.02".into(), owned_by: "test".into(), non_chat: false },
                ],
            },
        );
        harness.step();
        // Models -> All providers -> global search -> click result (stays on Models)
        click_label(&mut harness, "Models");
        assert_eq!(harness.state().tab, Tab::Models);
        click_label(&mut harness, "All providers");
        harness.step();
        {
            let inputs: Vec<_> = harness.get_all_by_role(egui::accesskit::Role::TextInput).collect();
            assert_eq!(inputs.len(), 1, "one search input");
            inputs[0].click();
            inputs[0].type_text("llama");
        }
        harness.step();
        click_label(&mut harness, "Llama Test 70B");
        assert_eq!(harness.state().tab, Tab::Models);
        assert_eq!(harness.state().def().id, "groq");
        assert_eq!(harness.state().selected_model.as_deref(), Some("llama-test-70b"));

        // inspector: check live limits starts a real probe
        click_label(&mut harness, "Check live limits");
        assert!(harness.state().message.as_ref().map(|(m, _)| m.contains("Checking live limits")).unwrap_or(false));

        drop(harness);

        // ---------- responsive: small windows still usable ----------
        for (w, h) in [(820.0, 600.0), (700.0, 540.0)] {
            let mut harness = make_harness(w, h);
            harness.step();
            harness.state_mut().states.insert(
                "groq".to_string(),
                ProviderState {
                    status: Some(true),
                    latency_ms: None,
                    live: Vec::new(),
                    models: vec![ModelInfo { id: "llama-test-70b".into(), context: Some(131_072), max_out: None, price_in: String::new(), price_out: String::new(), owned_by: String::new(), non_chat: false }],
                },
            );
            harness.step();
            click_label(&mut harness, "Models");
            assert_eq!(harness.state().tab, Tab::Models, "models tab at {}x{}", w, h);
            click_label(&mut harness, "API Keys");
            assert_eq!(harness.state().tab, Tab::Keys, "keys tab at {}x{}", w, h);
            click_label(&mut harness, "Home");
            assert_eq!(harness.state().tab, Tab::Home, "home tab at {}x{}", w, h);
        }
    }
    /// Visual snapshots (manual): UPDATE_SNAPSHOTS=true cargo test --release grab_snapshots -- --ignored
    #[test]
    #[ignore = "visual-only: run with UPDATE_SNAPSHOTS=true"]
    fn grab_snapshots() {
        let home = std::env::temp_dir().join("kdtest_home_snap");
        let _ = std::fs::remove_dir_all(&home);
        std::fs::create_dir_all(home.join(".kd_ai")).unwrap();
        std::fs::write(
            home.join(".kd_ai").join("keys.env"),
            "OPENROUTER_API_KEY=sk-or-test\nGROQ_API_KEY=gsk_test\nGOOGLE_API_KEY=AIza_test\nCHUTES_API_KEY=cpk_test\n",
        )
        .unwrap();
        std::env::set_var("HOME", &home);
        std::fs::write(
            home.join(".kd_ai").join("recents.json"),
            "[\"groq/openai/gpt-oss-20b\", \"openrouter/meta-llama/llama-3.3-70b-instruct:free\"]",
        )
        .unwrap();
        for (name, w, h, workspace) in [
            ("home_1220", 1220.0f32, 780.0f32, false),
            ("workspace_1220", 1220.0, 780.0, true),
            ("home_760", 760.0, 600.0, false),
            ("keys_1220", 1220.0, 780.0, false),
            ("keys_open_1220", 1220.0, 780.0, false),
            ("search_1220", 1220.0, 780.0, false),
            ("home_480", 480.0, 640.0, false),
            ("home_fresh_480", 480.0, 640.0, false),
            ("workspace_480", 480.0, 640.0, true),
        ] {
            let mut harness = Harness::builder()
                .with_size(egui::Vec2::new(w, h))
                .with_max_steps(20)
                .wgpu()
                .build_eframe(|cc| {
                    setup_fonts(&cc.egui_ctx);
                    KdApp::default()
                });
            // inject deterministic populated state
            let counts: std::collections::HashMap<&str, usize> = [
                ("openrouter", 434usize),
                ("google", 70),
                ("groq", 11),
                ("pollinations", 1),
            ]
            .into_iter()
            .collect();
            for def in DEFS {
                let n = counts.get(def.id).copied().unwrap_or(0);
                let mut models: Vec<ModelInfo> = (0..n)
                    .map(|i| ModelInfo {
                        id: format!("model/{}-{}", def.id, i),
                        context: Some(131_072),
                        max_out: Some(4096),
                        price_in: String::new(),
                        price_out: String::new(),
                        owned_by: String::new(),
                        non_chat: false,
                    })
                    .collect();
                if def.id == "openrouter" && !models.is_empty() {
                    models[0] = ModelInfo {
                        id: "meta-llama/llama-3.3-70b-instruct:free".into(),
                        context: Some(131_072),
                        max_out: Some(4096),
                        price_in: "0".into(),
                        price_out: "0".into(),
                        owned_by: "meta".into(), non_chat: false,
                    };
                }
                harness.state_mut().states.insert(
                    def.id.to_string(),
                    ProviderState { status: if n > 0 { Some(true) } else { None }, latency_ms: Some(380), live: Vec::new(), models },
                );
            }
            harness.state_mut().or_usage =
                Some(("$0.1092 used • free tier • no spending limit".into(), None));
            harness.state_mut().current_model =
                "openrouter/meta-llama/llama-3.3-70b-instruct:free".into();
            if workspace {
                harness.state_mut().selected =
                    DEFS.iter().position(|d| d.id == "openrouter").unwrap();
                harness.state_mut().tab = Tab::Models;
                harness.state_mut().selected_model =
                    Some("meta-llama/llama-3.3-70b-instruct:free".into());
            } else if name.contains("home_fresh") {
                harness.state_mut().keys.clear();
                harness.state_mut().current_model = "none".to_string();
                harness.state_mut().states.clear();
            } else if name.contains("keys_open") {
                harness.state_mut().tab = Tab::Keys;
                harness.state_mut().selected = DEFS.iter().position(|d| d.id == "groq").unwrap();
                harness.state_mut().key_expanded = true;
            } else if name.contains("keys") {
                harness.state_mut().tab = Tab::Keys;
            } else if name.contains("search") {
                harness.state_mut().tab = Tab::Models;
                harness.state_mut().all_providers = true;
                harness.state_mut().search_all = "llama".to_string();
            }
            harness.step();
            harness.step();
            harness.snapshot(name);
        }
    }

}
