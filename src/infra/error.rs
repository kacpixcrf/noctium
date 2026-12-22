use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorCode {
    Network,
    NotFound,
    InvalidInput,
    AuthFailed,
    GameNotOwned,
    ProfileRequired,
    XboxAccountRequired,
    AccountRestricted,
    LoginCancelled,
    Cancelled,
    Storage,
    InstallFailed,
    LaunchFailed,
    Unsupported,
    Unknown,
}

impl ErrorCode {
    pub const fn translation_key(self) -> &'static str {
        match self {
            Self::Network => "errors.network",
            Self::NotFound => "errors.not_found",
            Self::InvalidInput => "errors.invalid_input",
            Self::AuthFailed => "errors.auth_failed",
            Self::GameNotOwned => "errors.game_not_owned",
            Self::ProfileRequired => "errors.profile_required",
            Self::XboxAccountRequired => "errors.xbox_account_required",
            Self::AccountRestricted => "errors.account_restricted",
            Self::LoginCancelled => "errors.login_cancelled",
            Self::Cancelled => "errors.cancelled",
            Self::Storage => "errors.storage",
            Self::InstallFailed => "errors.install_failed",
            Self::LaunchFailed => "errors.launch_failed",
            Self::Unsupported => "errors.unsupported",
            Self::Unknown => "errors.unknown",
        }
    }

    pub const fn is_user_cancellation(self) -> bool {
        matches!(self, Self::Cancelled | Self::LoginCancelled)
    }
}

impl From<onyxium::ErrorCode> for ErrorCode {
    fn from(code: onyxium::ErrorCode) -> Self {
        match code {
            onyxium::ErrorCode::Network => Self::Network,
            onyxium::ErrorCode::NotFound => Self::NotFound,
            onyxium::ErrorCode::InvalidInput => Self::InvalidInput,
            onyxium::ErrorCode::AuthFailed => Self::AuthFailed,
            onyxium::ErrorCode::GameNotOwned => Self::GameNotOwned,
            onyxium::ErrorCode::ProfileRequired => Self::ProfileRequired,
            onyxium::ErrorCode::XboxAccountRequired => Self::XboxAccountRequired,
            onyxium::ErrorCode::AccountRestricted => Self::AccountRestricted,
            onyxium::ErrorCode::LoginCancelled => Self::LoginCancelled,
            onyxium::ErrorCode::Cancelled => Self::Cancelled,
            onyxium::ErrorCode::Storage => Self::Storage,
            onyxium::ErrorCode::InstallFailed => Self::InstallFailed,
            onyxium::ErrorCode::LaunchFailed => Self::LaunchFailed,
            onyxium::ErrorCode::Unsupported => Self::Unsupported,
        }
    }
}

#[derive(Debug, Clone)]
pub struct AppError {
    pub code: ErrorCode,
    pub message: String,
}

pub type AppResult<T> = Result<T, AppError>;

impl AppError {
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        Self { code, message: message.into() }
    }
}

impl fmt::Display for AppError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl From<onyxium::Error> for AppError {
    fn from(error: onyxium::Error) -> Self {
        Self::new(ErrorCode::from(error.code), error.message)
    }
}

pub fn http_error(error: reqwest::Error) -> AppError {
    let code = if error.status() == Some(reqwest::StatusCode::NOT_FOUND) {
        ErrorCode::NotFound
    } else {
        ErrorCode::Network
    };
    AppError::new(code, error.to_string())
}

pub trait WithErrorCode<T> {
    fn with_code(self, code: ErrorCode) -> AppResult<T>;
}

impl<T, E: fmt::Display> WithErrorCode<T> for Result<T, E> {
    fn with_code(self, code: ErrorCode) -> AppResult<T> {
        self.map_err(|error| AppError::new(code, error.to_string()))
    }
}
