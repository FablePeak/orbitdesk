//! Sign in by email: a 6-digit code sent to an address signs its owner in.
//! No password. A new address gets an account at its first right code.
//!
//! * Codes belong to an address, not a user, so nothing is made for an
//!   address until somebody proved they read its mail.
//! * The address must be a *confirmed* one to open an existing account: an
//!   address somebody merely typed under My account opens nothing.
//! * LDAP and single sign-on accounts don't sign in this way. Turning
//!   someone off in the directory or at the provider keeps them out here.
//!   They get an email that says so instead of a code.
//! * An authenticator app still applies (`login::email_signin`).
//! * When not every address may sign in, the answer is the same for all of
//!   them, so the form doesn't tell who has an account.

use super::{mail, smtp_config, CODE_SECS, NOT_SENT, TOO_MANY_CODES};
use crate::{
    db::{NewAudit, User},
    lang::Lang,
    login, AppState, Shared,
};

pub const OFF: &str = "Sign in by email isn't turned on on this server";
pub const BAD_ADDRESS: &str = "That email address isn't valid";
pub const NOT_HERE: &str = "That address can't sign in by email here. Ask your admin.";
pub const NO_ACCOUNT: &str = "Your account couldn't be made. Try again later, or ask your admin.";

/// The `source` of accounts made by an emailed code.
pub const SOURCE: &str = "email";

const ON_KEY: &str = "email_signin";
const CREATE_KEY: &str = "email_signin_create";
const DOMAINS_KEY: &str = "email_signin_domains";

/// Settings › Email. Both switches are on unless an admin turned them off;
/// nothing is offered before the server can send email.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Policy {
    pub on: bool,
    /// A new address gets an account.
    pub create: bool,
    /// Only addresses in these domains get an account (empty: any).
    pub domains: Vec<String>,
}

impl Policy {
    /// Anybody with an address can get in.
    pub fn open(&self) -> bool {
        self.create && self.domains.is_empty()
    }

    /// Would a new account be made for this address?
    pub fn creates_for(&self, email: &str) -> bool {
        self.create && (self.domains.is_empty() || email.rsplit_once('@').is_some_and(|(_, d)| self.domains.iter().any(|x| x.eq_ignore_ascii_case(d))))
    }
}

pub fn policy(st: &AppState) -> Policy {
    let get = |k: &str| st.db.setting(k).ok().flatten();
    Policy {
        on: get(ON_KEY).as_deref() != Some("0"),
        create: get(CREATE_KEY).as_deref() != Some("0"),
        domains: get(DOMAINS_KEY).unwrap_or_default().split(',').filter(|d| !d.is_empty()).map(str::to_string).collect(),
    }
}

pub fn set_policy(st: &AppState, p: &Policy) -> anyhow::Result<()> {
    st.db.set_setting(ON_KEY, Some(if p.on { "1" } else { "0" }))?;
    st.db.set_setting(CREATE_KEY, Some(if p.create { "1" } else { "0" }))?;
    st.db.set_setting(DOMAINS_KEY, Some(p.domains.join(",").as_str()).filter(|d| !d.is_empty()))
}

/// Domains as an admin types them (`example.com, @example.org`); `Err` is
/// the one that isn't a domain.
pub fn parse_domains(s: &str) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    for d in s.split([',', ';', ' ', '\n', '\r', '\t']).map(|d| d.trim().trim_start_matches('@').to_lowercase()).filter(|d| !d.is_empty()) {
        if mail::normalize_email(&format!("a@{d}")).is_none() {
            return Err(d);
        }
        if !out.contains(&d) {
            out.push(d);
        }
    }
    Ok(out)
}

/// The policy, when signing in by email works on this server now.
pub fn offered(st: &AppState) -> Option<Policy> {
    Some(policy(st)).filter(|p| p.on && smtp_config(st).usable())
}

/// Whose address is it?
pub enum Who {
    User(Box<User>),
    /// Nobody's: a right code makes an account.
    New,
    /// Nobody's, and no account is made for it.
    Unknown,
    /// Somebody's who doesn't sign in this way (why, for the audit log).
    Refused(&'static str),
}

/// Can this account be opened with an emailed code?
pub fn may_sign_in(u: &User) -> bool {
    !u.disabled && !u.is_ldap() && u.email_verified && !u.email.is_empty() && (u.has_password() || u.source == "local" || u.source == SOURCE)
}

pub fn who(st: &AppState, p: &Policy, email: &str) -> Who {
    let Ok(mut users) = st.db.users_by_verified_email(email) else { return Who::Refused("the server couldn't look the address up") };
    if users.len() > 1 {
        return Who::Refused("several accounts have this address");
    }
    if let Some(u) = users.pop() {
        return if u.disabled {
            Who::Refused("account disabled")
        } else if !may_sign_in(&u) {
            Who::Refused("this account signs in with LDAP or single sign-on")
        } else {
            Who::User(Box::new(u))
        };
    }
    // An admin made an account for this address and it was never used: the
    // person should end up in that one, not in a second one.
    if st.db.unused_account_with_email(email).unwrap_or(false) {
        return Who::Refused("an admin made an account for this address that was never used");
    }
    if p.creates_for(email) { Who::New } else { Who::Unknown }
}

/// Send a sign-in code to `email`. `Ok` carries the address as it is stored.
/// Limited to 5 an address per 10 minutes and 20 a day, and to 30 an IP
/// address per hour (together with the other emailed codes).
pub async fn send(st: &Shared, email: &str, ip: &str, lang: Lang, via: &str) -> Result<String, String> {
    let Some(p) = offered(st) else { return Err(OFF.into()) };
    let Some(email) = mail::normalize_email(email) else { return Err(BAD_ADDRESS.into()) };
    if login::locked(st, &email, ip) {
        return Err(login::LOCKED.into());
    }
    let now = crate::now();
    if !st.throttle.allow(&format!("email-ip:{ip}"), 30, 3600, now)
        || !st.throttle.allow(&format!("signin:{email}"), 5, 600, now)
        || !st.throttle.allow(&format!("signin-day:{email}"), 20, 86_400, now)
    {
        return Err(TOO_MANY_CODES.into());
    }
    let (user, letter) = match who(st, &p, &email) {
        Who::User(u) => (u.name, code_letter(st, &email, lang)?),
        Who::New => (String::new(), code_letter(st, &email, lang)?),
        Who::Refused(why) => {
            audit(st, "console", "email_signin_refused", &email, ip, format!("{why} ({via})"));
            (String::new(), notice_letter(lang))
        }
        Who::Unknown => {
            audit(st, "console", "email_signin_refused", &email, ip, format!("no account with this address, and none is made for it ({via})"));
            return Ok(email);
        }
    };
    let job = deliver(st.clone(), email.clone(), user, ip.to_string(), letter);
    if p.open() {
        job.await?;
    } else {
        // In the background, so the answer takes as long for every address.
        tokio::spawn(job);
    }
    Ok(email)
}

struct Letter {
    subject: String,
    body: String,
    what: &'static str,
}

fn code_letter(st: &AppState, email: &str, lang: Lang) -> Result<Letter, String> {
    let code = mail::new_code();
    st.db.put_signin_code(email, &code, CODE_SECS).map_err(crate::actions::internal)?;
    let body = match lang {
        Lang::En => format!("Your code to sign in to Orbitdesk is:\n\n    {code}\n\nIt works once, for 10 minutes. Don't give it to anyone: nobody from Orbitdesk will ask for it. If you didn't ask for it, ignore this email.\n"),
        Lang::Vi => format!("Mã đăng nhập Orbitdesk của bạn là:\n\n    {code}\n\nMã dùng được một lần, trong 10 phút. Đừng đưa mã cho ai: không ai từ Orbitdesk hỏi bạn mã này. Nếu bạn không yêu cầu mã, hãy bỏ qua email này.\n"),
    };
    Ok(Letter { subject: lang.t("Your Orbitdesk sign-in code", "Mã đăng nhập Orbitdesk").into(), body, what: "sign-in code" })
}

/// For the owner of an address that has an account, but not one a code opens.
fn notice_letter(lang: Lang) -> Letter {
    let body = lang.t(
        "Someone (hopefully you) asked to sign in to Orbitdesk with this address.\n\nYour account doesn't sign in with an emailed code. Use the way your organization gave you (your invitation, your directory password or single sign-on), or ask your Orbitdesk admin.\n\nIf you didn't ask, ignore this email.\n",
        "Có người (có thể là bạn) vừa yêu cầu đăng nhập Orbitdesk bằng địa chỉ này.\n\nTài khoản của bạn không đăng nhập bằng mã qua email. Hãy dùng cách mà tổ chức đã cấp cho bạn (thư mời, mật khẩu thư mục hoặc đăng nhập một lần), hoặc hỏi quản trị viên Orbitdesk.\n\nNếu bạn không yêu cầu, hãy bỏ qua email này.\n",
    );
    Letter { subject: lang.t("Signing in to Orbitdesk", "Đăng nhập Orbitdesk").into(), body: body.into(), what: "notice instead of a sign-in code" }
}

async fn deliver(st: Shared, email: String, user: String, ip: String, l: Letter) -> Result<(), String> {
    let r = mail::send(&smtp_config(&st), &email, &l.subject, &l.body).await;
    st.audit(NewAudit {
        category: if r.is_ok() { "console" } else { "alarm" },
        action: if r.is_ok() { "email_code_sent".into() } else { "email_failed".into() },
        user,
        ip,
        detail: match &r {
            Ok(()) => format!("{} to {}", l.what, mail::mask(&email)),
            Err(e) => format!("{} to {}: {e}", l.what, mail::mask(&email)),
        },
        ..Default::default()
    });
    r.map_err(|e| {
        tracing::warn!("email to {}: {e}", mail::mask(&email));
        NOT_SENT.to_string()
    })
}

fn audit(st: &AppState, category: &'static str, action: &str, email: &str, ip: &str, detail: String) {
    st.audit(NewAudit { category, action: action.into(), user: mail::mask(email), ip: ip.into(), detail, ..Default::default() });
}

/// Make the account of a new address, after its code was right.
pub fn create(st: &AppState, email: &str, ip: &str) -> Option<User> {
    let made = super::new_username(st, "", email, "").and_then(|name| st.db.create_external_user(&name, SOURCE, email, true, "", None));
    let id = match made {
        Ok(id) => id,
        Err(e) => {
            tracing::warn!("creating a user for {}: {e:#}", mail::mask(email));
            return None;
        }
    };
    let u = st.db.user(id).ok().flatten()?;
    st.audit(NewAudit {
        category: "console",
        action: "user_created".into(),
        user: u.name.clone(),
        ip: ip.into(),
        detail: format!("by an emailed code at the first sign-in ({}, {})", mail::mask(email), u.role.as_str()),
        ..Default::default()
    });
    Some(u)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        auth,
        db::Role,
        login::{email_signin, Outcome, Second},
    };
    use std::sync::{Arc, Mutex};
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

    const IP: &str = "203.0.113.9";

    /// A mail server that takes everything and keeps it.
    async fn mail_server() -> (u16, Arc<Mutex<Vec<String>>>) {
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = l.local_addr().unwrap().port();
        let box_ = Arc::new(Mutex::new(Vec::new()));
        let kept = box_.clone();
        tokio::spawn(async move {
            while let Ok((mut s, _)) = l.accept().await {
                let kept = kept.clone();
                tokio::spawn(async move {
                    let (r, mut w) = s.split();
                    let mut lines = BufReader::new(r).lines();
                    let _ = w.write_all(b"220 test\r\n").await;
                    let (mut data, mut letter) = (false, String::new());
                    while let Ok(Some(line)) = lines.next_line().await {
                        let answer = if data {
                            if line != "." {
                                letter.push_str(&line);
                                letter.push('\n');
                                continue;
                            }
                            data = false;
                            kept.lock().unwrap().push(std::mem::take(&mut letter));
                            "250 ok\r\n"
                        } else if line.starts_with("DATA") {
                            data = true;
                            "354 go on\r\n"
                        } else if line.starts_with("QUIT") {
                            "221 bye\r\n"
                        } else {
                            "250 ok\r\n"
                        };
                        if w.write_all(answer.as_bytes()).await.is_err() {
                            break;
                        }
                    }
                });
            }
        });
        (port, box_)
    }

    async fn server() -> (Shared, Arc<Mutex<Vec<String>>>) {
        let st = crate::test_state();
        let (port, letters) = mail_server().await;
        let c = mail::SmtpConfig { enabled: true, host: "127.0.0.1".into(), port, security: "none".into(), from: "Orbitdesk <orbitdesk@example.com>".into(), ..Default::default() };
        crate::idp::save_smtp(&st, &c, None).unwrap();
        (st, letters)
    }

    /// The code in the newest letter.
    fn code(letters: &Mutex<Vec<String>>) -> String {
        let letter = letters.lock().unwrap().last().cloned().expect("a letter");
        code_in(&letter).expect("a code in the letter")
    }

    /// The line of six digits; a Vietnamese letter travels as Base64.
    fn code_in(letter: &str) -> Option<String> {
        use base64::{engine::general_purpose::STANDARD, Engine};
        let (head, body) = letter.split_once("\n\n")?;
        let body = if head.to_ascii_lowercase().contains("content-transfer-encoding: base64") {
            String::from_utf8(STANDARD.decode(body.replace('\n', "")).ok()?).ok()?
        } else {
            body.to_string()
        };
        body.lines().map(str::trim).find(|x| x.len() == 6 && x.bytes().all(|b| b.is_ascii_digit())).map(str::to_string)
    }

    /// Letters sent in the background have arrived.
    async fn wait_for(letters: &Mutex<Vec<String>>, n: usize) {
        for _ in 0..200 {
            if letters.lock().unwrap().len() >= n {
                return;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        panic!("{} letters, not {n}", letters.lock().unwrap().len());
    }

    fn local(st: &AppState, name: &str, email: &str, verified: bool) -> i64 {
        let id = st.db.create_user(name, "$argon2-not-a-real-hash", Role::User, false).unwrap();
        st.db.set_user_email(id, email, verified).unwrap();
        st.db.touch_login(id).unwrap();
        id
    }

    fn name(o: &Outcome) -> &str {
        match o {
            Outcome::Ok(u) => &u.name,
            Outcome::NeedCode(_) => "(needs a code)",
            Outcome::NeedEmailCode(_) => "(needs an emailed code)",
            Outcome::Failed(m) => m,
            Outcome::Locked => "(locked)",
        }
    }

    #[tokio::test]
    async fn a_new_address_gets_an_account_once_its_code_is_right() {
        let (st, letters) = server().await;
        let to = send(&st, " Ban.Mai@Example.com ", IP, Lang::En, "test").await.unwrap();
        assert_eq!(to, "ban.mai@example.com");
        assert!(st.db.users().unwrap().iter().all(|u| u.email != to), "nothing is made before the code is right");
        let c = code(&letters);
        let wrong = if c == "000000" { "111111" } else { "000000" };
        assert_eq!(name(&email_signin(&st, &to, wrong, Second::Later, IP, "test")), login::WRONG_CODE);
        assert!(st.db.users().unwrap().iter().all(|u| u.email != to));
        let Outcome::Ok(u) = email_signin(&st, &to, &c, Second::Later, IP, "test") else { panic!("the right code signs in") };
        assert_eq!((u.name.as_str(), u.source.as_str(), u.role, u.email_verified, u.has_password()), ("ban.mai", SOURCE, Role::User, true, false));
        assert_eq!(name(&email_signin(&st, &to, &c, Second::Later, IP, "test")), login::CODE_GONE, "single use");
        // The next time it is the same account.
        send(&st, &to, IP, Lang::Vi, "test").await.unwrap();
        let Outcome::Ok(again) = email_signin(&st, "BAN.MAI@example.com", &code(&letters), Second::Now(None), IP, "test") else { panic!() };
        assert_eq!(again.id, u.id);
        // Same name before the @ at another domain: another account.
        send(&st, "ban.mai@example.org", IP, Lang::En, "test").await.unwrap();
        let Outcome::Ok(other) = email_signin(&st, "ban.mai@example.org", &code(&letters), Second::Later, IP, "test") else { panic!() };
        assert_eq!(other.name, "ban.mai-2");
        // Disabled: no code any more, and one sent before doesn't work.
        st.db.put_signin_code(&to, "123456", 600).unwrap();
        st.db.0.lock().unwrap().execute("UPDATE users SET disabled=1 WHERE id=?1", [u.id]).unwrap();
        assert_eq!(name(&email_signin(&st, &to, "123456", Second::Later, IP, "test")), NOT_HERE);
        let n = letters.lock().unwrap().len();
        send(&st, &to, IP, Lang::En, "test").await.unwrap();
        assert_eq!(letters.lock().unwrap().len(), n + 1);
        assert_eq!(code_in(&letters.lock().unwrap()[n]), None, "a notice, not a code");
    }

    #[tokio::test]
    async fn an_existing_account_needs_a_confirmed_address_and_its_authenticator() {
        let (st, letters) = server().await;
        let ana = local(&st, "ana", "ana@example.com", true);
        // Someone typed an address that isn't theirs: it opens nothing of theirs.
        let eve = local(&st, "eve", "victim@example.com", false);
        send(&st, "victim@example.com", IP, Lang::En, "test").await.unwrap();
        let Outcome::Ok(v) = email_signin(&st, "victim@example.com", &code(&letters), Second::Later, IP, "test") else { panic!() };
        assert_ne!(v.id, eve);

        st.db.set_totp(ana, Some("JBSWY3DPEHPK3PXP"), 0, &[auth::hash_token(&auth::normalize_recovery("aaaaa-bbbbb"))]).unwrap();
        send(&st, "ana@example.com", IP, Lang::En, "test").await.unwrap();
        let c = code(&letters);
        assert_eq!(name(&email_signin(&st, "ana@example.com", &c, Second::Now(None), IP, "test")), "(needs a code)");
        assert_eq!(name(&email_signin(&st, "ana@example.com", &c, Second::Now(Some("nope")), IP, "test")), login::WRONG_CODE);
        assert_eq!(name(&email_signin(&st, "ana@example.com", &c, Second::Now(Some("aaaaa-bbbbb")), IP, "test")), "ana", "the emailed code still worked");
        assert_eq!(name(&email_signin(&st, "ana@example.com", &c, Second::Now(None), IP, "test")), login::CODE_GONE);
        // On two pages, the emailed code is used up on the first.
        send(&st, "ana@example.com", IP, Lang::En, "test").await.unwrap();
        let c = code(&letters);
        assert_eq!(name(&email_signin(&st, "ana@example.com", &c, Second::Later, IP, "test")), "(needs a code)");
        assert_eq!(name(&email_signin(&st, "ana@example.com", &c, Second::Later, IP, "test")), login::CODE_GONE);
    }

    #[tokio::test]
    async fn directory_and_unused_accounts_get_a_notice() {
        let (st, letters) = server().await;
        for (n, source) in [("ldapuser", "ldap"), ("ssouser", "oidc:example")] {
            let id = st.db.create_external_user(n, source, &format!("{n}@example.com"), true, "", None).unwrap();
            assert!(!may_sign_in(&st.db.user(id).unwrap().unwrap()));
            send(&st, &format!("{n}@example.com"), IP, Lang::En, "test").await.unwrap();
        }
        let id = st.db.create_user("invited", "$argon2-not-a-real-hash", Role::User, true).unwrap();
        st.db.set_user_email(id, "invited@example.com", false).unwrap();
        send(&st, "invited@example.com", IP, Lang::Vi, "test").await.unwrap();
        assert_eq!(letters.lock().unwrap().len(), 3);
        for a in ["ldapuser", "ssouser", "invited"] {
            assert_eq!(st.db.check_signin_code(&format!("{a}@example.com"), "123456").unwrap(), crate::idp::store::CodeCheck::Missing, "{a}: no code was made");
        }
    }

    #[tokio::test]
    async fn the_admin_decides_who_gets_an_account() {
        let (st, letters) = server().await;
        local(&st, "ana", "ana@example.org", true);
        set_policy(&st, &Policy { on: true, create: true, domains: vec!["example.com".into()] }).unwrap();
        // The same answer for everyone, but only some get a letter.
        for a in ["new@example.com", "ana@example.org", "new@example.net"] {
            assert_eq!(send(&st, a, IP, Lang::En, "test").await.as_deref(), Ok(a));
        }
        wait_for(&letters, 2).await;
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        assert_eq!(letters.lock().unwrap().len(), 2, "none for an address nobody has, in a domain that isn't allowed");
        // The policy counts when the code comes back, too.
        st.db.put_signin_code("late@example.com", "123456", 600).unwrap();
        set_policy(&st, &Policy { on: true, create: false, domains: vec![] }).unwrap();
        assert_eq!(name(&email_signin(&st, "late@example.com", "123456", Second::Later, IP, "test")), NOT_HERE);
        set_policy(&st, &Policy { on: false, create: true, domains: vec![] }).unwrap();
        assert!(offered(&st).is_none());
        assert_eq!(send(&st, "new@example.com", IP, Lang::En, "test").await, Err(OFF.into()));
        assert_eq!(name(&email_signin(&st, "new@example.com", "123456", Second::Later, IP, "test")), OFF);
    }

    #[tokio::test]
    async fn limits() {
        let (st, _letters) = server().await;
        assert_eq!(send(&st, "not an address", IP, Lang::En, "test").await, Err(BAD_ADDRESS.into()));
        for _ in 0..5 {
            send(&st, "a@example.com", IP, Lang::En, "test").await.unwrap();
        }
        assert_eq!(send(&st, "a@example.com", IP, Lang::En, "test").await, Err(TOO_MANY_CODES.into()));
        send(&st, "b@example.com", IP, Lang::En, "test").await.unwrap();
        st.db.put_signin_code("a@example.com", "123456", 600).unwrap();
        for _ in 0..auth::USER_MAX_FAILS {
            email_signin(&st, "a@example.com", "000000", Second::Later, IP, "test");
        }
        assert_eq!(name(&email_signin(&st, "a@example.com", "123456", Second::Later, IP, "test")), "(locked)");
        // Without a mail server there is nothing to offer.
        assert!(offered(&crate::test_state()).is_none());
        assert_eq!(policy(&crate::test_state()), Policy { on: true, create: true, domains: vec![] });
    }

    #[test]
    fn domains() {
        assert_eq!(parse_domains(" Example.com, @example.org\nexample.com ").unwrap(), ["example.com", "example.org"]);
        assert_eq!(parse_domains("").unwrap(), Vec::<String>::new());
        assert_eq!(parse_domains("example.com, localhost").unwrap_err(), "localhost");
        let p = Policy { on: true, create: true, domains: vec!["example.com".into()] };
        assert!(p.creates_for("a@example.com") && !p.creates_for("a@evil-example.com") && !p.creates_for("a@example.com.evil.net") && !p.open());
    }
}
