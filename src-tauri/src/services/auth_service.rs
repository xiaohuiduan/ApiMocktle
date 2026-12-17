use crate::db::auth_repo;
use crate::db::client::Db;
use crate::models::{AuthResult, LoginPayload, RegisterPayload, SessionUser, ChangePasswordPayload};
use crate::services::crypto;

const DEFAULT_SESSION_DAYS: i64 = 7;
const DAY_MS: i64 = 24 * 60 * 60 * 1000;

/// 按前端「保持登录状态」时长计算 session 过期时间。
/// remember_days：0/缺省 = 默认 7 天，-1 = 永久，>0 = 指定天数。
fn session_expires_at(remember_days: i64) -> i64 {
    if remember_days < 0 {
        return i64::MAX;
    }

    let days = if remember_days == 0 { DEFAULT_SESSION_DAYS } else { remember_days };
    chrono::Utc::now()
        .timestamp_millis()
        .saturating_add(days.saturating_mul(DAY_MS))
}

pub fn register(
    db: &Db,
    payload: &RegisterPayload,
) -> Result<AuthResult, crate::errors::AppError> {
    let existing = auth_repo::get_user_by_username(db, &payload.username);
    if existing.is_some() {
        return Err(crate::errors::AppError::Conflict("用户名已存在".into()));
    }

    let password_hash = crypto::hash_password(&payload.password)
        .map_err(|e| crate::errors::AppError::Internal(e))?;

    let user = auth_repo::create_user(db, &payload.username, &password_hash)?;

    let expires_at = chrono::Utc::now().timestamp_millis() + DEFAULT_SESSION_DAYS * DAY_MS;
    let session_id = auth_repo::create_session(db, &user.id, expires_at)?;

    Ok(AuthResult {
        user: SessionUser {
            id: user.id,
            username: user.username,
        },
        session_id,
    })
}

pub fn login(
    db: &Db,
    payload: &LoginPayload,
) -> Result<AuthResult, crate::errors::AppError> {
    let user =
        auth_repo::get_user_by_username(db, &payload.username)
            .ok_or_else(|| crate::errors::AppError::Unauthorized("用户名或密码错误".into()))?;

    if !crypto::verify_password(&payload.password, &user.password_hash) {
        return Err(crate::errors::AppError::Unauthorized("用户名或密码错误".into()));
    }

    let expires_at = session_expires_at(payload.remember_days);
    let session_id = auth_repo::create_session(db, &user.id, expires_at)?;

    Ok(AuthResult {
        user: SessionUser {
            id: user.id,
            username: user.username,
        },
        session_id,
    })
}

pub fn logout(db: &Db, session_id: &str) {
    auth_repo::delete_session(db, session_id);
}

pub fn get_current_user(db: &Db, session_id: &str) -> Option<SessionUser> {
    auth_repo::get_valid_session_user(db, session_id)
}

pub fn change_password(
    db: &Db,
    session_id: &str,
    payload: &ChangePasswordPayload,
) -> Result<(), crate::errors::AppError> {
    let session_user = auth_repo::get_valid_session_user(db, session_id)
        .ok_or_else(|| crate::errors::AppError::Unauthorized("未登录".into()))?;

    let user = auth_repo::get_user_by_username(db, &session_user.username)
        .ok_or_else(|| crate::errors::AppError::NotFound("用户不存在".into()))?;

    if !crypto::verify_password(&payload.old_password, &user.password_hash) {
        return Err(crate::errors::AppError::Unauthorized("旧密码错误".into()));
    }

    let new_hash = crypto::hash_password(&payload.new_password)
        .map_err(|e| crate::errors::AppError::Internal(e))?;

    auth_repo::update_password(db, &session_user.id, &new_hash)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_within_days(days: i64, expires: i64) {
        let now = chrono::Utc::now().timestamp_millis();
        let expected = now + days * DAY_MS;

        assert!((expires - expected).abs() < 5000, "expires={expires}, expected≈{expected}");
    }

    #[test]
    fn default_session_expires_in_seven_days() {
        assert_within_days(DEFAULT_SESSION_DAYS, session_expires_at(0));
    }

    #[test]
    fn custom_session_days_are_honoured() {
        assert_within_days(30, session_expires_at(30));
    }

    #[test]
    fn negative_days_mean_never_expire() {
        assert_eq!(session_expires_at(-1), i64::MAX);
    }

    #[test]
    fn login_payload_reads_remember_days_from_ipc() {
        let payload: LoginPayload =
            serde_json::from_str(r#"{"username":"u","password":"p","rememberDays":-1}"#).unwrap();
        assert_eq!(payload.remember_days, -1);

        let legacy: LoginPayload =
            serde_json::from_str(r#"{"username":"u","password":"p"}"#).unwrap();
        assert_eq!(legacy.remember_days, 0);
    }
}
