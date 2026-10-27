//! Codex 降智检测计划、即时诊断与流转日志的 HTTP 接口实现
//!
//! 遵循管理端只使用 GET 与 POST 以及全静态路径的架构约定

use axum::{
    extract::State,
    http::StatusCode,
    response::IntoResponse,
};
use gateway_admin::model::codex_diagnostic::{
    CodexDiagnosticAccountRecord, CodexDiagnosticRunSummary, CodexDiagnosticScheduleConfig,
};
use serde::Deserialize;

use crate::{
    admin::{
        AdminAuth, AdminEnvelope, AdminError, AdminJson, AdminResponse,
        accounts::presenter::map_service_error,
    },
    auth::SessionState,
};

/// 上报降智检测计划执行结果的请求载荷
#[derive(Debug, Deserialize)]
pub struct ReportCodexDiagnosticScheduleRequest {
    pub summary: Option<CodexDiagnosticRunSummary>,
    #[serde(default)]
    pub records: Vec<CodexDiagnosticAccountRecord>,
}

/// 执行单账号即时诊断的请求载荷
#[derive(Debug, Clone, PartialEq)]
pub struct RunAccountCodexDiagnosticRequest {
    pub account_id: String,
    pub models: Option<Vec<String>>,
}

impl<'de> Deserialize<'de> for RunAccountCodexDiagnosticRequest {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let value = serde_json::Value::deserialize(deserializer)?;
        let account_id_val = value
            .get("account_id")
            .or_else(|| value.get("accountId"))
            .ok_or_else(|| serde::de::Error::missing_field("account_id"))?;

        let account_id = match account_id_val {
            serde_json::Value::String(s) => s.clone(),
            serde_json::Value::Number(n) => n.to_string(),
            _ => return Err(serde::de::Error::custom("account_id must be a string or number")),
        };

        let models = match value.get("models") {
            Some(serde_json::Value::Array(arr)) => {
                let mut list = Vec::new();
                for it in arr {
                    if let serde_json::Value::String(s) = it {
                        list.push(s.clone());
                    }
                }
                Some(list)
            }
            _ => None,
        };

        Ok(Self { account_id, models })
    }
}

/// 获取降智检测全局配置、上轮汇总、各账号历史与分组流转日志
pub(super) async fn get_codex_diagnostic_schedule<S>(
    _auth: AdminAuth,
    State(state): State<S>,
) -> Result<impl IntoResponse, AdminError>
where
    S: SessionState + Send + Sync,
{
    let result = state
        .admin_services()
        .codex_diagnostic()
        .get_schedule_state()
        .await
        .map_err(map_service_error)?;
    Ok(AdminResponse::new(StatusCode::OK, AdminEnvelope::ok(result)))
}

/// 更新降智检测全局配置
pub(super) async fn update_codex_diagnostic_schedule<S>(
    _auth: AdminAuth,
    State(state): State<S>,
    AdminJson(config): AdminJson<CodexDiagnosticScheduleConfig>,
) -> Result<impl IntoResponse, AdminError>
where
    S: SessionState + Send + Sync,
{
    let result = state
        .admin_services()
        .codex_diagnostic()
        .update_schedule_config(config)
        .await
        .map_err(map_service_error)?;
    Ok(AdminResponse::new(StatusCode::OK, AdminEnvelope::ok(result)))
}

/// 上报最新批次运行结果并按需触发分组流转
pub(super) async fn report_codex_diagnostic_schedule<S>(
    _auth: AdminAuth,
    State(state): State<S>,
    AdminJson(payload): AdminJson<ReportCodexDiagnosticScheduleRequest>,
) -> Result<impl IntoResponse, AdminError>
where
    S: SessionState + Send + Sync,
{
    let result = state
        .admin_services()
        .codex_diagnostic()
        .report_schedule(payload.summary, payload.records)
        .await
        .map_err(map_service_error)?;
    Ok(AdminResponse::new(StatusCode::OK, AdminEnvelope::ok(result)))
}

/// 清空分组流转日志
pub(super) async fn clear_codex_diagnostic_switch_logs<S>(
    _auth: AdminAuth,
    State(state): State<S>,
) -> Result<impl IntoResponse, AdminError>
where
    S: SessionState + Send + Sync,
{
    state
        .admin_services()
        .codex_diagnostic()
        .clear_switch_logs()
        .await
        .map_err(map_service_error)?;
    Ok(AdminResponse::new(
        StatusCode::OK,
        AdminEnvelope::ok(serde_json::json!({ "cleared": true })),
    ))
}

/// 即时执行单账号的降智检测
pub(super) async fn run_account_codex_diagnostic<S>(
    _auth: AdminAuth,
    State(state): State<S>,
    AdminJson(payload): AdminJson<RunAccountCodexDiagnosticRequest>,
) -> Result<impl IntoResponse, AdminError>
where
    S: SessionState + Send + Sync,
{
    let result = state
        .admin_services()
        .codex_diagnostic()
        .run_diagnostic_for_account(&payload.account_id, payload.models)
        .await
        .map_err(map_service_error)?;
    Ok(AdminResponse::new(StatusCode::OK, AdminEnvelope::ok(result)))
}

/// 获取支持的诊断模型列表
pub(super) async fn get_codex_diagnostic_models<S>(
    _auth: AdminAuth,
    State(state): State<S>,
) -> Result<impl IntoResponse, AdminError>
where
    S: SessionState + Send + Sync,
{
    let models = state
        .admin_services()
        .codex_diagnostic()
        .supported_models();
    Ok(AdminResponse::new(
        StatusCode::OK,
        AdminEnvelope::ok(serde_json::json!({ "models": models })),
    ))
}
