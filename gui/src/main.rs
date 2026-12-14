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

#[derive(Clone, PartialEq)]
enum Tab {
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

fn refresh_all(keys: Vec<(String, String)>, tx: Sender<Msg>) {
    let mut usage_tx = tx.clone();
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
        let url = sub_env(&format!("{}/models", def.base.trim_end_matches('/')), &keys);
        let tx2 = tx.clone();
        let id = def.id.to_string();
        let key_spawn = key.clone();
        std::thread::spawn(move || {
            let (ok, models) = match curl_get(&url, &key_spawn) {
                Some(text) => parse_models(&text),
                None => (false, Vec::new()),
            };
            let _ = tx2.send(Msg::ProviderData(id, ok, models));
        });
        if def.id == "openrouter" {
            let k2 = key.clone();
            std::thread::spawn(move || {
                let _ = usage_tx.send(Msg::Usage(fetch_openrouter_usage(&k2)));
            });
            usage_tx = tx.clone();
        }
    }
}

// ---------------------------------------------------------------- glass UI

const C_CYAN: Color32 = Color32::from_rgb(34, 211, 238);
const C_VIOLET: Color32 = Color32::from_rgb(167, 139, 250);
const C_GREEN: Color32 = Color32::from_rgb(52, 211, 153);
const C_AMBER: Color32 = Color32::from_rgb(251, 191, 36);
const C_RED: Color32 = Color32::from_rgb(248, 113, 113);
const C_TEXT: Color32 = Color32::from_rgb(226, 232, 240);
const C_MUTED: Color32 = Color32::from_rgb(148, 163, 184);

fn rgba(c: Color32, a: u8) -> Color32 {
    Color32::from_rgba_premultiplied(c.r(), c.g(), c.b(), a)
}

fn glass_frame() -> Frame {
    Frame::new()
        .fill(Color32::from_rgba_premultiplied(255, 255, 255, 14))
        .stroke(Stroke::new(1.0_f32, Color32::from_rgba_premultiplied(255, 255, 255, 55)))
        .corner_radius(CornerRadius::same(14))
        .inner_margin(Margin::same(12))
}

fn draw_background(ctx: &Context) {
    let rect = ctx.input(|i| i.screen_rect);
    let painter = ctx.layer_painter(egui::LayerId::background());
    let top = Color32::from_rgb(30, 27, 75);
    let mid = Color32::from_rgb(17, 24, 54);
    let bottom = Color32::from_rgb(8, 10, 22);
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
    painter.circle_filled(egui::Pos2::new(rect.right() - 90.0, rect.top() + 70.0), 150.0, rgba(C_CYAN, 26));
    painter.circle_filled(egui::Pos2::new(rect.left() + 120.0, rect.bottom() - 80.0), 190.0, rgba(C_VIOLET, 24));
    painter.circle_filled(egui::Pos2::new(rect.right() - 260.0, rect.bottom() - 180.0), 90.0, rgba(C_GREEN, 16));
}

fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let f = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(f(a.r(), b.r()), f(a.g(), b.g()), f(a.b(), b.b()))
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
}

impl Default for KdApp {
    fn default() -> Self {
        let (tx, rx) = channel::<Msg>();
        let keys = load_keys();
        let app = KdApp {
            states: HashMap::new(),
            selected: 0,
            tab: Tab::Models,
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

    fn refresh(&mut self) {
        self.states.clear();
        self.or_usage = None;
        refresh_all(self.keys.clone(), self.tx.clone());
    }
}

impl eframe::App for KdApp {
    fn update(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        // drain background results
        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                Msg::ProviderData(id, ok, models) => {
                    self.states.insert(id, ProviderState { status: Some(ok), models });
                }
                Msg::Usage(u) => self.or_usage = u,
            }
        }
        if !self.started {
            self.started = true;
        }
        draw_background(ctx);

        // ---- top bar ----
        egui::TopBottomPanel::top("top")
            .frame(Frame::new().fill(Color32::TRANSPARENT).inner_margin(Margin::same(14)))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(RichText::new("kd Free AI").size(26.0).strong().color(C_CYAN));
                        ui.label(RichText::new("free AI providers · keys · models · limits · OpenCode").size(12.0).color(C_MUTED));
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.button(RichText::new("⟳ Refresh").color(C_TEXT)).clicked() {
                            self.refresh();
                        }
                        ui.label(RichText::new(format!("current: {}", self.current_model)).size(13.0).color(C_AMBER));
                    });
                });
            });

        // ---- sidebar ----
        egui::SidePanel::left("providers")
            .default_width(272.0)
            .frame(
                Frame::new()
                    .fill(Color32::from_rgba_premultiplied(10, 12, 24, 165))
                    .corner_radius(CornerRadius::same(18))
                    .inner_margin(Margin::same(10))
                    .stroke(Stroke::new(1.0_f32, Color32::from_rgba_premultiplied(255, 255, 255, 40))),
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
                        glass_frame().show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            let title = RichText::new(def.name).size(15.0).strong()
                                .color(if selected { C_CYAN } else { C_TEXT });
                            if ui.selectable_label(selected, title).clicked() {
                                self.selected = i;
                                self.selected_model = None;
                                self.key_input.clear();
                            }
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("●").color(dot));
                                ui.label(RichText::new(&status_text).size(12.0).color(dot));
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
                    .fill(Color32::from_rgba_premultiplied(12, 14, 26, 175))
                    .corner_radius(CornerRadius::same(18))
                    .inner_margin(Margin::same(14))
                    .stroke(Stroke::new(1.0_f32, Color32::from_rgba_premultiplied(255, 255, 255, 40))),
            )
            .show(ctx, |ui| {
                // tabs
                ui.horizontal(|ui| {
                    for (label, tab) in [("Models", Tab::Models), ("API Keys", Tab::Keys), ("Guide", Tab::Guide)] {
                        let active = self.tab == tab;
                        let txt = RichText::new(label).size(15.0).strong()
                            .color(if active { Color32::BLACK } else { C_TEXT });
                        let btn = egui::Button::new(txt)
                            .fill(if active { C_CYAN } else { Color32::from_rgba_premultiplied(255, 255, 255, 22) })
                            .corner_radius(CornerRadius::same(10));
                        if ui.add(btn).clicked() {
                            self.tab = tab;
                        }
                    }
                });
                ui.add_space(10.0);
                if let Some((msg, ok)) = &self.message {
                    ui.label(RichText::new(msg).size(13.0).color(if *ok { C_GREEN } else { C_RED }));
                    ui.add_space(6.0);
                }

                match self.tab.clone() {
                    Tab::Models => self.ui_models(ui),
                    Tab::Keys => self.ui_keys(ui),
                    Tab::Guide => self.ui_guide(ui),
                }
            });

        ctx.request_repaint_after(std::time::Duration::from_millis(300));
    }
}

impl KdApp {
    fn ui_models(&mut self, ui: &mut Ui) {
        let def = self.def();
        let has_key = def.env.is_empty() || key_for(&self.keys, def.env).is_some();
        let (status_opt, models): (Option<bool>, Vec<ModelInfo>) = match self.state(def.id) {
            Some(st) => (st.status, st.models.clone()),
            None => (None, Vec::new()),
        };
        ui.horizontal(|ui| {
            ui.label(RichText::new(def.name).size(20.0).strong().color(C_CYAN));
            match status_opt {
                Some(true) => { ui.label(RichText::new("● available").color(C_GREEN)); }
                Some(false) => { ui.label(RichText::new("● unreachable / bad key").color(C_RED)); }
                None => {
                    if has_key {
                        ui.label(RichText::new("● loading…").color(C_AMBER));
                        ui.spinner();
                    } else {
                        ui.label(RichText::new("● add an API key first (API Keys tab)").color(C_MUTED));
                    }
                }
            }
        });
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new("filter:").color(C_MUTED));
            ui.add(egui::TextEdit::singleline(&mut self.search).hint_text("type model name… e.g. gpt, llama, coder").desired_width(320.0));
        });
        ui.add_space(8.0);

        let flt = self.search.to_lowercase();
        let filtered: Vec<&ModelInfo> = models
            .iter()
            .filter(|m| flt.is_empty() || m.id.to_lowercase().contains(&flt))
            .collect();
        ui.label(RichText::new(format!("{} models ({} shown)", models.len(), filtered.len())).size(12.0).color(C_MUTED));
        ui.add_space(6.0);

        // sync selection default
        if self.selected_model.is_none() {
            if let Some(first) = filtered.first() {
                self.selected_model = Some(first.id.clone());
            }
        }

        let mut clicked: Option<String> = None;
        ui.columns(2, |cols| {
            ScrollArea::vertical().id_salt("models").max_width(430.0).show(&mut cols[0], |ui| {
                if filtered.is_empty() {
                    ui.label(RichText::new("No models loaded yet — press Refresh or add a key.").color(C_MUTED));
                }
                for m in &filtered {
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
            // details card
            let detail_w = cols[1].available_width();
            glass_frame().show(&mut cols[1], |ui| {
                ui.set_width(detail_w);
                let sel = self.selected_model.clone().and_then(|sid| models.iter().find(|m| m.id == sid).cloned());
                match sel {
                    Some(m) => {
                        ui.label(RichText::new(&m.id).size(17.0).strong().color(C_CYAN));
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
                        let is_current = self.current_model == format!("{}/{}", def.id, m.id);
                        if is_current {
                            ui.add_space(6.0);
                            ui.label(RichText::new("✓ active in OpenCode").color(C_GREEN).strong());
                        }
                        ui.add_space(10.0);
                        let btn = egui::Button::new(RichText::new("Install to OpenCode").strong().color(Color32::BLACK))
                            .fill(C_GREEN)
                            .corner_radius(CornerRadius::same(10));
                        if ui.add(btn).clicked() {
                            // handled after columns (borrow)
                            clicked = Some(format!("\u{1}install:{}", m.id));
                        }
                    }
                    None => {
                        ui.label(RichText::new("Pick a model from the list.").color(C_MUTED));
                    }
                }
            });
        });
        if let Some(c) = clicked {
            if let Some(mid) = c.strip_prefix("\u{1}install:") {
                self.selected_model = Some(mid.to_string());
                self.do_install();
            } else {
                self.selected_model = Some(c);
            }
        }
    }

    fn ui_keys(&mut self, ui: &mut Ui) {
        let def = self.def();
        ui.label(RichText::new(def.name).size(20.0).strong().color(C_CYAN));
        ui.add_space(8.0);
        glass_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            if def.env.is_empty() {
                ui.label(RichText::new("This provider is free with no sign-up — no API key needed. 🎉").color(C_GREEN));
                return;
            }
            ui.label(RichText::new(format!("env var: {}", def.env)).color(C_MUTED));
            let cur = key_for(&self.keys, def.env);
            if let Some(v) = &cur {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("current key:").color(C_MUTED));
                    ui.label(RichText::new(mask_key(v)).color(C_AMBER));
                });
            } else {
                ui.label(RichText::new("current key: not set").color(C_MUTED));
            }
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("new key:").color(C_TEXT));
                ui.add(egui::TextEdit::singleline(&mut self.key_input).password(true).hint_text("paste API key…").desired_width(420.0));
            });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                let save = egui::Button::new(RichText::new("Save key").strong().color(Color32::BLACK))
                    .fill(C_CYAN).corner_radius(CornerRadius::same(10));
                if ui.add(save).clicked() {
                    self.save_key();
                }
                if cur.is_some() {
                    let del = egui::Button::new(RichText::new("Remove key").color(C_RED))
                    .fill(Color32::from_rgba_premultiplied(255, 255, 255, 18))
                        .corner_radius(CornerRadius::same(10));
                    if ui.add(del).clicked() {
                        self.remove_key();
                    }
                }
            });
            ui.add_space(6.0);
            ui.label(RichText::new("Keys are stored only in ~/.kd_ai/keys.env (mode 600). Use Guide tab if you need a free key.").size(12.0).color(C_MUTED));
        });
        ui.add_space(12.0);
        ui.label(RichText::new("Stored keys").size(14.0).strong().color(C_TEXT));
        let names: Vec<String> = self.keys.iter().map(|(k, _)| k.clone()).collect();
        if names.is_empty() {
            ui.label(RichText::new("(none yet)").color(C_MUTED));
        } else {
            for n in &names {
                ui.label(RichText::new(format!("• {}", n)).color(C_MUTED));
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

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1220.0, 780.0])
            .with_title("kd Free AI"),
        ..Default::default()
    };
    eframe::run_native(
        "kd Free AI",
        options,
        Box::new(|_cc| Ok(Box::new(KdApp::default()))),
    )
}
