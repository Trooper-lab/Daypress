//! Brand-layer authentication and first-run setup screens:
//! `/login`, `/login/2fa`, `/login/lost-password`, `/login/reset-password`, and `/setup`.
//!
//! Styled with `/static/daypress-brand.css` (self-hosted Instrument Serif, Instrument Sans,
//! IBM Plex Mono, and the seven time-of-day palettes).

use crate::models::DaypressSettingsResponse;
use crate::password_reset::{LOST_PASSWORD_PATH, MIN_PASSWORD_LENGTH, RESET_PASSWORD_PATH};
use crate::templates::utils::escape_html;

/// Client script that picks the visitor's local time-of-day slot for standalone brand screens
/// (`/login`, `/login/2fa`, `/login/lost-password`, `/login/reset-password`).
/// Without JS, pages remain cleanly at `data-time="dawn"` (or `data-time="dusk"` on error states).
const BRAND_CLOCK_SCRIPT: &str = r##"<script data-dp-brand-clock>
(function () {
  var NAMES = {
    dawn:      { n: "Dawn",         g: "Good morning." },
    morning:   { n: "Morning",      g: "Good morning." },
    late:      { n: "Late morning", g: "Good morning." },
    noon:      { n: "Noon",         g: "Good afternoon." },
    afternoon: { n: "Afternoon",    g: "Good afternoon." },
    dusk:      { n: "Dusk",         g: "Good evening." },
    night:     { n: "Night",        g: "Good evening." }
  };
  function pad(v) { return (v < 10 ? "0" : "") + v; }
  function slotFor(h) {
    if (h < 5) return "night";
    if (h < 7) return "dawn";
    if (h < 10) return "morning";
    if (h < 12) return "late";
    if (h < 15) return "noon";
    if (h < 18) return "afternoon";
    if (h < 21) return "dusk";
    return "night";
  }
  function paintClock() {
    var body = document.body;
    var now = new Date();
    var locked = body.getAttribute("data-time-lock");
    var slot = locked || slotFor(now.getHours());
    body.setAttribute("data-time", slot);
    var meta = NAMES[slot] || NAMES.dawn;
    var clock = document.getElementById("dp-clock");
    if (clock) {
      clock.innerHTML = "<b>" + pad(now.getHours()) + ":" + pad(now.getMinutes()) + "</b><span>" + meta.n + "</span>";
    }
    document.querySelectorAll("[data-greet]").forEach(function (el) {
      el.textContent = meta.g;
    });
  }
  paintClock();
  setInterval(paintClock, 30000);

  document.querySelectorAll("[data-show-pwd]").forEach(function (btn) {
    btn.addEventListener("click", function () {
      var target = document.getElementById(btn.getAttribute("data-show-pwd"));
      if (!target) return;
      var show = target.type === "password";
      target.type = show ? "text" : "password";
      btn.textContent = show ? "Hide" : "Show";
      btn.setAttribute("aria-pressed", show ? "true" : "false");
    });
  });
})();
</script>"##;

/// A message above a login form. Text is escaped when rendered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoginNotice<'a> {
    None,
    Error(&'a str),
    Info(&'a str),
}

impl LoginNotice<'_> {
    fn to_html(self) -> String {
        match self {
            LoginNotice::None => String::new(),
            LoginNotice::Error(text) => format!(
                r#"<div class="dp-banner dp-banner--bad" role="alert"><span>{}</span></div>"#,
                escape_html(text)
            ),
            LoginNotice::Info(text) => format!(
                r#"<div class="dp-banner dp-banner--good" role="status"><span>{}</span></div>"#,
                escape_html(text)
            ),
        }
    }
}

/// Shared brand-layer page skeleton for login, 2FA, and password reset screens.
#[allow(clippy::too_many_arguments)]
fn render_login_shell(
    settings: &DaypressSettingsResponse,
    page_title: &str,
    default_time: &str,
    lock_time: bool,
    kicker: &str,
    headline_html: &str,
    lede_html: &str,
    form_html: &str,
    extra_script: &str,
) -> String {
    let site_name = escape_html(if settings.title.trim().is_empty() {
        "Daypress"
    } else {
        settings.title.trim()
    });
    let page_title = escape_html(page_title);
    let lock_attr = if lock_time {
        format!(r#" data-time-lock="{default_time}""#)
    } else {
        String::new()
    };
    let kicker_html = if kicker.is_empty() {
        String::new()
    } else {
        format!(
            r#"<span class="dp-label"><span class="dp-dot"></span>{}</span>"#,
            escape_html(kicker)
        )
    };
    format!(
        r##"<!doctype html>
<html lang="en">
<head>
	<meta charset="utf-8" />
	<meta name="viewport" content="width=device-width, initial-scale=1" />
	<title>{page_title} · {site_name}</title>
	<meta name="referrer" content="no-referrer" />
	<meta name="robots" content="noindex" />
	<link rel="icon" type="image/svg+xml" href="/static/favicon.svg" />
	<link rel="stylesheet" href="/static/daypress-brand.css?v=2" />
</head>
<body class="dp dp-shell" data-time="{default_time}"{lock_attr}>
	<div class="dp-sun" aria-hidden="true"></div>

	<header class="dp-top">
		<div class="dp-brand">
			<a class="dp-wordmark" href="/" aria-label="{site_name}">daypress</a>
			<span class="dp-label">{site_name}</span>
		</div>
		<nav aria-label="Site navigation">
			<a href="/">← Back to {site_name}</a>
		</nav>
	</header>

	<main class="dp-stage">
		<section class="dp-panel">
			<div class="dp-say">
				{kicker_html}
				{headline_html}
				{lede_html}
			</div>
			<div class="dp-form">
				{form_html}
			</div>
		</section>
	</main>

	<footer class="dp-foot">
		<span class="dp-clock" id="dp-clock"><b>--:--</b><span>Dawn</span></span>
		<span class="dp-label">{site_name} · Daypress</span>
	</footer>

	{BRAND_CLOCK_SCRIPT}
	{extra_script}
</body>
</html>"##
    )
}

// 8d. Login View (/login)
pub fn render_login_view(
    settings: &DaypressSettingsResponse,
    error_message: Option<&str>,
    loggedout: bool,
    redirect_to: Option<&str>,
) -> String {
    let notice = match (error_message, loggedout) {
        (Some(err), _) => LoginNotice::Error(err),
        (None, true) => LoginNotice::Info("You are now logged out."),
        (None, false) => LoginNotice::None,
    };
    render_login_view_with_notice_state(settings, notice, redirect_to, loggedout)
}

/// The login form with any notice (for example "Your password has been reset").
pub fn render_login_view_with_notice(
    settings: &DaypressSettingsResponse,
    notice: LoginNotice<'_>,
    redirect_to: Option<&str>,
) -> String {
    render_login_view_with_notice_state(settings, notice, redirect_to, false)
}

fn render_login_view_with_notice_state(
    settings: &DaypressSettingsResponse,
    notice: LoginNotice<'_>,
    redirect_to: Option<&str>,
    loggedout: bool,
) -> String {
    let target = escape_html(&crate::auth::sanitize_redirect_target(redirect_to));
    let site_name = escape_html(if settings.title.trim().is_empty() {
        "your site"
    } else {
        settings.title.trim()
    });
    let headline = if loggedout {
        r#"<h1 class="dp-h1">See you <i>soon</i>.</h1>"#.to_string()
    } else {
        r#"<h1 class="dp-h1" data-greet>Good morning.</h1>"#.to_string()
    };
    let lede = if loggedout {
        format!(r#"<p class="dp-lede">You signed out of {site_name}. Sign back in anytime.</p>"#)
    } else {
        format!(r#"<p class="dp-lede">Sign in to manage {site_name}.</p>"#)
    };
    let form = format!(
        r#"{notice}
		<form method="post" action="/login" style="display:grid;gap:16px;">
			<input type="hidden" name="redirect_to" value="{target}" />
			<div class="dp-field">
				<label for="user_login">Username or email address</label>
				<span class="dp-inp">
					<input class="dp-input" type="text" name="log" id="user_login" required autofocus autocomplete="username" spellcheck="false" autocapitalize="off" enterkeyhint="next" />
				</span>
			</div>
			<div class="dp-field">
				<div class="dp-row">
					<label for="user_pass" style="font-size:var(--dp-label);font-weight:500;">Password</label>
					<a class="dp-link" href="{LOST_PASSWORD_PATH}">Lost your password?</a>
				</div>
				<span class="dp-inp">
					<input class="dp-input dp-input--with-act" type="password" name="pwd" id="user_pass" required autocomplete="current-password" enterkeyhint="done" />
					<button type="button" class="dp-inp-act" data-show-pwd="user_pass" aria-pressed="false">Show</button>
				</span>
			</div>
			<label class="dp-check">
				<input type="checkbox" name="rememberme" value="forever" />
				<i></i>
				<span>Keep me signed in</span>
			</label>
			<button type="submit" class="dp-btn dp-btn--full">Log in →</button>
		</form>"#,
        notice = notice.to_html(),
    );
    render_login_shell(
        settings, "Log In", "dawn", false, "Sign in", &headline, &lede, &form, "",
    )
}

/// `/login/2fa`: Two-Factor Authentication verification step (6-digit TOTP or recovery code).
pub fn render_login_2fa_view(
    settings: &DaypressSettingsResponse,
    error_message: Option<&str>,
    redirect_to: Option<&str>,
) -> String {
    let target = escape_html(&crate::auth::sanitize_redirect_target(redirect_to));
    let notice = match error_message {
        Some(err) => LoginNotice::Error(err).to_html(),
        None => String::new(),
    };
    let form = format!(
        r#"{notice}
		<form method="post" action="/login/2fa" id="dp-2fa-form" style="display:grid;gap:16px;">
			<input type="hidden" name="redirect_to" value="{target}" />
			<div class="dp-field">
				<label for="authcode" id="dp-2fa-label">6-digit authenticator code</label>
				<span class="dp-hint" id="dp-2fa-hint">Enter or paste the 6-digit code from your authenticator app.</span>
				<span class="dp-inp">
					<input class="dp-otp-input" type="text" name="authcode" id="authcode" required autofocus autocomplete="one-time-code" inputmode="numeric" spellcheck="false" autocapitalize="off" enterkeyhint="done" placeholder="000000" aria-describedby="dp-2fa-hint" />
				</span>
			</div>
			<button type="submit" class="dp-btn dp-btn--full">Verify &amp; Log in →</button>
			<div class="dp-links">
				<button type="button" class="dp-link" id="dp-toggle-recovery">Use a recovery code instead</button>
				<a class="dp-link" href="/login">← Use a different account</a>
			</div>
		</form>"#,
    );
    let script = r##"<script>
(function () {
  var inp = document.getElementById("authcode");
  var btn = document.getElementById("dp-toggle-recovery");
  var lbl = document.getElementById("dp-2fa-label");
  var hint = document.getElementById("dp-2fa-hint");
  var form = document.getElementById("dp-2fa-form");
  if (!inp || !btn) return;
  var recovery = false;
  btn.addEventListener("click", function () {
    recovery = !recovery;
    inp.value = "";
    if (recovery) {
      inp.inputMode = "text";
      inp.placeholder = "xxxx-xxxx";
      inp.classList.add("dp-otp-input--recovery");
      lbl.textContent = "Backup recovery code";
      hint.textContent = "Enter one of your single-use backup recovery codes.";
      btn.textContent = "Use a 6-digit authenticator code";
    } else {
      inp.inputMode = "numeric";
      inp.placeholder = "000000";
      inp.classList.remove("dp-otp-input--recovery");
      lbl.textContent = "6-digit authenticator code";
      hint.textContent = "Enter or paste the 6-digit code from your authenticator app.";
      btn.textContent = "Use a recovery code instead";
    }
    inp.focus();
  });
  inp.addEventListener("paste", function (e) {
    if (recovery) return;
    var text = (e.clipboardData || window.clipboardData).getData("text") || "";
    var digits = text.replace(/\D/g, "").slice(0, 6);
    if (digits.length === 6) {
      e.preventDefault();
      inp.value = digits;
      if (form && form.requestSubmit) form.requestSubmit();
    }
  });
})();
</script>"##;
    render_login_shell(
        settings,
        "Two-Factor Authentication",
        "dawn",
        false,
        "Two-step check",
        r#"<h1 class="dp-h1">One more <i>step</i>.</h1>"#,
        r#"<p class="dp-lede">Open your authenticator app and enter the 6-digit code, or switch to a backup recovery code.</p>"#,
        &form,
        script,
    )
}

/// `/login/lost-password`: asks for a username or email address.
pub fn render_lost_password_view(
    settings: &DaypressSettingsResponse,
    notice: LoginNotice<'_>,
) -> String {
    let is_sent = matches!(notice, LoginNotice::Info(_));
    let headline = if is_sent {
        r#"<h1 class="dp-h1">Check your <i>inbox</i>.</h1>"#
    } else {
        r#"<h1 class="dp-h1">Forgot it? <i>Happens.</i></h1>"#
    };
    let lede = if is_sent {
        r#"<p class="dp-lede">If an account matches what you entered, a reset link is on its way. It works once and expires after an hour.</p>"#
    } else {
        r#"<p class="dp-lede">Enter your username or email address and we'll send a one-time link to choose a new password.</p>"#
    };
    let form = format!(
        r#"{notice}
		<form method="post" action="{LOST_PASSWORD_PATH}" style="display:grid;gap:16px;">
			<div class="dp-field">
				<label for="user_login">Username or email address</label>
				<span class="dp-inp">
					<input class="dp-input" type="text" name="user_login" id="user_login" required autofocus autocomplete="username" spellcheck="false" autocapitalize="off" enterkeyhint="done" />
				</span>
			</div>
			<button type="submit" class="dp-btn dp-btn--full">Send reset link →</button>
			<div class="dp-links">
				<a class="dp-link" href="/login">← Back to log in</a>
			</div>
		</form>"#,
        notice = notice.to_html(),
    );
    render_login_shell(
        settings,
        "Lost Password",
        "dawn",
        false,
        "Account recovery",
        headline,
        lede,
        &form,
        "",
    )
}

/// `/login/reset-password`: the new-password form behind a valid reset link.
pub fn render_reset_password_view(
    settings: &DaypressSettingsResponse,
    token: &str,
    notice: LoginNotice<'_>,
) -> String {
    let form = format!(
        r#"{notice}
		<form method="post" action="{RESET_PASSWORD_PATH}" style="display:grid;gap:16px;">
			<input type="hidden" name="token" value="{token}" />
			<div class="dp-field">
				<label for="pass1">New password</label>
				<span class="dp-inp">
					<input class="dp-input dp-input--with-act" type="password" name="pass1" id="pass1" required minlength="{MIN_PASSWORD_LENGTH}" autofocus autocomplete="new-password" enterkeyhint="next" />
					<button type="button" class="dp-inp-act" data-show-pwd="pass1" aria-pressed="false">Show</button>
				</span>
				<div class="dp-meter" id="dp-reset-meter" aria-hidden="true"><i></i><i></i><i></i><i></i></div>
				<span class="dp-hint" id="dp-reset-hint">At least {MIN_PASSWORD_LENGTH} characters.</span>
			</div>
			<div class="dp-field">
				<label for="pass2">Confirm new password</label>
				<span class="dp-inp">
					<input class="dp-input dp-input--with-act" type="password" name="pass2" id="pass2" required minlength="{MIN_PASSWORD_LENGTH}" autocomplete="new-password" enterkeyhint="done" />
					<button type="button" class="dp-inp-act" data-show-pwd="pass2" aria-pressed="false">Show</button>
				</span>
			</div>
			<button type="submit" class="dp-btn dp-btn--full">Save new password →</button>
			<div class="dp-links">
				<a class="dp-link" href="/login">← Back to log in</a>
			</div>
		</form>"#,
        notice = notice.to_html(),
        token = escape_html(token),
    );
    let script = format!(
        r##"<script>
(function () {{
  var p1 = document.getElementById("pass1");
  var bars = document.querySelectorAll("#dp-reset-meter i");
  var hint = document.getElementById("dp-reset-hint");
  if (!p1) return;
  p1.addEventListener("input", function () {{
    var v = p1.value || "";
    var score = 0;
    if (v.length >= {MIN_PASSWORD_LENGTH}) score++;
    if (v.length >= 12) score++;
    if (/[A-Z]/.test(v) && /[a-z]/.test(v)) score++;
    if (/[0-9]/.test(v) || /[^A-Za-z0-9]/.test(v)) score++;
    bars.forEach(function (b, idx) {{ b.classList.toggle("is-on", idx < score); }});
    if (!v.length) hint.textContent = "At least {MIN_PASSWORD_LENGTH} characters.";
    else if (v.length < {MIN_PASSWORD_LENGTH}) hint.textContent = "Too short (minimum {MIN_PASSWORD_LENGTH} characters).";
    else if (score >= 4) hint.textContent = "Strong password.";
    else hint.textContent = "Good password.";
  }});
}})();
</script>"##
    );
    render_login_shell(
        settings,
        "Reset Password",
        "dawn",
        false,
        "Account recovery",
        r#"<h1 class="dp-h1">Pick a new <i>one</i>.</h1>"#,
        &format!(
            r#"<p class="dp-lede">Choose a new password of at least {MIN_PASSWORD_LENGTH} characters.</p>"#
        ),
        &form,
        &script,
    )
}

/// `/login/reset-password` when the link is unknown, used or expired.
/// Fixed at Dusk per the Daypress brand system error rule.
pub fn render_reset_link_invalid_view(settings: &DaypressSettingsResponse) -> String {
    let form = format!(
        r#"{notice}
		<a class="dp-btn dp-btn--full" href="{LOST_PASSWORD_PATH}">Request a new link →</a>
		<div class="dp-links">
			<a class="dp-link" href="/login">← Back to log in</a>
		</div>"#,
        notice =
            LoginNotice::Error("This password reset link is invalid or has expired.").to_html(),
    );
    render_login_shell(
        settings,
        "Link Expired",
        "dusk",
        true,
        "Account recovery",
        r#"<h1 class="dp-h1">This link has <i>expired</i>.</h1>"#,
        r#"<p class="dp-lede">Reset links work once and expire an hour after they're sent. Ask for a fresh link to continue.</p>"#,
        &form,
        "",
    )
}

/// `/setup` (and `/d-admin/install` / `/wp-admin/install.php`): First-Time Onboarding & Admin Account Creation Wizard.
/// Progresses through the day: Dawn (Account) -> Morning (Start) -> Late (Look/Import) ->
/// Noon (Network) -> Afternoon (Installing) -> Dusk (Ready), then hands off to `/d-admin/getting-started`.
pub fn render_onboarding_view(
    settings: &DaypressSettingsResponse,
    prefill: Option<&crate::adapters::database::schema::OnboardingSetupRequest>,
    error_message: Option<&str>,
) -> String {
    let site_title = prefill
        .map(|p| p.site_title.as_str())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| {
            if settings.title.trim().is_empty() {
                "Daypress"
            } else {
                settings.title.trim()
            }
        });
    let tagline = prefill
        .map(|p| p.tagline.as_str())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| {
            if settings.description.trim().is_empty() {
                "A self-hosted CMS written in Rust."
            } else {
                settings.description.trim()
            }
        });
    let username = prefill
        .map(|p| p.username.as_str())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("admin");
    let display_name = prefill
        .map(|p| p.display_name.as_str())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("Admin");
    let email = prefill
        .map(|p| p.email.as_str())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("");
    let theme = prefill
        .map(|p| p.theme.as_str())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("Daypress Daylight");
    let brand_color = prefill
        .map(|p| p.brand_color.as_str())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("#a8401b");
    let typography = prefill
        .map(|p| p.typography_scale.as_str())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("serif");
    let starter_mode = prefill
        .map(|p| p.starter_mode.as_str())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("starter");

    let notice_html = match error_message {
        Some(err) => LoginNotice::Error(err).to_html(),
        None => String::new(),
    };

    let chk_daylight = if theme == "Daypress Daylight" {
        "checked"
    } else {
        ""
    };
    let chk_modern = if theme == "Daypress Modern" {
        "checked"
    } else {
        ""
    };
    let chk_night = if theme == "Daypress Night" {
        "checked"
    } else {
        ""
    };

    let sel_serif = if typography == "serif" {
        "selected"
    } else {
        ""
    };
    let sel_system = if typography == "system" {
        "selected"
    } else {
        ""
    };
    let sel_mono = if typography == "mono" { "selected" } else { "" };

    let chk_starter = if starter_mode == "starter" {
        "checked"
    } else {
        ""
    };
    let chk_blank = if starter_mode == "blank" {
        "checked"
    } else {
        ""
    };
    let chk_migrate = if starter_mode == "migrate" {
        "checked"
    } else {
        ""
    };

    format!(
        r##"<!doctype html>
<html lang="en">
<head>
	<meta charset="utf-8" />
	<meta name="viewport" content="width=device-width, initial-scale=1" />
	<title>Welcome to Daypress · Setup</title>
	<meta name="referrer" content="no-referrer" />
	<meta name="robots" content="noindex" />
	<link rel="icon" type="image/svg+xml" href="/static/favicon.svg" />
	<link rel="stylesheet" href="/static/daypress-brand.css?v=2" />
</head>
<body class="dp dp-shell" data-time="dawn">
	<div class="dp-sun" aria-hidden="true"></div>

	<header class="dp-top">
		<a class="dp-wordmark" href="/setup" aria-label="Daypress">daypress</a>
		<ol class="dp-steps" id="dp-setup-steps" aria-label="Setup steps">
			<li class="is-on" data-for="1">01 Account</li>
			<li data-for="2">02 Start</li>
			<li data-for="3">03 Look</li>
			<li data-for="4">04 Network</li>
		</ol>
	</header>

	<main class="dp-stage">
		<form method="post" action="/setup" id="daypress-setup-form" style="display:contents;">
			<input type="hidden" name="import_payload" id="import_payload" value="" />
			<input type="hidden" name="import_format" id="import_format" value="" />
			<input type="hidden" name="display_name" id="display_name" value="{display_name}" />

			<!-- STEP 1 · DAWN · ACCOUNT & SITE -->
			<section class="dp-panel dp-panel--wide" id="setup-step-1" data-slot="dawn">
				<div class="dp-say">
					<span class="dp-label"><span class="dp-dot"></span>Step 01 of 04 · Local setup</span>
					<h1 class="dp-h1">Let&rsquo;s make <i>your</i> site.</h1>
					<p class="dp-lede">Name your website and create the administrator account stored locally in SQLite.</p>
				</div>
				<div class="dp-form">
					{notice_html}
					<div id="setup-ajax-error" class="dp-banner dp-banner--bad" role="alert" hidden><span></span></div>
					<div class="dp-f2">
						<div class="dp-field">
							<label for="site_title">Website name</label>
							<input class="dp-input" type="text" name="site_title" id="site_title" value="{site_title}" placeholder="Studio Nord" required enterkeyhint="next" />
						</div>
						<div class="dp-field">
							<label for="tagline">Short tagline</label>
							<input class="dp-input" type="text" name="tagline" id="tagline" value="{tagline}" placeholder="Notes, projects, and essays." enterkeyhint="next" />
						</div>
					</div>
					<div class="dp-f2">
						<div class="dp-field">
							<label for="username">Admin username</label>
							<input class="dp-input" type="text" name="username" id="username" value="{username}" required autocomplete="username" spellcheck="false" autocapitalize="off" enterkeyhint="next" />
						</div>
						<div class="dp-field">
							<label for="email">Admin email</label>
							<input class="dp-input" type="email" name="email" id="email" value="{email}" placeholder="you@example.com" required autocomplete="email" spellcheck="false" enterkeyhint="next" />
						</div>
					</div>
					<div class="dp-field">
						<div class="dp-row">
							<label for="password" style="font-size:var(--dp-label);font-weight:500;">Admin password</label>
							<button type="button" class="dp-link" onclick="generateStrongPassword()">Generate strong password</button>
						</div>
						<span class="dp-inp">
							<input class="dp-input dp-input--with-act" type="password" name="password" id="password" required minlength="{MIN_PASSWORD_LENGTH}" autocomplete="new-password" oninput="syncAndValidatePassword()" placeholder="At least {MIN_PASSWORD_LENGTH} characters" enterkeyhint="next" />
							<button type="button" class="dp-inp-act" id="toggle-pwd-btn" onclick="togglePasswordVisibility()" aria-pressed="false">Show</button>
						</span>
						<input type="hidden" name="confirm_password" id="confirm_password" value="" />
						<div class="dp-meter" id="pwd-meter" aria-hidden="true"><i></i><i></i><i></i><i></i></div>
						<span class="dp-hint" id="pwd-strength-badge">At least {MIN_PASSWORD_LENGTH} characters · stored locally with Argon2id.</span>
					</div>
					<div class="dp-row" style="margin-top:8px;">
						<span class="dp-hint">100% self-hosted</span>
						<button type="button" class="dp-btn" onclick="advanceFromStep1()">Continue →</button>
					</div>
				</div>
			</section>

			<!-- STEP 2 · MORNING · STARTING PATH -->
			<section class="dp-panel dp-panel--wide" id="setup-step-2" data-slot="morning" hidden>
				<div class="dp-say">
					<span class="dp-label"><span class="dp-dot"></span>Step 02 of 04 · Starting path</span>
					<h1 class="dp-h1">How do you want to <i>start</i>?</h1>
					<p class="dp-lede">Pick the workflow that fits your project. You can connect an AI agent right after setup.</p>
				</div>
				<div class="dp-form">
					<fieldset class="dp-choices">
						<legend>Choose a starting point</legend>
						<label class="dp-choice">
							<input type="radio" name="starter_mode" value="starter" {chk_starter} onchange="selectStarterPath('starter')" />
							<span class="dp-radio" aria-hidden="true"></span>
							<b>Start with a Daypress design <small>Recommended</small></b>
							<p>Launches a front page in your chosen theme plus a sample post so you can edit visually or with AI immediately.</p>
						</label>
						<label class="dp-choice">
							<input type="radio" name="starter_mode" value="blank" {chk_blank} onchange="selectStarterPath('blank')" />
							<span class="dp-radio" aria-hidden="true"></span>
							<b>Start from scratch</b>
							<p>Clean minimal front page with no sample posts — ready for DayStudio or your AI coding agent.</p>
						</label>
						<label class="dp-choice">
							<input type="radio" name="starter_mode" value="migrate" {chk_migrate} onchange="selectStarterPath('migrate')" />
							<span class="dp-radio" aria-hidden="true"></span>
							<b>Import a WordPress site <small>WXR / JSON</small></b>
							<p>Drop a WordPress XML or Daypress JSON export in the next step, or open the full importer after launch.</p>
						</label>
					</fieldset>
					<div class="dp-row" style="margin-top:8px;">
						<button type="button" class="dp-back" onclick="goToSetupStep(1)">← Back</button>
						<button type="button" class="dp-btn" onclick="goToSetupStep(3)">Continue →</button>
					</div>
				</div>
			</section>

			<!-- STEP 3 · LATE MORNING · LOOK OR IMPORT -->
			<section class="dp-panel dp-panel--wide" id="setup-step-3" data-slot="late" hidden>
				<div class="dp-say">
					<span class="dp-label" id="step3-kicker"><span class="dp-dot"></span>Step 03 of 04 · Appearance</span>
					<h1 class="dp-h1" id="step3-title">Pick a <i>look</i>.</h1>
					<p class="dp-lede" id="step3-lede">Choose a starting theme and accent color. You can change everything later in DayStudio.</p>
				</div>
				<div class="dp-form">
					<div id="step3-design-panel" style="display:grid;gap:18px;">
						<fieldset class="dp-themes-wrap">
							<legend>Theme preset</legend>
							<div class="dp-themes">
								<label class="dp-theme">
									<input type="radio" name="theme" value="Daypress Daylight" {chk_daylight} onchange="pickThemeCard('Daypress Daylight', '#a8401b', 'serif')" />
									<div class="dp-theme-pv" style="background:#f3eee4;color:#16171a;">
										<b>Aa</b>
										<div><i></i><i></i></div>
									</div>
									<p>Daylight<span>Warm editorial</span></p>
								</label>
								<label class="dp-theme">
									<input type="radio" name="theme" value="Daypress Modern" {chk_modern} onchange="pickThemeCard('Daypress Modern', '#2563eb', 'system')" />
									<div class="dp-theme-pv" style="background:#f8fafc;color:#0f172a;">
										<b style="font-family:var(--dp-sans);font-weight:500;">Aa</b>
										<div><i></i><i></i></div>
									</div>
									<p>Modern<span>Crisp studio</span></p>
								</label>
								<label class="dp-theme">
									<input type="radio" name="theme" value="Daypress Night" {chk_night} onchange="pickThemeCard('Daypress Night', '#38bdf8', 'system')" />
									<div class="dp-theme-pv" style="background:#090d16;color:#f8fafc;">
										<b style="font-family:var(--dp-mono);">Aa</b>
										<div><i></i><i></i></div>
									</div>
									<p>Night<span>Dark obsidian</span></p>
								</label>
							</div>
						</fieldset>

						<div class="dp-f2">
							<div class="dp-field">
								<label for="typography_scale">Typography pairing</label>
								<select class="dp-input dp-select" name="typography_scale" id="typography_scale">
									<option value="serif" {sel_serif}>Editorial Serif</option>
									<option value="system" {sel_system}>Modern Sans</option>
									<option value="mono" {sel_mono}>Technical Mono</option>
								</select>
							</div>
							<div class="dp-field">
								<label for="brand_color">Accent color</label>
								<div class="dp-swatches" style="height:52px;">
									<input type="color" name="brand_color" id="brand_color" value="{brand_color}" aria-label="Custom accent color" style="width:36px;height:36px;border-radius:50%;border:1px solid var(--dp-rule);background:none;cursor:pointer;padding:2px;" />
									<label><input type="radio" name="brand_preset" value="#a8401b" onclick="setBrandColor('#a8401b')" /><i style="background:#a8401b;" title="Oxide"></i></label>
									<label><input type="radio" name="brand_preset" value="#2563eb" onclick="setBrandColor('#2563eb')" /><i style="background:#2563eb;" title="Cobalt"></i></label>
									<label><input type="radio" name="brand_preset" value="#3d5a39" onclick="setBrandColor('#3d5a39')" /><i style="background:#3d5a39;" title="Moss"></i></label>
									<label><input type="radio" name="brand_preset" value="#38bdf8" onclick="setBrandColor('#38bdf8')" /><i style="background:#38bdf8;" title="Sky"></i></label>
									<span class="dp-mono dp-hint" id="brand_color_label">{brand_color}</span>
								</div>
							</div>
						</div>
					</div>

					<div id="step3-migrate-panel" hidden style="display:grid;gap:14px;">
						<label class="dp-drop" for="wp_export_file_input">
							<input type="file" id="wp_export_file_input" accept=".xml,.json" hidden onchange="handleWpSetupFile(this)" />
							<span class="dp-drop-plus" aria-hidden="true">+</span>
							<strong id="wp-dropzone-title">Select a WordPress <code>.xml</code> or Daypress <code>.json</code> export</strong>
							<span class="dp-hint" id="wp-dropzone-sub">Optional — leave empty to open the full 1-Click Importer right after setup.</span>
						</label>
					</div>

					<div class="dp-row" style="margin-top:8px;">
						<button type="button" class="dp-back" onclick="goToSetupStep(2)">← Back</button>
						<button type="button" class="dp-btn" onclick="goToSetupStep(4)">Continue →</button>
					</div>
				</div>
			</section>

			<!-- STEP 4 · NOON · NETWORK PERMISSIONS -->
			<section class="dp-panel dp-panel--wide" id="setup-step-4" data-slot="noon" hidden>
				<div class="dp-say">
					<span class="dp-label"><span class="dp-dot"></span>Step 04 of 04 · Network</span>
					<h1 class="dp-h1">Who can <i>see</i> it?</h1>
					<p class="dp-lede">Keep it private on this computer, or allow phones and other devices on your local network.</p>
				</div>
				<div class="dp-form">
					<fieldset class="dp-choices">
						<legend>Network listener mode</legend>
						<label class="dp-choice">
							<input type="radio" name="network_bind_mode" value="localhost" checked />
							<span class="dp-radio" aria-hidden="true"></span>
							<b>This computer only <small>127.0.0.1</small></b>
							<p>Runs locally without triggering OS firewall prompts. Local browsers and AI agents connect directly.</p>
						</label>
						<label class="dp-choice">
							<input type="radio" name="network_bind_mode" value="lan" />
							<span class="dp-radio" aria-hidden="true"></span>
							<b>Local network &amp; public <small>0.0.0.0</small></b>
							<p>Reach your site from phones and tablets on Wi-Fi, or behind a reverse proxy.</p>
						</label>
					</fieldset>

					<div class="dp-card" style="padding:16px 18px;">
						<div class="dp-row">
							<div style="display:grid;gap:2px;">
								<strong id="net-perm-status-title" style="font-weight:500;font-size:14px;">Pre-authorize network access</strong>
								<span class="dp-hint" id="net-perm-status-sub">Optional — test the listener now so the OS firewall never interrupts later.</span>
							</div>
							<button type="button" class="dp-btn dp-btn--line dp-btn--sm" id="verify-net-btn" onclick="verifyNetworkPermission()">Test listener</button>
						</div>
					</div>

					<div class="dp-row" style="margin-top:8px;">
						<button type="button" class="dp-back" onclick="goToSetupStep(3)">← Back</button>
						<button type="submit" class="dp-btn" id="final-submit-btn">Install Daypress →</button>
					</div>
				</div>
			</section>
		</form>

		<!-- STEP 5 · AFTERNOON · INSTALLING -->
		<section class="dp-panel dp-panel--wide" id="setup-step-5" data-slot="afternoon" hidden aria-live="polite">
			<div class="dp-say">
				<span class="dp-label"><span class="dp-dot"></span>Installing</span>
				<h1 class="dp-h1">Setting the <i>press</i>.</h1>
				<p class="dp-lede">Creating your administrator account, initializing SQLite, and building your front page.</p>
			</div>
			<div class="dp-form">
				<ul class="dp-ticks" id="install-ticks">
					<li class="dp-tick is-now"><i></i><span>Creating administrator account &amp; session</span></li>
					<li class="dp-tick"><i></i><span>Configuring theme &amp; site settings</span></li>
					<li class="dp-tick"><i></i><span>Publishing your front page</span></li>
				</ul>
				<div class="dp-bar"><i id="install-bar" style="--dp-progress:25%;"></i></div>
			</div>
		</section>

		<!-- STEP 6 · DUSK · READY (HANDS OFF TO /d-admin/getting-started) -->
		<section class="dp-panel dp-panel--wide" id="setup-step-6" data-slot="dusk" hidden>
			<div class="dp-say">
				<span class="dp-label"><span class="dp-dot"></span>Setup complete</span>
				<h1 class="dp-h1">Your site is <i>live</i>.</h1>
				<p class="dp-lede">You&rsquo;re signed in as administrator. Head to Getting Started to connect an AI agent or start editing.</p>
			</div>
			<div class="dp-form">
				<div class="dp-facts">
					<div><span>Site</span><b id="ready-site-name">{site_title}</b></div>
					<div><span>Address</span><a href="/" id="ready-site-url" class="dp-mono">/</a></div>
					<div><span>Admin account</span><span id="ready-admin-user" class="dp-mono">{username}</span></div>
					<div><span>Theme</span><span id="ready-theme-name">{theme}</span></div>
				</div>
				<a class="dp-btn dp-btn--full" id="ready-next-btn" href="/d-admin/getting-started">Open Getting Started →</a>
				<a class="dp-btn dp-btn--line dp-btn--full" href="/">View live site ↗</a>
			</div>
		</section>
	</main>

	<footer class="dp-foot">
		<span class="dp-clock" id="setup-slot-label"><b>01 / 04</b><span>Dawn</span></span>
		<span class="dp-label">Daypress · first-run setup</span>
	</footer>

<script>
(function () {{
  var SLOTS = {{
    1: {{ time: "dawn",      label: "Dawn",         step: "01 / 04" }},
    2: {{ time: "morning",   label: "Morning",      step: "02 / 04" }},
    3: {{ time: "late",      label: "Late morning", step: "03 / 04" }},
    4: {{ time: "noon",      label: "Noon",         step: "04 / 04" }},
    5: {{ time: "afternoon", label: "Afternoon",    step: "Installing" }},
    6: {{ time: "dusk",      label: "Dusk",         step: "Ready" }}
  }};
  var currentStep = 1;

  window.goToSetupStep = function (step) {{
    currentStep = step;
    for (var i = 1; i <= 6; i++) {{
      var el = document.getElementById("setup-step-" + i);
      if (el) el.hidden = (i !== step);
    }}
    var meta = SLOTS[step] || SLOTS[1];
    document.body.setAttribute("data-time", meta.time);
    var slotEl = document.getElementById("setup-slot-label");
    if (slotEl) slotEl.innerHTML = "<b>" + meta.step + "</b><span>" + meta.label + "</span>";
    document.querySelectorAll("#dp-setup-steps li").forEach(function (li) {{
      var n = parseInt(li.getAttribute("data-for"), 10);
      li.classList.toggle("is-on", n === step);
      li.classList.toggle("is-done", n < step);
    }});
    var active = document.getElementById("setup-step-" + step);
    var h = active && active.querySelector("h1");
    if (h) {{ h.setAttribute("tabindex", "-1"); h.focus({{ preventScroll: true }}); }}
  }};

  window.advanceFromStep1 = function () {{
    var title = document.getElementById("site_title");
    var user = document.getElementById("username");
    var email = document.getElementById("email");
    var pwd = document.getElementById("password");
    if (!title.value.trim()) {{ title.focus(); return; }}
    if (!user.value.trim()) {{ user.focus(); return; }}
    if (!email.value.trim() || !email.value.includes("@")) {{ email.focus(); return; }}
    if (!pwd.value || pwd.value.length < {MIN_PASSWORD_LENGTH}) {{
      pwd.focus();
      syncAndValidatePassword();
      return;
    }}
    syncAndValidatePassword();
    goToSetupStep(2);
  }};

  window.selectStarterPath = function (mode) {{
    var designPanel = document.getElementById("step3-design-panel");
    var migratePanel = document.getElementById("step3-migrate-panel");
    var title = document.getElementById("step3-title");
    var lede = document.getElementById("step3-lede");
    var kicker = document.getElementById("step3-kicker");
    var isMigrate = mode === "migrate";
    if (designPanel) designPanel.hidden = isMigrate;
    if (migratePanel) migratePanel.hidden = !isMigrate;
    if (kicker) kicker.innerHTML = '<span class="dp-dot"></span>Step 03 of 04 · ' + (isMigrate ? "Import" : "Appearance");
    if (title) title.innerHTML = isMigrate ? "Bring your site <i>over</i>." : "Pick a <i>look</i>.";
    if (lede) lede.textContent = isMigrate
      ? "Drop a WordPress WXR (.xml) or Daypress (.json) export file now, or skip to open the 1-Click Importer after launch."
      : "Choose a starting theme and accent color. You can change everything later in DayStudio.";
  }};

  window.pickThemeCard = function (themeName, accentHex, typo) {{
    var typoSel = document.getElementById("typography_scale");
    if (typoSel && typo) typoSel.value = typo;
    if (accentHex) setBrandColor(accentHex);
  }};

  window.setBrandColor = function (hex) {{
    var input = document.getElementById("brand_color");
    var label = document.getElementById("brand_color_label");
    if (input) input.value = hex;
    if (label) label.textContent = hex;
  }};

  var colorInput = document.getElementById("brand_color");
  if (colorInput) {{
    colorInput.addEventListener("input", function (e) {{
      var label = document.getElementById("brand_color_label");
      if (label) label.textContent = e.target.value;
    }});
  }}

  window.togglePasswordVisibility = function () {{
    var p1 = document.getElementById("password");
    var btn = document.getElementById("toggle-pwd-btn");
    if (!p1) return;
    var show = p1.type === "password";
    p1.type = show ? "text" : "password";
    if (btn) {{ btn.textContent = show ? "Hide" : "Show"; btn.setAttribute("aria-pressed", show ? "true" : "false"); }}
  }};

  window.generateStrongPassword = function () {{
    var alphabet = "abcdefghijkmnopqrstuvwxyzABCDEFGHJKLMNPQRSTUVWXYZ23456789!@#$%&*-_";
    var bytes = new Uint8Array(18);
    if (window.crypto && window.crypto.getRandomValues) window.crypto.getRandomValues(bytes);
    else for (var i = 0; i < bytes.length; i++) bytes[i] = Math.floor(Math.random() * 256);
    var out = "";
    for (var j = 0; j < bytes.length; j++) out += alphabet[bytes[j] % alphabet.length];
    var p1 = document.getElementById("password");
    var p2 = document.getElementById("confirm_password");
    var btn = document.getElementById("toggle-pwd-btn");
    if (p1) {{
      p1.value = out;
      if (p2) p2.value = out;
      p1.type = "text";
      if (btn) {{ btn.textContent = "Hide"; btn.setAttribute("aria-pressed", "true"); }}
      syncAndValidatePassword();
    }}
  }};

  window.syncAndValidatePassword = function () {{
    var p1 = (document.getElementById("password") || {{}}).value || "";
    var p2 = document.getElementById("confirm_password");
    if (p2) p2.value = p1;
    var badge = document.getElementById("pwd-strength-badge");
    var bars = document.querySelectorAll("#pwd-meter i");
    var score = 0;
    if (p1.length >= {MIN_PASSWORD_LENGTH}) score++;
    if (p1.length >= 12) score++;
    if (/[A-Z]/.test(p1) && /[a-z]/.test(p1)) score++;
    if (/[0-9]/.test(p1) || /[^A-Za-z0-9]/.test(p1)) score++;
    bars.forEach(function (b, idx) {{ b.classList.toggle("is-on", idx < score); }});
    if (!badge) return;
    if (!p1.length) {{
      badge.className = "dp-hint";
      badge.textContent = "At least {MIN_PASSWORD_LENGTH} characters · stored locally with Argon2id.";
    }} else if (p1.length < {MIN_PASSWORD_LENGTH}) {{
      badge.className = "dp-err";
      badge.textContent = "Too short (minimum {MIN_PASSWORD_LENGTH} characters).";
    }} else {{
      badge.className = "dp-ok";
      badge.textContent = score >= 4 ? "Strong password." : "Good password.";
    }}
  }};

  window.handleWpSetupFile = function (input) {{
    var file = input.files && input.files[0];
    if (!file) return;
    var reader = new FileReader();
    reader.onload = function (evt) {{
      var content = evt.target.result || "";
      document.getElementById("import_payload").value = content;
      var isJson = file.name.toLowerCase().endsWith(".json") || content.trim().startsWith("{{");
      document.getElementById("import_format").value = isJson ? "json" : "wxr";
      document.getElementById("wp-dropzone-title").textContent = "Ready to import: " + file.name;
      document.getElementById("wp-dropzone-sub").textContent = (file.size / 1024).toFixed(1) + " KB loaded — will import during launch.";
    }};
    reader.readAsText(file);
  }};

  window.verifyNetworkPermission = async function () {{
    var btn = document.getElementById("verify-net-btn");
    var title = document.getElementById("net-perm-status-title");
    var sub = document.getElementById("net-perm-status-sub");
    var checked = document.querySelector('input[name="network_bind_mode"]:checked');
    var selected = checked ? checked.value : "localhost";
    if (btn) {{ btn.disabled = true; btn.textContent = "Checking…"; }}
    try {{
      var res = await fetch("/setup/network-permission", {{
        method: "POST",
        headers: {{ "Content-Type": "application/json" }},
        body: JSON.stringify({{ mode: selected }})
      }});
      var data = await res.json();
      if (data.success) {{
        if (title) title.textContent = "Network listener verified (" + (selected === "lan" ? "0.0.0.0" : "127.0.0.1") + ")";
        if (sub) sub.textContent = "Bound " + (data.bound_test_addr || selected) + " — ready to launch.";
        if (btn) {{ btn.textContent = "Verified"; btn.disabled = false; }}
      }} else {{
        if (title) title.textContent = "Could not bind network socket";
        if (sub) sub.textContent = data.error || "Try Localhost mode.";
        if (btn) {{ btn.textContent = "Retry"; btn.disabled = false; }}
      }}
    }} catch (e) {{
      if (btn) {{ btn.textContent = "Retry"; btn.disabled = false; }}
    }}
  }};

  var setupForm = document.getElementById("daypress-setup-form");
  if (setupForm) {{
    setupForm.addEventListener("submit", async function (e) {{
      e.preventDefault();
      syncAndValidatePassword();
      var errBox = document.getElementById("setup-ajax-error");
      if (errBox) errBox.hidden = true;
      goToSetupStep(5);
      var ticks = document.querySelectorAll("#install-ticks li");
      var bar = document.getElementById("install-bar");
      function setTick(idx, pct) {{
        ticks.forEach(function (t, i) {{
          t.classList.toggle("is-done", i < idx);
          t.classList.toggle("is-now", i === idx);
        }});
        if (bar) bar.style.setProperty("--dp-progress", pct + "%");
      }}
      setTick(0, 30);
      var body = new URLSearchParams(new FormData(setupForm));
      try {{
        var res = await fetch("/setup", {{
          method: "POST",
          headers: {{ "Accept": "application/json", "Content-Type": "application/x-www-form-urlencoded" }},
          body: body.toString()
        }});
        setTick(1, 70);
        var data = await res.json();
        if (!res.ok || !data.ok) {{
          goToSetupStep(1);
          if (errBox) {{
            errBox.querySelector("span").textContent = (data && data.error) || "Setup could not be completed. Please check your entries.";
            errBox.hidden = false;
          }}
          return;
        }}
        setTick(3, 100);
        var siteNameEl = document.getElementById("ready-site-name");
        var siteUrlEl = document.getElementById("ready-site-url");
        var userEl = document.getElementById("ready-admin-user");
        var themeEl = document.getElementById("ready-theme-name");
        var nextBtn = document.getElementById("ready-next-btn");
        if (siteNameEl && data.site_title) siteNameEl.textContent = data.site_title;
        if (siteUrlEl) siteUrlEl.textContent = window.location.origin + "/";
        if (userEl && data.username) userEl.textContent = data.username;
        if (themeEl && data.theme) themeEl.textContent = data.theme;
        if (nextBtn) {{
          nextBtn.href = data.getting_started_url || "/d-admin/getting-started";
          if (data.getting_started_label) nextBtn.textContent = data.getting_started_label;
        }}
        setTimeout(function () {{ goToSetupStep(6); }}, 350);
      }} catch (err) {{
        // Fall back to standard form submission if AJAX fails unexpectedly
        setupForm.submit();
      }}
    }});
  }}

  var checkedStarter = document.querySelector('input[name="starter_mode"]:checked');
  if (checkedStarter) selectStarterPath(checkedStarter.value);
}})();
</script>
</body>
</html>"##,
        MIN_PASSWORD_LENGTH = MIN_PASSWORD_LENGTH,
        notice_html = notice_html,
        site_title = escape_html(site_title),
        tagline = escape_html(tagline),
        username = escape_html(username),
        display_name = escape_html(display_name),
        email = escape_html(email),
        theme = escape_html(theme),
        brand_color = escape_html(brand_color),
        chk_daylight = chk_daylight,
        chk_modern = chk_modern,
        chk_night = chk_night,
        sel_serif = sel_serif,
        sel_system = sel_system,
        sel_mono = sel_mono,
        chk_starter = chk_starter,
        chk_blank = chk_blank,
        chk_migrate = chk_migrate,
    )
}
