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
    Def { id: "felo", name: "Felo", base: "https://openapi.felo.ai", pkg: "@opencode/ai/providers/anthropic-compatible", env: "FELOTOKEN", signup: "https://openapi.felo.ai", steps: "Sign in, open API settings, create a key. Put it in FELOTOKEN." },
    Def { id: "chutes", name: "Chutes.ai", base: "https://llm.chutes.ai/v1", pkg: "@opencode/ai/providers/openai-compatible", env: "CHUTES_API_KEY", signup: "https://chutes.ai/account/access/", steps: "Sign up, open Access, create an API key (CHUTES_API_KEY)." },
    Def { id: "google", name: "Google AI Studio", base: "https://generativelanguage.googleapis.com/v1beta/openai", pkg: "@opencode/ai/providers/openai-compatible", env: "GOOGLE_API_KEY", signup: "https://aistudio.google.com/app/apikey", steps: "AI Studio: Create API key (GOOGLE_API_KEY). Free tier, no card." },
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
}

#[derive(Clone, Debug, PartialEq)]
enum Tab {
    Home,
    Search,
    Models,
    Keys,
    Guide,
}

enum Msg {
    ProviderData(String, bool, Vec<ModelInfo>, u64),
    Usage(Option<(String, Option<f64>)>),
    UpdateDone(bool, String),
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

/// Install a model into the OpenCode config (same format as the kd_ai CLI).
fn install_to_opencode(def: &Def, model_id: &str) -> Result<String, String> {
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
    let entry = serde_json::json!({
        "name": def.id,
        "env": if def.env.is_empty() { serde_json::json!([]) } else { serde_json::json!([def.env]) },
        "package": def.pkg,
        "settings": settings,
        "models": { "default": {} }
    });
    providers
        .as_object_mut()
        .ok_or("providers is not an object")?
        .insert(def.id.to_string(), entry);
    let model_ref = format!("{}/{}", def.id, model_id);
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
        cmd.arg("-H").arg(format!("Authorization: Bearer {}", key));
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
        Some((format!("${:.4} used • free tier • no spending limit", usage), None))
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

fn telemetry_card_inner(ui: &mut Ui, card: &(String, String, Color32, String, String, Option<f64>)) {
    let (label, right, rc, big, sub, frac) = card;
    ui.horizontal(|ui| {
        ui.label(RichText::new(label.as_str()).size(11.0).strong().color(C_MUTED));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(mono(right.clone(), 11.0, *rc));
        });
    });
    ui.label(head(big.clone(), 24.0, C_TEXT));
    if let Some(fr) = frac {
        usage_bar(ui, *fr, ui.available_width() * 0.92, C_PRIMARY);
    }
    ui.label(RichText::new(sub.as_str()).size(12.0).color(C_MUTED));
}

/// Static free-tier rate limits (rpm, rpd, summary) per provider.
fn rate_for(id: &str) -> (Option<u32>, Option<u32>, &'static str) {
    match id {
        "openrouter" => (Some(20), Some(200), "20 RPM · 200 RPD"),
        "google" => (Some(15), Some(1500), "15 RPM · 1,500 RPD"),
        "chutes" => (Some(30), Some(500), "30 RPM · 500 RPD"),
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
    p.rect_filled(rect, CornerRadius::same(5), Color32::from_rgba_premultiplied(10, 15, 18, 230));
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
    setup_dismissed: bool,
    test_pending: Option<String>,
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
            setup_dismissed: false,
            test_pending: None,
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

    fn do_install(&mut self) {
        let def = self.def();
        let Some(model) = self.selected_model.clone() else { return };
        match install_to_opencode(def, &model) {
            Ok(mref) => {
                push_recent(&mref);
                self.recents = load_recents();
                self.current_model = mref.clone();
                self.message = Some((format!("Installed to OpenCode: {}", mref), true));
            }
            Err(e) => self.message = Some((format!("Install failed: {}", e), false)),
        }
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
        self.message = Some((format!("Saved {} to ~/.kd_ai/keys.env", def.env), true));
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
        let def = self.def();
        let model = self
            .selected_model
            .clone()
            .or_else(|| self.state(def.id).and_then(|st| st.models.first().map(|m| m.id.clone())));
        let Some(model) = model else {
            self.message = Some(("Load models first (Refresh), then check live limits.".to_string(), false));
            return;
        };
        if def.base.is_empty() {
            self.message = Some(("This provider has no base URL yet (see Guide).".to_string(), false));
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
            }
        }
        if !self.started {
            self.started = true;
        }
        draw_background(ctx);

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
                                let items = [
                                    ("Home", Tab::Home),
                                    ("Providers & Models", Tab::Models),
                                    ("Search", Tab::Search),
                                    ("Add API Key", Tab::Keys),
                                    ("Guide", Tab::Guide),
                                ];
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
                let right_group = |ui: &mut Ui, current: &str| -> (bool, bool, bool) {
                    let mut refresh = false;
                    let mut copied = false;
                    let mut update = false;
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if pill_secondary(ui, "⟳ Refresh") {
                            refresh = true;
                        }
                        if pill_secondary(ui, "Update") {
                            update = true;
                        }
                        let chip = egui::Button::new(mono(format!("path: {}", current), 12.0, C_PRIMARY))
                            .fill(Color32::from_rgba_premultiplied(27, 32, 36, 180))
                            .stroke(Stroke::new(1.0_f32, Color32::from_rgba_premultiplied(62, 72, 79, 140)))
                            .corner_radius(CornerRadius::same(255));
                        if ui.add(chip).clicked() {
                            copied = true;
                        }
                    });
                    (refresh, copied, update)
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
                        let (refresh, copied, update) = right_group(ui, &self.current_model.clone());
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
                        let (refresh, copied, update) = right_group(ui, &self.current_model.clone());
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
                    });
                    ui.add_space(8.0);
                    if let Some(t) = nav(ui, &self.tab) {
                        self.tab = t;
                    }
                }
            });

        // ---- sidebar ----
        egui::SidePanel::left("providers")
            .default_width(272.0)
            .resizable(true)
            .width_range(200.0..=400.0)
            .frame(
                Frame::new()
                    .fill(Color32::from_rgba_premultiplied(23, 28, 32, 195))
                    .corner_radius(CornerRadius::same(20))
                    .inner_margin(Margin::same(10))
                    .stroke(Stroke::new(1.0_f32, Color32::from_rgba_premultiplied(62, 72, 79, 160))),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("PROVIDERS").size(11.0).strong().color(C_OUTLINE));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let total: usize = DEFS
                            .iter()
                            .map(|d| self.state(d.id).map(|s| s.models.len()).unwrap_or(0))
                            .sum();
                        ui.label(mono(format!("{} models", total), 11.0, C_MUTED));
                    });
                });
                ui.add_space(8.0);
                ScrollArea::vertical().show(ui, |ui| {
                    struct Row {
                        idx: usize,
                        name: String,
                        sub: String,
                        sub_color: Color32,
                        right: String,
                        right_color: Color32,
                    }
                    let mut rows: Vec<Row> = Vec::new();
                    for (i, def) in DEFS.iter().enumerate() {
                        let st = self.state(def.id);
                        let status = st.and_then(|s| s.status);
                        let has_key = def.env.is_empty() || key_for(&self.keys, def.env).is_some();
                        let (right, right_color) = match status {
                            Some(true) => ("OK".to_string(), C_GREEN),
                            Some(false) => ("FAIL".to_string(), C_RED),
                            None => {
                                if has_key {
                                    ("…".to_string(), C_WARN)
                                } else {
                                    ("no key".to_string(), C_OUTLINE)
                                }
                            }
                        };
                        let mc = st.map(|s| s.models.len()).unwrap_or(0);
                        let (sub, sub_color) = if def.id == "openrouter" {
                            match &self.or_usage {
                                Some((line, _)) => (line.clone(), C_AMBER),
                                None => (format!("{} models", mc), C_MUTED),
                            }
                        } else if status == Some(true) {
                            (format!("OK · {} models", mc), C_MUTED)
                        } else if status == Some(false) {
                            ("unreachable".to_string(), C_MUTED)
                        } else if has_key {
                            ("loading…".to_string(), C_MUTED)
                        } else {
                            ("no key".to_string(), C_MUTED)
                        };
                        rows.push(Row {
                            idx: i,
                            name: def.name.to_string(),
                            sub,
                            sub_color,
                            right,
                            right_color,
                        });
                    }
                    for row in rows {
                        let selected = row.idx == self.selected;
                        let fill = if selected {
                            Color32::from_rgb(0x25, 0x2B, 0x2E)
                        } else {
                            Color32::TRANSPARENT
                        };
                        let stroke_c = if selected { C_PRIMARY } else { Color32::TRANSPARENT };
                        Frame::new()
                            .fill(fill)
                            .stroke(Stroke::new(1.0_f32, stroke_c))
                            .corner_radius(CornerRadius::same(10))
                            .inner_margin(Margin::symmetric(12, 7))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    let t = RichText::new(row.name.clone()).size(13.0).strong().color(C_TEXT);
                                    if ui.selectable_label(false, t).clicked() {
                                        self.selected = row.idx;
                                        self.selected_model = None;
                                        self.key_input.clear();
                                    }
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        ui.label(mono(row.right.clone(), 11.0, row.right_color));
                                    });
                                });
                                ui.add(egui::Label::new(RichText::new(row.sub.clone()).size(12.0).color(row.sub_color)).truncate());
                            });
                        ui.add_space(4.0);
                    }
                });
            });

        // ---- center ----
        egui::CentralPanel::default()
            .frame(
                Frame::new()
                    .fill(Color32::from_rgba_premultiplied(23, 28, 32, 185))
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
                    Tab::Search => self.ui_search(ui),
                    Tab::Models => self.ui_models(ui),
                    Tab::Keys => self.ui_keys(ui),
                    Tab::Guide => self.ui_guide(ui),
                }
            });

        ctx.request_repaint_after(std::time::Duration::from_millis(300));
    }
}

impl KdApp {
    fn ui_home(&mut self, ui: &mut Ui) {
        // snapshot everything needed (avoid borrowing self inside closures)
        let healthy_defs: Vec<&'static Def> = DEFS
            .iter()
            .filter(|d| matches!(self.state(d.id).and_then(|s| s.status), Some(true)))
            .collect();
        let total_models: usize = DEFS
            .iter()
            .map(|d| self.state(d.id).map(|s| s.models.len()).unwrap_or(0))
            .sum();
        let cur = self.current_model.clone();
        let (cur_provider, cur_model_id) = match cur.split_once('/') {
            Some((p, m)) => (p.to_string(), m.to_string()),
            None => (String::new(), cur.clone()),
        };
        let cur_def = DEFS.iter().find(|d| d.id == cur_provider);
        let cur_ctx = cur_def
            .and_then(|d| self.state(d.id))
            .and_then(|s| s.models.iter().find(|m| m.id == cur_model_id))
            .and_then(|m| m.context);
        let cur_online = cur_def
            .and_then(|d| self.state(d.id))
            .and_then(|s| s.status)
            .unwrap_or(false);
        let usage_line = self.or_usage.as_ref().map(|(l, _)| l.clone());
        let usage_frac = self.or_usage.as_ref().and_then(|(_, f)| *f);
        let usage_amt = usage_line
            .as_ref()
            .map(|l| {
                let s = l.split(" used").next().unwrap_or(l);
                s.split(" / ").next().unwrap_or(s).trim().to_string()
            })
            .unwrap_or_default();
        let loaded_ids: Vec<&'static Def> = DEFS
            .iter()
            .filter(|d| self.state(d.id).map(|s| s.status.is_some()).unwrap_or(false))
            .collect();
        let cur_provider_name = cur_def.map(|d| d.name).unwrap_or("—").to_string();

        ScrollArea::vertical().show(ui, |ui| {
            // first-time setup banner
            if self.keys.is_empty() && !self.setup_dismissed {
                glass_card(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.label(head("Welcome to kd Free AI", 20.0, C_TEXT));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui.small_button("Dismiss").clicked() {
                                self.setup_dismissed = true;
                            }
                        });
                    });
                    ui.add_space(6.0);
                    for line in [
                        "✓  Free provider registry loaded — 13 providers, no credit card needed",
                        "✓  Keys are stored locally in ~/.kd_ai/keys.env (mode 600)",
                        "✓  Install any model to OpenCode in one click",
                    ] {
                        ui.label(RichText::new(line).color(C_GREEN));
                    }
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if pill_primary(ui, "Add a free API key") {
                            self.tab = Tab::Keys;
                        }
                        if pill_secondary(ui, "Read the guide") {
                            self.tab = Tab::Guide;
                        }
                    });
                });
                ui.add_space(16.0);
            }

            // hero: active opencode model
            glass_card_pad(ui, 24.0, |ui| {
                ui.set_width(ui.available_width());
                let hero_wide = ui.available_width() > 760.0;
                let hero_text = |ui: &mut Ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("ACTIVE OPENCODE MODEL").size(11.0).strong().color(C_PRIMARY));
                        let (badge, bg, fg) = if cur_online {
                            ("Online · Free Tier", C_SUCCESS_CONTAINER, C_ON_SUCCESS_CONTAINER)
                        } else {
                            ("Not connected", C_ERROR_CONTAINER, C_ON_ERROR_CONTAINER)
                        };
                        ui.label(mono(badge, 11.0, fg).background_color(bg));
                    });
                    ui.label(head(pretty_model_name(&cur_model_id), 24.0, C_TEXT));
                    let sub = format!(
                        "{} · {}{}",
                        cur_provider_name,
                        cur_model_id,
                        cur_ctx.map(|c| format!(" · {} tok", fmt_num(c))).unwrap_or_default()
                    );
                    ui.label(mono(sub, 12.0, C_MUTED));
                };
                if hero_wide {
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| hero_text(ui));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if pill_primary(ui, format!("Browse {} Models", total_models)) {
                                self.tab = Tab::Models;
                            }
                            if pill_secondary(ui, "Add API Key") {
                                self.tab = Tab::Keys;
                            }
                        });
                    });
                } else {
                    ui.vertical(|ui| hero_text(ui));
                    ui.add_space(12.0);
                    ui.horizontal(|ui| {
                        if pill_primary(ui, format!("Browse {} Models", total_models)) {
                            self.tab = Tab::Models;
                        }
                        if pill_secondary(ui, "Add API Key") {
                            self.tab = Tab::Keys;
                        }
                    });
                }
            });
            ui.add_space(16.0);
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
                                    match install_to_opencode(d, mid) {
                                        Ok(mref) => {
                                            push_recent(&mref);
                                            self.recents = load_recents();
                                            self.current_model = mref.clone();
                                            self.message = Some((format!("Installed to OpenCode: {}", mref), true));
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
                ui.add_space(16.0);
            }

            // telemetry cards (responsive: stack on narrow windows)
            let tele_cards: Vec<(String, String, Color32, String, String, Option<f64>)> = {
                let names = healthy_defs.iter().map(|d| d.name).collect::<Vec<_>>().join(", ");
                let right_limit = match usage_frac {
                    Some(fr) => format!("{:.0}% left", (1.0 - fr) * 100.0),
                    None => "Free Tier".to_string(),
                };
                vec![
                    (
                        "PROVIDERS".to_string(),
                        if healthy_defs.is_empty() { "—".to_string() } else { "Healthy".to_string() },
                        C_GREEN,
                        format!("{} / {}", healthy_defs.len(), DEFS.len()),
                        if names.is_empty() { "Add keys to connect providers".to_string() } else { names },
                        None,
                    ),
                    (
                        "OPENROUTER LIMIT".to_string(),
                        right_limit,
                        C_PRIMARY,
                        if usage_amt.is_empty() { "—".to_string() } else { usage_amt.clone() },
                        usage_line.clone().unwrap_or_else(|| "Add an OpenRouter key to track spend".to_string()),
                        usage_frac,
                    ),
                    (
                        "MONTHLY SPEND".to_string(),
                        "Free Tier".to_string(),
                        C_WARN,
                        if usage_amt.is_empty() { "—".to_string() } else { usage_amt.clone() },
                        "OpenRouter micro-usage · no paid keys active".to_string(),
                        None,
                    ),
                ]
            };
            if ui.available_width() < 780.0 {
                for card in &tele_cards {
                    glass_card(ui, |ui| {
                        telemetry_card_inner(ui, card);
                    });
                    ui.add_space(12.0);
                }
            } else {
                ui.columns(3, |cols| {
                    for (i, card) in tele_cards.iter().enumerate() {
                        glass_card(&mut cols[i], |ui| {
                            ui.set_width(ui.available_width());
                            telemetry_card_inner(ui, card);
                        });
                    }
                });
            }
            ui.add_space(16.0);

            // connected providers + opencode profile
            ui.columns(2, |cols| {
                glass_card(&mut cols[0], |ui| {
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
                        for d in &loaded_ids {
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
                // profile card
                let json_text = format!(
                    "{{\n  \"provider\": \"{}\",\n  \"model\": \"{}\",\n  \"enforce_free_tier\": true\n}}",
                    cur_provider, cur_model_id
                );
                glass_card(&mut cols[1], |ui| {
                    ui.horizontal(|ui| {
                        ui.label(head("OpenCode Profile", 15.0, C_TEXT));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.add(egui::Label::new(mono(cur.clone(), 11.0, C_PRIMARY)).truncate());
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
            });
        });
    }

    fn model_list_widget(&mut self, ui: &mut Ui, filtered: &[ModelInfo], max_height: Option<f32>, has_key: bool) -> Option<String> {
        let mut clicked: Option<String> = None;
        glass_card(ui, |ui| {
            ui.set_width(ui.available_width());
            if filtered.is_empty() {
                ui.vertical_centered(|ui| {
                    ui.add_space(28.0);
                    ui.label(RichText::new("🔑").size(28.0).color(C_OUTLINE));
                    ui.label(head("No models loaded yet", 15.0, C_TEXT));
                    ui.label(RichText::new("Press Refresh to fetch endpoints, or add an API key for this provider.").size(12.0).color(C_MUTED));
                    ui.add_space(10.0);
                    if has_key {
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.label(RichText::new("loading models…").color(C_MUTED));
                        });
                    } else if pill_primary(ui, "Configure API Key") {
                        clicked = Some("\u{1}addkey".to_string());
                    }
                    ui.add_space(28.0);
                });
            } else {
            let mut area = ScrollArea::vertical().id_salt("models");
            if let Some(h) = max_height {
                area = area.max_height(h);
            }
            area.show(ui, |ui| {
                for (idx, m) in filtered.iter().enumerate() {
                    if idx > 0 {
                        ui.separator();
                    }
                    let active = self.selected_model.as_deref() == Some(m.id.as_str());
                    let fill = if active {
                        Color32::from_rgb(0x25, 0x2B, 0x2E)
                    } else {
                        Color32::TRANSPARENT
                    };
                    Frame::new()
                        .fill(fill)
                        .corner_radius(CornerRadius::same(0))
                        .inner_margin(Margin::symmetric(16, 10))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                ui.vertical(|ui| {
                                    let nm = pretty_model_name(&m.id);
                                    let t = RichText::new(nm)
                                        .size(15.0)
                                        .strong()
                                        .color(if active { C_PRIMARY } else { C_TEXT });
                                    if ui.selectable_label(false, t).clicked() {
                                        clicked = Some(m.id.clone());
                                    }
                                    ui.label(mono(m.id.clone(), 11.0, C_MUTED));
                                });
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if let Some(c) = m.context {
                                        ui.label(mono(format!("{} tok", fmt_num(c)), 11.0, C_OUTLINE));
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

    fn ui_search(&mut self, ui: &mut Ui) {
        let mut total_loaded = 0usize;
        let mut loaded_providers = 0usize;
        for d in DEFS {
            if let Some(st) = self.state(d.id) {
                if st.status.is_some() {
                    loaded_providers += 1;
                    total_loaded += st.models.len();
                }
            }
        }
        ui.label(head("Search all models", 18.0, C_TEXT));
        ui.label(
            RichText::new(format!(
                "Across {} loaded providers · {} models (press Refresh to load more)",
                loaded_providers, total_loaded
            ))
            .size(12.0)
            .color(C_MUTED),
        );
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new("🔍").size(13.0).color(C_OUTLINE));
            let fw = (ui.available_width() - 24.0).max(160.0);
            ui.add(
                egui::TextEdit::singleline(&mut self.search_all)
                    .hint_text("search every provider… e.g. llama, coder, gemini")
                    .desired_width(fw)
                    .font(egui::FontId::new(13.0, egui::FontFamily::Monospace)),
            );
        });
        ui.add_space(10.0);

        struct Hit {
            provider_idx: usize,
            provider_id: String,
            name: String,
            id: String,
            context: Option<u64>,
        }
        let q = self.search_all.trim().to_lowercase();
        let mut hits: Vec<Hit> = Vec::new();
        for (idx, def) in DEFS.iter().enumerate() {
            let Some(st) = self.state(def.id) else { continue };
            for m in &st.models {
                if q.is_empty() {
                    if hits.iter().filter(|h| h.provider_idx == idx).count() >= 5 {
                        continue;
                    }
                } else if !(m.id.to_lowercase().contains(&q) || pretty_model_name(&m.id).to_lowercase().contains(&q)) {
                    continue;
                }
                hits.push(Hit {
                    provider_idx: idx,
                    provider_id: def.id.to_string(),
                    name: pretty_model_name(&m.id),
                    id: m.id.clone(),
                    context: m.context,
                });
            }
        }

        let mut goto: Option<(usize, String)> = None;
        glass_card(ui, |ui| {
            ui.set_width(ui.available_width());
            if hits.is_empty() {
                ui.vertical_centered(|ui| {
                    ui.add_space(24.0);
                    ui.label(head("No models match", 15.0, C_TEXT));
                    ui.label(RichText::new("Try another search, or press Refresh to load providers.").size(12.0).color(C_MUTED));
                    ui.add_space(24.0);
                });
                return;
            }
            ScrollArea::vertical().id_salt("search_results").max_height(520.0).show(ui, |ui| {
                let mut last_provider: Option<usize> = None;
                for hit in &hits {
                    if last_provider != Some(hit.provider_idx) {
                        if last_provider.is_some() {
                            ui.separator();
                        }
                        ui.label(
                            RichText::new(hit.provider_id.to_uppercase())
                                .size(11.0)
                                .strong()
                                .color(C_PRIMARY),
                        );
                        last_provider = Some(hit.provider_idx);
                    }
                    let is_current = self.current_model == format!("{}/{}", hit.provider_id, hit.id);
                    let fill = if is_current {
                        Color32::from_rgb(0x25, 0x2B, 0x2E)
                    } else {
                        Color32::TRANSPARENT
                    };
                    Frame::new()
                        .fill(fill)
                        .corner_radius(CornerRadius::same(0))
                        .inner_margin(Margin::symmetric(16, 10))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                ui.vertical(|ui| {
                                    let t = RichText::new(hit.name.clone())
                                        .size(15.0)
                                        .strong()
                                        .color(if is_current { C_PRIMARY } else { C_TEXT });
                                    if ui.selectable_label(false, t).clicked() {
                                        goto = Some((hit.provider_idx, hit.id.clone()));
                                    }
                                    ui.label(mono(hit.id.clone(), 11.0, C_MUTED));
                                });
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if let Some(c) = hit.context {
                                        ui.label(mono(format!("{} tok", fmt_num(c)), 11.0, C_OUTLINE));
                                    }
                                });
                            });
                        });
                }
            });
        });
        if let Some((idx, mid)) = goto {
            self.selected = idx;
            self.selected_model = Some(mid);
            self.key_input.clear();
            self.tab = Tab::Models;
        }
    }

    fn ui_models(&mut self, ui: &mut Ui) {
        ScrollArea::vertical().id_salt("models_page").show(ui, |ui| {
        let def = self.def();
        let has_key = def.env.is_empty() || key_for(&self.keys, def.env).is_some();
        let (status_opt, models): (Option<bool>, Vec<ModelInfo>) = match self.state(def.id) {
            Some(st) => (st.status, st.models.clone()),
            None => (None, Vec::new()),
        };
        let latency_ms = self.state(def.id).and_then(|s| s.latency_ms);
        let live_snapshot: Vec<(String, String)> = self
            .state(def.id)
            .map(|st| st.live.clone())
            .unwrap_or_default();
        let flt = self.search.to_lowercase();
        let filtered: Vec<ModelInfo> = models
            .iter()
            .filter(|m| flt.is_empty() || m.id.to_lowercase().contains(&flt))
            .cloned()
            .collect();
        let (_, _, summary) = rate_for(def.id);
        let usage_short = if def.id == "openrouter" {
            self.or_usage
                .as_ref()
                .map(|(l, _)| {
                    let s = l.split(" used").next().unwrap_or(l);
                    s.split(" / ").next().unwrap_or(s).trim().to_string()
                })
                .unwrap_or_default()
        } else {
            String::new()
        };

        // provider header row
        ui.horizontal_wrapped(|ui| {
            ui.label(head(def.name, 18.0, C_TEXT));
            let (badge, bg, fg) = match status_opt {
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
            if status_opt.is_none() && has_key {
                ui.spinner();
            }
            let sub = if def.id == "openrouter" && !usage_short.is_empty() {
                format!("{} used · free tier · {}", usage_short, summary)
            } else {
                summary.to_string()
            };
            ui.label(RichText::new(sub).size(12.0).color(C_MUTED));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(mono(format!("{} models ({} shown)", models.len(), filtered.len()), 11.0, C_MUTED));
            });
        });
        ui.add_space(8.0);
        // full-width filter
        ui.horizontal(|ui| {
            ui.label(RichText::new("🔍").size(13.0).color(C_OUTLINE));
            let fw = (ui.available_width() - 24.0).max(160.0);
            ui.add(
                egui::TextEdit::singleline(&mut self.search)
                    .hint_text("filter: type model name... e.g. gpt, llama, coder")
                    .desired_width(fw)
                    .font(egui::FontId::new(13.0, egui::FontFamily::Monospace)),
            );
        });
        ui.add_space(10.0);

        // sync selection default
        if self.selected_model.is_none() {
            if let Some(first) = filtered.first() {
                self.selected_model = Some(first.id.clone());
            }
        }

        let mut clicked: Option<String> = None;
        if ui.available_width() < 900.0 {
            clicked = self.model_list_widget(ui, &filtered, Some(260.0), has_key);
            ui.add_space(12.0);
            if let Some(c2) = self.model_details_widget(ui, &models, def, status_opt, latency_ms, live_snapshot.as_slice()) {
                clicked = Some(c2);
            }
        } else {
            ui.columns(2, |cols| {
                if let Some(c1) = self.model_list_widget(&mut cols[0], &filtered, None, has_key) {
                    clicked = Some(c1);
                }
                if let Some(c2) = self.model_details_widget(&mut cols[1], &models, def, status_opt, latency_ms, live_snapshot.as_slice()) {
                    clicked = Some(c2);
                }
            });
        }
        if let Some(c) = clicked {
            if let Some(mid) = c.strip_prefix("\u{1}copy:") {
                ui.ctx().copy_text(mid.to_string());
                self.message = Some((format!("Copied model ID: {}", mid), true));
            } else if let Some(mid) = c.strip_prefix("\u{1}install:") {
                self.selected_model = Some(mid.to_string());
                self.do_install();
            } else if c == "\u{1}live" {
                self.start_live_limits();
            } else if c == "\u{1}addkey" {
                self.tab = Tab::Keys;
            } else {
                self.selected_model = Some(c);
            }
        }
        });
    }

    fn ui_keys(&mut self, ui: &mut Ui) {
        ScrollArea::vertical().id_salt("keys_page").show(ui, |ui| {
        let def = self.def();
        ui.label(head(format!("{} — API key", def.name), 20.0, C_TEXT));
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new("Provider:").color(C_MUTED));
            egui::ComboBox::from_id_salt("provider_combo")
                .selected_text(def.name)
                .show_ui(ui, |ui| {
                    for (i, d) in DEFS.iter().enumerate() {
                        if ui.selectable_label(i == self.selected, d.name).clicked() {
                            self.selected = i;
                            self.key_input.clear();
                        }
                    }
                });
            ui.label(RichText::new("(or pick in the left rail)").size(12.0).color(C_MUTED));
        });
        ui.add_space(10.0);
        glass_card(ui, |ui| {
            ui.set_width(ui.available_width());
            if def.env.is_empty() {
                ui.label(RichText::new("This provider is free with no sign-up — no API key needed.").color(C_GREEN));
                return;
            }
            ui.horizontal(|ui| {
                ui.label(RichText::new("env var:").color(C_MUTED));
                ui.label(mono(def.env, 12.0, C_PRIMARY));
                if ui.small_button("Copy").clicked() {
                    ui.ctx().copy_text(def.env.to_string());
                }
            });
            let cur = key_for(&self.keys, def.env);
            ui.add_space(4.0);
            if let Some(v) = &cur {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("current key:").color(C_MUTED));
                    ui.label(mono(mask_key(v), 12.0, C_AMBER));
                });
            } else {
                ui.label(RichText::new("current key: not set").color(C_MUTED));
            }
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("API Key:").color(C_TEXT));
                let input_w = (ui.available_width() * 0.55).clamp(180.0, 420.0);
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
            ui.add_space(10.0);
            ui.horizontal_wrapped(|ui| {
                if pill_secondary(ui, "Test Connection") {
                    let candidate = if !self.key_input.trim().is_empty() {
                        self.key_input.trim().to_string()
                    } else {
                        cur.clone().unwrap_or_default()
                    };
                    self.test_connection(candidate);
                }
                if pill_primary(ui, "Save API Key") {
                    self.save_key();
                }
                if cur.is_some()
                    && pill_secondary(ui, "Remove key") {
                        self.remove_key();
                    }
            });
            ui.add_space(6.0);
            ui.label(RichText::new("Keys are stored only in ~/.kd_ai/keys.env (mode 600). Use the Guide tab if you need a free key.").size(12.0).color(C_MUTED));
        });
        ui.add_space(12.0);
        ui.label(head("All providers", 14.0, C_TEXT));
        ui.add_space(6.0);
        let grid_rows: Vec<(usize, &'static Def, Option<String>, Option<bool>)> = DEFS
            .iter()
            .enumerate()
            .map(|(i, d)| {
                (i, d, if d.env.is_empty() { None } else { key_for(&self.keys, d.env) }, self.state(d.id).and_then(|s| s.status))
            })
            .collect();
        let mut configure_idx: Option<usize> = None;
        let mut render_grid_card = |ui2: &mut Ui, idx: usize, d: &Def, masked: &Option<String>, status: &Option<bool>| {
            glass_card(ui2, |ui| {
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
                    ui.label(mono("no key needed (free endpoint)", 11.0, C_GREEN));
                } else if let Some(v) = masked {
                    ui.label(mono(mask_key(v), 11.0, C_AMBER));
                } else {
                    ui.label(RichText::new("No key saved").size(12.0).color(C_MUTED));
                }
                if ui.small_button("Configure").clicked() {
                    configure_idx = Some(idx);
                }
            });
        };
        if ui.available_width() < 780.0 {
            for (i, d, masked, status) in &grid_rows {
                render_grid_card(ui, *i, d, masked, status);
                ui.add_space(10.0);
            }
        } else {
            ui.columns(2, |cols| {
                for (n, (i, d, masked, _status)) in grid_rows.iter().enumerate() {
                    let col = n % 2;
                    glass_card(&mut cols[col], |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.label(head(d.name, 15.0, C_TEXT));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                let (txt, colr) = match _status {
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
                                ui.label(mono(txt, 11.0, colr));
                            });
                        });
                        let (_, _, summary) = rate_for(d.id);
                        ui.label(mono(summary, 11.0, C_MUTED));
                        if d.env.is_empty() {
                            ui.label(mono("no key needed (free endpoint)", 11.0, C_GREEN));
                        } else if let Some(v) = masked {
                            ui.label(mono(mask_key(v), 11.0, C_AMBER));
                        } else {
                            ui.label(RichText::new("No key saved").size(12.0).color(C_MUTED));
                        }
                        if ui.small_button("Configure").clicked() {
                            configure_idx = Some(*i);
                        }
                    });
                }
            });
        }
        if let Some(i) = configure_idx {
            self.selected = i;
            self.key_input.clear();
        }
        });
    }

    fn ui_guide(&mut self, ui: &mut Ui) {
        ScrollArea::vertical().id_salt("guide_page").show(ui, |ui| {
        let def = self.def();
        ui.label(head("OpenCode Free-Tier Setup Guide", 18.0, C_TEXT));
        ui.label(
            RichText::new("Route zero-cost inference endpoints into OpenCode with automatic rate-limit awareness.")
                .size(12.0)
                .color(C_MUTED),
        );
        ui.add_space(14.0);
        let steps: [(&str, &str, &str); 3] = [
            ("STEP 1", "Add Provider Keys", "Open the API Keys tab and paste free-tier keys from OpenRouter, Google AI Studio, or Groq."),
            ("STEP 2", "Monitor Quotas", "Check RPM and daily request headroom before long coding sessions to avoid 429 throttling."),
            ("STEP 3", "Bind to OpenCode", "Click Set Active in OpenCode on any model to write it straight into your active profile."),
        ];
        if ui.available_width() < 780.0 {
            for (tag, title, body) in &steps {
                glass_card(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(mono(*tag, 11.0, C_PRIMARY));
                    ui.label(head(*title, 15.0, C_TEXT));
                    ui.label(RichText::new(*body).size(12.0).color(C_MUTED));
                });
                ui.add_space(12.0);
            }
        } else {
            ui.columns(3, |cols| {
                for (i, (tag, title, body)) in steps.iter().enumerate() {
                    let _ = i;
                    glass_card(&mut cols[i], |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(mono(*tag, 11.0, C_PRIMARY));
                        ui.label(head(*title, 15.0, C_TEXT));
                        ui.label(RichText::new(*body).size(12.0).color(C_MUTED));
                    });
                }
            });
            ui.add_space(14.0);
        }

        // selected provider signup guide
        glass_card(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(head(format!("{} — get a free key", def.name), 15.0, C_TEXT));
            ui.add_space(6.0);
            if def.signup.starts_with("http") {
                ui.hyperlink_to(RichText::new(def.signup).color(C_PRIMARY), def.signup);
            } else {
                ui.label(RichText::new(def.signup).color(C_MUTED));
            }
            ui.add_space(6.0);
            ui.label(RichText::new(def.steps).size(13.0).color(C_TEXT));
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("env var:").color(C_MUTED));
                let env_name = if def.env.is_empty() { "(none needed)" } else { def.env };
                ui.label(mono(env_name, 12.0, C_AMBER));
                if !def.env.is_empty() && ui.small_button("Copy").clicked() {
                    ui.ctx().copy_text(def.env.to_string());
                }
            });
            if !def.base.is_empty() {
                ui.label(mono(format!("base: {}", def.base), 11.0, C_MUTED));
            }
        });
        ui.add_space(14.0);

        // live config preview from the real opencode config
        let (cp, cm) = match self.current_model.split_once('/') {
            Some((p, m)) => (p.to_string(), m.to_string()),
            None => (String::new(), self.current_model.clone()),
        };
        let json_text = format!(
            "{{\n  \"provider\": \"{}\",\n  \"model\": \"{}\",\n  \"enforce_free_tier\": true\n}}",
            cp, cm
        );
        glass_card(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(RichText::new("OPENCODE CONFIG PREVIEW (opencode/default)").size(11.0).strong().color(C_OUTLINE));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(mono(self.current_model.clone(), 11.0, C_PRIMARY));
                });
            });
            ui.add_space(8.0);
            Frame::new()
                .fill(Color32::from_rgb(0x0A, 0x0F, 0x12))
                .stroke(Stroke::new(1.0_f32, Color32::from_rgba_premultiplied(62, 72, 79, 120)))
                .corner_radius(CornerRadius::same(10))
                .inner_margin(Margin::same(12))
                .show(ui, |ui| {
                    ui.label(mono(json_text, 12.0, C_TEXT));
                });
        });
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
                    ModelInfo { id: "llama-test-70b".into(), context: Some(131_072), max_out: Some(4096), price_in: "0.01".into(), price_out: "0.02".into(), owned_by: "test".into() },
                    ModelInfo { id: "mixtral-test-8x7b".into(), context: Some(32_768), max_out: None, price_in: String::new(), price_out: String::new(), owned_by: String::new() },
                ],
            },
        );
        harness.step();
        assert_eq!(harness.state().tab, Tab::Home);
        assert!(harness.query_by_label("Connected Providers").is_some(), "home renders connected providers");

        // nav: Home -> Providers & Models
        click_label(&mut harness, "Providers & Models");
        assert_eq!(harness.state().tab, Tab::Models);

        // sidebar: pick Groq (leftmost "Groq" node = sidebar card)
        {
            let nodes: Vec<_> = harness.get_all_by_label("Groq").collect();
            assert!(!nodes.is_empty());
            let sidebar = nodes.iter().min_by(|a, b| a.rect().left().partial_cmp(&b.rect().left()).unwrap()).unwrap();
            sidebar.click();
        }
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

        // nav: Add API Key -> type a key -> save
        click_label(&mut harness, "Add API Key");
        assert_eq!(harness.state().tab, Tab::Keys);
        let inputs: Vec<_> = harness.get_all_by_role(egui::accesskit::Role::PasswordInput).collect();
        assert_eq!(inputs.len(), 1, "exactly one text input on keys page");
        inputs[0].click();
        inputs[0].type_text("gsk_fake_test_key");
        harness.step();
        assert_eq!(harness.state().key_input, "gsk_fake_test_key");
        click_label(&mut harness, "Save API Key");
        let keys_file = std::fs::read_to_string(keys_path()).unwrap();
        assert!(keys_file.contains("GROQ_API_KEY=gsk_fake_test_key"), "key persisted: {}", keys_file);

        // nav: Guide shows signup link for groq
        click_label(&mut harness, "Guide");
        assert_eq!(harness.state().tab, Tab::Guide);
        assert!(harness.query_by_label_contains("console.groq").is_some(), "guide signup link visible");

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
                    ModelInfo { id: "llama-test-70b".into(), context: Some(131_072), max_out: Some(4096), price_in: "0.01".into(), price_out: "0.02".into(), owned_by: "test".into() },
                ],
            },
        );
        harness.step();
        // nav: Search all providers -> type -> click result -> lands on Models
        click_label(&mut harness, "Search");
        assert_eq!(harness.state().tab, Tab::Search);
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
                    models: vec![ModelInfo { id: "llama-test-70b".into(), context: Some(131_072), max_out: None, price_in: String::new(), price_out: String::new(), owned_by: String::new() }],
                },
            );
            harness.step();
            click_label(&mut harness, "Providers & Models");
            assert_eq!(harness.state().tab, Tab::Models, "models tab at {}x{}", w, h);
            click_label(&mut harness, "Add API Key");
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
            ("guide_1220", 1220.0, 780.0, false),
            ("search_1220", 1220.0, 780.0, false),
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
                ("chutes", 23),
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
                    })
                    .collect();
                if def.id == "openrouter" && !models.is_empty() {
                    models[0] = ModelInfo {
                        id: "meta-llama/llama-3.3-70b-instruct:free".into(),
                        context: Some(131_072),
                        max_out: Some(4096),
                        price_in: "0".into(),
                        price_out: "0".into(),
                        owned_by: "meta".into(),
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
            } else if name.contains("keys") {
                harness.state_mut().tab = Tab::Keys;
            } else if name.contains("guide") {
                harness.state_mut().tab = Tab::Guide;
            } else if name.contains("search") {
                harness.state_mut().tab = Tab::Search;
                harness.state_mut().search_all = "llama".to_string();
            }
            harness.step();
            harness.step();
            harness.snapshot(name);
        }
    }

}
