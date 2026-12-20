use std::sync::Arc;

use crate::models::ApiResult;
use crate::services::app_config::AppConfigService;
use crate::summon_hotkey::{SummonHotkeyRuntime, SummonHotkeyState};

type HotkeyCommandResult<T> = Result<ApiResult<T>, String>;

fn failure<T: serde::Serialize>(code: &'static str) -> HotkeyCommandResult<T> {
    Ok(ApiResult {
        ok: false,
        data: None,
        error: Some(code.to_string()),
    })
}

#[tauri::command]
pub async fn get_summon_hotkey_state(
    runtime: tauri::State<'_, Arc<SummonHotkeyRuntime>>,
) -> HotkeyCommandResult<SummonHotkeyState> {
    Ok(ApiResult::success(runtime.snapshot()))
}

#[tauri::command]
pub async fn begin_summon_hotkey_capture(
    runtime: tauri::State<'_, Arc<SummonHotkeyRuntime>>,
    app: tauri::AppHandle,
) -> HotkeyCommandResult<SummonHotkeyState> {
    let _guard = runtime.lock_operation().await;
    match runtime.begin_capture(&app) {
        Ok(state) => Ok(ApiResult::success(state)),
        Err(code) => failure(code),
    }
}

#[tauri::command]
pub async fn apply_summon_hotkey(
    runtime: tauri::State<'_, Arc<SummonHotkeyRuntime>>,
    config: tauri::State<'_, Arc<AppConfigService>>,
    app: tauri::AppHandle,
    accelerator: String,
) -> HotkeyCommandResult<SummonHotkeyState> {
    let _guard = runtime.lock_operation().await;
    match runtime.apply(&app, &config, &accelerator) {
        Ok(state) => Ok(ApiResult::success(state)),
        Err(code) => failure(code),
    }
}

#[tauri::command]
pub async fn cancel_summon_hotkey_capture(
    runtime: tauri::State<'_, Arc<SummonHotkeyRuntime>>,
    app: tauri::AppHandle,
) -> HotkeyCommandResult<SummonHotkeyState> {
    let _guard = runtime.lock_operation().await;
    match runtime.cancel_capture(&app) {
        Ok(state) => Ok(ApiResult::success(state)),
        Err(code) => failure(code),
    }
}
