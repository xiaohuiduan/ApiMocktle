//! 全局“呼出主窗口”快捷键：校验、运行期注册状态与窗口切换。
//!
//! 运行期状态只在这里维护，前端通过 `commands::summon_hotkey` 读取/修改。
//! 快捷键只在进程运行期间有效，不写注册表、不驻留后台。

use std::str::FromStr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use serde::Serialize;
use tauri::{AppHandle, Manager};
use tauri_plugin_global_shortcut::{
    Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutEvent, ShortcutState,
};

use crate::services::app_config::AppConfigService;

pub const DEFAULT_ACCELERATOR: &str = "Ctrl+O";
pub const CONFIG_KEY: &str = "summon_hotkey";

pub const ERROR_INVALID_HOTKEY: &str = "invalid_hotkey";
pub const ERROR_HOTKEY_IN_USE: &str = "hotkey_in_use";
pub const ERROR_PERSIST_FAILED: &str = "persist_failed";
pub const ERROR_RESTORE_FAILED: &str = "restore_failed";
pub const ERROR_CAPTURE_FAILED: &str = "capture_failed";

/// 发给前端的快捷键运行期状态（camelCase）。
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SummonHotkeyState {
    /// 界面展示用的快捷键标签，如 `Ctrl+O`。
    pub shortcut: String,
    /// 当前绑定此刻是否已成功注册到系统。
    pub registered: bool,
    /// 是否正在等待用户录入（此时当前绑定已临时注销）。
    pub capturing: bool,
    /// 稳定错误码，由前端映射为当前语言文案。
    pub error_code: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowAction {
    Minimize,
    RestoreAndFocus,
    ShowAndFocus,
}

/// 前台活动 → 最小化；已最小化 → 还原并聚焦；仅被遮挡/失焦 → 显示并聚焦。
pub fn toggle_action(focused: bool, minimized: bool) -> WindowAction {
    if minimized {
        WindowAction::RestoreAndFocus
    } else if focused {
        WindowAction::Minimize
    } else {
        WindowAction::ShowAndFocus
    }
}

fn default_shortcut() -> Shortcut {
    parse_and_validate(DEFAULT_ACCELERATOR).expect("默认全局呼出快捷键必须合法")
}

/// 解析并校验用户输入的加速器字符串（也用于读取持久化值）。
pub fn parse_and_validate(accelerator: &str) -> Result<Shortcut, &'static str> {
    let shortcut = Shortcut::from_str(accelerator.trim()).map_err(|_| ERROR_INVALID_HOTKEY)?;
    validate_shortcut(&shortcut)?;
    Ok(shortcut)
}

fn validate_shortcut(shortcut: &Shortcut) -> Result<(), &'static str> {
    let mods = shortcut.mods;
    let allowed_mods = (Modifiers::CONTROL | Modifiers::ALT | Modifiers::SHIFT).bits();
    if mods.bits() & !allowed_mods != 0 {
        return Err(ERROR_INVALID_HOTKEY);
    }
    if mods.bits() & (Modifiers::CONTROL | Modifiers::ALT).bits() == 0 {
        return Err(ERROR_INVALID_HOTKEY);
    }
    if !is_supported_main_key(shortcut.key) {
        return Err(ERROR_INVALID_HOTKEY);
    }
    // Ctrl+S 是已有的应用内保存键；其余是常用编辑组合。把它们设为全局键会
    // 在所有程序里截走这些操作，也会破坏 ApiMocktle 自己的保存流程。
    if mods == Modifiers::CONTROL
        && matches!(
            shortcut.key,
            Code::KeyS | Code::KeyC | Code::KeyV | Code::KeyX | Code::KeyA | Code::KeyZ | Code::KeyY
        )
    {
        return Err(ERROR_INVALID_HOTKEY);
    }
    Ok(())
}

fn key_name(code: Code) -> String {
    format!("{code:?}")
}

fn is_supported_main_key(code: Code) -> bool {
    let name = key_name(code);
    let is_letter = name
        .strip_prefix("Key")
        .is_some_and(|s| s.len() == 1 && s.as_bytes()[0].is_ascii_uppercase());
    let is_digit = name
        .strip_prefix("Digit")
        .is_some_and(|s| s.len() == 1 && s.as_bytes()[0].is_ascii_digit());
    let is_function_key = name
        .strip_prefix('F')
        .and_then(|s| s.parse::<u8>().ok())
        .is_some_and(|n| (1..=24).contains(&n));
    let is_named_key = matches!(name.as_str(), "Space" | "ArrowUp" | "ArrowDown" | "ArrowLeft" | "ArrowRight");
    is_letter || is_digit || is_function_key || is_named_key
}

fn main_key_label(code: Code) -> String {
    let name = key_name(code);
    if let Some(rest) = name.strip_prefix("Key") {
        return rest.to_string();
    }
    if let Some(rest) = name.strip_prefix("Digit") {
        return rest.to_string();
    }
    if let Some(rest) = name.strip_prefix("Arrow") {
        return rest.to_string();
    }
    name
}

/// 给界面看的标签（修饰键固定顺序 `Ctrl` → `Alt` → `Shift`）。
pub fn display_label(shortcut: &Shortcut) -> String {
    let mut parts = Vec::new();
    if shortcut.mods.contains(Modifiers::CONTROL) {
        parts.push("Ctrl".to_string());
    }
    if shortcut.mods.contains(Modifiers::ALT) {
        parts.push("Alt".to_string());
    }
    if shortcut.mods.contains(Modifiers::SHIFT) {
        parts.push("Shift".to_string());
    }
    parts.push(main_key_label(shortcut.key));
    parts.join("+")
}

pub fn load_saved_shortcut(config: &AppConfigService) -> Shortcut {
    let raw = config
        .get(CONFIG_KEY)
        .and_then(|value| value.as_str().map(str::trim).filter(|s| !s.is_empty()).map(str::to_string));
    let Some(raw) = raw else {
        return default_shortcut();
    };
    match parse_and_validate(&raw) {
        Ok(shortcut) => shortcut,
        Err(_) => {
            log::warn!("保存的全局呼出快捷键无效，已回退默认组合");
            default_shortcut()
        }
    }
}

struct RuntimeState {
    shortcut: Shortcut,
    label: String,
    registered: bool,
    capturing: bool,
    error_code: Option<&'static str>,
}

fn snapshot_from(inner: &RuntimeState) -> SummonHotkeyState {
    SummonHotkeyState {
        shortcut: inner.label.clone(),
        registered: inner.registered,
        capturing: inner.capturing,
        error_code: inner.error_code.map(str::to_string),
    }
}

/// 注册/注销动作的抽象，仅用于把失败回滚路径做成可单测的协调逻辑。
trait HotkeyRegistrar {
    fn register(&self, shortcut: &Shortcut) -> Result<(), String>;
    fn unregister(&self, shortcut: &Shortcut) -> Result<(), String>;
}

struct TauriRegistrar<'a> {
    app: &'a AppHandle,
}

impl HotkeyRegistrar for TauriRegistrar<'_> {
    fn register(&self, shortcut: &Shortcut) -> Result<(), String> {
        self.app
            .global_shortcut()
            .register(shortcut.clone())
            .map_err(|err| err.to_string())
    }

    fn unregister(&self, shortcut: &Shortcut) -> Result<(), String> {
        self.app
            .global_shortcut()
            .unregister(shortcut.clone())
            .map_err(|err| err.to_string())
    }
}

pub struct SummonHotkeyRuntime {
    inner: Mutex<RuntimeState>,
    /// 给快捷键事件回调读的无锁标志：录入期间事件不切换窗口。
    capture_active: AtomicBool,
    /// 串行化“读取状态 → 注册/注销 → 写配置”的命令；不保护事件回调。
    operation_lock: tokio::sync::Mutex<()>,
}

impl SummonHotkeyRuntime {
    fn new(shortcut: Shortcut, registered: bool, error_code: Option<&'static str>) -> Self {
        let label = display_label(&shortcut);
        Self {
            inner: Mutex::new(RuntimeState {
                shortcut,
                label,
                registered,
                capturing: false,
                error_code,
            }),
            capture_active: AtomicBool::new(false),
            operation_lock: tokio::sync::Mutex::new(()),
        }
    }

    fn lock_inner(&self) -> MutexGuard<'_, RuntimeState> {
        self.inner.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub async fn lock_operation(&self) -> tokio::sync::MutexGuard<'_, ()> {
        self.operation_lock.lock().await
    }

    pub fn snapshot(&self) -> SummonHotkeyState {
        snapshot_from(&self.lock_inner())
    }

    pub fn begin_capture(&self, app: &AppHandle) -> Result<SummonHotkeyState, &'static str> {
        self.begin_capture_with(&TauriRegistrar { app })
    }

    pub fn cancel_capture(&self, app: &AppHandle) -> Result<SummonHotkeyState, &'static str> {
        self.cancel_capture_with(&TauriRegistrar { app })
    }

    pub fn apply(
        &self,
        app: &AppHandle,
        config: &AppConfigService,
        accelerator: &str,
    ) -> Result<SummonHotkeyState, &'static str> {
        let registrar = TauriRegistrar { app };
        let mut persist = |shortcut: &Shortcut| persist_hotkey(config, shortcut);
        self.apply_with(&registrar, &mut persist, accelerator)
    }

    fn begin_capture_with(&self, registrar: &impl HotkeyRegistrar) -> Result<SummonHotkeyState, &'static str> {
        let (old, was_registered, was_capturing) = {
            let inner = self.lock_inner();
            (inner.shortcut.clone(), inner.registered, inner.capturing)
        };
        if was_capturing {
            return Ok(self.snapshot());
        }

        // 先置标志再注销，避免注销瞬间仍在途的 Pressed 事件把窗口最小化。
        self.capture_active.store(true, Ordering::SeqCst);
        if was_registered {
            if let Err(err) = registrar.unregister(&old) {
                self.capture_active.store(false, Ordering::SeqCst);
                log::warn!("进入快捷键录入前注销当前绑定失败：{err}");
                return Err(ERROR_CAPTURE_FAILED);
            }
        }

        let state = {
            let mut inner = self.lock_inner();
            inner.capturing = true;
            inner.registered = false;
            inner.error_code = None;
            snapshot_from(&inner)
        };
        Ok(state)
    }

    fn cancel_capture_with(&self, registrar: &impl HotkeyRegistrar) -> Result<SummonHotkeyState, &'static str> {
        let (old, was_capturing) = {
            let inner = self.lock_inner();
            (inner.shortcut.clone(), inner.capturing)
        };
        if !was_capturing {
            return Ok(self.snapshot());
        }

        let result = registrar.register(&old);
        let state = {
            let mut inner = self.lock_inner();
            inner.capturing = false;
            match &result {
                Ok(()) => {
                    inner.registered = true;
                    inner.error_code = None;
                }
                Err(err) => {
                    log::warn!("取消快捷键录入后恢复旧绑定失败：{err}");
                    inner.registered = false;
                    inner.error_code = Some(ERROR_RESTORE_FAILED);
                }
            }
            snapshot_from(&inner)
        };
        self.capture_active.store(false, Ordering::SeqCst);
        if result.is_ok() {
            Ok(state)
        } else {
            Err(ERROR_RESTORE_FAILED)
        }
    }

    /// 录入失败/校验失败后的统一收尾：尝试重新注册旧绑定并退出录入态。
    fn restore_after_capture_failure(
        &self,
        registrar: &impl HotkeyRegistrar,
        old: &Shortcut,
        code: &'static str,
    ) -> &'static str {
        let restored = registrar.register(old).is_ok();
        {
            let mut inner = self.lock_inner();
            inner.capturing = false;
            inner.registered = restored;
            inner.error_code = if restored { None } else { Some(ERROR_RESTORE_FAILED) };
        }
        self.capture_active.store(false, Ordering::SeqCst);
        if restored {
            code
        } else {
            log::warn!("快捷键应用失败且无法恢复旧绑定");
            ERROR_RESTORE_FAILED
        }
    }

    fn apply_with(
        &self,
        registrar: &impl HotkeyRegistrar,
        persist: &mut dyn FnMut(&Shortcut) -> Result<(), String>,
        accelerator: &str,
    ) -> Result<SummonHotkeyState, &'static str> {
        let candidate = match parse_and_validate(accelerator) {
            Ok(shortcut) => shortcut,
            Err(code) => {
                let (old, was_capturing) = {
                    let inner = self.lock_inner();
                    (inner.shortcut.clone(), inner.capturing)
                };
                if was_capturing {
                    return Err(self.restore_after_capture_failure(registrar, &old, code));
                }
                return Err(code);
            }
        };

        let (old, was_registered, was_capturing) = {
            let inner = self.lock_inner();
            (inner.shortcut.clone(), inner.registered, inner.capturing)
        };

        if was_capturing {
            if registrar.register(&candidate).is_err() {
                return Err(self.restore_after_capture_failure(registrar, &old, ERROR_HOTKEY_IN_USE));
            }
            if persist(&candidate).is_err() {
                let _ = registrar.unregister(&candidate);
                return Err(self.restore_after_capture_failure(registrar, &old, ERROR_PERSIST_FAILED));
            }
            let state = {
                let mut inner = self.lock_inner();
                inner.shortcut = candidate.clone();
                inner.label = display_label(&candidate);
                inner.registered = true;
                inner.capturing = false;
                inner.error_code = None;
                snapshot_from(&inner)
            };
            self.capture_active.store(false, Ordering::SeqCst);
            return Ok(state);
        }

        if candidate == old && was_registered {
            return Ok(self.snapshot());
        }

        if let Err(err) = registrar.register(&candidate) {
            log::warn!("注册新的全局呼出快捷键失败：{err}");
            return Err(ERROR_HOTKEY_IN_USE);
        }

        // 新组合已经注册成功后再注销旧组合；旧的注册在写盘期间仍然存在，
        // 因此写盘失败时可以无空窗地恢复。
        if was_registered && candidate != old {
            if let Err(err) = registrar.unregister(&old) {
                log::warn!("注销旧全局呼出快捷键失败：{err}");
            }
        }

        if persist(&candidate).is_err() {
            let _ = registrar.unregister(&candidate);
            if was_registered {
                if registrar.register(&old).is_ok() {
                    let mut inner = self.lock_inner();
                    inner.capturing = false;
                    inner.registered = true;
                    inner.error_code = None;
                } else {
                    let mut inner = self.lock_inner();
                    inner.capturing = false;
                    inner.registered = false;
                    inner.error_code = Some(ERROR_RESTORE_FAILED);
                    return Err(ERROR_RESTORE_FAILED);
                }
            } else {
                let mut inner = self.lock_inner();
                inner.capturing = false;
                inner.registered = false;
                inner.error_code = Some(ERROR_PERSIST_FAILED);
            }
            return Err(ERROR_PERSIST_FAILED);
        }

        let state = {
            let mut inner = self.lock_inner();
            inner.shortcut = candidate.clone();
            inner.label = display_label(&candidate);
            inner.registered = true;
            inner.capturing = false;
            inner.error_code = None;
            snapshot_from(&inner)
        };
        Ok(state)
    }
}

fn persist_hotkey(config: &AppConfigService, shortcut: &Shortcut) -> Result<(), String> {
    config.try_set(CONFIG_KEY, serde_json::Value::String(shortcut.to_string()))
}

/// 启动时读取已保存的绑定并注册；失败只记录状态，不阻断启动。
pub fn init(app: &AppHandle, config: &AppConfigService) -> Arc<SummonHotkeyRuntime> {
    let shortcut = load_saved_shortcut(config);
    let label = display_label(&shortcut);
    let (registered, error_code) = match app.global_shortcut().register(shortcut.clone()) {
        Ok(()) => {
            log::info!("全局呼出快捷键已注册：{label}");
            (true, None)
        }
        Err(err) => {
            log::warn!("全局呼出快捷键 {label} 注册失败：{err}");
            (false, Some(ERROR_HOTKEY_IN_USE))
        }
    };
    Arc::new(SummonHotkeyRuntime::new(shortcut, registered, error_code))
}

/// 全局热键插件的事件回调。只在 Pressed 时切换主窗口；不取命令锁、不回调插件。
pub fn on_shortcut(app: &AppHandle, _shortcut: &Shortcut, event: ShortcutEvent) {
    if event.state() != ShortcutState::Pressed {
        return;
    }
    let Some(runtime) = app.try_state::<Arc<SummonHotkeyRuntime>>() else {
        return;
    };
    if runtime.capture_active.load(Ordering::SeqCst) {
        return;
    }
    toggle_main_window(app);
}

fn toggle_main_window(app: &AppHandle) {
    let Some(window) = app.get_webview_window("main") else {
        log::warn!("全局呼出快捷键触发，但找不到主窗口 main");
        return;
    };
    let minimized = window.is_minimized().unwrap_or(false);
    // Tauri 的 is_focused 读的是窗口事件缓存；热键把窗口带到前台后紧接着再按
    // 一次时可能还没收到 Focused 事件。Windows 上直接问系统当前前台窗口，
    // 避免第二次按键误判成“只是遮挡”而无法立刻最小化。
    let focused = is_window_foreground(&window);
    match toggle_action(focused, minimized) {
        WindowAction::Minimize => {
            if let Err(err) = window.minimize() {
                log::warn!("全局呼出快捷键最小化主窗口失败：{err}");
            }
        }
        WindowAction::RestoreAndFocus => {
            if let Err(err) = window.unminimize() {
                log::warn!("全局呼出快捷键还原主窗口失败：{err}");
            }
            show_and_focus(&window);
        }
        WindowAction::ShowAndFocus => {
            show_and_focus(&window);
        }
    }
}

#[cfg(target_os = "windows")]
fn is_window_foreground(window: &tauri::WebviewWindow) -> bool {
    extern "system" {
        fn GetForegroundWindow() -> *mut std::ffi::c_void;
    }

    match window.hwnd() {
        Ok(hwnd) => {
            let foreground = unsafe { GetForegroundWindow() };
            !foreground.is_null() && foreground as isize == hwnd.0 as isize
        }
        Err(_) => window.is_focused().unwrap_or(false),
    }
}

#[cfg(not(target_os = "windows"))]
fn is_window_foreground(window: &tauri::WebviewWindow) -> bool {
    window.is_focused().unwrap_or(false)
}

fn show_and_focus(window: &tauri::WebviewWindow) {
    if let Err(err) = window.show() {
        log::warn!("全局呼出快捷键显示主窗口失败：{err}");
    }
    if let Err(err) = window.set_focus() {
        log::warn!("全局呼出快捷键聚焦主窗口失败：{err}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct FakeRegistrar {
        registered: Mutex<Vec<Shortcut>>,
        fail_register: Mutex<Vec<Code>>,
    }

    impl FakeRegistrar {
        fn new(initial: &[Shortcut]) -> Self {
            Self {
                registered: Mutex::new(initial.to_vec()),
                fail_register: Mutex::new(Vec::new()),
            }
        }

        fn fail_next(&self, code: Code) {
            self.fail_register.lock().unwrap().push(code);
        }

        fn registered(&self) -> Vec<Shortcut> {
            self.registered.lock().unwrap().clone()
        }
    }

    impl HotkeyRegistrar for FakeRegistrar {
        fn register(&self, shortcut: &Shortcut) -> Result<(), String> {
            let mut fails = self.fail_register.lock().unwrap();
            if let Some(pos) = fails.iter().position(|code| *code == shortcut.key) {
                fails.remove(pos);
                return Err("已被占用".to_string());
            }
            drop(fails);
            let mut registered = self.registered.lock().unwrap();
            if registered.contains(shortcut) {
                return Err("重复注册".to_string());
            }
            registered.push(shortcut.clone());
            Ok(())
        }

        fn unregister(&self, shortcut: &Shortcut) -> Result<(), String> {
            let mut registered = self.registered.lock().unwrap();
            match registered.iter().position(|item| item == shortcut) {
                Some(pos) => {
                    registered.remove(pos);
                    Ok(())
                }
                None => Err("未注册".to_string()),
            }
        }
    }

    fn shortcut(value: &str) -> Shortcut {
        parse_and_validate(value).unwrap()
    }

    fn runtime(registered: bool) -> SummonHotkeyRuntime {
        SummonHotkeyRuntime::new(
            shortcut(DEFAULT_ACCELERATOR),
            registered,
            if registered { None } else { Some(ERROR_HOTKEY_IN_USE) },
        )
    }

    fn accept(persisted: &mut Vec<Shortcut>) -> impl FnMut(&Shortcut) -> Result<(), String> + '_ {
        move |item| {
            persisted.push(item.clone());
            Ok(())
        }
    }

    #[test]
    fn parse_and_label_default_and_modifiers() {
        let default = shortcut("Ctrl+O");
        assert_eq!(default.key, Code::KeyO);
        assert_eq!(default.mods, Modifiers::CONTROL);
        assert_eq!(display_label(&default), "Ctrl+O");
        assert_eq!(display_label(&shortcut("Shift+Alt+Control+KeyM")), "Ctrl+Alt+Shift+M");
        assert_eq!(display_label(&shortcut("Alt+F8")), "Alt+F8");
        assert_eq!(display_label(&shortcut("Ctrl+ArrowUp")), "Ctrl+Up");

        let canonical = default.to_string();
        let reparsed = parse_and_validate(&canonical).unwrap();
        assert_eq!(reparsed.key, default.key);
        assert_eq!(reparsed.mods, default.mods);
        assert_eq!(display_label(&reparsed), "Ctrl+O");
    }

    #[test]
    fn accepts_reasonable_alternative_combinations() {
        for accelerator in [
            "Ctrl+Shift+O",
            "Ctrl+Alt+M",
            "Alt+F8",
            "Ctrl+Alt+Digit1",
            "Ctrl+Space",
            "Ctrl+ArrowUp",
            "Ctrl+Shift+F12",
        ] {
            assert!(parse_and_validate(accelerator).is_ok(), "{accelerator} 应被接受");
        }
    }

    #[test]
    fn rejects_unsafe_and_forbidden_combinations() {
        for accelerator in [
            "O",
            "Shift+O",
            "Super+O",
            "Ctrl+S",
            "Ctrl+C",
            "Ctrl+V",
            "Ctrl+X",
            "Ctrl+A",
            "Ctrl+Z",
            "Ctrl+Y",
            "Ctrl+Shift",
            "Ctrl+Fn",
            "Ctrl+NoSuchKey",
            "",
        ] {
            assert_eq!(
                parse_and_validate(accelerator),
                Err(ERROR_INVALID_HOTKEY),
                "{accelerator} 应被拒绝"
            );
        }
    }

    #[test]
    fn toggle_action_covers_focus_and_minimize_states() {
        assert_eq!(toggle_action(true, false), WindowAction::Minimize);
        assert_eq!(toggle_action(false, true), WindowAction::RestoreAndFocus);
        assert_eq!(toggle_action(true, true), WindowAction::RestoreAndFocus);
        assert_eq!(toggle_action(false, false), WindowAction::ShowAndFocus);
    }

    #[test]
    fn apply_success_switches_registration_and_persists() {
        let old = shortcut(DEFAULT_ACCELERATOR);
        let fake = FakeRegistrar::new(&[old.clone()]);
        let runtime = runtime(true);
        let mut persisted = Vec::new();
        let state = runtime
            .apply_with(&fake, &mut accept(&mut persisted), "Ctrl+Alt+M")
            .unwrap();
        let candidate = shortcut("Ctrl+Alt+M");

        assert_eq!(state.shortcut, "Ctrl+Alt+M");
        assert!(state.registered);
        assert!(!state.error_code.as_deref().is_some());
        assert_eq!(fake.registered(), vec![candidate.clone()]);
        assert_eq!(persisted, vec![candidate]);
        assert_eq!(runtime.snapshot(), state);
    }

    #[test]
    fn apply_conflict_keeps_old_binding() {
        let old = shortcut(DEFAULT_ACCELERATOR);
        let fake = FakeRegistrar::new(&[old.clone()]);
        fake.fail_next(Code::KeyM);
        let runtime = runtime(true);
        let mut persisted = Vec::new();

        assert_eq!(
            runtime.apply_with(&fake, &mut accept(&mut persisted), "Ctrl+Alt+M"),
            Err(ERROR_HOTKEY_IN_USE)
        );
        assert_eq!(fake.registered(), vec![old]);
        assert!(persisted.is_empty());
        assert_eq!(runtime.snapshot().shortcut, "Ctrl+O");
        assert!(runtime.snapshot().registered);
        assert_eq!(runtime.snapshot().error_code, None);
    }

    #[test]
    fn apply_persist_failure_rolls_back_to_old_binding() {
        let old = shortcut(DEFAULT_ACCELERATOR);
        let fake = FakeRegistrar::new(&[old.clone()]);
        let runtime = runtime(true);
        let mut persist = |_shortcut: &Shortcut| Err("磁盘已满".to_string());

        assert_eq!(
            runtime.apply_with(&fake, &mut persist, "Ctrl+Alt+M"),
            Err(ERROR_PERSIST_FAILED)
        );
        assert_eq!(fake.registered(), vec![old]);
        assert_eq!(runtime.snapshot().shortcut, "Ctrl+O");
        assert!(runtime.snapshot().registered);
        assert_eq!(runtime.snapshot().error_code, None);
    }

    #[test]
    fn capture_then_cancel_restores_old_binding() {
        let old = shortcut(DEFAULT_ACCELERATOR);
        let fake = FakeRegistrar::new(&[old.clone()]);
        let runtime = runtime(true);

        let state = runtime.begin_capture_with(&fake).unwrap();
        assert!(state.capturing);
        assert!(!state.registered);
        assert!(fake.registered().is_empty());
        assert!(runtime.capture_active.load(Ordering::SeqCst));

        let state = runtime.cancel_capture_with(&fake).unwrap();
        assert!(!state.capturing);
        assert!(state.registered);
        assert_eq!(fake.registered(), vec![old]);
        assert!(!runtime.capture_active.load(Ordering::SeqCst));
    }

    #[test]
    fn capture_then_apply_success_uses_new_binding() {
        let old = shortcut(DEFAULT_ACCELERATOR);
        let fake = FakeRegistrar::new(&[old]);
        let runtime = runtime(true);
        runtime.begin_capture_with(&fake).unwrap();
        let mut persisted = Vec::new();

        let state = runtime
            .apply_with(&fake, &mut accept(&mut persisted), "Ctrl+Alt+M")
            .unwrap();
        assert_eq!(state.shortcut, "Ctrl+Alt+M");
        assert!(state.registered);
        assert!(!state.capturing);
        assert_eq!(fake.registered(), vec![shortcut("Ctrl+Alt+M")]);
        assert!(!runtime.capture_active.load(Ordering::SeqCst));
    }

    #[test]
    fn capture_conflict_restores_old_binding() {
        let old = shortcut(DEFAULT_ACCELERATOR);
        let fake = FakeRegistrar::new(&[old.clone()]);
        let runtime = runtime(true);
        runtime.begin_capture_with(&fake).unwrap();
        fake.fail_next(Code::KeyM);
        let mut persist = |_s: &Shortcut| Err("不应写盘".to_string());

        assert_eq!(
            runtime.apply_with(&fake, &mut persist, "Ctrl+Alt+M"),
            Err(ERROR_HOTKEY_IN_USE)
        );
        assert_eq!(fake.registered(), vec![old]);
        let state = runtime.snapshot();
        assert_eq!(state.shortcut, "Ctrl+O");
        assert!(state.registered);
        assert!(!state.capturing);
        assert_eq!(state.error_code, None);
        assert!(!runtime.capture_active.load(Ordering::SeqCst));
    }

    #[test]
    fn capture_invalid_input_restores_old_binding() {
        let old = shortcut(DEFAULT_ACCELERATOR);
        let fake = FakeRegistrar::new(&[old.clone()]);
        let runtime = runtime(true);
        runtime.begin_capture_with(&fake).unwrap();
        let mut persist = |_s: &Shortcut| Err("不应写盘".to_string());

        assert_eq!(
            runtime.apply_with(&fake, &mut persist, "Shift+O"),
            Err(ERROR_INVALID_HOTKEY)
        );
        assert_eq!(fake.registered(), vec![old]);
        let state = runtime.snapshot();
        assert!(state.registered);
        assert!(!state.capturing);
        assert!(!runtime.capture_active.load(Ordering::SeqCst));
    }

    #[test]
    fn capture_persist_failure_restores_old_binding() {
        let old = shortcut(DEFAULT_ACCELERATOR);
        let fake = FakeRegistrar::new(&[old.clone()]);
        let runtime = runtime(true);
        runtime.begin_capture_with(&fake).unwrap();
        let mut persist = |_s: &Shortcut| Err("写入失败".to_string());

        assert_eq!(
            runtime.apply_with(&fake, &mut persist, "Ctrl+Alt+M"),
            Err(ERROR_PERSIST_FAILED)
        );
        assert_eq!(fake.registered(), vec![old]);
        let state = runtime.snapshot();
        assert_eq!(state.shortcut, "Ctrl+O");
        assert!(state.registered);
        assert_eq!(state.error_code, None);
        assert!(!runtime.capture_active.load(Ordering::SeqCst));
    }

    #[test]
    fn capture_can_start_when_previous_registration_failed() {
        let fake = FakeRegistrar::new(&[]);
        let runtime = runtime(false);

        let state = runtime.begin_capture_with(&fake).unwrap();
        assert!(state.capturing);
        assert!(!state.registered);
        assert_eq!(state.error_code, None);

        let mut persisted = Vec::new();
        let state = runtime
            .apply_with(&fake, &mut accept(&mut persisted), "Ctrl+Alt+M")
            .unwrap();
        assert_eq!(state.shortcut, "Ctrl+Alt+M");
        assert!(state.registered);
    }

    #[test]
    fn saved_shortcut_missing_or_invalid_falls_back_to_default() {
        let base = std::env::temp_dir().join(format!(
            "apimocktle-summon-hotkey-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&base).unwrap();
        let config = AppConfigService::new(&base);
        assert_eq!(display_label(&load_saved_shortcut(&config)), "Ctrl+O");

        config.set(CONFIG_KEY, serde_json::Value::String("not a hotkey".to_string()));
        assert_eq!(display_label(&load_saved_shortcut(&config)), "Ctrl+O");

        let custom = shortcut("Ctrl+Alt+M");
        config.set(CONFIG_KEY, serde_json::Value::String(custom.to_string()));
        let loaded = load_saved_shortcut(&config);
        assert_eq!(loaded.key, custom.key);
        assert_eq!(loaded.mods, custom.mods);
        let _ = std::fs::remove_dir_all(base);
    }
}
