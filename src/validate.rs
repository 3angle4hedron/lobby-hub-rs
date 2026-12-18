//! Validation for `lobby group ask` requests (JSON body and query string).

use crate::json::Json;

pub const MAX_QUESTION_CHARS: usize = 4000;
pub const MIN_USERS: u32 = 1;
pub const MAX_USERS: u32 = 64;
pub const MIN_MAX_PROFILES: u32 = 1;
pub const MAX_MAX_PROFILES: u32 = 32;
pub const MAX_PROFILE_NAME_LEN: usize = 64;
pub const EFFORTS: [&str; 4] = ["auto", "low", "medium", "high"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Profiles {
    Auto,
    All,
    List(Vec<String>),
}

impl Profiles {
    pub fn as_arg(&self) -> Option<String> {
        match self {
            Profiles::Auto => None,
            Profiles::All => Some("all".to_string()),
            Profiles::List(names) => Some(names.join(",")),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AskRequest {
    pub question: String,
    pub users: u32,
    pub profiles: Profiles,
    pub effort: String,
    pub max_profiles: Option<u32>,
}

/// Profile names: `^[a-z0-9_-]+$`, capped at 64 chars.
pub fn valid_profile_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= MAX_PROFILE_NAME_LEN
        && name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-')
}

fn parse_u32_field(v: &Json, field: &str) -> Result<u32, String> {
    match v {
        Json::Num(n) => {
            if !n.is_finite() || n.fract() != 0.0 {
                return Err(format!("{field} must be a whole number"));
            }
            u32::try_from(*n as i64).map_err(|_| format!("{field} is out of range"))
        }
        Json::Str(s) => s.trim().parse::<u32>().map_err(|_| format!("{field} must be a whole number")),
        _ => Err(format!("{field} must be a whole number")),
    }
}

fn parse_profiles_value(v: &Json) -> Result<Profiles, String> {
    match v {
        Json::Str(s) => {
            let t = s.trim();
            if t.eq_ignore_ascii_case("all") {
                Ok(Profiles::All)
            } else if t.eq_ignore_ascii_case("auto") {
                Ok(Profiles::Auto)
            } else {
                let names: Vec<String> = t.split(',').map(|p| p.trim().to_string()).filter(|p| !p.is_empty()).collect();
                validate_profile_list(names)
            }
        }
        Json::Arr(items) => {
            let mut names = Vec::with_capacity(items.len());
            for item in items {
                match item.as_str() {
                    Some(s) => names.push(s.trim().to_string()),
                    None => return Err("profiles entries must be strings".into()),
                }
            }
            validate_profile_list(names)
        }
        Json::Null => Ok(Profiles::All),
        _ => Err("profiles must be \"all\" or an array of profile names".into()),
    }
}

fn validate_profile_list(names: Vec<String>) -> Result<Profiles, String> {
    if names.is_empty() {
        return Err("profiles must not be empty: use \"all\" or choose at least one profile".into());
    }
    if names.iter().any(|n| n.eq_ignore_ascii_case("all")) {
        return Ok(Profiles::All);
    }
    if names.iter().any(|n| n.eq_ignore_ascii_case("auto")) {
        return Ok(Profiles::Auto);
    }
    let mut out: Vec<String> = Vec::new();
    for name in names {
        if !valid_profile_name(&name) {
            return Err(format!(
                "invalid profile name {:?}: names must match ^[a-z0-9_-]+$ (max {MAX_PROFILE_NAME_LEN} chars)",
                name
            ));
        }
        if !out.contains(&name) {
            out.push(name);
        }
    }
    Ok(Profiles::List(out))
}

pub fn validate_question(q: &str) -> Result<String, String> {
    let trimmed = q.trim();
    if trimmed.is_empty() {
        return Err("question is required and must not be empty".into());
    }
    let chars = trimmed.chars().count();
    if chars > MAX_QUESTION_CHARS {
        return Err(format!("question is too long: {chars} characters (max {MAX_QUESTION_CHARS})"));
    }
    Ok(trimmed.to_string())
}

pub fn validate_users(users: u32) -> Result<u32, String> {
    if !(MIN_USERS..=MAX_USERS).contains(&users) {
        return Err(format!("users must be between {MIN_USERS} and {MAX_USERS} (got {users})"));
    }
    Ok(users)
}

pub fn validate_max_profiles(max_profiles: u32) -> Result<u32, String> {
    if !(MIN_MAX_PROFILES..=MAX_MAX_PROFILES).contains(&max_profiles) {
        return Err(format!(
            "max_profiles must be between {MIN_MAX_PROFILES} and {MAX_MAX_PROFILES} (got {max_profiles})"
        ));
    }
    Ok(max_profiles)
}

pub fn validate_effort(effort: &str) -> Result<String, String> {
    let e = effort.trim().to_ascii_lowercase();
    if EFFORTS.contains(&e.as_str()) {
        Ok(e)
    } else {
        Err(format!("effort must be one of {} (got {:?})", EFFORTS.join("|"), effort))
    }
}

/// Parse and validate the POST /ask JSON body.
pub fn parse_ask_json(body: &str) -> Result<AskRequest, String> {
    if body.trim().is_empty() {
        return Err("request body is empty: send a JSON object".into());
    }
    let v = crate::json::parse(body).map_err(|e| format!("invalid JSON body: {e}"))?;
    if v.as_object().is_none() {
        return Err("request body must be a JSON object".into());
    }

    let question = match v.get("question") {
        Some(Json::Str(s)) => validate_question(s)?,
        Some(_) => return Err("question must be a string".into()),
        None => return Err("question is required".into()),
    };

    let users = match v.get("users") {
        Some(x) if !x.is_empty() => validate_users(parse_u32_field(x, "users")?)?,
        _ => MIN_USERS,
    };

    let profiles = match v.get("profiles") {
        Some(x) => parse_profiles_value(x)?,
        None => Profiles::All,
    };

    let effort = match v.get("effort") {
        Some(Json::Str(s)) => validate_effort(s)?,
        Some(Json::Null) | None => "auto".to_string(),
        Some(_) => return Err("effort must be a string".into()),
    };

    let max_profiles = match v.get("max_profiles") {
        Some(Json::Null) | None => None,
        Some(x) => Some(validate_max_profiles(parse_u32_field(x, "max_profiles")?)?),
    };

    Ok(AskRequest { question, users, profiles, effort, max_profiles })
}

/// Percent-decode a query-string component (`+` is space).
pub fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'%' if i + 2 < bytes.len() => {
                let hi = hexval(bytes[i + 1]);
                let lo = hexval(bytes[i + 2]);
                if let (Some(h), Some(l)) = (hi, lo) {
                    out.push((h << 4) | l);
                    i += 3;
                } else {
                    out.push(bytes[i]);
                    i += 1;
                }
            }
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hexval(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

/// Parse an `application/x-www-form-urlencoded` query string into pairs.
pub fn parse_query(query: &str) -> Vec<(String, String)> {
    query
        .split('&')
        .filter(|p| !p.is_empty())
        .map(|p| match p.split_once('=') {
            Some((k, v)) => (percent_decode(k), percent_decode(v)),
            None => (percent_decode(p), String::new()),
        })
        .collect()
}

/// Parse and validate the GET /api/group query parameters.
pub fn parse_ask_query(query: &str) -> Result<AskRequest, String> {
    let pairs = parse_query(query);
    let mut question: Option<String> = None;
    let mut users: Option<String> = None;
    let mut profiles: Option<String> = None;
    let mut effort: Option<String> = None;
    let mut max_profiles: Option<String> = None;
    for (k, v) in pairs {
        match k.as_str() {
            "question" | "q" => question = Some(v),
            "users" => users = Some(v),
            "profiles" => profiles = Some(v),
            "effort" => effort = Some(v),
            "max_profiles" => max_profiles = Some(v),
            "token" => {}
            _ => {}
        }
    }
    let question = question.ok_or_else(|| "question query parameter is required".to_string())?;
    let question = validate_question(&question)?;
    let users = match users {
        Some(s) if !s.trim().is_empty() => {
            let n = s.trim().parse::<u32>().map_err(|_| "users must be a whole number".to_string())?;
            validate_users(n)?
        }
        _ => MIN_USERS,
    };
    let profiles = match profiles {
        Some(s) => parse_profiles_value(&Json::Str(s))?,
        None => Profiles::All,
    };
    let effort = match effort {
        Some(s) => validate_effort(&s)?,
        None => "auto".to_string(),
    };
    let max_profiles = match max_profiles {
        Some(s) if !s.trim().is_empty() => {
            let n = s.trim().parse::<u32>().map_err(|_| "max_profiles must be a whole number".to_string())?;
            Some(validate_max_profiles(n)?)
        }
        _ => None,
    };
    Ok(AskRequest { question, users, profiles, effort, max_profiles })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profile_names() {
        assert!(valid_profile_name("alpha"));
        assert!(valid_profile_name("repo-engineer_2"));
        assert!(!valid_profile_name(""));
        assert!(!valid_profile_name("Eni"));
        assert!(!valid_profile_name("../etc"));
        assert!(!valid_profile_name("a b"));
        assert!(!valid_profile_name(&"a".repeat(65)));
    }

    #[test]
    fn parses_json_defaults() {
        let r = parse_ask_json(r#"{"question":"  what now?  "}"#).unwrap();
        assert_eq!(r.question, "what now?");
        assert_eq!(r.users, 1);
        assert_eq!(r.profiles, Profiles::All);
        assert_eq!(r.effort, "auto");
        assert_eq!(r.max_profiles, None);
    }

    #[test]
    fn parses_json_full() {
        let r = parse_ask_json(
            r#"{"question":"q","users":3,"profiles":["alpha","researcher"],"effort":"HIGH","max_profiles":4}"#,
        )
        .unwrap();
        assert_eq!(r.users, 3);
        assert_eq!(r.profiles, Profiles::List(vec!["alpha".into(), "researcher".into()]));
        assert_eq!(r.effort, "high");
        assert_eq!(r.max_profiles, Some(4));
    }

    #[test]
    fn profiles_csv_and_empty() {
        let r = parse_ask_json(r#"{"question":"q","profiles":"alpha, researcher,alpha"}"#).unwrap();
        assert_eq!(r.profiles, Profiles::List(vec!["alpha".into(), "researcher".into()]));
        let all = parse_ask_json(r#"{"question":"q","profiles":"all"}"#).unwrap();
        assert_eq!(all.profiles, Profiles::All);
        let all2 = parse_ask_json(r#"{"question":"q","profiles":["ALL"]}"#).unwrap();
        assert_eq!(all2.profiles, Profiles::All);
        assert!(parse_ask_json(r#"{"question":"q","profiles":""}"#).is_err());
        assert!(parse_ask_json(r#"{"question":"q","profiles":[]}"#).is_err());
        let auto = parse_ask_json(r#"{"question":"q","profiles":"auto"}"#).unwrap();
        assert_eq!(auto.profiles, Profiles::Auto);
        assert_eq!(auto.profiles.as_arg(), None);
        let auto2 = parse_ask_json(r#"{"question":"q","profiles":["auto"]}"#).unwrap();
        assert_eq!(auto2.profiles, Profiles::Auto);
    }

    #[test]
    fn limits_are_enforced() {
        assert!(parse_ask_json(r#"{"question":""}"#).is_err());
        assert!(parse_ask_json(&format!(r#"{{"question":"{}"}}"#, "a".repeat(4001))).is_err());
        assert!(parse_ask_json(&format!(r#"{{"question":"{}"}}"#, "a".repeat(4000))).is_ok());
        assert!(parse_ask_json(r#"{"question":"q","users":0}"#).is_err());
        assert!(parse_ask_json(r#"{"question":"q","users":65}"#).is_err());
        assert!(parse_ask_json(r#"{"question":"q","users":64}"#).is_ok());
        assert!(parse_ask_json(r#"{"question":"q","max_profiles":0}"#).is_err());
        assert!(parse_ask_json(r#"{"question":"q","max_profiles":33}"#).is_err());
        assert!(parse_ask_json(r#"{"question":"q","effort":"ultra"}"#).is_err());
        assert!(parse_ask_json(r#"{"question":"q","profiles":["Bad Name"]}"#).is_err());
        assert!(parse_ask_json("not json").is_err());
        assert!(parse_ask_json("[]").is_err());
    }

    #[test]
    fn parses_query() {
        let r = parse_ask_query("question=what+is+up%3F&users=2&profiles=alpha&effort=low&max_profiles=3").unwrap();
        assert_eq!(r.question, "what is up?");
        assert_eq!(r.users, 2);
        assert_eq!(r.profiles, Profiles::List(vec!["alpha".into()]));
        assert_eq!(r.effort, "low");
        assert_eq!(r.max_profiles, Some(3));
        assert!(parse_ask_query("users=2").is_err());
        assert!(parse_ask_query("question=q&users=999").is_err());
    }
}
