//! Sign in by email: the page that asks for an address, and the one that
//! asks for the code sent to it. In English and Vietnamese.

use super::{
    field,
    view::{self, icon, Flash},
    Form,
};
use crate::{
    auth,
    idp::{mail, signin},
    lang::Lang,
    login, Shared,
};
use axum::{
    extract::{ConnectInfo, State},
    http::{header, HeaderMap, StatusCode},
    response::{Html, IntoResponse, Redirect, Response},
};
use maud::{html, Markup};
use std::net::SocketAddr;

fn address_page(l: Lang, p: &signin::Policy, csrf: &str, email: &str, error: Option<&str>) -> Markup {
    let title = l.t("Sign in by email", "Đăng nhập bằng email");
    view::bare_in(
        l,
        title,
        html! {
            div.login {
                div.logo { (icon("mail")) }
                h1 { (title) }
                p.muted {
                    @if p.create { (l.t("Enter the code we send you. A new email creates an account automatically. No password to remember.", "Nhập mã chúng tôi gửi cho bạn. Email mới sẽ tự động tạo tài khoản. Không cần nhớ mật khẩu.")) }
                    @else { (l.t("Enter the code we send you. No password to remember.", "Nhập mã chúng tôi gửi cho bạn. Không cần nhớ mật khẩu.")) }
                }
                @if let Some(e) = error { (view::banner(&Flash { ok: false, text: l.msg(e).into() })) }
                form method="post" action="/login/email" {
                    input type="hidden" name="csrf" value=(csrf);
                    div.field {
                        label for="em" { (l.t("Email address", "Địa chỉ email")) }
                        input #em type="email" name="email" value=(email) autocomplete="email" autocapitalize="none" spellcheck="false" maxlength="254" placeholder="you@example.com" required autofocus;
                        @if p.create && !p.domains.is_empty() {
                            span.help { (l.t("New accounts are for ", "Chỉ tạo tài khoản mới cho ")) (p.domains.join(", ")) }
                        }
                    }
                    button.btn.wide type="submit" { (l.t("Send code", "Gửi mã")) }
                }
                p.foot { a href="/login" { (l.t("Back to log in", "Quay lại đăng nhập")) } }
            }
        },
    )
}

fn code_page(l: Lang, p: &signin::Policy, csrf: &str, email: &str, msg: Option<&Flash>) -> Markup {
    let title = l.t("Check your email", "Kiểm tra email");
    view::bare_in(
        l,
        title,
        html! {
            div.login {
                div.logo { (icon("mail")) }
                h1 { (title) }
                p.muted {
                    @if p.open() {
                        (l.t("We sent a 6-digit code to ", "Chúng tôi đã gửi mã 6 chữ số đến ")) strong { (email) } (l.t(". It works once, for 10 minutes.", ". Mã dùng được một lần, trong 10 phút."))
                    } @else {
                        (l.t("If ", "Nếu ")) strong { (email) } (l.t(" can sign in here, a 6-digit code is on its way. It works once, for 10 minutes.", " đăng nhập được ở đây, mã 6 chữ số đang được gửi đến. Mã dùng được một lần, trong 10 phút."))
                    }
                }
                @if let Some(m) = msg { (view::banner(m)) }
                form method="post" action="/login/email/code" {
                    input type="hidden" name="csrf" value=(csrf);
                    input type="hidden" name="email" value=(email);
                    div.field {
                        label for="c" { (l.t("Code", "Mã")) }
                        input.code #c type="text" name="code" inputmode="numeric" autocomplete="one-time-code" maxlength="7" required autofocus;
                    }
                    button.btn.wide type="submit" { (l.t("Sign in", "Đăng nhập")) }
                }
                form.resend method="post" action="/login/email/resend" {
                    input type="hidden" name="csrf" value=(csrf);
                    input type="hidden" name="email" value=(email);
                    button.btn.text.wide type="submit" { (l.t("Send a new code", "Gửi mã mới")) }
                }
                p.foot { a href="/login/email" { (l.t("Use another address", "Dùng địa chỉ khác")) } }
            }
        },
    )
}

fn answer(status: StatusCode, m: Markup) -> Response {
    (status, Html(m.into_string())).into_response()
}

fn wrong(l: Lang, m: &str) -> Flash {
    Flash { ok: false, text: l.msg(m).into() }
}

/// The form token and the policy; `Err` is the answer when there is neither.
#[allow(clippy::result_large_err)] // The refusal is the page's own answer.
fn begin(st: &Shared, headers: &HeaderMap, f: &std::collections::HashMap<String, String>) -> Result<(String, signin::Policy), Response> {
    let expected = super::login_csrf(headers).unwrap_or("").to_string();
    if !auth::csrf_ok(&expected, f.get("csrf").map(String::as_str)) {
        return Err(super::forbidden());
    }
    match signin::offered(st) {
        Some(p) => Ok((expected, p)),
        None => Err(Redirect::to("/login").into_response()),
    }
}

pub async fn form(State(st): State<Shared>, headers: HeaderMap) -> Response {
    let Some(p) = signin::offered(&st) else { return Redirect::to("/login").into_response() };
    let csrf = auth::random_secret();
    let mut r = answer(StatusCode::OK, address_page(Lang::of(&headers), &p, &csrf, "", None));
    r.headers_mut().append(header::SET_COOKIE, super::login_csrf_cookie(&csrf, crate::is_https(&headers)));
    r
}

pub async fn submit(State(st): State<Shared>, ConnectInfo(peer): ConnectInfo<SocketAddr>, headers: HeaderMap, axum::Form(f): Form) -> Response {
    let (csrf, p) = match begin(&st, &headers, &f) {
        Ok(x) => x,
        Err(r) => return r,
    };
    let (l, email) = (Lang::of(&headers), field(&f, "email"));
    match signin::send(&st, email, &crate::client_ip(&headers, peer), l, "console").await {
        Ok(to) => answer(StatusCode::OK, code_page(l, &p, &csrf, &to, None)),
        Err(m) => answer(StatusCode::BAD_REQUEST, address_page(l, &p, &csrf, email.trim(), Some(&m))),
    }
}

/// "Send a new code".
pub async fn resend(State(st): State<Shared>, ConnectInfo(peer): ConnectInfo<SocketAddr>, headers: HeaderMap, axum::Form(f): Form) -> Response {
    let (csrf, p) = match begin(&st, &headers, &f) {
        Ok(x) => x,
        Err(r) => return r,
    };
    let (l, email) = (Lang::of(&headers), field(&f, "email"));
    let Some(email) = mail::normalize_email(email) else { return Redirect::to("/login/email").into_response() };
    let msg = match signin::send(&st, &email, &crate::client_ip(&headers, peer), l, "console").await {
        Ok(_) => Flash { ok: true, text: l.t("A new code is on its way. Only the newest code works.", "Mã mới đang được gửi. Chỉ mã mới nhất dùng được.").into() },
        Err(m) => wrong(l, &m),
    };
    answer(StatusCode::OK, code_page(l, &p, &csrf, &email, Some(&msg)))
}

pub async fn code(State(st): State<Shared>, ConnectInfo(peer): ConnectInfo<SocketAddr>, headers: HeaderMap, axum::Form(f): Form) -> Response {
    let (csrf, p) = match begin(&st, &headers, &f) {
        Ok(x) => x,
        Err(r) => return r,
    };
    let (l, ip, https) = (Lang::of(&headers), crate::client_ip(&headers, peer), crate::is_https(&headers));
    let Some(email) = mail::normalize_email(field(&f, "email")) else { return Redirect::to("/login/email").into_response() };
    let (user, stage, ttl, to) = match login::email_signin(&st, &email, field(&f, "code"), login::Second::Later, &ip, "console") {
        login::Outcome::Ok(u) => {
            let to = super::pages::landing(&u);
            (u, "full", super::IDLE_SECS, to)
        }
        login::Outcome::NeedCode(u) => (u, "2fa", super::SECOND_STEP_TTL, "/login/2fa"),
        login::Outcome::Locked => return answer(StatusCode::TOO_MANY_REQUESTS, code_page(l, &p, &csrf, &email, Some(&wrong(l, login::LOCKED)))),
        login::Outcome::Failed(m) => return answer(StatusCode::UNAUTHORIZED, code_page(l, &p, &csrf, &email, Some(&wrong(l, m)))),
        login::Outcome::NeedEmailCode(_) => return answer(StatusCode::UNAUTHORIZED, code_page(l, &p, &csrf, &email, Some(&wrong(l, login::WRONG_CODE)))),
    };
    // A new session on every login (no fixation): drop the old cookie's session.
    if let Some((old, _)) = super::session_of(&st, &headers, 1) {
        let _ = st.db.delete_web_session(&old);
    }
    match super::start_session(&st, user.id, stage, ttl, &ip, https, None) {
        Ok(cookie) => {
            let mut r = Redirect::to(to).into_response();
            r.headers_mut().append(header::SET_COOKIE, cookie);
            r
        }
        Err(e) => {
            tracing::warn!("starting a session: {e:#}");
            answer(StatusCode::INTERNAL_SERVER_ERROR, code_page(l, &p, &csrf, &email, Some(&wrong(l, "The server couldn't log you in. Try again."))))
        }
    }
}
