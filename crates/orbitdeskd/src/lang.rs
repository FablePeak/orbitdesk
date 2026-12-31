//! English and Vietnamese for the pages and emails people see before they
//! are logged in (the console itself is in English). The browser's
//! Accept-Language picks the language; the app sends its own.

use axum::http::{header, HeaderMap};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Lang {
    #[default]
    En,
    Vi,
}

impl Lang {
    /// From a language code such as `vi` or `vi-VN`; anything else is English.
    pub fn parse(code: &str) -> Lang {
        let primary = code.trim().split(['-', '_']).next().unwrap_or("");
        if primary.eq_ignore_ascii_case("vi") { Lang::Vi } else { Lang::En }
    }

    /// The first of ours the browser asks for, by weight.
    pub fn of(headers: &HeaderMap) -> Lang {
        let v = headers.get(header::ACCEPT_LANGUAGE).and_then(|v| v.to_str().ok()).unwrap_or("");
        let mut best: Option<(f32, Lang)> = None;
        for part in v.split(',') {
            let mut it = part.split(';');
            let tag = it.next().unwrap_or("").trim();
            let primary = tag.split('-').next().unwrap_or("").to_ascii_lowercase();
            if primary != "en" && primary != "vi" {
                continue;
            }
            let q = it.find_map(|p| p.trim().strip_prefix("q=").and_then(|q| q.parse::<f32>().ok())).unwrap_or(1.0);
            if q > 0.0 && best.is_none_or(|(b, _)| q > b) {
                best = Some((q, Lang::parse(tag)));
            }
        }
        best.map(|(_, l)| l).unwrap_or_default()
    }

    pub fn code(self) -> &'static str {
        match self {
            Lang::En => "en",
            Lang::Vi => "vi",
        }
    }

    pub fn t<'a>(self, en: &'a str, vi: &'a str) -> &'a str {
        match self {
            Lang::En => en,
            Lang::Vi => vi,
        }
    }

    /// A message from the login code (all written in English there).
    pub fn msg(self, en: &str) -> &str {
        if self == Lang::En {
            return en;
        }
        MESSAGES.iter().find(|(e, _)| *e == en).map_or(en, |(_, v)| v)
    }
}

const MESSAGES: &[(&str, &str)] = &[
    (crate::login::WRONG, "Sai tên đăng nhập hoặc mật khẩu"),
    (crate::login::WRONG_CODE, "Sai mã"),
    (crate::login::LOCKED, "Đăng nhập sai quá nhiều lần. Thử lại sau 15 phút."),
    (crate::login::DIRECTORY_DOWN, "Máy chủ thư mục chưa kiểm tra được. Thử lại sau, hoặc hỏi quản trị viên."),
    (crate::login::CODE_GONE, "Mã này không còn dùng được. Gửi mã mới."),
    (crate::login::DISABLED, "Tài khoản này đã bị tắt"),
    (crate::idp::signin::OFF, "Máy chủ này không bật đăng nhập bằng email"),
    (crate::idp::signin::BAD_ADDRESS, "Địa chỉ email không hợp lệ"),
    (crate::idp::signin::NOT_HERE, "Địa chỉ này không đăng nhập bằng email ở đây được. Hỏi quản trị viên."),
    (crate::idp::signin::NO_ACCOUNT, "Chưa tạo được tài khoản. Thử lại sau, hoặc hỏi quản trị viên."),
    (crate::idp::TOO_MANY_CODES, "Đã gửi quá nhiều mã. Đợi vài phút rồi thử lại."),
    (crate::idp::NOT_SENT, "Chưa gửi được email. Thử lại sau, hoặc hỏi quản trị viên."),
    ("That sign-in took too long. Try again.", "Phiên đăng nhập đã quá lâu. Thử lại."),
    ("The server couldn't log you in. Try again.", "Máy chủ chưa đăng nhập được cho bạn. Thử lại."),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_the_language() {
        let of = |v: &str| {
            let mut h = HeaderMap::new();
            h.insert(header::ACCEPT_LANGUAGE, v.parse().unwrap());
            Lang::of(&h)
        };
        assert_eq!(of("vi-VN,vi;q=0.9,en;q=0.8"), Lang::Vi);
        assert_eq!(of("en-US,en;q=0.9,vi;q=0.8"), Lang::En);
        assert_eq!(of("fr-FR,vi;q=0.7,en;q=0.5"), Lang::Vi, "the next one we have");
        assert_eq!(of("vi;q=0,en"), Lang::En, "q=0 is a no");
        assert_eq!(of("de"), Lang::En);
        assert_eq!(Lang::of(&HeaderMap::new()), Lang::En);
        assert_eq!((Lang::parse("vi_VN"), Lang::parse("VI"), Lang::parse("zh-CN"), Lang::parse("")), (Lang::Vi, Lang::Vi, Lang::En, Lang::En));
        assert_eq!(Lang::Vi.msg(crate::login::WRONG_CODE), "Sai mã");
        assert_eq!(Lang::Vi.msg("something else"), "something else");
        assert_eq!(Lang::En.msg(crate::login::WRONG_CODE), crate::login::WRONG_CODE);
    }
}
