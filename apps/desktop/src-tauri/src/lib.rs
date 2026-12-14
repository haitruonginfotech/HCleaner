//! Thin Tauri wrappers around `hcleaner-service`. No cleanup logic lives here: the UI can
//! only refer to scan items and plans by ids that the backend generated.

use hcleaner_service::dto::*;
use hcleaner_service::{
    AppService, CleanupItemRecord, CleanupRecord, ExclusionRecord, LiveUsage, ServiceError,
    ServiceOptions, Settings,
};
use std::sync::Arc;
use tauri::{AppHandle, Emitter, State};
use tauri_plugin_dialog::DialogExt;

type Svc<'a> = State<'a, Arc<AppService>>;
type Res<T> = Result<T, ServiceError>;

/// Runs blocking service work off the UI thread.
async fn blocking<T, F>(f: F) -> Res<T>
where
    T: Send + 'static,
    F: FnOnce() -> Res<T> + Send + 'static,
{
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|e| ServiceError::new("internal", e.to_string()))?
}

#[tauri::command]
fn app_info(svc: Svc<'_>) -> AppInfoDto {
    svc.app_info()
}

#[tauri::command]
async fn dashboard(svc: Svc<'_>) -> Res<DashboardDto> {
    let svc = svc.inner().clone();
    blocking(move || svc.dashboard()).await
}

#[tauri::command]
async fn health_check(svc: Svc<'_>) -> Res<hcleaner_service::HealthReport> {
    let svc = svc.inner().clone();
    blocking(move || svc.health_check()).await
}

#[tauri::command]
async fn live_usage(svc: Svc<'_>) -> Res<LiveUsage> {
    let svc = svc.inner().clone();
    blocking(move || Ok(svc.live_usage())).await
}

#[tauri::command]
async fn start_scan(
    app: AppHandle,
    svc: Svc<'_>,
    rule_ids: Option<Vec<String>>,
) -> Res<ScanResultDto> {
    let svc = svc.inner().clone();
    blocking(move || {
        svc.start_scan_rules(rule_ids.as_deref(), &|p| {
            let _ = app.emit("scan-progress", p);
        })
    })
    .await
}

#[tauri::command]
async fn rules_info(svc: Svc<'_>) -> Res<Vec<hcleaner_service::dto::RuleInfoDto>> {
    let svc = svc.inner().clone();
    blocking(move || Ok(svc.rules_info())).await
}

#[tauri::command]
fn dup_folders(svc: Svc<'_>) -> Vec<DupFolderDto> {
    svc.dup_folders()
}

/// Opens the native folder dialog from the backend. The chosen path never travels through
/// the UI: it is validated and registered here, and the UI only gets an id back.
#[tauri::command]
async fn add_dup_folder(app: AppHandle, svc: Svc<'_>) -> Res<Option<DupFolderDto>> {
    let svc = svc.inner().clone();
    let picked = tauri::async_runtime::spawn_blocking(move || {
        app.dialog().file().blocking_pick_folder()
    })
    .await
    .map_err(|e| ServiceError::new("internal", e.to_string()))?;
    let Some(picked) = picked else {
        return Ok(None);
    };
    let path = picked
        .into_path()
        .map_err(|e| ServiceError::new("not_a_folder", e.to_string()))?;
    blocking(move || svc.add_dup_folder(&path).map(Some)).await
}

#[tauri::command]
fn remove_dup_folder(svc: Svc<'_>, id: String) {
    svc.remove_dup_folder(&id);
}

#[tauri::command]
async fn start_duplicate_scan(
    app: AppHandle,
    svc: Svc<'_>,
    folder_ids: Vec<String>,
    min_size_bytes: u64,
) -> Res<DupResultDto> {
    let svc = svc.inner().clone();
    blocking(move || {
        svc.start_duplicate_scan(&folder_ids, min_size_bytes, &|p| {
            let _ = app.emit("dup-progress", p);
        })
    })
    .await
}

#[tauri::command]
fn last_duplicates(svc: Svc<'_>) -> Option<DupResultDto> {
    svc.last_duplicates()
}

#[tauri::command]
async fn startup_entries(svc: Svc<'_>) -> Res<Vec<StartupEntryDto>> {
    let svc = svc.inner().clone();
    blocking(move || svc.startup_entries()).await
}

#[tauri::command]
async fn set_startup_enabled(svc: Svc<'_>, id: String, enabled: bool) -> Res<Vec<StartupEntryDto>> {
    let svc = svc.inner().clone();
    blocking(move || svc.set_startup_enabled(&id, enabled)).await
}

#[tauri::command]
async fn installed_apps(svc: Svc<'_>) -> Res<Vec<InstalledAppDto>> {
    let svc = svc.inner().clone();
    blocking(move || svc.installed_apps()).await
}

#[tauri::command]
async fn app_icons(svc: Svc<'_>, ids: Vec<String>) -> Res<Vec<AppIconDto>> {
    let svc = svc.inner().clone();
    blocking(move || svc.app_icons(&ids)).await
}

#[tauri::command]
async fn scan_drivers(svc: Svc<'_>) -> Res<DriverScanDto> {
    let svc = svc.inner().clone();
    blocking(move || svc.scan_drivers()).await
}

#[tauri::command]
async fn ignore_driver(svc: Svc<'_>, id: String) -> Res<()> {
    let svc = svc.inner().clone();
    blocking(move || svc.ignore_driver(&id)).await
}

#[tauri::command]
async fn unignore_driver(svc: Svc<'_>, id: String) -> Res<()> {
    let svc = svc.inner().clone();
    blocking(move || svc.unignore_driver(&id)).await
}

#[tauri::command]
async fn measure_app_sizes(svc: Svc<'_>) -> Res<Vec<AppSizeDto>> {
    let svc = svc.inner().clone();
    blocking(move || svc.measure_app_sizes()).await
}

#[tauri::command]
async fn recently_uninstalled(svc: Svc<'_>) -> Res<Vec<UninstalledAppDto>> {
    let svc = svc.inner().clone();
    blocking(move || svc.recently_uninstalled()).await
}

#[tauri::command]
async fn forget_uninstalled(svc: Svc<'_>, id: String) -> Res<()> {
    let svc = svc.inner().clone();
    blocking(move || svc.forget_uninstalled(&id)).await
}

#[tauri::command]
async fn start_uninstall(svc: Svc<'_>, id: String) -> Res<()> {
    let svc = svc.inner().clone();
    blocking(move || svc.start_uninstall(&id)).await
}

#[tauri::command]
async fn speedup_report(svc: Svc<'_>) -> Res<SpeedUpDto> {
    let svc = svc.inner().clone();
    blocking(move || svc.speedup_report()).await
}

#[tauri::command]
async fn open_windows_page(svc: Svc<'_>, code: String) -> Res<()> {
    let svc = svc.inner().clone();
    blocking(move || svc.open_windows_page(&code)).await
}

#[tauri::command]
async fn software_updates(svc: Svc<'_>) -> Res<Vec<AppUpdateDto>> {
    let svc = svc.inner().clone();
    blocking(move || svc.software_updates()).await
}

#[tauri::command]
async fn start_software_update(svc: Svc<'_>, id: String) -> Res<()> {
    let svc = svc.inner().clone();
    blocking(move || svc.start_software_update(&id)).await
}

#[tauri::command]
fn cancel_operation(svc: Svc<'_>) {
    svc.cancel();
}

#[tauri::command]
fn is_busy(svc: Svc<'_>) -> bool {
    svc.is_busy()
}

#[tauri::command]
fn last_scan_result(svc: Svc<'_>) -> Option<ScanResultDto> {
    svc.last_scan_result()
}

#[tauri::command]
fn preview_cleanup(svc: Svc<'_>, selected_ids: Vec<String>, dry_run: bool) -> Res<PlanDto> {
    svc.preview_cleanup(&selected_ids, dry_run)
}

#[tauri::command]
fn discard_plan(svc: Svc<'_>, plan_id: String) {
    svc.discard_plan(&plan_id);
}

#[tauri::command]
async fn execute_cleanup(
    app: AppHandle,
    svc: Svc<'_>,
    plan_id: String,
    token: String,
) -> Res<CleanupResultDto> {
    let svc = svc.inner().clone();
    blocking(move || {
        svc.execute_cleanup(&plan_id, &token, &|p| {
            let _ = app.emit("cleanup-progress", p);
        })
    })
    .await
}

#[tauri::command]
fn reveal_item(svc: Svc<'_>, id: String) -> Res<()> {
    svc.reveal_item(&id)
}

#[tauri::command]
fn exclude_items(svc: Svc<'_>, ids: Vec<String>) -> Res<Vec<String>> {
    svc.exclude_items(&ids)
}

#[tauri::command]
fn exclusions(svc: Svc<'_>) -> Res<Vec<ExclusionRecord>> {
    svc.exclusions()
}

#[tauri::command]
fn add_exclusion(svc: Svc<'_>, path: String) -> Res<()> {
    svc.add_exclusion(&path)
}

#[tauri::command]
fn remove_exclusion(svc: Svc<'_>, path: String) -> Res<()> {
    svc.remove_exclusion(&path)
}

#[tauri::command]
fn history(
    svc: Svc<'_>,
    limit: u32,
    offset: u32,
) -> Res<Vec<CleanupRecord>> {
    svc.history(limit, offset)
}

#[tauri::command]
fn history_items(
    svc: Svc<'_>,
    session_id: String,
) -> Res<Vec<CleanupItemRecord>> {
    svc.history_items(&session_id)
}

#[tauri::command]
fn clear_history(svc: Svc<'_>) -> Res<()> {
    svc.clear_history()
}

#[tauri::command]
fn get_settings(svc: Svc<'_>) -> Settings {
    svc.settings()
}

#[tauri::command]
fn save_settings(svc: Svc<'_>, settings: Settings) -> Res<Settings> {
    svc.save_settings(settings)
}

#[tauri::command]
fn reset_settings(svc: Svc<'_>) -> Res<Settings> {
    svc.reset_settings()
}

#[cfg(desktop)]
fn show_main_window(app: &tauri::AppHandle) {
    use tauri::Manager;
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

/// System tray icon with "Open" and "Quit". Quit is ignored while a scan or cleanup is
/// running, so an operation is never cut off half way through.
#[cfg(desktop)]
fn build_tray(app: &tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    use tauri::menu::{Menu, MenuItem};
    use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
    use tauri::Manager;

    let open = MenuItem::with_id(app, "open", "Open HCleaner", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open, &quit])?;
    let icon = tauri::image::Image::from_bytes(include_bytes!("../icons/tray.png"))?;

    TrayIconBuilder::new()
        .icon(icon)
        .tooltip("HCleaner")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "open" => show_main_window(app),
            "quit" => {
                let busy = app
                    .try_state::<Arc<AppService>>()
                    .is_some_and(|svc| svc.is_busy());
                if busy {
                    show_main_window(app);
                } else {
                    app.exit(0);
                }
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_main_window(tray.app_handle());
            }
        })
        .build(app)?;
    Ok(())
}

pub fn run() {
    let service = match AppService::new(ServiceOptions::system()) {
        Ok(s) => Arc::new(s),
        Err(e) => {
            eprintln!("HCleaner could not start: {e}");
            std::process::exit(1);
        }
    };

    let mut builder = tauri::Builder::default();

    #[cfg(desktop)]
    {
        use tauri::Manager;
        builder = builder.plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.unminimize();
                let _ = w.set_focus();
            }
        }));
    }

    builder
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_process::init())
        .setup(|app| {
            // Registered at runtime so a missing/placeholder updater key never prevents the
            // app from starting: the UI then simply reports that updates are unavailable.
            #[cfg(desktop)]
            let _ = app
                .handle()
                .plugin(tauri_plugin_updater::Builder::new().build());

            #[cfg(desktop)]
            build_tray(app)?;

            let _ = app;
            Ok(())
        })
        .manage(service)
        .invoke_handler(tauri::generate_handler![
            app_info,
            dashboard,
            health_check,
            live_usage,
            start_scan,
            rules_info,
            installed_apps,
            start_uninstall,
            measure_app_sizes,
            app_icons,
            scan_drivers,
            ignore_driver,
            unignore_driver,
            recently_uninstalled,
            forget_uninstalled,
            speedup_report,
            open_windows_page,
            software_updates,
            start_software_update,
            startup_entries,
            set_startup_enabled,
            dup_folders,
            add_dup_folder,
            remove_dup_folder,
            start_duplicate_scan,
            last_duplicates,
            cancel_operation,
            is_busy,
            last_scan_result,
            preview_cleanup,
            discard_plan,
            execute_cleanup,
            reveal_item,
            exclude_items,
            exclusions,
            add_exclusion,
            remove_exclusion,
            history,
            history_items,
            clear_history,
            get_settings,
            save_settings,
            reset_settings,
        ])
        .run(tauri::generate_context!())
        .unwrap_or_else(|e| {
            eprintln!("error while running HCleaner: {e}");
            std::process::exit(1);
        });
}
