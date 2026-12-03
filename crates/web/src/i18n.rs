use axum::http::{HeaderMap, HeaderValue};

use crate::auth;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lang {
    En,
    Id,
}

impl Lang {
    pub fn parse(s: &str) -> Option<Self> {
        match s.to_lowercase().as_str() {
            "en" => Some(Lang::En),
            "id" => Some(Lang::Id),
            _ => None,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Lang::En => "en",
            Lang::Id => "id",
        }
    }
}

pub const LANG_COOKIE: &str = "ebot_lang";

/// Defaults to EN if never chosen before (matches the EN|ID order of the nav toggle).
pub fn resolve_lang(headers: &HeaderMap) -> Lang {
    auth::extract_cookie(headers, LANG_COOKIE)
        .and_then(|v| Lang::parse(&v))
        .unwrap_or(Lang::En)
}

pub fn lang_cookie_header(lang: Lang) -> HeaderValue {
    HeaderValue::from_str(&format!(
        "{LANG_COOKIE}={}; Path=/; SameSite=Lax; Max-Age=31536000",
        lang.as_str()
    ))
    .expect("header value valid")
}

/// Picks the EN/ID string for the active language. Used in every template function and
/// handler so all dashboard text can be switched between English and Indonesian.
pub fn t(lang: Lang, en: &'static str, id: &'static str) -> &'static str {
    match lang {
        Lang::En => en,
        Lang::Id => id,
    }
}
