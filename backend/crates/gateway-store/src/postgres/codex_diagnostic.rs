//! Codex 降智检测计划、汇总、历史与流转日志的 PostgreSQL 持久化实现

use std::collections::BTreeMap;

use async_trait::async_trait;
use chrono::Utc;
use gateway_admin::{
    model::codex_diagnostic::{
        CodexDiagnosticAccountRecord, CodexDiagnosticRunSummary, CodexDiagnosticScheduleConfig,
        CodexDiagnosticScheduleState, CodexDiagnosticSwitchLog, compute_codex_diagnostic_next_run,
    },
    ports::store::{AdminStoreResult, CodexDiagnosticStore},
};
use sqlx::{FromRow, PgPool, types::Json};

use crate::{admin_store_error, postgres_unavailable};

const ENTITY: &str = "codex_diagnostic_schedule";
const MAX_HISTORY_PER_ACCOUNT: usize = 50;
const MAX_SWITCH_LOGS: usize = 100;

#[derive(Debug, FromRow)]
struct ScheduleRow {
    config_json: Json<CodexDiagnosticScheduleConfig>,
    summary_json: Option<Json<CodexDiagnosticRunSummary>>,
    history_json: Json<BTreeMap<String, Vec<CodexDiagnosticAccountRecord>>>,
    switch_logs_json: Json<Vec<CodexDiagnosticSwitchLog>>,
}

/// 基于 PostgreSQL 的降智检测持久化存储
#[derive(Clone)]
pub struct PgCodexDiagnosticStore {
    pool: PgPool,
    timezone: gateway_core::time::DeploymentTimeZone,
}

impl PgCodexDiagnosticStore {
    #[must_use]
    pub fn new(pool: PgPool) -> Self {
        Self {
            pool,
            timezone: gateway_core::time::DeploymentTimeZone::default(),
        }
    }

    #[must_use]
    pub fn with_timezone(mut self, timezone: gateway_core::time::DeploymentTimeZone) -> Self {
        self.timezone = timezone;
        self
    }
}

fn map_db<T>(result: Result<T, sqlx::Error>, operation: &'static str) -> AdminStoreResult<T> {
    result.map_err(|source| admin_store_error(ENTITY, postgres_unavailable(operation, source)))
}

#[async_trait]
impl CodexDiagnosticStore for PgCodexDiagnosticStore {
    async fn get_codex_diagnostic_schedule_state(
        &self,
    ) -> AdminStoreResult<CodexDiagnosticScheduleState> {
        let row = map_db(
            sqlx::query_as::<_, ScheduleRow>(
                "SELECT config_json, summary_json, history_json, switch_logs_json FROM codex_diagnostic_schedule WHERE id = 1",
            )
            .fetch_optional(&self.pool)
            .await,
            "get codex diagnostic schedule state",
        )?;

        match row {
            Some(r) => {
                Ok(CodexDiagnosticScheduleState {
                    config: r.config_json.0,
                    summary: r.summary_json.map(|s| s.0),
                    history: r.history_json.0,
                    switch_logs: r.switch_logs_json.0,
                })
            }
            None => {
                let default_state = CodexDiagnosticScheduleState::default();
                let config_json = Json(&default_state.config);
                let history_json = Json(&default_state.history);
                let logs_json = Json(&default_state.switch_logs);

                map_db(
                    sqlx::query(
                        "INSERT INTO codex_diagnostic_schedule (id, config_json, history_json, switch_logs_json, updated_at) \
                         VALUES (1, $1, $2, $3, NOW()) \
                         ON CONFLICT (id) DO NOTHING",
                    )
                    .bind(config_json)
                    .bind(history_json)
                    .bind(logs_json)
                    .execute(&self.pool)
                    .await,
                    "init codex diagnostic schedule default row",
                )?;

                Ok(default_state)
            }
        }
    }

    async fn update_codex_diagnostic_schedule_config(
        &self,
        mut config: CodexDiagnosticScheduleConfig,
    ) -> AdminStoreResult<CodexDiagnosticScheduleState> {
        // 修剪 Cron 表达式
        if config.cron_expression.trim().is_empty() {
            config.cron_expression = "0 * * * *".to_owned();
        }
        // 控制并发度边界在 1..=10 之间
        config.concurrency = config.concurrency.clamp(1, 10);
        if config.target_models.is_empty() {
            config.target_models = vec!["gpt-6.1-sol".to_owned(), "gpt-5.6-sol".to_owned()];
        }

        // 重新计算下次运行时间
        if config.enabled {
            let now = Utc::now();
            let now_milli = now.timestamp_millis();
            if config.next_run_at.is_none_or(|next| next <= now_milli)
                && let Ok(next) = compute_codex_diagnostic_next_run(&config.cron_expression, now, self.timezone.iana())
            {
                config.next_run_at = Some(next.timestamp_millis());
            }
        } else {
            config.next_run_at = None;
        }

        let config_json = Json(&config);

        map_db(
            sqlx::query(
                "INSERT INTO codex_diagnostic_schedule (id, config_json, updated_at) \
                 VALUES (1, $1, NOW()) \
                 ON CONFLICT (id) DO UPDATE SET config_json = EXCLUDED.config_json, updated_at = NOW()",
            )
            .bind(config_json)
            .execute(&self.pool)
            .await,
            "update codex diagnostic schedule config",
        )?;

        self.get_codex_diagnostic_schedule_state().await
    }

    async fn report_codex_diagnostic_schedule(
        &self,
        summary: Option<CodexDiagnosticRunSummary>,
        records: Vec<CodexDiagnosticAccountRecord>,
    ) -> AdminStoreResult<CodexDiagnosticScheduleState> {
        let mut tx = self.pool.begin().await.map_err(|source| {
            admin_store_error(ENTITY, postgres_unavailable("begin report transaction", source))
        })?;

        let row = sqlx::query_as::<_, ScheduleRow>(
            "SELECT config_json, summary_json, history_json, switch_logs_json FROM codex_diagnostic_schedule WHERE id = 1 FOR UPDATE",
        )
        .fetch_optional(&mut *tx)
        .await
        .map_err(|source| {
            admin_store_error(ENTITY, postgres_unavailable("lock schedule row", source))
        })?;

        let Some(r) = row else {
            return Err(gateway_admin::ports::store::AdminStoreError::new(
                gateway_admin::ports::store::AdminStoreErrorKind::NotFound,
                ENTITY,
                "schedule not found",
            ));
        };

        let mut history = r.history_json.0;
        let should_update_history = !records.is_empty();

        if should_update_history {
            for record in records {
                let account_id = record.account_id.clone();
                let list = history.entry(account_id).or_default();
                list.push(record);
                if list.len() > MAX_HISTORY_PER_ACCOUNT {
                    let start = list.len() - MAX_HISTORY_PER_ACCOUNT;
                    *list = list[start..].to_vec();
                }
            }
        }

        let history_json = Json(&history);
        let summary_json = summary.map(Json);

        match (summary_json, should_update_history) {
            (Some(sum_val), true) => {
                sqlx::query(
                    "UPDATE codex_diagnostic_schedule \
                     SET summary_json = $1, history_json = $2, updated_at = NOW() \
                     WHERE id = 1",
                )
                .bind(sum_val)
                .bind(history_json)
                .execute(&mut *tx)
                .await
                .map_err(|source| {
                    admin_store_error(ENTITY, postgres_unavailable("update summary and history", source))
                })?;
            }
            (Some(sum_val), false) => {
                // 当 records 为空时，只更新 summary，绝不覆写已有的各账号检测历史
                sqlx::query(
                    "UPDATE codex_diagnostic_schedule \
                     SET summary_json = $1, updated_at = NOW() \
                     WHERE id = 1",
                )
                .bind(sum_val)
                .execute(&mut *tx)
                .await
                .map_err(|source| {
                    admin_store_error(ENTITY, postgres_unavailable("update summary only", source))
                })?;
            }
            (None, true) => {
                sqlx::query(
                    "UPDATE codex_diagnostic_schedule \
                     SET history_json = $1, updated_at = NOW() \
                     WHERE id = 1",
                )
                .bind(history_json)
                .execute(&mut *tx)
                .await
                .map_err(|source| {
                    admin_store_error(ENTITY, postgres_unavailable("update history only", source))
                })?;
            }
            (None, false) => {}
        }

        tx.commit().await.map_err(|source| {
            admin_store_error(ENTITY, postgres_unavailable("commit report transaction", source))
        })?;

        self.get_codex_diagnostic_schedule_state().await
    }

    async fn record_codex_diagnostic_switch_logs(
        &self,
        logs: Vec<CodexDiagnosticSwitchLog>,
    ) -> AdminStoreResult<()> {
        if logs.is_empty() {
            return Ok(());
        }

        let current_state = self.get_codex_diagnostic_schedule_state().await?;
        let mut combined = logs;
        combined.extend(current_state.switch_logs);
        if combined.len() > MAX_SWITCH_LOGS {
            combined.truncate(MAX_SWITCH_LOGS);
        }

        let logs_json = Json(&combined);
        map_db(
            sqlx::query(
                "UPDATE codex_diagnostic_schedule \
                 SET switch_logs_json = $1, updated_at = NOW() \
                 WHERE id = 1",
            )
            .bind(logs_json)
            .execute(&self.pool)
            .await,
            "record codex diagnostic switch logs",
        )?;

        Ok(())
    }

    async fn clear_codex_diagnostic_switch_logs(&self) -> AdminStoreResult<()> {
        map_db(
            sqlx::query(
                "UPDATE codex_diagnostic_schedule \
                 SET switch_logs_json = '[]'::jsonb, updated_at = NOW() \
                 WHERE id = 1",
            )
            .execute(&self.pool)
            .await,
            "clear codex diagnostic switch logs",
        )?;

        Ok(())
    }
}
