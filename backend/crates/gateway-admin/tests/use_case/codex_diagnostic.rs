//! Codex 降智检测计划、计算推算与用例逻辑测试

use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use chrono::{TimeZone, Utc};
use gateway_admin::{
    SUPPORTED_DIAGNOSTIC_MODELS,
    model::codex_diagnostic::{
        CodexDiagnosticAccountRecord, CodexDiagnosticRecordItem, CodexDiagnosticRunSummary,
        CodexDiagnosticScheduleConfig, CodexDiagnosticScheduleState, CodexDiagnosticSwitchLog,
        compute_codex_diagnostic_next_run,
    },
    ports::store::{AdminStoreResult, CodexDiagnosticStore},
};

#[derive(Default)]
struct MemoryCodexDiagnosticStore {
    state: Mutex<CodexDiagnosticScheduleState>,
}

#[async_trait]
impl CodexDiagnosticStore for MemoryCodexDiagnosticStore {
    async fn get_codex_diagnostic_schedule_state(
        &self,
    ) -> AdminStoreResult<CodexDiagnosticScheduleState> {
        let lock = self.state.lock().unwrap();
        Ok(lock.clone())
    }

    async fn update_codex_diagnostic_schedule_config(
        &self,
        mut config: CodexDiagnosticScheduleConfig,
    ) -> AdminStoreResult<CodexDiagnosticScheduleState> {
        if config.cron_expression.trim().is_empty() {
            config.cron_expression = "0 * * * *".to_owned();
        }
        config.concurrency = config.concurrency.clamp(1, 10);
        if config.enabled {
            if let Ok(next) = compute_codex_diagnostic_next_run(&config.cron_expression, Utc::now(), chrono_tz::UTC) {
                config.next_run_at = Some(next.timestamp_millis());
            }
        } else {
            config.next_run_at = None;
        }

        let mut lock = self.state.lock().unwrap();
        lock.config = config;
        Ok(lock.clone())
    }

    async fn report_codex_diagnostic_schedule(
        &self,
        summary: Option<CodexDiagnosticRunSummary>,
        records: Vec<CodexDiagnosticAccountRecord>,
    ) -> AdminStoreResult<CodexDiagnosticScheduleState> {
        let mut lock = self.state.lock().unwrap();
        if let Some(sum) = summary {
            lock.summary = Some(sum);
        }
        for rec in records {
            let list = lock.history.entry(rec.account_id.clone()).or_default();
            list.push(rec);
            if list.len() > 50 {
                let start = list.len() - 50;
                *list = list[start..].to_vec();
            }
        }
        Ok(lock.clone())
    }

    async fn record_codex_diagnostic_switch_logs(
        &self,
        logs: Vec<CodexDiagnosticSwitchLog>,
    ) -> AdminStoreResult<()> {
        let mut lock = self.state.lock().unwrap();
        let mut combined = logs;
        combined.extend(lock.switch_logs.clone());
        if combined.len() > 100 {
            combined.truncate(100);
        }
        lock.switch_logs = combined;
        Ok(())
    }

    async fn clear_codex_diagnostic_switch_logs(&self) -> AdminStoreResult<()> {
        let mut lock = self.state.lock().unwrap();
        lock.switch_logs.clear();
        Ok(())
    }
}

#[test]
fn test_codex_diagnostic_next_run_calculation() {
    let base_time = Utc.with_ymd_and_hms(2026, 10, 27, 10, 15, 0).unwrap();

    // 默认空表达式 -> 每小时整点 "0 * * * *"
    let next_hourly = compute_codex_diagnostic_next_run("", base_time, chrono_tz::UTC).unwrap();
    assert_eq!(next_hourly, Utc.with_ymd_and_hms(2026, 10, 27, 11, 0, 0).unwrap());

    // 每天固定点 "30 3 * * *" (UTC) -> 下次是次日凌晨 03:30
    let next_daily = compute_codex_diagnostic_next_run("30 3 * * *", base_time, chrono_tz::UTC).unwrap();
    assert_eq!(next_daily, Utc.with_ymd_and_hms(2026, 10, 28, 3, 30, 0).unwrap());

    // 按亚洲/上海时区 (UTC+8): base_time 是北京时间 18:15。
    // "30 3 * * *" 指北京时间 03:30 (即 UTC 前一天 19:30)。下次应为 2026-10-28 03:30 CST -> 2026-10-27 19:30 UTC
    let next_shanghai = compute_codex_diagnostic_next_run("30 3 * * *", base_time, chrono_tz::Asia::Shanghai).unwrap();
    assert_eq!(next_shanghai, Utc.with_ymd_and_hms(2026, 10, 27, 19, 30, 0).unwrap());

    // 非法表达式
    assert!(compute_codex_diagnostic_next_run("invalid-cron-expr", base_time, chrono_tz::UTC).is_err());
}

#[tokio::test]
async fn test_codex_diagnostic_store_state_and_history_limits() {
    let store = Arc::new(MemoryCodexDiagnosticStore::default());

    // 1. 获取默认初始状态
    let state = store.get_codex_diagnostic_schedule_state().await.unwrap();
    assert!(!state.config.enabled);
    assert_eq!(state.config.concurrency, 3);
    assert!(state.history.is_empty());
    assert!(state.switch_logs.is_empty());

    // 2. 更新配置：并发度超界限自动被 clamp 到 10
    let new_cfg = CodexDiagnosticScheduleConfig {
        enabled: true,
        cron_expression: "0 * * * *".to_owned(),
        interval_minutes: 60,
        target_account_ids: vec!["acc_1".to_owned(), "acc_2".to_owned()],
        target_models: vec!["gpt-6.1-sol".to_owned()],
        concurrency: 50,
        next_run_at: None,
        auto_switch_group: true,
        normal_group_id: Some("grp_normal".to_owned()),
        degraded_group_id: Some("grp_degraded".to_owned()),
    };
    let updated = store.update_codex_diagnostic_schedule_config(new_cfg).await.unwrap();
    assert!(updated.config.enabled);
    assert_eq!(updated.config.concurrency, 10);
    assert!(updated.config.next_run_at.is_some());

    // 3. 上报记录：测试单账号历史限制最多 50 条
    for i in 0..60 {
        let record = CodexDiagnosticAccountRecord {
            account_id: "acc_1".to_owned(),
            verdict: if i % 2 == 0 { "normal".to_owned() } else { "degraded".to_owned() },
            checked_at: Utc::now().to_rfc3339(),
            items: vec![CodexDiagnosticRecordItem {
                model: "gpt-6.1-sol".to_owned(),
                status: "normal".to_owned(),
                predicted_model: Some("gpt-6-astra".to_owned()),
                probability: Some(0.99),
                reason: None,
                error_message: None,
                http_status: Some(200),
                prompt: Some("1 + 1 = ?".to_owned()),
                response: Some("2".to_owned()),
            }],
        };
        let _ = store.report_codex_diagnostic_schedule(None, vec![record]).await.unwrap();
    }

    let state = store.get_codex_diagnostic_schedule_state().await.unwrap();
    assert_eq!(state.history.get("acc_1").unwrap().len(), 50);

    // 4. 记录流转日志：限制最多 100 条
    let mut logs = Vec::new();
    for i in 0..110 {
        logs.push(CodexDiagnosticSwitchLog {
            id: format!("log-{i}"),
            account_id: "acc_1".to_owned(),
            account_name: "Test Account".to_owned(),
            from_group_ids: vec!["grp_normal".to_owned()],
            from_group_names: vec!["Normal Group".to_owned()],
            to_group_id: "grp_degraded".to_owned(),
            to_group_name: "Degraded Group".to_owned(),
            verdict: "degraded".to_owned(),
            switched_at: Utc::now().to_rfc3339(),
        });
    }
    store.record_codex_diagnostic_switch_logs(logs).await.unwrap();
    let state = store.get_codex_diagnostic_schedule_state().await.unwrap();
    assert_eq!(state.switch_logs.len(), 100);

    // 5. 清空流转日志
    store.clear_codex_diagnostic_switch_logs().await.unwrap();
    let state = store.get_codex_diagnostic_schedule_state().await.unwrap();
    assert!(state.switch_logs.is_empty());
}

#[tokio::test]
async fn test_codex_diagnostic_service_models_list() {
    let harness = super::AdminHarness::new();
    let services = harness.build().await;
    let models = services.codex_diagnostic().supported_models();

    assert!(models.contains(&"gpt-6.1-sol".to_string()));
    assert!(models.contains(&"gpt-5.6-sol".to_string()));
    assert_eq!(models.len(), SUPPORTED_DIAGNOSTIC_MODELS.len());
}

#[test]
fn test_codex_diagnostic_deserialization_tolerance() {
    // 验证无论传入数字还是字符串，即使同时包含下划线和驼峰字段，也能完美反序列化并不报 duplicate field
    let json_record_number = r#"{
        "accountId": 123,
        "account_id": "123",
        "verdict": "normal",
        "checkedAt": "2026-10-27T10:00:00Z",
        "items": []
    }"#;
    let rec: CodexDiagnosticAccountRecord = serde_json::from_str(json_record_number).unwrap();
    assert_eq!(rec.account_id, "123");
    assert_eq!(rec.verdict, "normal");

    let json_config_mixed = r#"{
        "enabled": true,
        "cronExpression": "*/10 * * * *",
        "targetAccountIds": [1, 2, "3"],
        "normalGroupId": 88,
        "degradedGroupId": "99"
    }"#;
    let cfg: CodexDiagnosticScheduleConfig = serde_json::from_str(json_config_mixed).unwrap();
    assert_eq!(cfg.target_account_ids, vec!["1", "2", "3"]);
    assert_eq!(cfg.normal_group_id, Some("88".to_string()));
    assert_eq!(cfg.degraded_group_id, Some("99".to_string()));
}
