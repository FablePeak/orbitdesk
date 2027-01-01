//! The app's languages (RustDesk's "Language" setting).
//!
//! The words are in `locales/<code>.json`, one file a language, looked up by
//! a key with nsh's `t!`; a value goes where the words say `%{name}`. Here
//! are the languages there are, and which of them is in use. The tests check
//! that every file has every key.

use std::sync::atomic::{AtomicUsize, Ordering};

/// A language the app speaks.
pub struct Lang {
    /// What the config stores, e.g. `de` or `zh-CN`.
    pub code: &'static str,
    /// The language's name in itself.
    pub name: &'static str,
}

/// English first, then the others.
pub const LANGS: &[Lang] = &[
    Lang { code: "en", name: "English" },
    Lang { code: "id", name: "Bahasa Indonesia" },
    Lang { code: "es", name: "Español" },
    Lang { code: "fr", name: "Français" },
    Lang { code: "de", name: "Deutsch" },
    Lang { code: "pt-BR", name: "Português (Brasil)" },
    Lang { code: "it", name: "Italiano" },
    Lang { code: "nl", name: "Nederlands" },
    Lang { code: "pl", name: "Polski" },
    Lang { code: "ru", name: "Русский" },
    Lang { code: "tr", name: "Türkçe" },
    Lang { code: "vi", name: "Tiếng Việt" },
    Lang { code: "zh-CN", name: "简体中文" },
    Lang { code: "zh-TW", name: "繁體中文" },
    Lang { code: "ja", name: "日本語" },
    Lang { code: "ko", name: "한국어" },
];

/// The language in use, as an index into `LANGS`.
static CURRENT: AtomicUsize = AtomicUsize::new(0);

/// Use the language with this code; empty (or unknown) follows the system.
pub fn set(code: &str) {
    let code = if code.is_empty() { system() } else { code };
    let i = LANGS.iter().position(|l| l.code.eq_ignore_ascii_case(code)).unwrap_or(0);
    CURRENT.store(i, Ordering::Relaxed);
}

/// The code of the language in use.
pub fn current() -> &'static str {
    LANGS[CURRENT.load(Ordering::Relaxed)].code
}

/// The system's language, as one of `LANGS`' codes (English if it isn't one).
pub fn system() -> &'static str {
    sys_locale::get_locale().map_or("en", |l| from_locale(&l))
}

/// A locale such as `de-DE`, `zh-Hant-TW` or `pt_BR.UTF-8` as one of
/// `LANGS`' codes.
fn from_locale(locale: &str) -> &'static str {
    let l = locale.split('.').next().unwrap_or("").to_ascii_lowercase().replace('_', "-");
    let mut parts = l.split('-');
    let lang = parts.next().unwrap_or("");
    let rest: Vec<&str> = parts.collect();
    match lang {
        "zh" if rest.iter().any(|p| matches!(*p, "hant" | "tw" | "hk" | "mo")) => "zh-TW",
        "zh" => "zh-CN",
        "pt" => "pt-BR",
        // Old Java-style code for Indonesian.
        "in" => "id",
        _ => LANGS.iter().find(|x| x.code == lang).map_or("en", |x| x.code),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    /// The controller's status lines, which the session window translates.
    const STATUSES: &[&str] = &["Connecting directly…", "Asking the server…", "Connecting…", "Waiting for the other person to accept…"];

    #[test]
    fn statuses_are_the_controllers() {
        let src = include_str!("controller.rs");
        for s in STATUSES {
            assert!(src.contains(&format!("Event::Status(\"{s}\"")), "the controller no longer says \"{s}\"");
        }
    }

    /// `locales/`: every language has every key, with
    /// the placeholders the English has.
    #[test]
    fn every_locale_file_is_whole() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("locales");
        let read = |code: &str| -> std::collections::BTreeMap<String, String> {
            let path = dir.join(format!("{code}.json"));
            let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
            serde_json::from_str(&text).unwrap_or_else(|e| panic!("{code}: {e}"))
        };
        let names = |s: &str| {
            let mut v: Vec<String> = s.split("%{").skip(1).filter_map(|r| r.split_once('}')).map(|(n, _)| n.to_string()).collect();
            v.sort();
            v
        };
        let english = read("en");
        assert!(english.len() > 500, "found only {} keys", english.len());
        for l in LANGS {
            let other = read(l.code);
            let missing: Vec<_> = english.keys().filter(|k| !other.contains_key(*k)).collect();
            assert!(missing.is_empty(), "{} is missing {missing:?}", l.code);
            let stale: Vec<_> = other.keys().filter(|k| !english.contains_key(*k)).collect();
            assert!(stale.is_empty(), "{} has keys English doesn't: {stale:?}", l.code);
            for (key, text) in &other {
                assert!(!text.is_empty(), "{}: {key} is empty", l.code);
                assert_eq!(names(text), names(&english[key]), "{}: {key}", l.code);
            }
        }
        let files = std::fs::read_dir(&dir).unwrap().count();
        assert_eq!(files, LANGS.len(), "a locale file has no language in LANGS");
    }

    /// The screens' sources.
    fn screen_sources() -> Vec<(std::path::PathBuf, String)> {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let mut folders = vec![root.join("src/screens"), root.join("src/ui")];
        let mut sources = Vec::new();
        while let Some(folder) = folders.pop() {
            for entry in std::fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    folders.push(path);
                } else if path.extension().is_some_and(|x| x == "rs") {
                    let text = std::fs::read_to_string(&path).unwrap();
                    sources.push((path, text));
                }
            }
        }
        sources
    }

    /// Words handed over as read keep that language: nsh changes the language
    /// after a page is built, at the start and when another is chosen. A page
    /// takes them in a closure, which reads them again.
    #[test]
    fn no_page_reads_its_words_once() {
        let mut once = Vec::new();
        for (path, source) in screen_sources() {
            let code: String = source.split_whitespace().collect();
            for taker in [".placeholder(t!(", ".label(t!(", ".accessibility_label(t!(", "text(t!(", "title(t!(", "note(t!("] {
                if code.contains(taker) {
                    once.push(format!("{}: {taker}", path.display()));
                }
            }
        }
        assert!(once.is_empty(), "words read once: {once:#?}");
    }

    /// Every `t!("key", ..)` gives each placeholder its words have.
    #[test]
    fn every_placeholder_is_given() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let text = std::fs::read_to_string(root.join("locales/en.json")).unwrap();
        let english: std::collections::BTreeMap<String, String> = serde_json::from_str(&text).unwrap();
        let mut missing = Vec::new();
        for (path, source) in screen_sources() {
            for call in source.split("t!(\"").skip(1) {
                let Some((key, rest)) = call.split_once('"') else { continue };
                let Some(words) = english.get(key) else { continue };
                // The call's arguments run to the parenthesis that closes it.
                let mut open = 1;
                let end = rest.find(|c| {
                    open += match c {
                        '(' => 1,
                        ')' => -1,
                        _ => 0,
                    };
                    open == 0
                });
                let arguments: String = rest[..end.unwrap_or(rest.len())].split_whitespace().collect();
                for name in words.split("%{").skip(1).filter_map(|r| r.split_once('}')).map(|(name, _)| name) {
                    if !arguments.contains(&format!(",{name}=")) {
                        missing.push(format!("{}: {key} without {name}", path.display()));
                    }
                }
            }
        }
        assert!(missing.is_empty(), "placeholders left in the words: {missing:#?}");
    }

    /// Every key the screens name exists in English.
    #[test]
    fn every_key_the_screens_use_exists() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let text = std::fs::read_to_string(root.join("locales/en.json")).unwrap();
        let english: std::collections::BTreeMap<String, String> = serde_json::from_str(&text).unwrap();
        let spaces: std::collections::BTreeSet<&str> =
            english.keys().filter_map(|k| k.split('.').next()).collect();
        let mut missing = Vec::new();
        for (path, source) in screen_sources() {
            // String literals are every other piece between quotes.
            for literal in source.split('"').skip(1).step_by(2) {
                let dotted = literal.split_once('.').is_some_and(|(space, rest)| {
                    spaces.contains(space) && !rest.is_empty() && rest.chars().all(|c| c.is_ascii_alphanumeric() || c == '.')
                });
                if dotted && !english.contains_key(literal) {
                    missing.push(format!("{}: {literal}", path.display()));
                }
            }
        }
        assert!(missing.is_empty(), "keys with no words: {missing:#?}");
    }

    #[test]
    fn codes_are_unique() {
        let codes: BTreeSet<_> = LANGS.iter().map(|l| l.code).collect();
        assert_eq!(codes.len(), LANGS.len());
    }

    #[test]
    fn locales() {
        assert_eq!(from_locale("de-DE"), "de");
        assert_eq!(from_locale("en_US.UTF-8"), "en");
        assert_eq!(from_locale("zh-Hans-CN"), "zh-CN");
        assert_eq!(from_locale("zh-TW"), "zh-TW");
        assert_eq!(from_locale("zh_HK"), "zh-TW");
        assert_eq!(from_locale("pt-PT"), "pt-BR");
        assert_eq!(from_locale("in-ID"), "id");
        assert_eq!(from_locale("ja"), "ja");
        assert_eq!(from_locale("xx-YY"), "en");
    }

}
