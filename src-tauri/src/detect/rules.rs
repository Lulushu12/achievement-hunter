//! Per-game rule files (`achievement-hunter/rules@1`) for games without an achievement system.
//! User files in `<data>/rules/<game_id>.json` override bundled ones in `<project>/rules/`.
use super::runners::{self, steam};
use super::{Ctx, Detector, Request, WatchSpec};
use crate::db::{self, Db, Paths};
use crate::models::{Game, RuleTestResult, UnlockTarget};
use crate::settings::Settings;
use anyhow::{anyhow, bail, Result};
use regex::Regex;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use tauri::AppHandle;

pub const FORMAT: &str = "achievement-hunter/rules@1";

const HELP: &str = "Rules unlock achievements when a condition becomes true. Set \"when\" to a condition (null = rule disabled). \
Conditions: {\"fileExists\": \"path\"} or {\"fileExists\": {\"file\": \"glob\", \"min\": 3}} | \
{\"regex\": {\"file\": \"glob\", \"pattern\": \"re\", \"minMatches\": 1}} | \
{\"json\": {\"file\": \"f\", \"pointer\": \"/career/wins\", \"op\": \">=\", \"value\": 10}} | \
{\"ini\": {\"file\": \"f\", \"section\": \"Stats\", \"key\": \"Wins\", \"op\": \">=\", \"value\": 10}} | \
{\"bytes\": {\"file\": \"f\", \"offset\": 16, \"type\": \"u32le\", \"op\": \">=\", \"value\": 10}} (types u8 i8 u16le i16le u32le i32le u64le i64le f32le f64le, *be too; negative offset = from end) | \
{\"logLine\": {\"file\": \"f\", \"pattern\": \"re\"}} (only lines written after watching began) | \
{\"playtime\": {\"minutes\": 60}} | {\"all\": [..]} | {\"any\": [..]} | {\"not\": {..}}. \
Ops: == != > >= < <= contains exists. Paths may use globs (* ? [..] **) and placeholders {prefix} {install} {home} {user} {steam} {appid} {gameId} plus your own \"vars\". \
Files used by conditions are watched automatically; add extra paths to \"watch\" if needed. Use \"Test rules\" to see what each rule currently evaluates to.";

// ------------------------------------------------------------------ model

#[derive(Debug, Clone)]
pub struct RuleFile {
    pub game_id: Option<String>,
    pub set_id: Option<String>,
    pub vars: Vec<(String, String)>,
    pub watch: Vec<String>,
    pub rules: Vec<Rule>,
}

#[derive(Debug, Clone)]
pub struct Rule {
    pub achievement: String,
    pub set_id: Option<String>,
    pub when: Option<Cond>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Op {
    Eq,
    Ne,
    Gt,
    Ge,
    Lt,
    Le,
    Contains,
    Exists,
}

impl Op {
    fn parse(s: &str) -> Option<Op> {
        Some(match s.trim() {
            "==" | "=" => Op::Eq,
            "!=" => Op::Ne,
            ">" => Op::Gt,
            ">=" => Op::Ge,
            "<" => Op::Lt,
            "<=" => Op::Le,
            "contains" => Op::Contains,
            "exists" => Op::Exists,
            _ => return None,
        })
    }
    fn sym(self) -> &'static str {
        match self {
            Op::Eq => "==",
            Op::Ne => "!=",
            Op::Gt => ">",
            Op::Ge => ">=",
            Op::Lt => "<",
            Op::Le => "<=",
            Op::Contains => "contains",
            Op::Exists => "exists",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NumType {
    kind: char,
    bytes: usize,
    big: bool,
}

impl NumType {
    fn parse(s: &str) -> Option<NumType> {
        let s = s.trim().to_ascii_lowercase();
        let (body, big) = if let Some(b) = s.strip_suffix("be") {
            (b, true)
        } else {
            (s.strip_suffix("le").unwrap_or(&s), false)
        };
        let kind = body.chars().next()?;
        let bits: usize = body[1..].parse().ok()?;
        let ok = match kind {
            'u' | 'i' => matches!(bits, 8 | 16 | 32 | 64),
            'f' => matches!(bits, 32 | 64),
            _ => false,
        };
        ok.then_some(NumType { kind, bytes: bits / 8, big })
    }

    fn read(self, b: &[u8]) -> Option<Value> {
        let b = b.get(..self.bytes)?;
        let mut buf = [0u8; 8];
        if self.big {
            buf[8 - self.bytes..].copy_from_slice(b);
            buf.reverse();
        } else {
            buf[..self.bytes].copy_from_slice(b);
        }
        let raw = u64::from_le_bytes(buf);
        Some(match (self.kind, self.bytes) {
            ('u', _) => Value::from(raw),
            ('i', n) => {
                let shift = 64 - n * 8;
                Value::from(((raw << shift) as i64) >> shift)
            }
            ('f', 4) => serde_json::Number::from_f64(f32::from_bits(raw as u32) as f64).map(Value::Number)?,
            ('f', _) => serde_json::Number::from_f64(f64::from_bits(raw)).map(Value::Number)?,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone)]
pub enum Cond {
    FileExists { file: String, min: usize },
    Regex { file: String, pattern: Regex, min: usize },
    Json { file: String, pointer: String, op: Op, value: Option<Value> },
    Ini { file: String, section: Option<String>, key: String, op: Op, value: Option<Value> },
    Bytes { file: String, offset: i64, ty: NumType, op: Op, value: Option<Value> },
    LogLine { file: String, pattern: Regex },
    Playtime { minutes: f64 },
    All(Vec<Cond>),
    Any(Vec<Cond>),
    Not(Box<Cond>),
}

impl Cond {
    fn walk<'a>(&'a self, f: &mut impl FnMut(&'a Cond)) {
        f(self);
        match self {
            Cond::All(v) | Cond::Any(v) => v.iter().for_each(|c| c.walk(f)),
            Cond::Not(c) => c.walk(f),
            _ => {}
        }
    }

    fn file(&self) -> Option<&str> {
        match self {
            Cond::FileExists { file, .. }
            | Cond::Regex { file, .. }
            | Cond::Json { file, .. }
            | Cond::Ini { file, .. }
            | Cond::Bytes { file, .. }
            | Cond::LogLine { file, .. } => Some(file),
            _ => None,
        }
    }
}

// ------------------------------------------------------------------ parsing / validation

fn is_meta_key(k: &str) -> bool {
    k.starts_with('_') || matches!(k, "name" | "description" | "note" | "comment")
}

fn check_keys(o: &serde_json::Map<String, Value>, allowed: &[&str], path: &str) -> Result<(), String> {
    for k in o.keys() {
        if !allowed.contains(&k.as_str()) && !is_meta_key(k) {
            return Err(format!("{path}: unknown field \"{k}\" (expected {})", allowed.join(", ")));
        }
    }
    Ok(())
}

fn req_str(o: &serde_json::Map<String, Value>, k: &str, path: &str) -> Result<String, String> {
    match o.get(k) {
        Some(Value::String(s)) if !s.is_empty() => Ok(s.clone()),
        Some(_) => Err(format!("{path}.{k}: must be a non-empty string")),
        None => Err(format!("{path}: missing \"{k}\"")),
    }
}

fn opt_str(o: &serde_json::Map<String, Value>, k: &str, path: &str) -> Result<Option<String>, String> {
    match o.get(k) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => Ok(Some(s.clone())),
        Some(_) => Err(format!("{path}.{k}: must be a string")),
    }
}

fn opt_usize(o: &serde_json::Map<String, Value>, k: &str, path: &str, default: usize) -> Result<usize, String> {
    match o.get(k) {
        None | Some(Value::Null) => Ok(default),
        Some(v) => v.as_u64().map(|n| n as usize).ok_or_else(|| format!("{path}.{k}: must be a non-negative integer")),
    }
}

fn regex(o: &serde_json::Map<String, Value>, path: &str) -> Result<Regex, String> {
    let p = req_str(o, "pattern", path)?;
    Regex::new(&p).map_err(|e| format!("{path}.pattern: invalid regex: {e}"))
}

fn op_value(o: &serde_json::Map<String, Value>, path: &str) -> Result<(Op, Option<Value>), String> {
    let value = o.get("value").cloned();
    let op = match o.get("op") {
        None => {
            if value.is_some() {
                Op::Eq
            } else {
                Op::Exists
            }
        }
        Some(Value::String(s)) => Op::parse(s).ok_or_else(|| {
            format!("{path}.op: unknown operator \"{s}\" (expected == != > >= < <= contains exists)")
        })?,
        Some(_) => return Err(format!("{path}.op: must be a string")),
    };
    if op != Op::Exists && value.is_none() {
        return Err(format!("{path}: \"value\" is required for op \"{}\"", op.sym()));
    }
    Ok((op, value))
}

const COND_KINDS: &[&str] = &["fileExists", "regex", "json", "ini", "bytes", "logLine", "playtime", "all", "any", "not"];

fn parse_cond(v: &Value, path: &str) -> Result<Cond, String> {
    let Value::Object(outer) = v else {
        return Err(format!("{path}: a condition must be an object like {{\"json\": {{...}}}}"));
    };
    let kinds: Vec<&String> = outer.keys().filter(|k| !is_meta_key(k)).collect();
    let [kind] = kinds.as_slice() else {
        return Err(format!(
            "{path}: a condition needs exactly one of {} (found {})",
            COND_KINDS.join(", "),
            if kinds.is_empty() { "none".to_string() } else { kinds.iter().map(|k| k.as_str()).collect::<Vec<_>>().join(", ") }
        ));
    };
    let kind = kind.as_str();
    let body = &outer[kind];
    let p = format!("{path}.{kind}");
    let obj = || body.as_object().ok_or_else(|| format!("{p}: must be an object"));
    Ok(match kind {
        "fileExists" => match body {
            Value::String(s) => Cond::FileExists { file: s.clone(), min: 1 },
            _ => {
                let o = obj()?;
                check_keys(o, &["file", "min"], &p)?;
                Cond::FileExists { file: req_str(o, "file", &p)?, min: opt_usize(o, "min", &p, 1)?.max(1) }
            }
        },
        "regex" => {
            let o = obj()?;
            check_keys(o, &["file", "pattern", "minMatches"], &p)?;
            Cond::Regex { file: req_str(o, "file", &p)?, pattern: regex(o, &p)?, min: opt_usize(o, "minMatches", &p, 1)?.max(1) }
        }
        "json" => {
            let o = obj()?;
            check_keys(o, &["file", "pointer", "op", "value"], &p)?;
            let pointer = opt_str(o, "pointer", &p)?.unwrap_or_default();
            if !pointer.is_empty() && !pointer.starts_with('/') {
                return Err(format!("{p}.pointer: must start with \"/\" (RFC 6901), e.g. \"/career/wins\""));
            }
            let (op, value) = op_value(o, &p)?;
            Cond::Json { file: req_str(o, "file", &p)?, pointer, op, value }
        }
        "ini" => {
            let o = obj()?;
            check_keys(o, &["file", "section", "key", "op", "value"], &p)?;
            let (op, value) = op_value(o, &p)?;
            Cond::Ini { file: req_str(o, "file", &p)?, section: opt_str(o, "section", &p)?, key: req_str(o, "key", &p)?, op, value }
        }
        "bytes" => {
            let o = obj()?;
            check_keys(o, &["file", "offset", "type", "op", "value"], &p)?;
            let offset = match o.get("offset") {
                Some(Value::Number(n)) => n.as_i64().ok_or_else(|| format!("{p}.offset: must be an integer"))?,
                Some(Value::String(s)) => {
                    let s = s.trim();
                    let (neg, s) = s.strip_prefix('-').map(|r| (true, r)).unwrap_or((false, s));
                    let n = match s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")) {
                        Some(h) => i64::from_str_radix(h, 16),
                        None => s.parse(),
                    }
                    .map_err(|_| format!("{p}.offset: expected a number or hex string like \"0x1A\""))?;
                    if neg { -n } else { n }
                }
                None => return Err(format!("{p}: missing \"offset\"")),
                _ => return Err(format!("{p}.offset: must be an integer")),
            };
            let t = req_str(o, "type", &p)?;
            let ty = NumType::parse(&t).ok_or_else(|| format!("{p}.type: unknown type \"{t}\" (e.g. u8, u16le, u32le, i32le, u64le, f32le, f64le)"))?;
            let (op, value) = op_value(o, &p)?;
            Cond::Bytes { file: req_str(o, "file", &p)?, offset, ty, op, value }
        }
        "logLine" => {
            let o = obj()?;
            check_keys(o, &["file", "pattern"], &p)?;
            Cond::LogLine { file: req_str(o, "file", &p)?, pattern: regex(o, &p)? }
        }
        "playtime" => {
            let minutes = match body {
                Value::Number(n) => n.as_f64(),
                Value::Object(o) => {
                    check_keys(o, &["minutes"], &p)?;
                    o.get("minutes").and_then(Value::as_f64)
                }
                _ => None,
            }
            .ok_or_else(|| format!("{p}: expected {{\"minutes\": <number>}}"))?;
            Cond::Playtime { minutes }
        }
        "all" | "any" => {
            let arr = body.as_array().ok_or_else(|| format!("{p}: must be an array of conditions"))?;
            if arr.is_empty() {
                return Err(format!("{p}: must contain at least one condition"));
            }
            let list = arr.iter().enumerate().map(|(i, c)| parse_cond(c, &format!("{p}[{i}]"))).collect::<Result<Vec<_>, _>>()?;
            if kind == "all" { Cond::All(list) } else { Cond::Any(list) }
        }
        "not" => Cond::Not(Box::new(parse_cond(body, &p)?)),
        other => return Err(format!("{path}: unknown condition \"{other}\" (expected one of {})", COND_KINDS.join(", "))),
    })
}

/// 1-based line of the n-th `"achievement"` key, to point schema errors at the right rule.
fn line_of_rule(text: &str, n: usize) -> Option<usize> {
    let mut seen = 0;
    for (i, line) in text.lines().enumerate() {
        let c = line.matches("\"achievement\"").count();
        if seen + c > n {
            return Some(i + 1);
        }
        seen += c;
    }
    None
}

/// Parse and validate a rule file. Errors carry line/column (syntax) or a field path (schema).
pub fn parse(text: &str) -> Result<RuleFile, String> {
    let v: Value = serde_json::from_str(text.trim_start_matches('\u{feff}'))
        .map_err(|e| format!("line {}, column {}: {}", e.line(), e.column(), e))?;
    let Value::Object(top) = &v else { return Err("the file must contain a JSON object".into()) };
    check_keys(top, &["format", "gameId", "setId", "vars", "watch", "rules"], "file")?;
    match top.get("format").and_then(Value::as_str) {
        Some(FORMAT) => {}
        Some(other) => return Err(format!("format: unsupported \"{other}\" (expected \"{FORMAT}\")")),
        None => return Err(format!("missing \"format\": \"{FORMAT}\"")),
    }
    let game_id = opt_str(top, "gameId", "file")?;
    let set_id = opt_str(top, "setId", "file")?.filter(|s| !s.is_empty());
    let mut vars = vec![];
    match top.get("vars") {
        None | Some(Value::Null) => {}
        Some(Value::Object(m)) => {
            for (k, v) in m {
                if !k.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
                    return Err(format!("vars.{k}: names may only contain letters, digits and _"));
                }
                let s = v.as_str().ok_or_else(|| format!("vars.{k}: must be a string"))?;
                vars.push((k.clone(), s.to_string()));
            }
        }
        Some(_) => return Err("vars: must be an object of name -> string".into()),
    }
    let watch = match top.get("watch") {
        None | Some(Value::Null) => vec![],
        Some(Value::Array(a)) => a
            .iter()
            .enumerate()
            .map(|(i, x)| x.as_str().map(String::from).ok_or_else(|| format!("watch[{i}]: must be a string")))
            .collect::<Result<_, _>>()?,
        Some(_) => return Err("watch: must be an array of paths".into()),
    };
    let arr = match top.get("rules") {
        Some(Value::Array(a)) => a.as_slice(),
        None | Some(Value::Null) => &[],
        Some(_) => return Err("rules: must be an array".into()),
    };
    let mut rules = vec![];
    for (i, r) in arr.iter().enumerate() {
        let path = format!("rules[{i}]");
        let near = || line_of_rule(text, i).map(|l| format!(" (near line {l})")).unwrap_or_default();
        let o = r.as_object().ok_or_else(|| format!("{path}: must be an object{}", near()))?;
        let res = (|| {
            check_keys(o, &["achievement", "setId", "when"], &path)?;
            let achievement = req_str(o, "achievement", &path)?;
            let set_id = opt_str(o, "setId", &path)?.filter(|s| !s.is_empty());
            let when = match o.get("when") {
                None | Some(Value::Null) => None,
                Some(c) => Some(parse_cond(c, &format!("{path}.when"))?),
            };
            Ok::<_, String>(Rule { achievement, set_id, when })
        })();
        rules.push(res.map_err(|e| format!("{e}{}", near()))?);
    }
    Ok(RuleFile { game_id, set_id, vars, watch, rules })
}

// ------------------------------------------------------------------ files

fn check_game_id(game_id: &str) -> Result<()> {
    if game_id.is_empty() || game_id.contains(['/', '\\']) || game_id.starts_with('.') {
        bail!("invalid game id \"{game_id}\"");
    }
    Ok(())
}

pub fn user_file(paths: &Paths, game_id: &str) -> PathBuf {
    paths.rules.join(format!("{game_id}.json"))
}

pub fn bundled_file(game_id: &str) -> PathBuf {
    Paths::bundled_dir("rules").join(format!("{game_id}.json"))
}

fn read_rule_text(rules_dir: &Path, game_id: &str) -> Option<String> {
    let user = rules_dir.join(format!("{game_id}.json"));
    std::fs::read_to_string(user).ok().or_else(|| std::fs::read_to_string(bundled_file(game_id)).ok())
}

pub fn load_text(app: &AppHandle, game_id: &str) -> Result<Option<String>> {
    check_game_id(game_id)?;
    Ok(read_rule_text(&crate::library::state(app).paths.rules, game_id))
}

/// Validates and writes the user's rule file. Empty text removes the user file (bundled default applies again).
pub fn save_text(app: &AppHandle, game_id: &str, text: &str) -> Result<()> {
    check_game_id(game_id)?;
    let path = user_file(&crate::library::state(app).paths, game_id);
    if text.trim().is_empty() {
        if path.exists() {
            std::fs::remove_file(&path)?;
        }
        return Ok(());
    }
    let parsed = parse(text).map_err(|e| anyhow!("{e}"))?;
    if let Some(g) = parsed.game_id.as_deref().filter(|g| !g.is_empty() && *g != game_id) {
        bail!("gameId \"{g}\" doesn't match this game (\"{game_id}\")");
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, text)?;
    std::fs::rename(&tmp, &path)?;
    Ok(())
}

fn json_str(s: &str) -> String {
    serde_json::to_string(s).unwrap_or_else(|_| "\"\"".into())
}

pub fn template(app: &AppHandle, game_id: &str) -> Result<String> {
    check_game_id(game_id)?;
    let (game, set, achs) = crate::library::db(app).with(|c| {
        let game = db::get_game(c, game_id)?.ok_or_else(|| anyhow!("game not found: {game_id}"))?;
        let set = db::sets_for_game(c, game_id)?.into_iter().next();
        let achs = match &set {
            Some(s) => db::achievements_for_set(c, &s.id)?,
            None => vec![],
        };
        Ok((game, set, achs))
    })?;
    let mut vars: Vec<(String, String)> = vec![];
    if game.prefix_path.is_some() {
        vars.push(("docs".into(), "{prefix}/drive_c/users/{user}/Documents".into()));
        vars.push(("appdata".into(), "{prefix}/drive_c/users/{user}/AppData".into()));
    }
    if game.install_path.is_some() {
        vars.push(("game".into(), "{install}".into()));
    }
    if vars.is_empty() {
        vars.push(("saves".into(), "{home}/.local/share".into()));
    }
    let mut out = String::from("{\n");
    out += &format!("  \"format\": {},\n", json_str(FORMAT));
    out += &format!("  \"gameId\": {},\n", json_str(game_id));
    out += &format!("  \"setId\": {},\n", json_str(set.as_ref().map(|s| s.id.as_str()).unwrap_or("")));
    out += &format!("  \"_help\": {},\n", json_str(HELP));
    out += "  \"vars\": {\n";
    out += &vars.iter().map(|(k, v)| format!("    {}: {}", json_str(k), json_str(v))).collect::<Vec<_>>().join(",\n");
    out += "\n  },\n  \"watch\": [],\n  \"rules\": [";
    let rules: Vec<String> = achs
        .iter()
        .map(|a| {
            let label = if a.description.is_empty() { a.name.clone() } else { format!("{} — {}", a.name, a.description) };
            format!("\n    {{ \"achievement\": {}, \"name\": {}, \"when\": null }}", json_str(&a.id), json_str(&label))
        })
        .collect();
    out += &rules.join(",");
    out += if rules.is_empty() { "]\n}\n" } else { "\n  ]\n}\n" };
    Ok(out)
}

pub fn test(app: &AppHandle, game_id: &str) -> Result<Vec<RuleTestResult>> {
    check_game_id(game_id)?;
    let text = load_text(app, game_id)?.ok_or_else(|| anyhow!("This game has no rule file yet"))?;
    let file = parse(&text).map_err(|e| anyhow!("{e}"))?;
    let store = crate::library::db(app);
    let game = store.with(|c| db::get_game(c, game_id))?.ok_or_else(|| anyhow!("game not found: {game_id}"))?;
    let s = crate::library::settings(app);
    Ok(evaluate(&store, &s, &game, &file, Mode::Test)
        .into_iter()
        .map(|r| RuleTestResult { achievement_id: r.achievement, matched: r.matched, detail: r.detail })
        .collect())
}

// ------------------------------------------------------------------ evaluation

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Test,
    Live,
}

struct RuleEval {
    achievement: String,
    set_id: Option<String>,
    matched: bool,
    detail: String,
}

struct Outcome {
    ok: bool,
    detail: String,
}

fn out(ok: bool, detail: impl Into<String>) -> Outcome {
    Outcome { ok, detail: detail.into() }
}

struct Chunk {
    text: String,
    new_offset: u64,
    fresh: bool,
}

struct Env<'a> {
    db: Option<&'a Db>,
    game_id: String,
    vars: HashMap<String, String>,
    playtime_sec: i64,
    test: bool,
    since: i64,
    chunks: HashMap<PathBuf, Chunk>,
}

const MAX_READ: u64 = 16 * 1024 * 1024;
const MAX_LOG_CHUNK: u64 = 4 * 1024 * 1024;

fn builtin_vars(s: &Settings, game: &Game) -> HashMap<String, String> {
    let mut v = HashMap::new();
    v.insert("home".into(), runners::path_str(&runners::home()));
    v.insert("gameId".into(), game.id.clone());
    if let Some(p) = game.prefix_path.as_deref().filter(|p| !p.is_empty()) {
        v.insert("prefix".into(), p.trim_end_matches('/').to_string());
        if let Some(u) = runners::wine_user(Path::new(p)) {
            v.insert("user".into(), u);
        }
    }
    if v.get("user").is_none() {
        if let Ok(u) = std::env::var("USER") {
            v.insert("user".into(), u);
        }
    }
    if let Some(i) = game.install_path.as_deref().filter(|p| !p.is_empty()) {
        v.insert("install".into(), i.trim_end_matches('/').to_string());
    }
    if let Some(r) = steam::client_roots(s).first() {
        v.insert("steam".into(), runners::path_str(r));
    }
    if let Some(a) = game.steam_appid {
        v.insert("appid".into(), a.to_string());
    }
    v
}

fn substitute(s: &str, vars: &HashMap<String, String>) -> Result<String, String> {
    let mut outp = String::new();
    let mut rest = s;
    while let Some(start) = rest.find('{') {
        outp.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        match after.find('}') {
            Some(end) if !after[..end].is_empty() && after[..end].chars().all(|c| c.is_ascii_alphanumeric() || c == '_') => {
                let name = &after[..end];
                match vars.get(name) {
                    Some(v) => outp.push_str(v),
                    None => {
                        return Err(match name {
                            "prefix" => "{prefix} is not set for this game (no Wine prefix)".into(),
                            "install" => "{install} is not set for this game (no install path)".into(),
                            "appid" => "{appid} is not set for this game (no Steam appid)".into(),
                            "steam" => "{steam}: no Steam installation found".into(),
                            _ => format!("unknown placeholder {{{name}}}"),
                        })
                    }
                }
                rest = &after[end + 1..];
            }
            _ => {
                outp.push('{');
                rest = after;
            }
        }
    }
    outp.push_str(rest);
    Ok(outp)
}

fn resolve_vars(s: &Settings, game: &Game, file: &RuleFile) -> HashMap<String, String> {
    let mut vars = builtin_vars(s, game);
    let mut pending: Vec<(String, String)> = file.vars.clone();
    // User vars may reference each other; resolve in dependency order by repeated passes.
    for _ in 0..8 {
        let mut next = vec![];
        for (k, v) in pending {
            match substitute(&v, &vars) {
                Ok(r) => {
                    vars.insert(k, r);
                }
                Err(_) => next.push((k, v)),
            }
        }
        if next.is_empty() {
            break;
        }
        pending = next;
    }
    vars
}

fn has_glob(s: &str) -> bool {
    s.contains(['*', '?', '['])
}

fn meta(p: &Path) -> Option<std::fs::Metadata> {
    std::fs::metadata(p).ok()
}

fn read_capped(p: &Path) -> Result<Vec<u8>, String> {
    let f = std::fs::File::open(p).map_err(|e| format!("{}: {e}", p.display()))?;
    let mut buf = vec![];
    f.take(MAX_READ).read_to_end(&mut buf).map_err(|e| format!("{}: {e}", p.display()))?;
    Ok(buf)
}

fn short(p: &Path) -> String {
    let s = p.to_string_lossy();
    let home = runners::path_str(&runners::home());
    match s.strip_prefix(&home) {
        Some(r) => format!("~{r}"),
        None => s.into_owned(),
    }
}

fn render(v: &Value) -> String {
    match v {
        Value::String(s) => format!("{s:?}"),
        other => {
            let s = other.to_string();
            if s.len() > 60 { format!("{}…", &s[..s.char_indices().nth(57).map(|(i, _)| i).unwrap_or(s.len())]) } else { s }
        }
    }
}

fn as_int(v: &Value) -> Option<i128> {
    match v {
        Value::Number(n) => n.as_i64().map(i128::from).or_else(|| n.as_u64().map(i128::from)),
        Value::String(s) => s.trim().parse().ok(),
        Value::Bool(b) => Some(*b as i128),
        _ => None,
    }
}

fn as_f64(v: &Value) -> Option<f64> {
    match v {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().parse().ok(),
        Value::Bool(b) => Some(*b as u8 as f64),
        _ => None,
    }
}

fn as_text(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

fn loose_eq(a: &Value, b: &Value) -> bool {
    if let (Some(x), Some(y)) = (as_int(a), as_int(b)) {
        return x == y;
    }
    if let (Some(x), Some(y)) = (as_f64(a), as_f64(b)) {
        if !matches!((a, b), (Value::String(_), Value::String(_))) {
            return x == y;
        }
    }
    as_text(a) == as_text(b)
}

fn compare(actual: Option<&Value>, op: Op, expected: Option<&Value>) -> bool {
    let present = actual.is_some_and(|v| !v.is_null());
    if op == Op::Exists {
        return present;
    }
    let (Some(a), Some(e)) = (actual, expected) else { return false };
    match op {
        Op::Eq => loose_eq(a, e),
        Op::Ne => !loose_eq(a, e),
        Op::Contains => match a {
            Value::Array(items) => items.iter().any(|x| loose_eq(x, e)),
            Value::Object(m) => m.contains_key(&as_text(e)),
            _ => as_text(a).contains(&as_text(e)),
        },
        _ => {
            let ord = match (as_int(a), as_int(e)) {
                (Some(x), Some(y)) => x.partial_cmp(&y),
                _ => match (as_f64(a), as_f64(e)) {
                    (Some(x), Some(y)) => x.partial_cmp(&y),
                    _ => None,
                },
            };
            let Some(o) = ord else { return false };
            match op {
                Op::Gt => o.is_gt(),
                Op::Ge => o.is_ge(),
                Op::Lt => o.is_lt(),
                Op::Le => o.is_le(),
                _ => false,
            }
        }
    }
}

fn need(op: Op, value: Option<&Value>) -> String {
    match (op, value) {
        (Op::Exists, _) => "need: exists".into(),
        (_, Some(v)) => format!("need {} {}", op.sym(), render(v)),
        _ => String::new(),
    }
}

/// Minimal INI lookup: case-insensitive section/key; `section: None` searches everywhere.
fn ini_lookup(text: &str, section: Option<&str>, key: &str) -> Option<String> {
    let mut cur: Option<String> = None;
    for line in text.lines() {
        let l = line.trim();
        if l.is_empty() || l.starts_with(';') || l.starts_with('#') {
            continue;
        }
        if l.starts_with('[') && l.ends_with(']') {
            cur = Some(l[1..l.len() - 1].trim().to_string());
            continue;
        }
        let Some((k, v)) = l.split_once('=').or_else(|| l.split_once(':')) else { continue };
        let in_section = match section {
            None => true,
            Some(s) => cur.as_deref().is_some_and(|c| c.eq_ignore_ascii_case(s)),
        };
        if in_section && k.trim().eq_ignore_ascii_case(key) {
            let v = v.trim();
            let v = v.strip_prefix('"').and_then(|x| x.strip_suffix('"')).unwrap_or(v);
            return Some(v.to_string());
        }
    }
    None
}

fn unix_now() -> i64 {
    chrono::Utc::now().timestamp()
}

impl Env<'_> {
    fn kv_get(&self, k: &str) -> Option<String> {
        self.db?.with(|c| db::kv_get(c, k)).ok().flatten()
    }

    fn kv_set(&self, k: &str, v: &str) {
        if self.test {
            return;
        }
        if let Some(d) = self.db {
            let _ = d.with(|c| db::kv_set(c, k, v));
        }
    }

    fn files(&self, pattern: &str) -> Result<Vec<PathBuf>, String> {
        let p = substitute(pattern, &self.vars)?;
        let p = runners::path_str(&runners::expand_home(&p));
        if !has_glob(&p) {
            return Ok(vec![PathBuf::from(p)]);
        }
        let opts = glob::MatchOptions { case_sensitive: false, require_literal_separator: true, require_literal_leading_dot: false };
        let mut v: Vec<PathBuf> = glob::glob_with(&p, opts)
            .map_err(|e| format!("bad glob \"{p}\": {e}"))?
            .flatten()
            .take(1000)
            .collect();
        v.sort();
        Ok(v)
    }

    fn first_file(&self, pattern: &str) -> Result<PathBuf, String> {
        let files = self.files(pattern)?;
        files
            .iter()
            .find(|p| p.is_file())
            .cloned()
            .ok_or_else(|| format!("{}: not found", files.first().map(|p| short(p)).unwrap_or_else(|| pattern.to_string())))
    }

    fn chunk(&mut self, p: &Path) -> &Chunk {
        if !self.chunks.contains_key(p) {
            let c = self.read_chunk(p);
            self.chunks.insert(p.to_path_buf(), c);
        }
        &self.chunks[p]
    }

    fn off_key(&self, p: &Path) -> String {
        format!("rules:logoff:{}:{}", self.game_id, p.display())
    }

    fn read_chunk(&self, p: &Path) -> Chunk {
        let Some(m) = meta(p) else { return Chunk { text: String::new(), new_offset: 0, fresh: true } };
        let len = m.len();
        let stored = self.kv_get(&self.off_key(p)).and_then(|s| s.parse::<u64>().ok());
        let fresh = stored.is_none();
        let mut start = match stored {
            Some(o) if o <= len => o,
            Some(_) => 0,
            None => {
                let created = m.created().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs() as i64);
                if !self.test && created.is_some_and(|c| c >= self.since) { 0 } else { len }
            }
        };
        if len - start > MAX_LOG_CHUNK {
            start = len - MAX_LOG_CHUNK;
        }
        let mut buf = vec![];
        if let Ok(mut f) = std::fs::File::open(p) {
            if f.seek(SeekFrom::Start(start)).is_ok() {
                let _ = f.take(len - start).read_to_end(&mut buf);
            }
        }
        let complete = buf.iter().rposition(|&b| b == b'\n').map(|i| i + 1).unwrap_or(0);
        buf.truncate(complete);
        Chunk { text: String::from_utf8_lossy(&buf).into_owned(), new_offset: start + complete as u64, fresh }
    }

    fn commit(&self) {
        for (p, c) in &self.chunks {
            self.kv_set(&self.off_key(p), &c.new_offset.to_string());
        }
    }

    fn eval(&mut self, c: &Cond) -> Outcome {
        match c {
            Cond::FileExists { file, min } => match self.files(file) {
                Err(e) => out(false, e),
                Ok(files) => {
                    let n = files.iter().filter(|p| p.exists()).count();
                    let label = if files.len() == 1 && !has_glob(file) { short(&files[0]) } else { file.clone() };
                    if *min <= 1 {
                        out(n >= 1, format!("fileExists {label}: {}", if n >= 1 { "found" } else { "not found" }))
                    } else {
                        out(n >= *min, format!("fileExists {label}: {n} match(es) (need >= {min})"))
                    }
                }
            },
            Cond::Regex { file, pattern, min } => match self.files(file) {
                Err(e) => out(false, e),
                Ok(files) => {
                    let mut n = 0;
                    let mut read = 0;
                    for f in files.iter().filter(|p| p.is_file()) {
                        if let Ok(b) = read_capped(f) {
                            read += 1;
                            n += pattern.find_iter(&String::from_utf8_lossy(&b)).count();
                        }
                    }
                    if read == 0 {
                        return out(false, format!("regex /{}/: no file matches {file}", pattern.as_str()));
                    }
                    out(n >= *min, format!("regex /{}/ in {read} file(s): {n} match(es) (need >= {min})", pattern.as_str()))
                }
            },
            Cond::Json { file, pointer, op, value } => {
                let f = match self.first_file(file) {
                    Ok(f) => f,
                    Err(e) => return out(false, format!("json: {e}")),
                };
                let doc: Value = match read_capped(&f).and_then(|b| {
                    let t = String::from_utf8_lossy(&b).trim_start_matches('\u{feff}').to_string();
                    serde_json::from_str(&t).map_err(|e| format!("{}: invalid JSON ({e})", short(&f)))
                }) {
                    Ok(d) => d,
                    Err(e) => return out(false, format!("json: {e}")),
                };
                let actual = if pointer.is_empty() { Some(&doc) } else { doc.pointer(pointer) };
                let ok = compare(actual, *op, value.as_ref());
                let shown = actual.map(render).unwrap_or_else(|| "(missing)".into());
                let ptr = if pointer.is_empty() { "/" } else { pointer };
                out(ok, format!("json {ptr} = {shown} ({})", need(*op, value.as_ref())))
            }
            Cond::Ini { file, section, key, op, value } => {
                let f = match self.first_file(file) {
                    Ok(f) => f,
                    Err(e) => return out(false, format!("ini: {e}")),
                };
                let text = match read_capped(&f) {
                    Ok(b) => String::from_utf8_lossy(&b).trim_start_matches('\u{feff}').to_string(),
                    Err(e) => return out(false, format!("ini: {e}")),
                };
                let actual = ini_lookup(&text, section.as_deref(), key).map(Value::String);
                let ok = compare(actual.as_ref(), *op, value.as_ref());
                let label = match section {
                    Some(s) => format!("[{s}] {key}"),
                    None => key.clone(),
                };
                let shown = actual.as_ref().map(render).unwrap_or_else(|| "(missing)".into());
                out(ok, format!("ini {label} = {shown} ({})", need(*op, value.as_ref())))
            }
            Cond::Bytes { file, offset, ty, op, value } => {
                let f = match self.first_file(file) {
                    Ok(f) => f,
                    Err(e) => return out(false, format!("bytes: {e}")),
                };
                let data = match std::fs::read(&f) {
                    Ok(d) => d,
                    Err(e) => return out(false, format!("bytes: {}: {e}", short(&f))),
                };
                let pos = if *offset < 0 { data.len() as i64 + offset } else { *offset };
                let actual = (pos >= 0).then(|| data.get(pos as usize..)).flatten().and_then(|b| ty.read(b));
                let ok = compare(actual.as_ref(), *op, value.as_ref());
                let shown = actual.as_ref().map(render).unwrap_or_else(|| format!("(file is only {} bytes)", data.len()));
                out(ok, format!("bytes @{offset:#x} = {shown} ({})", need(*op, value.as_ref())))
            }
            Cond::LogLine { file, pattern } => {
                let latch = format!("rules:loghit:{}:{}:{}", self.game_id, file, pattern.as_str());
                if self.kv_get(&latch).is_some() {
                    return out(true, format!("logLine /{}/: seen earlier", pattern.as_str()));
                }
                let files = match self.files(file) {
                    Ok(f) => f,
                    Err(e) => return out(false, e),
                };
                let (mut hits, mut lines, mut old_hits, mut any) = (0, 0, 0, false);
                let test = self.test;
                for f in files.iter().filter(|p| p.is_file()) {
                    any = true;
                    let c = self.chunk(f);
                    lines += c.text.lines().count();
                    hits += c.text.lines().filter(|l| pattern.is_match(l)).count();
                    if test && c.fresh {
                        if let Ok(b) = read_capped(f) {
                            old_hits += String::from_utf8_lossy(&b).lines().filter(|l| pattern.is_match(l)).count();
                        }
                    }
                }
                if !any {
                    return out(false, format!("logLine /{}/: no file matches {file}", pattern.as_str()));
                }
                if hits > 0 {
                    self.kv_set(&latch, "1");
                    return out(true, format!("logLine /{}/: {hits} new matching line(s)", pattern.as_str()));
                }
                let mut d = format!("logLine /{}/: no match in {lines} new line(s)", pattern.as_str());
                if old_hits > 0 {
                    d += &format!("; {old_hits} older line(s) match but only lines written after watching began count");
                }
                out(false, d)
            }
            Cond::Playtime { minutes } => {
                let have = self.playtime_sec as f64 / 60.0;
                out(have >= *minutes, format!("playtime {:.0} min (need >= {minutes})", have.floor()))
            }
            Cond::All(list) | Cond::Any(list) => {
                let all = matches!(c, Cond::All(_));
                // No short-circuit: logLine conditions must consume their new lines every pass.
                let res: Vec<Outcome> = list.iter().map(|x| self.eval(x)).collect();
                let n = res.iter().filter(|r| r.ok).count();
                let ok = if all { n == res.len() } else { n > 0 };
                let parts: Vec<String> = res.iter().map(|r| format!("{} {}", if r.ok { "✓" } else { "✗" }, r.detail)).collect();
                out(ok, format!("{}({n}/{}): {}", if all { "all" } else { "any" }, res.len(), parts.join("; ")))
            }
            Cond::Not(inner) => {
                let r = self.eval(inner);
                out(!r.ok, format!("not ({})", r.detail))
            }
        }
    }
}

fn game_playtime(store: &Db, game_id: &str) -> i64 {
    store
        .with(|c| {
            let base: i64 = c
                .query_row("SELECT playtime_sec FROM games WHERE id = ?1", [game_id], |r| r.get(0))
                .unwrap_or(0);
            let open: Option<String> = c
                .query_row(
                    "SELECT started_at FROM play_sessions WHERE game_id = ?1 AND ended_at IS NULL ORDER BY id DESC LIMIT 1",
                    [game_id],
                    |r| r.get(0),
                )
                .ok();
            let live = open
                .and_then(|s| chrono::DateTime::parse_from_rfc3339(&s).ok())
                .map(|t| (chrono::Utc::now() - t.with_timezone(&chrono::Utc)).num_seconds().max(0))
                .unwrap_or(0);
            Ok(base + live)
        })
        .unwrap_or(0)
}

fn evaluate(store: &Db, s: &Settings, game: &Game, file: &RuleFile, mode: Mode) -> Vec<RuleEval> {
    let test = mode == Mode::Test;
    let (primary, unlocked, known): (Option<String>, HashSet<(String, String)>, HashSet<(String, String)>) = store
        .with(|c| {
            let primary = db::sets_for_game(c, &game.id)?.into_iter().next().map(|s| s.id);
            let mut unlocked = HashSet::new();
            let mut known = HashSet::new();
            let mut stmt = c.prepare(
                "SELECT a.set_id, a.id, u.set_id IS NOT NULL FROM achievements a
                   JOIN achievement_sets s ON s.id = a.set_id
                   LEFT JOIN unlocks u ON u.set_id = a.set_id AND u.achievement_id = a.id
                  WHERE s.game_id = ?1",
            )?;
            let rows = stmt.query_map([&game.id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, bool>(2)?)))?;
            for row in rows.flatten() {
                if row.2 {
                    unlocked.insert((row.0.clone(), row.1.clone()));
                }
                known.insert((row.0, row.1));
            }
            Ok((primary, unlocked, known))
        })
        .unwrap_or_default();

    let since_key = format!("rules:since:{}", game.id);
    let mut env = Env {
        db: Some(store),
        game_id: game.id.clone(),
        vars: resolve_vars(s, game, file),
        playtime_sec: game_playtime(store, &game.id),
        test,
        since: 0,
        chunks: HashMap::new(),
    };
    env.since = match env.kv_get(&since_key).and_then(|v| v.parse().ok()) {
        Some(t) => t,
        None => {
            let now = unix_now();
            env.kv_set(&since_key, &now.to_string());
            now
        }
    };

    let mut results = vec![];
    for r in &file.rules {
        let set_id = r.set_id.clone().or_else(|| file.set_id.clone()).or_else(|| primary.clone());
        let key = set_id.clone().map(|s| (s, r.achievement.clone()));
        let Some(cond) = &r.when else {
            results.push(RuleEval { achievement: r.achievement.clone(), set_id, matched: false, detail: "disabled (\"when\" is null)".into() });
            continue;
        };
        if !test && key.as_ref().is_some_and(|k| unlocked.contains(k)) {
            continue;
        }
        let o = env.eval(cond);
        let mut detail = o.detail;
        if key.as_ref().is_none_or(|k| !known.contains(k)) {
            detail = match &set_id {
                Some(sid) => format!("unknown achievement \"{}\" in list \"{sid}\" — {detail}", r.achievement),
                None => format!("this game has no achievement list — {detail}"),
            };
        } else if test && key.as_ref().is_some_and(|k| unlocked.contains(k)) {
            detail = format!("(already unlocked) {detail}");
        }
        results.push(RuleEval { achievement: r.achievement.clone(), set_id, matched: o.ok, detail });
    }
    env.commit();
    results
}

/// Paths to watch for a game's rules: explicit `watch` entries plus every file a condition reads.
fn watch_specs(s: &Settings, game: &Game, file: &RuleFile) -> (Vec<WatchSpec>, Vec<String>) {
    let vars = resolve_vars(s, game, file);
    let mut patterns: Vec<String> = file.watch.clone();
    for r in &file.rules {
        if let Some(c) = &r.when {
            c.walk(&mut |c| {
                if let Some(f) = c.file() {
                    patterns.push(f.to_string());
                }
            });
        }
    }
    let mut specs: Vec<WatchSpec> = vec![];
    let mut errors = vec![];
    for pat in patterns {
        let resolved = match substitute(&pat, &vars) {
            Ok(p) => runners::expand_home(&p),
            Err(e) => {
                errors.push(e);
                continue;
            }
        };
        let comps: Vec<_> = resolved.components().collect();
        let first_glob = comps.iter().position(|c| has_glob(&c.as_os_str().to_string_lossy()));
        let spec = match first_glob {
            None => WatchSpec { path: resolved.parent().map(Path::to_path_buf).unwrap_or(resolved.clone()), recursive: false },
            Some(i) => {
                let base: PathBuf = comps[..i].iter().collect();
                WatchSpec { path: base, recursive: i + 1 < comps.len() || pat.contains("**") }
            }
        };
        if spec.path.parent().is_none() {
            continue;
        }
        if let Some(existing) = specs.iter_mut().find(|x| x.path == spec.path) {
            existing.recursive |= spec.recursive;
        } else {
            specs.push(spec);
        }
    }
    (specs, errors)
}

// ------------------------------------------------------------------ detector

struct Loaded {
    game: Game,
    file: RuleFile,
    specs: Vec<WatchSpec>,
    uses_playtime: bool,
}

#[derive(Default)]
pub struct Rules {
    loaded: Vec<Loaded>,
    rules_dir: Option<PathBuf>,
    hashes: HashMap<String, u64>,
    dirty: Vec<String>,
    errors: Vec<String>,
    logged: HashSet<String>,
    request: Request,
}

impl Rules {
    fn run(&mut self, ctx: &Ctx, idx: usize, silent: bool) {
        let store = ctx.db();
        let l = &self.loaded[idx];
        for r in evaluate(&store, &ctx.settings, &l.game, &l.file, Mode::Live) {
            if !r.matched {
                continue;
            }
            if let Some(set_id) = r.set_id {
                ctx.report(UnlockTarget::Direct { set_id, achievement_id: r.achievement }, None, "rule", silent);
            }
        }
    }
}

impl Detector for Rules {
    fn id(&self) -> &'static str {
        "rules"
    }
    fn label(&self) -> &'static str {
        "Rule files"
    }
    fn enabled(&self, s: &Settings) -> bool {
        s.detection.rules
    }

    fn watches(&mut self, ctx: &Ctx) -> Vec<WatchSpec> {
        self.loaded.clear();
        self.errors.clear();
        self.rules_dir = Some(ctx.rules_dir.clone());
        for g in &ctx.games {
            if check_game_id(&g.id).is_err() {
                continue;
            }
            let Some(text) = read_rule_text(&ctx.rules_dir, &g.id) else { continue };
            let h = {
                use std::hash::{Hash, Hasher};
                let mut hs = std::collections::hash_map::DefaultHasher::new();
                text.hash(&mut hs);
                hs.finish()
            };
            if self.hashes.insert(g.id.clone(), h) != Some(h) {
                self.dirty.push(g.id.clone());
            }
            match parse(&text) {
                Ok(file) => {
                    let (specs, errs) = watch_specs(&ctx.settings, g, &file);
                    for e in errs {
                        self.errors.push(format!("{}: {e}", g.name));
                    }
                    let mut uses_playtime = false;
                    for r in &file.rules {
                        if let Some(c) = &r.when {
                            c.walk(&mut |c| uses_playtime |= matches!(c, Cond::Playtime { .. }));
                        }
                    }
                    self.loaded.push(Loaded { game: g.clone(), file, specs, uses_playtime });
                }
                Err(e) => self.errors.push(format!("{}: {e}", g.name)),
            }
        }
        for e in &self.errors {
            if self.logged.insert(e.clone()) {
                ctx.log("warn", format!("Rule file problem — {e}"));
            }
        }
        let mut specs = vec![WatchSpec { path: ctx.rules_dir.clone(), recursive: false }];
        for l in &self.loaded {
            specs.extend(l.specs.iter().cloned());
        }
        specs
    }

    fn sync(&mut self, ctx: &Ctx, silent: bool) {
        self.dirty.clear();
        for i in 0..self.loaded.len() {
            self.run(ctx, i, silent);
        }
    }

    fn reloaded(&mut self, ctx: &Ctx) {
        // New or edited rule files: evaluate now, silently (conditions may already have been true for ages).
        let dirty = std::mem::take(&mut self.dirty);
        for i in 0..self.loaded.len() {
            if dirty.contains(&self.loaded[i].game.id) {
                self.run(ctx, i, true);
            }
        }
    }

    fn changed(&mut self, ctx: &Ctx, paths: &[PathBuf]) {
        if self.rules_dir.as_ref().is_some_and(|d| paths.iter().any(|p| p.parent() == Some(d.as_path()) || p == d)) {
            self.request = Request::Reload;
        }
        let hit: Vec<usize> = (0..self.loaded.len())
            .filter(|&i| {
                self.loaded[i].specs.iter().any(|s| {
                    paths.iter().any(|p| p.starts_with(&s.path) && (s.recursive || p.parent() == Some(s.path.as_path()) || *p == s.path))
                })
            })
            .collect();
        for i in hit {
            self.run(ctx, i, false);
        }
    }

    fn game_event(&mut self, ctx: &Ctx, game_id: &str, _started: bool) {
        if let Some(i) = self.loaded.iter().position(|l| l.game.id == game_id) {
            self.run(ctx, i, false);
        }
    }

    fn tick(&mut self, ctx: &Ctx, playing: &[String]) {
        for i in 0..self.loaded.len() {
            if self.loaded[i].uses_playtime && playing.contains(&self.loaded[i].game.id) {
                self.run(ctx, i, false);
            }
        }
    }

    fn state(&self) -> (&'static str, String) {
        if !self.errors.is_empty() {
            return ("error", self.errors.join(" | "));
        }
        let n: usize = self.loaded.iter().map(|l| l.file.rules.iter().filter(|r| r.when.is_some()).count()).sum();
        if self.loaded.is_empty() {
            ("idle", "No rule files".into())
        } else {
            ("ok", format!("{} game(s), {n} active rule(s)", self.loaded.len()))
        }
    }

    fn take_request(&mut self) -> Request {
        std::mem::take(&mut self.request)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmpdir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("ah-rules-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn env(vars: HashMap<String, String>) -> Env<'static> {
        Env { db: None, game_id: "g".into(), vars, playtime_sec: 3600, test: true, since: 0, chunks: HashMap::new() }
    }

    #[test]
    fn parse_errors_are_helpful() {
        let e = parse("{\n \"format\": \"achievement-hunter/rules@1\",\n \"rules\": [ }").unwrap_err();
        assert!(e.starts_with("line 3"), "{e}");
        let e = parse(r#"{"format":"achievement-hunter/rules@1","rules":[{"achievement":"a","when":{"jsn":{}}}]}"#).unwrap_err();
        assert!(e.contains("rules[0].when") && e.contains("jsn"), "{e}");
        let e = parse(r#"{"format":"achievement-hunter/rules@1","rules":[{"achievement":"a","when":{"json":{"file":"x","pointer":"/a","op":"=>","value":1}}}]}"#).unwrap_err();
        assert!(e.contains("unknown operator"), "{e}");
        assert!(parse(r#"{"format":"x"}"#).is_err());
    }

    #[test]
    fn conditions_evaluate() {
        let d = tmpdir("eval");
        std::fs::write(d.join("career.json"), r#"{"career":{"wins":12,"name":"Radu","tags":["a","b"]}}"#).unwrap();
        std::fs::write(d.join("opts.ini"), "[Stats]\nWins = 7\nName=\"GRID\"\n").unwrap();
        std::fs::write(d.join("save.bin"), [0u8, 0, 0, 0, 42, 0, 0, 0, 0, 0, 0x80, 0x3f]).unwrap();
        std::fs::write(d.join("log.txt"), "race finished 1st\nrace finished 2nd\n").unwrap();
        std::fs::create_dir_all(d.join("PBgrade_a001")).unwrap();
        std::fs::create_dir_all(d.join("PBgrade_a002")).unwrap();
        let text = r#"{ "format": "achievement-hunter/rules@1", "vars": { "save": "{base}" },
          "rules": [
            { "achievement": "wins", "when": { "json": { "file": "{save}/career.json", "pointer": "/career/wins", "op": ">=", "value": 10 } } },
            { "achievement": "tag", "when": { "json": { "file": "{save}/career.json", "pointer": "/career/tags", "op": "contains", "value": "b" } } },
            { "achievement": "ini", "when": { "ini": { "file": "{save}/opts.ini", "section": "stats", "key": "wins", "op": ">", "value": "7" } } },
            { "achievement": "bytes", "when": { "all": [
                { "bytes": { "file": "{save}/save.bin", "offset": 4, "type": "u32le", "op": "==", "value": 42 } },
                { "bytes": { "file": "{save}/save.bin", "offset": -4, "type": "f32le", "op": "==", "value": 1.0 } } ] } },
            { "achievement": "grades", "when": { "fileExists": { "file": "{save}/PBgrade_*", "min": 2 } } },
            { "achievement": "regex", "when": { "regex": { "file": "{save}/*.txt", "pattern": "finished \\d", "minMatches": 2 } } },
            { "achievement": "not", "when": { "not": { "fileExists": "{save}/nope" } } },
            { "achievement": "play", "when": { "playtime": { "minutes": 61 } } },
            { "achievement": "bad", "when": { "fileExists": "{prefix}/x" } }
          ] }"#;
        let f = parse(text).unwrap();
        let mut vars = HashMap::new();
        vars.insert("base".to_string(), d.to_string_lossy().into_owned());
        let game = Game { id: "g".into(), ..Default::default() };
        let mut all = resolve_vars(&Settings::default(), &game, &f);
        all.extend(vars.clone());
        all.insert("save".into(), d.to_string_lossy().into_owned());
        let mut e = env(all);
        let got: Vec<(String, bool, String)> = f
            .rules
            .iter()
            .map(|r| {
                let o = e.eval(r.when.as_ref().unwrap());
                (r.achievement.clone(), o.ok, o.detail)
            })
            .collect();
        for g in &got {
            println!("{g:?}");
        }
        let m: HashMap<_, _> = got.iter().map(|(a, ok, _)| (a.as_str(), *ok)).collect();
        assert!(m["wins"] && m["tag"] && m["bytes"] && m["grades"] && m["regex"] && m["not"]);
        assert!(!m["ini"] && !m["play"] && !m["bad"]);
        assert!(got[0].2.contains("json /career/wins = 12 (need >= 10)"), "{}", got[0].2);
        assert!(got[8].2.contains("{prefix} is not set"), "{}", got[8].2);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn watch_spec_derivation() {
        let f = parse(r#"{ "format": "achievement-hunter/rules@1", "vars": {"s": "/tmp/x/save"}, "watch": ["{s}/**"],
            "rules": [ { "achievement": "a", "when": { "json": { "file": "/tmp/y/c.json", "pointer": "/a", "op": "exists" } } },
                       { "achievement": "b", "when": { "regex": { "file": "/tmp/z/*.log", "pattern": "x" } } } ] }"#)
        .unwrap();
        let (specs, errs) = watch_specs(&Settings::default(), &Game::default(), &f);
        assert!(errs.is_empty());
        let got: Vec<(String, bool)> = specs.iter().map(|s| (s.path.to_string_lossy().into_owned(), s.recursive)).collect();
        assert_eq!(got, vec![("/tmp/x/save".into(), true), ("/tmp/y".into(), false), ("/tmp/z".into(), false)]);
    }

    #[test]
    fn example_rule_file_is_valid() {
        let p = Paths::bundled_dir("rules").join("_example.json");
        let Ok(t) = std::fs::read_to_string(p) else { return };
        let f = parse(&t).unwrap();
        let home = runners::home();
        let game = Game {
            id: "grid".into(),
            prefix_path: Some(runners::path_str(&home.join(".wine"))),
            install_path: Some(runners::path_str(&home.join("Downloads/Race Driver - GRID"))),
            ..Default::default()
        };
        let mut e = env(resolve_vars(&Settings::default(), &game, &f));
        for r in &f.rules {
            match &r.when {
                Some(c) => {
                    let o = e.eval(c);
                    println!("{:<18} {} {}", r.achievement, if o.ok { "MATCH" } else { "no   " }, o.detail);
                }
                None => println!("{:<18} disabled", r.achievement),
            }
        }
        let (specs, errs) = watch_specs(&Settings::default(), &game, &f);
        println!("watch: {specs:?} errors: {errs:?}");
    }
}
