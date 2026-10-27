//! 账号近 X 分钟聚合统计接口
//!
//! 提供按时间窗口聚合的错误次数、请求数、Token、平均首字延迟与缓存率

use axum::{
    extract::State,
    http::{HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

use crate::{
    admin::{
        AdminAuth, AdminEnvelope, AdminError, AdminQuery, AdminResponse,
        accounts::presenter::map_service_error,
    },
    auth::SessionState,
};

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecentStatsQuery {
    pub minutes: Option<u32>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountRecentStatsItem {
    pub error_count: u64,
    pub request_count: u64,
    pub total_tokens: u64,
    pub avg_first_token_ms: Option<u64>,
    pub cache_rate: f64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecentStatsData {
    pub minutes: u32,
    pub stats: BTreeMap<String, AccountRecentStatsItem>,
}

/// 获取各账号近 X 分钟内的实时统计
pub(super) async fn get_recent_stats<S>(
    _auth: AdminAuth,
    State(state): State<S>,
    AdminQuery(query): AdminQuery<RecentStatsQuery>,
) -> Result<Response, AdminError>
where
    S: SessionState + Send + Sync,
{
    let minutes = query.minutes.unwrap_or(3).clamp(1, 1440);
    let stats_map = state
        .admin_services()
        .accounts()
        .recent_stats(minutes)
        .await
        .map_err(map_service_error)?;

    let mut stats = BTreeMap::new();
    for (account_id, item) in stats_map {
        stats.insert(
            account_id,
            AccountRecentStatsItem {
                error_count: item.error_count,
                request_count: item.request_count,
                total_tokens: item.total_tokens,
                avg_first_token_ms: item.avg_first_token_ms,
                cache_rate: item.cache_rate,
            },
        );
    }

    let mut response = AdminResponse::new(
        StatusCode::OK,
        AdminEnvelope::ok(RecentStatsData { minutes, stats }),
    )
    .into_response();

    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));

    Ok(response)
}
