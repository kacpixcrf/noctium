use image::imageops::{crop_imm, overlay};
use image::{ImageFormat, RgbaImage};
use onyxium::MinecraftProfile;
use slint::{Image, Rgba8Pixel, SharedPixelBuffer};
use crate::i18n::I18n;
use crate::infra::cancel::ActiveCancels;
use crate::infra::constants::{
    APP_ICON_SVG, APP_ID, APP_NAME, AUTHOR, CALLBACK_ACCENT_ERROR, CALLBACK_ACCENT_SUCCESS,
    COPYRIGHT_YEAR, DEFAULT_PLAYER_HEAD_BYTES, GITHUB_LABEL, GITHUB_REPOSITORY, GITHUB_URL,
    MICROSOFT_LOGIN_KEY, OFFLINE_USERNAME_MAX_LENGTH, OFFLINE_USERNAME_MIN_LENGTH, SKIN_FACE_X,
    SKIN_HAT_X, SKIN_HEAD_SIZE, SKIN_HEAD_Y, WEBSITE_DOWNLOAD_URL, WEBSITE_URL,
};
use crate::infra::error::{AppError, AppResult, ErrorCode, WithErrorCode};
use crate::infra::http;
use crate::infra::opener::open_with_system;
use crate::state::AccountRecord;

pub struct LoginCallbackPages {
    pub success: String,
    pub error: String,
}

fn escape_html(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

fn encode_svg_data_uri(svg: &str) -> String {
    let mut encoded = String::with_capacity(svg.len() * 2);
    for ch in svg.chars() {
        match ch {
            '%' => encoded.push_str("%25"),
            '<' => encoded.push_str("%3C"),
            '>' => encoded.push_str("%3E"),
            '#' => encoded.push_str("%23"),
            '"' => encoded.push('\''),
            '\n' | '\r' => {}
            _ => encoded.push(ch),
        }
    }
    encoded
}

struct CallbackLayout<'a> {
    lang: &'a str,
    download_label: &'a str,
    copyright: &'a str,
    disclaimer: &'a str,
}

fn render_callback_page(
    layout: &CallbackLayout<'_>,
    accent: &str,
    title: &str,
    subtitle: &str,
) -> String {
    let safe_lang = escape_html(layout.lang);
    let safe_app = escape_html(APP_NAME);
    let safe_brand = escape_html(APP_ID);
    let safe_title = escape_html(title);
    let safe_subtitle = escape_html(subtitle);
    let safe_download = escape_html(layout.download_label);
    let safe_github = escape_html(GITHUB_LABEL);
    let safe_copyright = escape_html(layout.copyright);
    let safe_disclaimer = escape_html(layout.disclaimer);
    let github_repo_url = format!("{GITHUB_URL}/{GITHUB_REPOSITORY}");
    let favicon = encode_svg_data_uri(APP_ICON_SVG);
    format!(
        "<!doctype html><html lang=\"{safe_lang}\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"><title>{safe_title} · {safe_app}</title><link rel=\"icon\" type=\"image/svg+xml\" href=\"data:image/svg+xml,{favicon}\"><style>:root{{color-scheme:dark}}*,*::before,*::after{{box-sizing:border-box;margin:0;padding:0}}body{{min-height:100vh;display:flex;flex-direction:column;background:#050505;color:#f2f2f2;font-family:Outfit,system-ui,-apple-system,sans-serif;font-size:1rem;line-height:1.6;-webkit-font-smoothing:antialiased;-moz-osx-font-smoothing:grayscale}}a{{color:inherit;text-decoration:none}}::selection{{background:rgba(80,200,120,0.15)}}.container{{width:100%;max-width:960px;margin:0 auto;padding:0 24px}}.site-header{{background:#0d0d0d}}.site-header-inner{{height:64px;display:flex;align-items:center;justify-content:space-between;gap:16px}}.brand{{display:inline-flex;align-items:center;gap:8px;font-weight:600;text-transform:lowercase}}.brand svg{{width:32px;height:32px;display:block}}.site-nav{{display:flex;align-items:center;gap:24px;font-size:0.875rem;font-weight:600}}.nav-link{{color:#a3a3a3;transition:color 150ms ease}}.nav-link:hover{{color:#ffffff}}.page{{flex:1;display:flex;align-items:center;padding:64px 0}}.hero{{display:flex;flex-direction:column;align-items:center;gap:24px;text-align:center}}.hero-icon{{width:96px;height:96px}}.hero-icon svg{{width:100%;height:100%;display:block}}.status-rule{{width:48px;height:2px;background:{accent}}}.hero-title{{font-size:clamp(2rem,5vw,3rem);font-weight:600;line-height:1.3;letter-spacing:-0.02em}}.hero-text{{max-width:680px;font-size:1.25rem;color:#a3a3a3}}.site-footer{{background:#0d0d0d;padding:32px 0;font-size:0.875rem;color:#a3a3a3}}.site-footer-inner{{display:flex;flex-wrap:wrap;justify-content:space-between;gap:16px}}.footer-links{{display:flex;flex-wrap:wrap;gap:24px}}.footer-note{{flex-basis:100%;font-size:0.75rem;color:#6e6e6e}}</style></head><body><header class=\"site-header\"><div class=\"container site-header-inner\"><a class=\"brand\" href=\"{WEBSITE_URL}\">{APP_ICON_SVG}<span>{safe_brand}</span></a><nav class=\"site-nav\"><a class=\"nav-link\" href=\"{WEBSITE_DOWNLOAD_URL}\">{safe_download}</a><a class=\"nav-link\" href=\"{github_repo_url}\">{safe_github}</a></nav></div></header><main class=\"page\"><div class=\"container\"><section class=\"hero\"><div class=\"hero-icon\">{APP_ICON_SVG}</div><div class=\"status-rule\"></div><h1 class=\"hero-title\">{safe_title}</h1><p class=\"hero-text\">{safe_subtitle}</p></section></div></main><footer class=\"site-footer\"><div class=\"container site-footer-inner\"><span>{safe_copyright}</span><nav class=\"footer-links\"><a class=\"nav-link\" href=\"{WEBSITE_DOWNLOAD_URL}\">{safe_download}</a><a class=\"nav-link\" href=\"{github_repo_url}\">{safe_github}</a></nav><p class=\"footer-note\">{safe_disclaimer}</p></div></footer></body></html>"
    )
}

pub fn build_login_callback_pages(i18n: &I18n) -> LoginCallbackPages {
    let download_label = i18n.t("accounts.callback_download");
    let copyright = i18n.t_with(
        "about.copyright",
        &[("year", &COPYRIGHT_YEAR.to_string()), ("author", AUTHOR)],
    );
    let disclaimer = i18n.t("about.disclaimer");
    let layout = CallbackLayout {
        lang: i18n.current_language(),
        download_label: &download_label,
        copyright: &copyright,
        disclaimer: &disclaimer,
    };
    let success = render_callback_page(
        &layout,
        CALLBACK_ACCENT_SUCCESS,
        &i18n.t("accounts.callback_success_title"),
        &i18n.t_with("accounts.callback_success_subtitle", &[("appName", APP_NAME)]),
    );
    let error = render_callback_page(
        &layout,
        CALLBACK_ACCENT_ERROR,
        &i18n.t("accounts.callback_error_title"),
        &i18n.t_with("accounts.callback_error_subtitle", &[("appName", APP_NAME)]),
    );
    LoginCallbackPages { success, error }
}

pub async fn list_accounts() -> AppResult<Vec<AccountRecord>> {
    let summaries = onyxium::accounts().await?;
    let serialized = serde_json::to_value(summaries).with_code(ErrorCode::Unknown)?;
    serde_json::from_value(serialized).with_code(ErrorCode::Unknown)
}

pub async fn add_offline_account(username: String) -> AppResult<()> {
    Ok(onyxium::add_offline_account(username).await?)
}

pub async fn add_microsoft_account(
    username: String,
    uuid: String,
    mc_token: String,
    refresh_token: String,
) -> AppResult<()> {
    Ok(onyxium::add_microsoft_account(username, uuid, mc_token, refresh_token).await?)
}

pub async fn select_account(username: String) -> AppResult<()> {
    Ok(onyxium::select_account(username).await?)
}

pub async fn delete_account(username: String) -> AppResult<()> {
    Ok(onyxium::delete_account(username).await?)
}

pub async fn start_microsoft_login(
    cancels: &ActiveCancels,
    pages: LoginCallbackPages,
) -> AppResult<MinecraftProfile> {
    let guard = cancels.register(MICROSOFT_LOGIN_KEY.to_string());
    let login = onyxium::Login::start().await?;
    open_with_system(login.url().as_str()).await?;
    Ok(login
        .complete(&pages.success, &pages.error, guard.handle())
        .await?)
}

pub async fn fetch_skin_head_image(account_id: &str) -> Option<RgbaImage> {
    let skin_url = onyxium::skin_url(account_id).await.ok()??;
    let bytes = http::get_bytes(&skin_url).await.ok()?;
    extract_head_image(&bytes)
}

pub fn default_player_head_image() -> RgbaImage {
    decode_rgba_image(DEFAULT_PLAYER_HEAD_BYTES).unwrap_or_else(|| RgbaImage::new(1, 1))
}

fn decode_rgba_image(bytes: &[u8]) -> Option<RgbaImage> {
    Some(
        image::load_from_memory_with_format(bytes, ImageFormat::Png)
            .ok()?
            .to_rgba8(),
    )
}

fn extract_head_image(bytes: &[u8]) -> Option<RgbaImage> {
    let skin = image::load_from_memory_with_format(bytes, ImageFormat::Png)
        .ok()?
        .to_rgba8();
    if skin.width() < SKIN_FACE_X + SKIN_HEAD_SIZE || skin.height() < SKIN_HEAD_Y + SKIN_HEAD_SIZE {
        return None;
    }
    let mut head = crop_imm(&skin, SKIN_FACE_X, SKIN_HEAD_Y, SKIN_HEAD_SIZE, SKIN_HEAD_SIZE).to_image();
    if skin.width() >= SKIN_HAT_X + SKIN_HEAD_SIZE {
        let hat = crop_imm(&skin, SKIN_HAT_X, SKIN_HEAD_Y, SKIN_HEAD_SIZE, SKIN_HEAD_SIZE).to_image();
        overlay(&mut head, &hat, 0, 0);
    }
    Some(head)
}

pub fn rgba_to_slint_image(rgba: &RgbaImage) -> Image {
    let buffer = SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(
        rgba.as_raw(),
        rgba.width(),
        rgba.height(),
    );
    Image::from_rgba8(buffer)
}

pub fn has_account_named(accounts: &[AccountRecord], name: &str) -> bool {
    accounts
        .iter()
        .any(|account| account.username.eq_ignore_ascii_case(name))
}

pub fn validate_offline_username(username: &str) -> AppResult<String> {
    let trimmed = username.trim();
    let length = trimmed.chars().count();
    let valid_chars = trimmed
        .chars()
        .all(|character| character.is_ascii_alphanumeric() || character == '_');
    if !(OFFLINE_USERNAME_MIN_LENGTH..=OFFLINE_USERNAME_MAX_LENGTH).contains(&length) || !valid_chars {
        return Err(AppError::new(ErrorCode::InvalidInput, "Invalid offline username"));
    }
    Ok(trimmed.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_offline_usernames() {
        assert_eq!(validate_offline_username("Steve_01").unwrap(), "Steve_01");
        assert!(validate_offline_username("ab").is_err());
        assert!(validate_offline_username("invalid name").is_err());
        assert!(validate_offline_username("a_very_long_username").is_err());
    }

    #[test]
    fn renders_escaped_callback_page() {
        let layout = CallbackLayout {
            lang: "pl-PL",
            download_label: "Pobierz",
            copyright: "© 2026 kacpixcrf",
            disclaimer: "Nieoficjalny <produkt>",
        };
        let html = render_callback_page(
            &layout,
            CALLBACK_ACCENT_SUCCESS,
            "Zalogowano <ok>",
            "Wróć do \"Noctium\" & zamknij",
        );
        assert!(html.contains("lang=\"pl-PL\""));
        assert!(html.contains("background:#50c878"));
        assert!(html.contains("Zalogowano &lt;ok&gt;"));
        assert!(html.contains("Wróć do &quot;Noctium&quot; &amp; zamknij"));
        assert!(html.contains("Nieoficjalny &lt;produkt&gt;"));
        assert!(html.contains("<header class=\"site-header\">"));
        assert!(html.contains("<footer class=\"site-footer\">"));
        assert!(html.contains(WEBSITE_DOWNLOAD_URL));
        assert!(html.contains("data:image/svg+xml,"));
    }
}
