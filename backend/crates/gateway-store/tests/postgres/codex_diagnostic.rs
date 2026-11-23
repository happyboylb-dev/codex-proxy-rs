//! 验证 Codex 降智检测调度配置持久化与到期时间戳保留行为

use chrono::Utc;
use gateway_admin::{
    model::codex_diagnostic::CodexDiagnosticScheduleConfig, ports::store::CodexDiagnosticStore,
};
use gateway_store::postgres::PgCodexDiagnosticStore;

use super::TestDatabase;

#[tokio::test]
async fn get_schedule_state_preserves_due_next_run_at_for_worker() {
    let Some(database) = TestDatabase::create("codex_diagnostic_due_next_run").await else {
        return;
    };
    let store = PgCodexDiagnosticStore::new(database.pool.clone());
    let past_ms = Utc::now().timestamp_millis() - 120_000;
    let cfg = CodexDiagnosticScheduleConfig {
        enabled: true,
        cron_expression: "*/30 * * * *".to_owned(),
        interval_minutes: 30,
        target_account_ids: vec!["acct_test_1".to_owned()],
        target_models: vec!["gpt-6.1-sol".to_owned()],
        concurrency: 2,
        next_run_at: Some(past_ms),
        auto_switch_group: false,
        normal_group_id: None,
        degraded_group_id: None,
    };

    sqlx::query(
        "INSERT INTO codex_diagnostic_schedule (id, config_json, updated_at) \
         VALUES (1, $1, NOW()) \
         ON CONFLICT (id) DO UPDATE SET config_json = EXCLUDED.config_json, updated_at = NOW()",
    )
    .bind(sqlx::types::Json(&cfg))
    .execute(&database.pool)
    .await
    .expect("seed due schedule config");

    // 读接口必须原样返回已到期的 next_run_at，不能在内存中顺延覆盖导致调度任务永久跳过
    let loaded = store
        .get_codex_diagnostic_schedule_state()
        .await
        .expect("load schedule state");
    assert_eq!(loaded.config.next_run_at, Some(past_ms));

    database.close().await;
}
