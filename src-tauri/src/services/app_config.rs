use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;

pub struct AppConfigService {
    config_path: PathBuf,
    cache: Mutex<serde_json::Map<String, serde_json::Value>>,
}

impl AppConfigService {
    pub fn new(app_data_dir: &PathBuf) -> Self {
        let config_dir = app_data_dir.join("config");
        fs::create_dir_all(&config_dir).ok();
        let config_path = config_dir.join("app_config.json");

        let cache = fs::read_to_string(&config_path)
            .ok()
            .and_then(|content| serde_json::from_str(&content).ok())
            .unwrap_or_default();

        AppConfigService {
            config_path,
            cache: Mutex::new(cache),
        }
    }

    pub fn get(&self, key: &str) -> Option<serde_json::Value> {
        let cache = self.cache.lock().unwrap();
        cache.get(key).cloned()
    }

    /// 写入配置并在失败时返回错误；缓存也回滚到写入前的值。
    ///
    /// 全局呼出快捷键需要据此判断“保存成功”，不能复用会吞掉写盘错误的 [`Self::set`]。
    pub fn try_set(&self, key: &str, value: serde_json::Value) -> Result<(), String> {
        let mut cache = self.cache.lock().map_err(|_| "配置锁已损坏".to_string())?;
        let previous = cache.get(key).cloned();
        cache.insert(key.to_string(), value);
        let result = match serde_json::to_string_pretty(&*cache) {
            Ok(content) => fs::write(&self.config_path, content).map_err(|err| format!("写入配置失败：{err}")),
            Err(err) => Err(format!("序列化配置失败：{err}")),
        };
        if let Err(err) = result {
            match previous {
                Some(value) => {
                    cache.insert(key.to_string(), value);
                }
                None => {
                    cache.remove(key);
                }
            }
            return Err(err);
        }
        Ok(())
    }

    pub fn set(&self, key: &str, value: serde_json::Value) {
        let _ = self.try_set(key, value);
    }
}
