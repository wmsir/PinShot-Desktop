use crate::state::AppState;
use crate::windows;
use pinshot_core::{
    canonical_feature_tier_matrix, EntitlementStatus, FeatureTierSpec, LocalFunnelMetrics,
    ProFeatureKey,
};
use tauri::{AppHandle, Emitter, State};

#[tauri::command]
pub fn get_entitlement_status(state: State<'_, AppState>) -> Result<EntitlementStatus, String> {
    Ok(state.resolve_entitlement_status())
}

#[tauri::command]
pub fn get_feature_tier_matrix() -> Result<Vec<FeatureTierSpec>, String> {
    Ok(canonical_feature_tier_matrix())
}

#[tauri::command]
pub fn start_free_trial(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<EntitlementStatus, String> {
    let status = state.start_trial()?;
    let _ = app.emit("entitlement-updated", &status);
    Ok(status)
}

#[tauri::command]
pub fn activate_license_key(
    app: AppHandle,
    state: State<'_, AppState>,
    license_key: String,
) -> Result<EntitlementStatus, String> {
    let status = state.activate_license(&license_key)?;
    let _ = app.emit("entitlement-updated", &status);
    Ok(status)
}

#[tauri::command]
pub fn deactivate_license_key(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<EntitlementStatus, String> {
    let status = state.deactivate_license();
    let _ = app.emit("entitlement-updated", &status);
    Ok(status)
}

#[tauri::command]
pub fn open_paywall(
    app: AppHandle,
    state: State<'_, AppState>,
    trigger_feature: Option<ProFeatureKey>,
    preserve_capture: Option<bool>,
) -> Result<(), String> {
    state.track_paywall_view(trigger_feature);
    if let Ok(mut trig) = state.active_paywall_trigger.lock() {
        *trig = trigger_feature;
    }
    if preserve_capture.unwrap_or(false) {
        if let Ok(mut preserved) = state.active_capture_preserved.lock() {
            *preserved = true;
        }
    }
    windows::open_paywall_window(&app)
}

#[tauri::command]
pub fn close_paywall(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    if let Ok(mut trig) = state.active_paywall_trigger.lock() {
        *trig = None;
    }
    windows::close_window_if_open(&app, windows::WINDOW_PAYWALL);
    Ok(())
}

#[tauri::command]
pub fn get_paywall_trigger(state: State<'_, AppState>) -> Result<Option<ProFeatureKey>, String> {
    let guard = state
        .active_paywall_trigger
        .lock()
        .map_err(|_| "active_paywall_trigger lock poisoned".to_string())?;
    Ok(*guard)
}

#[tauri::command]
pub fn get_local_funnel_metrics(state: State<'_, AppState>) -> Result<LocalFunnelMetrics, String> {
    let guard = state
        .funnel_metrics
        .lock()
        .map_err(|_| "funnel_metrics lock poisoned".to_string())?;
    Ok(guard.clone())
}
