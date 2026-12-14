// kd Free AI — native desktop app (egui + glassmorphism) to manage free AI
// provider API keys, browse models, see limits, and install models into
// OpenCode. Shares storage with the kd_ai CLI:
//   keys:        ~/.kd_ai/keys.env          (KEY=value lines, mode 600)
//   opencodecfg: ~/.config/opencode/opencode.json(c)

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
    Models,
    Keys,
    Guide,
}

enum Msg {
    ProviderData(String, bool, Vec<ModelInfo>),
    Usage(Option<(String, Option<f64>)>),
}

struct ProviderState {
    status: Option<bool>,
    models: Vec<ModelInfo>,
}

// ---------------------------------------------------------------- storage

fn home() -> String {
    std::env::var("HOME").expect("HOME is not set")
}

fn keys_path() -> PathBuf {
    PathBuf::from(home()).join(".kd_ai").join("keys.env")
}

fn opencode_cfg_path() -> PathBuf {
    PathBuf::from(home())
        .join(".config")
        .join("opencode")
        .join("opencode.json(c)")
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
    let path = opencode_cfg_path();
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let mut cfg: serde_json::Value = match std::fs::read_to_string(&path) {
        Ok(content) if !content.trim().is_empty() => {
            serde_json::from_str(&content).map_err(|e| format!("config parse: {}", e))?
        }
        _ => serde_json::json!({ "$schema": "https://opencode.ai/config.json" }),
    };
    let obj = cfg.as_object_mut().ok_or("config is not a JSON object")?;
    let providers = obj.entry("providers").or_insert_with(|| serde_json::json!({}));
    let entry = serde_json::json!({
        "name": def.id,
        "env": if def.env.is_empty() { serde_json::json!([]) } else { serde_json::json!([def.env]) },
        "package": def.pkg,
        "settings": { "baseURL": def.base },
        "models": { "default": {} }
    });
    providers
        .as_object_mut()
        .ok_or("providers is not an object")?
        .insert(def.id.to_string(), entry);
    let model_ref = format!("{}/{}", def.id, model_id);
    obj.insert("model".to_string(), serde_json::Value::String(model_ref.clone()));
    let pretty = serde_json::to_string_pretty(&cfg).map_err(|e| e.to_string())?;
    std::fs::write(&path, pretty + "\n").map_err(|e| e.to_string())?;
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
        let (ok, models) = match curl_get(&url, &key) {
            Some(text) => parse_models(&text),
            None => (false, Vec::new()),
        };
        let _ = tx.send(Msg::ProviderData(id, ok, models));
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
const C_CYAN: Color32 = C_PRIMARY;
const C_GREEN: Color32 = Color32::from_rgb(0x34, 0xD3, 0x99);
const C_AMBER: Color32 = Color32::from_rgb(0xFF, 0xC1, 0x76);
const C_WARN: Color32 = Color32::from_rgb(0xFB, 0xBF, 0x24);
const C_RED: Color32 = Color32::from_rgb(0xFF, 0xB4, 0xAB);
const C_TEXT: Color32 = Color32::from_rgb(0xDE, 0xE3, 0xE8);
const C_MUTED: Color32 = Color32::from_rgb(0xBD, 0xC8, 0xD1);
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
}

fn glass_frame_selected() -> Frame {
    Frame::new()
        .fill(Color32::from_rgba_premultiplied(56, 189, 248, 42))
        .stroke(Stroke::new(1.0_f32, Color32::from_rgba_premultiplied(142, 213, 255, 170)))
        .corner_radius(CornerRadius::same(20))
        .inner_margin(Margin::same(16))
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
            .corner_radius(CornerRadius::same(20)),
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
    // soft liquid blobs
    painter.circle_filled(egui::Pos2::new(rect.right() - 90.0, rect.top() + 70.0), 150.0, rgba(C_PRIMARY, 22));
    painter.circle_filled(egui::Pos2::new(rect.left() + 120.0, rect.bottom() - 80.0), 190.0, rgba(Color32::from_rgb(0x21, 0x4B, 0x61), 110));
    painter.circle_filled(egui::Pos2::new(rect.right() - 260.0, rect.bottom() - 180.0), 90.0, rgba(C_GREEN, 16));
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
        usage_bar(ui, *fr, ui.available_width() * 0.92);
    }
    ui.label(RichText::new(sub.as_str()).size(12.0).color(C_MUTED));
}

fn usage_bar(ui: &mut Ui, frac: f64, width: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 10.0), Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::same(5), Color32::from_rgba_premultiplied(255, 255, 255, 28));
    let color = if frac < 0.7 { C_GREEN } else if frac < 0.9 { C_AMBER } else { C_RED };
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
                Msg::ProviderData(id, ok, models) => {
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
                    self.states.insert(id, ProviderState { status: Some(ok), models });
                }
                Msg::Usage(u) => self.or_usage = u,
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
                let wide = ui.available_width() > 820.0;
                ui.horizontal_wrapped(|ui| {
                    ui.vertical(|ui| {
                        ui.label(head("kd Free AI", 19.0, C_TEXT));
                        if wide {
                            ui.label(
                                RichText::new("free AI providers · keys · models · limits · OpenCode")
                                    .size(12.0)
                                    .color(C_MUTED),
                            );
                        }
                    });
                    ui.add_space(28.0);
                    // pill navigation
                    Frame::new()
                        .fill(Color32::from_rgba_premultiplied(27, 32, 36, 170))
                        .stroke(Stroke::new(1.0_f32, Color32::from_rgba_premultiplied(62, 72, 79, 140)))
                        .corner_radius(CornerRadius::same(255))
                        .inner_margin(Margin::symmetric(4, 4))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                let nav = [
                                    ("Home", Tab::Home),
                                    ("Providers & Models", Tab::Models),
                                    ("Add API Key", Tab::Keys),
                                    ("Guide", Tab::Guide),
                                ];
                                for (label, tab) in nav {
                                    let active = self.tab == tab;
                                    let txt = RichText::new(label).size(13.0)
                                        .color(if active { C_ON_PRIMARY } else { C_MUTED });
                                    let btn = egui::Button::new(txt)
                                        .fill(if active { C_PRIMARY } else { Color32::TRANSPARENT })
                                        .corner_radius(CornerRadius::same(20));
                                    if ui.add(btn).clicked() {
                                        self.tab = tab;
                                    }
                                }
                            });
                        });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if pill_secondary(ui, "⟳ Refresh") {
                            self.refresh();
                        }
                        Frame::new()
                            .fill(Color32::from_rgba_premultiplied(27, 32, 36, 180))
                            .stroke(Stroke::new(1.0_f32, Color32::from_rgba_premultiplied(62, 72, 79, 140)))
                            .corner_radius(CornerRadius::same(255))
                            .inner_margin(Margin::symmetric(12, 5))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new("path:").size(12.0).color(C_MUTED));
                                    ui.label(mono(self.current_model.clone(), 12.0, C_PRIMARY));
                                });
                            });
                    });
                });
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
                ui.label(RichText::new("PROVIDERS").size(11.0).strong().color(C_MUTED));
                ui.add_space(6.0);
                ScrollArea::vertical().show(ui, |ui| {
                    for (i, def) in DEFS.iter().enumerate() {
                        let selected = i == self.selected;
                        let st = self.state(def.id);
                        let (dot, status_text) = match st.and_then(|s| s.status) {
                            Some(true) => (C_GREEN, "OK".to_string()),
                            Some(false) => (C_RED, "FAIL".to_string()),
                            None => {
                                if def.env.is_empty() || key_for(&self.keys, def.env).is_some() {
                                    (C_AMBER, "…".to_string())
                                } else {
                                    (C_MUTED, "no key".to_string())
                                }
                            }
                        };
                        let mc = st.map(|s| s.models.len()).unwrap_or(0);
                        let frame = if selected { glass_frame_selected() } else { glass_frame() };
                        frame.show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            let title = head(def.name, 15.0, if selected { C_PRIMARY } else { C_TEXT });
                            if ui.selectable_label(selected, title).clicked() {
                                self.selected = i;
                                self.selected_model = None;
                                self.key_input.clear();
                            }
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("●").color(dot));
                                ui.label(mono(status_text.clone(), 12.0, dot));
                                if mc > 0 {
                                    ui.label(RichText::new(format!("· {} models", mc)).size(12.0).color(C_MUTED));
                                }
                            });
                            if def.id == "openrouter" {
                                if let Some((line, frac)) = &self.or_usage {
                                    ui.label(RichText::new(line).size(11.0).color(C_AMBER));
                                    if let Some(fr) = frac {
                                        usage_bar(ui, *fr, ui.available_width().min(200.0));
                                    }
                                }
                            }
                        });
                        ui.add_space(8.0);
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
                glass_frame().show(ui, |ui| {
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
            glass_frame().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    ui.vertical(|ui| {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("ACTIVE OPENCODE MODEL").size(11.0).strong().color(C_PRIMARY));
                            let (badge, bg, fg) = if cur_online {
                                ("Online · Free Tier", C_SUCCESS_CONTAINER, C_ON_SUCCESS_CONTAINER)
                            } else {
                                ("Not connected", C_ERROR_CONTAINER, C_ON_ERROR_CONTAINER)
                            };
                            ui.label(mono(badge, 11.0, fg).background_color(bg));
                        });
                        let pretty_raw = cur_model_id.rsplit('/').next().unwrap_or(&cur_model_id);
                        let pretty = pretty_raw
                            .split(['-', '_'])
                            .map(|w| {
                                let mut c = w.chars();
                                match c.next() {
                                    Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
                                    None => String::new(),
                                }
                            })
                            .collect::<Vec<_>>()
                            .join(" ");
                        ui.label(head(pretty, 24.0, C_TEXT));
                        let sub = format!(
                            "{} · {}{}",
                            cur_provider_name,
                            cur_model_id,
                            cur_ctx.map(|c| format!(" · {} tok", fmt_num(c))).unwrap_or_default()
                        );
                        ui.label(mono(sub, 12.0, C_MUTED));
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if pill_primary(ui, format!("Browse {} Models", total_models)) {
                            self.tab = Tab::Models;
                        }
                        if pill_secondary(ui, "Add API Key") {
                            self.tab = Tab::Keys;
                        }
                    });
                });
            });
            ui.add_space(16.0);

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
                    glass_frame().show(ui, |ui| {
                        telemetry_card_inner(ui, card);
                    });
                    ui.add_space(12.0);
                }
            } else {
                ui.columns(3, |cols| {
                    let ws: Vec<f32> = (0..3).map(|i| cols[i].available_width()).collect();
                    for (i, card) in tele_cards.iter().enumerate() {
                        let w = ws[i];
                        glass_frame().show(&mut cols[i], |ui| {
                            ui.set_width(w);
                            telemetry_card_inner(ui, card);
                        });
                    }
                });
            }
            ui.add_space(16.0);

            // connected providers + opencode profile
            ui.columns(2, |cols| {
                glass_frame().show(&mut cols[0], |ui| {
                    ui.horizontal(|ui| {
                        ui.label(head("Connected Providers", 15.0, C_TEXT));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui.small_button(RichText::new(format!("View all {}", DEFS.len())).color(C_PRIMARY)).clicked() {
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
                glass_frame().show(&mut cols[1], |ui| {
                    ui.horizontal(|ui| {
                        ui.label(head("OpenCode Profile", 15.0, C_TEXT));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.label(mono(cur.clone(), 11.0, C_PRIMARY));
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

    fn model_list_widget(&mut self, ui: &mut Ui, filtered: &[ModelInfo], max_height: Option<f32>) -> Option<String> {
        let mut clicked: Option<String> = None;
        let mut area = ScrollArea::vertical().id_salt("models");
        if let Some(h) = max_height {
            area = area.max_height(h);
        }
        area.show(ui, |ui| {
            if filtered.is_empty() {
                ui.label(RichText::new("No models loaded yet — press Refresh or add a key.").color(C_MUTED));
            }
            for m in filtered {
                let suffix = match m.context {
                    Some(c) => format!("  ({} ctx)", fmt_num(c)),
                    None => String::new(),
                };
                let label = RichText::new(format!("{}{}", m.id, suffix)).color(C_TEXT);
                if ui.selectable_label(self.selected_model.as_deref() == Some(m.id.as_str()), label).clicked() {
                    clicked = Some(m.id.clone());
                }
            }
        });
        clicked
    }

    fn model_details_widget(&mut self, ui: &mut Ui, models: &[ModelInfo], provider_id: &str) -> Option<String> {
        let mut clicked: Option<String> = None;
        let w = ui.available_width();
        glass_frame().show(ui, |ui| {
            ui.set_width(w);
            let sel = self
                .selected_model
                .clone()
                .and_then(|sid| models.iter().find(|m| m.id == sid).cloned());
            match sel {
                Some(m) => {
                    ui.label(head(m.id.clone(), 17.0, C_PRIMARY));
                    ui.add_space(6.0);
                    let row = |ui: &mut Ui, k: &str, v: String| {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(k).color(C_MUTED));
                            ui.label(RichText::new(v).color(C_TEXT));
                        });
                    };
                    row(ui, "context:    ", m.context.map(fmt_num).unwrap_or_else(|| "?".into()));
                    row(ui, "max output: ", m.max_out.map(fmt_num).unwrap_or_else(|| "?".into()));
                    if !m.price_in.is_empty() || !m.price_out.is_empty() {
                        row(ui, "price in:   ", if m.price_in.is_empty() { "-".into() } else { m.price_in.clone() });
                        row(ui, "price out:  ", if m.price_out.is_empty() { "-".into() } else { m.price_out.clone() });
                    }
                    if !m.owned_by.is_empty() {
                        row(ui, "owned by:   ", m.owned_by.clone());
                    }
                    if self.current_model == format!("{}/{}", provider_id, m.id) {
                        ui.add_space(6.0);
                        ui.label(RichText::new("✓ active in OpenCode").color(C_GREEN).strong());
                    }
                    ui.add_space(10.0);
                    ui.horizontal_wrapped(|ui| {
                        if pill_secondary(ui, "Copy Model ID") {
                            clicked = Some(format!("\u{1}copy:{}", m.id));
                        }
                        if pill_primary(ui, "Set Active in OpenCode") {
                            clicked = Some(format!("\u{1}install:{}", m.id));
                        }
                    });
                }
                None => {
                    ui.label(RichText::new("Pick a model from the list.").color(C_MUTED));
                }
            }
        });
        clicked
    }

    fn ui_models(&mut self, ui: &mut Ui) {
        let def = self.def();
        let has_key = def.env.is_empty() || key_for(&self.keys, def.env).is_some();
        let (status_opt, models): (Option<bool>, Vec<ModelInfo>) = match self.state(def.id) {
            Some(st) => (st.status, st.models.clone()),
            None => (None, Vec::new()),
        };
        ui.horizontal(|ui| {
            ui.label(head(def.name, 20.0, C_TEXT));
            let (badge, bg, fg) = match status_opt {
                Some(true) => ("Online", C_SUCCESS_CONTAINER, C_ON_SUCCESS_CONTAINER),
                Some(false) => ("Unreachable", C_ERROR_CONTAINER, C_ON_ERROR_CONTAINER),
                None => {
                    if has_key {
                        ("Loading…", Color32::from_rgb(0x45, 0x1A, 0x03), Color32::from_rgb(0xFD, 0xE6, 0x8A))
                    } else {
                        ("No key — add in API Keys", Color32::from_rgb(0x25, 0x2B, 0x2E), C_MUTED)
                    }
                }
            };
            ui.label(mono(badge, 11.0, fg).background_color(bg));
            if status_opt.is_none() && has_key {
                ui.spinner();
            }
        });
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new("filter:").color(C_MUTED));
            ui.add(egui::TextEdit::singleline(&mut self.search).hint_text("type model name… e.g. gpt, llama, coder").desired_width(320.0));
        });
        ui.add_space(8.0);

        let flt = self.search.to_lowercase();
        let filtered: Vec<ModelInfo> = models
            .iter()
            .filter(|m| flt.is_empty() || m.id.to_lowercase().contains(&flt))
            .cloned()
            .collect();
        ui.label(RichText::new(format!("{} models ({} shown)", models.len(), filtered.len())).size(12.0).color(C_MUTED));
        ui.add_space(6.0);
        // limits / stats mini-cards (real data only)
        let max_ctx = models.iter().filter_map(|m| m.context).max();
        let usage_short = if def.id == "openrouter" {
            self.or_usage
                .as_ref()
                .map(|(l, _)| {
                    let s = l.split(" used").next().unwrap_or(l);
                    s.split(" / ").next().unwrap_or(s).trim().to_string()
                })
                .unwrap_or_else(|| "—".to_string())
        } else {
            "free tier".to_string()
        };
        let limit_cards: Vec<(String, String)> = vec![
            ("USAGE".to_string(), usage_short),
            ("MODELS".to_string(), models.len().to_string()),
            (
                "MAX CONTEXT".to_string(),
                max_ctx.map(|c| format!("{} tok", fmt_num(c))).unwrap_or_else(|| "?".to_string()),
            ),
        ];
        ui.columns(3, |cols| {
            for (i, (label, value)) in limit_cards.iter().enumerate() {
                glass_frame().show(&mut cols[i], |ui| {
                    ui.label(RichText::new(label.as_str()).size(11.0).strong().color(C_MUTED));
                    ui.label(head(value.clone(), 16.0, C_TEXT));
                });
            }
        });
        ui.add_space(8.0);

        // sync selection default
        if self.selected_model.is_none() {
            if let Some(first) = filtered.first() {
                self.selected_model = Some(first.id.clone());
            }
        }

        let mut clicked: Option<String> = None;
        if ui.available_width() < 760.0 {
            clicked = self.model_list_widget(ui, &filtered, Some(240.0));
            ui.add_space(10.0);
            if let Some(c2) = self.model_details_widget(ui, &models, def.id) {
                clicked = Some(c2);
            }
        } else {
            ui.columns(2, |cols| {
                if let Some(c1) = self.model_list_widget(&mut cols[0], &filtered, None) {
                    clicked = Some(c1);
                }
                if let Some(c2) = self.model_details_widget(&mut cols[1], &models, def.id) {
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
            } else {
                self.selected_model = Some(c);
            }
        }
    }

    fn ui_keys(&mut self, ui: &mut Ui) {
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
        glass_frame().show(ui, |ui| {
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
        ui.label(head("Stored keys", 14.0, C_TEXT));
        if self.keys.is_empty() {
            ui.label(RichText::new("(none yet)").color(C_MUTED));
        } else {
            for (k, _) in &self.keys {
                ui.label(mono(format!("• {}", k), 12.0, C_MUTED));
            }
        }
    }

    fn ui_guide(&mut self, ui: &mut Ui) {
        let def = self.def();
        ui.label(RichText::new(format!("{} — free guide", def.name)).size(20.0).strong().color(C_CYAN));
        ui.add_space(10.0);
        glass_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new("1. Get a free API key:").color(C_TEXT));
            if def.signup.starts_with("http") {
                ui.hyperlink_to(RichText::new(def.signup).color(C_CYAN), def.signup);
            } else {
                ui.label(RichText::new(def.signup).color(C_MUTED));
            }
            ui.add_space(6.0);
            ui.label(RichText::new("2. Steps:").color(C_TEXT));
            ui.label(RichText::new(def.steps).color(C_MUTED));
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("env var:").color(C_MUTED));
                let env_name = if def.env.is_empty() { "(none needed)" } else { def.env };
                ui.label(RichText::new(env_name).color(C_AMBER));
                if !def.env.is_empty() && ui.button("Copy").clicked() {
                    ui.ctx().copy_text(def.env.to_string());
                }
            });
            if !def.base.is_empty() {
                ui.label(RichText::new(format!("base URL: {}", def.base)).size(11.0).color(C_MUTED));
            }
            ui.add_space(8.0);
            ui.label(RichText::new("Then paste the key in the API Keys tab and press Refresh.").color(C_TEXT));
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
        click_label(&mut harness, "llama-test-70b  (131,072 ctx)");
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

        drop(harness);

        // ---------- responsive: small windows still usable ----------
        for (w, h) in [(820.0, 600.0), (700.0, 540.0)] {
            let mut harness = make_harness(w, h);
            harness.step();
            harness.state_mut().states.insert(
                "groq".to_string(),
                ProviderState {
                    status: Some(true),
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
}
