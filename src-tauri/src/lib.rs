mod commands;
pub mod db;
mod errors;
pub mod http;
pub mod models;
mod portable;
pub mod services;
mod summon_hotkey;


use std::sync::Arc;

use db::client::init_database;
use services::app_config::AppConfigService;
use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // 便携版：WebView2 的 localStorage 也要进 <exe>/data，须在建环境前设置
    portable::apply_webview2_user_data_folder();

    tauri::Builder::default()
        .plugin(tauri_plugin_shell::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_fs::init())
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(summon_hotkey::on_shortcut)
                .build(),
        )
        .setup(|app| {
            // 便携版只认 <exe 同级>/data，不回退 app_data_dir，避免读到安装版数据
            #[cfg(feature = "portable")]
            let app_data_dir = portable::base_data_dir()
                .expect("便携版无法创建 exe 同级 data 目录（所在目录只读或无权限），请把程序放到可写目录下");
            #[cfg(not(feature = "portable"))]
            let app_data_dir = app.path().app_data_dir().expect("Failed to get app data dir");
            let db = Arc::new(init_database(&app_data_dir));
            // 内置动态变量 seed（幂等）+ 引擎定义缓存；失败不阻断启动，IPC 保存时也会刷新
            db::dynamic_variables_repo::ensure_seed(&db).ok();
            services::dynamic_variables::refresh_defs(&db).ok();
            let db_http = db.clone();
            let db_mcp = db.clone();
            app.manage(db);

            let app_config = Arc::new(AppConfigService::new(&app_data_dir));

            // Start YApi HTTP server for EasyAPI plugin
            let yapi_handle = Arc::new(http::yapi_server::YApiServerHandle::new());
            let yapi_handle_clone = yapi_handle.clone();
            let yapi_app_handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                http::yapi_server::start_yapi_server(db_http, yapi_handle_clone, 14202, yapi_app_handle).await;
            });
            app.manage(yapi_handle);

            // MCP Server handle
            let mcp_handle = Arc::new(http::mcp_server::McpServerHandle::new());
            app.manage(mcp_handle.clone());

            // MCP 上次是被手动打开的就自动拉起：它是 agent 写文档的入口，
            // 每次开程序都要手动点一次太别扭。
            let mcp_auto_start = app_config
                .get("mcp_auto_start")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            if mcp_auto_start {
                let port = app_config
                    .get("mcp_port")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(14203) as u16;
                // 默认只绑回环。MCP 能整库读写，敞到局域网必须由用户显式把
                // mcp_host 改成 0.0.0.0 / 网卡地址，此时全部工具强制要求个人令牌
                // （见 McpServerState::require_auth）。
                let host = app_config
                    .get("mcp_host")
                    .and_then(|v| v.as_str().map(str::to_string))
                    .unwrap_or_else(|| "127.0.0.1".to_string());
                let db_mcp = db_mcp.clone();
                let handle_mcp = mcp_handle.clone();
                tauri::async_runtime::spawn(async move {
                    http::mcp_server::start_mcp_server(db_mcp, handle_mcp, port, &host).await;
                });
            }

            let hotkey_config = app_config.clone();
            app.manage(app_config);
            app.manage(summon_hotkey::init(app.handle(), &hotkey_config));

            // Share Server handle（不自动启动，由前端命令启动）
            let share_handle = Arc::new(http::share_server::ShareServerHandle::new());
            app.manage(share_handle);

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            // Auth
            commands::auth::login,
            commands::auth::register,
            commands::auth::logout,
            commands::auth::get_current_user,
            commands::auth::change_password,
            commands::auth::list_all_users,
            commands::auth::list_personal_tokens,
            commands::auth::create_personal_token,
            commands::auth::delete_personal_token,
            commands::auth::get_yapi_port,
            // Projects
            commands::projects::list_projects,
            commands::projects::create_project,
            commands::projects::get_project,
            commands::projects::update_project,
            commands::projects::delete_project,
            commands::projects::get_project_state,
            commands::projects::list_project_members,
            commands::projects::add_project_member,
            commands::projects::update_member_role,
            commands::projects::remove_project_member,
            // Menu items
            commands::menu_items::list_menu_items,
            commands::menu_items::create_menu_item,
            commands::menu_items::update_menu_item,
            commands::menu_items::delete_menu_item,
            commands::menu_items::move_menu_items,
            commands::menu_items::batch_delete_menu_items,
            commands::menu_items::get_flow_prompt,
            // Recycle
            commands::recycle::list_recycle_items,
            commands::recycle::restore_recycle_item,
            commands::recycle::delete_recycle_items,
            // Environments
            commands::environments::get_project_environments,
            commands::environments::save_project_environments,
            // Imports/Exports
            commands::imports::import_api_document,
            commands::exports::export_openapi,
            commands::exports::write_export_file,
            // Request runner
            commands::request_runner::run_api_request,
            commands::request_runner::test_proxy_connection,
            commands::request_runner::clear_cookie_jar,
            commands::request_runner::get_cookie_jar_count,
            commands::request_runner::save_response_file,
            // History
            commands::history::save_request_history,
            commands::history::list_request_history,
            commands::history::delete_request_history,
            // App config
            commands::app_config_cmd::get_app_config,
            commands::app_config_cmd::set_app_config,
            // Global summon hotkey
            commands::summon_hotkey::get_summon_hotkey_state,
            commands::summon_hotkey::begin_summon_hotkey_capture,
            commands::summon_hotkey::apply_summon_hotkey,
            commands::summon_hotkey::cancel_summon_hotkey_capture,
            // App info
            commands::app_info::get_app_version,
            // Test Folders
            commands::test_tasks::list_test_folders,
            commands::test_tasks::create_test_folder,
            commands::test_tasks::update_test_folder,
            commands::test_tasks::delete_test_folder,
            commands::test_tasks::move_test_task_to_folder,
            // Test Tasks
            commands::test_tasks::list_test_tasks,
            commands::test_tasks::get_test_task,
            commands::test_tasks::create_test_task,
            commands::test_tasks::update_test_task,
            commands::test_tasks::delete_test_task,
            commands::test_tasks::list_test_steps,
            commands::test_tasks::create_test_step,
            commands::test_tasks::update_test_step,
            commands::test_tasks::delete_test_step,
            commands::test_tasks::reorder_test_steps,
            commands::test_tasks::list_test_executions,
            commands::test_tasks::get_test_execution_detail,
            commands::test_tasks::delete_test_execution,
            commands::test_tasks::execute_test_step_request,
            commands::test_tasks::create_test_execution,
            commands::test_tasks::finish_test_execution,
            commands::test_tasks::create_test_step_result,
            commands::test_tasks::execute_extractors,
            commands::test_tasks::execute_assertions,
            commands::test_tasks::execute_flow_node_request,
            // Test Flow Graph
            commands::test_flow::save_test_flow_graph,
            commands::test_flow::load_test_flow_graph,
            commands::test_flow::delete_test_flow_graph,
            // MCP Server
            commands::mcp_server::get_mcp_server_status,
            commands::mcp_server::start_mcp_server,
            commands::mcp_server::stop_mcp_server,
            commands::mcp_server::get_mcp_server_config,
            commands::mcp_server::save_mcp_server_config,
            // Mock Agent
            commands::mock_agent::push_mock_rules,
            commands::mock_agent::clear_mock_rules,
            commands::mock_agent::get_mock_call_logs,
            commands::mock_agent::discover_mock_targets,
            commands::mock_agent::check_mock_agent_status,
            // Share Server
            commands::share_server::get_share_server_status,
            commands::share_server::start_share_server,
            commands::share_server::stop_share_server,
            commands::share_server::get_share_server_config,
            commands::share_server::save_share_server_config,
            commands::share_server::get_lan_ip,
            // Share Links
            commands::share_links::create_share_link,
            commands::share_links::update_share_link,
            commands::share_links::list_share_links,
            commands::share_links::get_share_link,
            commands::share_links::delete_share_link,
            // Dynamic Variables
            commands::dynamic_variables::resolve_template_batch,
            commands::dynamic_variables::list_dynamic_variables,
            commands::dynamic_variables::save_dynamic_variable,
            commands::dynamic_variables::delete_dynamic_variable,
            commands::dynamic_variables::test_script,
            // Tokens
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
