//! Codex 降智检测用例实现与调度任务
//!
//! 支持单账号与批量多模型即时诊断、后台 Cron 定时任务、历史记录与自动分组流转

use std::{collections::HashMap, sync::Arc};

use async_trait::async_trait;
use chrono::Utc;
use futures::StreamExt;
use gateway_core::{
    account::ProviderAccountId,
    lifecycle::CancellationToken,
    modeltrace::{
        bank::default_model_trace_bank, challenge::ModelTraceChallenge,
        evaluator::evaluate_codex_diagnostic,
    },
    routing::{AccountGroupId, UpstreamModelId},
    task::{ScheduledTask, WorkerCycleContext, WorkerTaskError},
};

use crate::{
    model::{
        AdminError, MutationActor, MutationContext, PageSize,
        account_groups::AccountGroupListQuery,
        accounts::{AccountConnectionTestEvent, AccountRuntimeSnapshot, BatchUpdateAccounts},
        codex_diagnostic::{
            CodexDiagnosticAccountRecord, CodexDiagnosticRecordItem, CodexDiagnosticRunSummary,
            CodexDiagnosticScheduleConfig, CodexDiagnosticScheduleState, CodexDiagnosticSwitchLog,
            compute_codex_diagnostic_next_run,
        },
    },
    ports::store::{AccountGroupStore, AccountStore, CodexDiagnosticStore},
    use_case::accounts::AccountsService,
};

/// 受支持的 Codex 降智检测模型列表
pub const SUPPORTED_DIAGNOSTIC_MODELS: &[&str] = &[
    "gpt-6-astra",
    "gpt-6.1-sol",
    "gpt-6-sol",
    "gpt-6-luna",
    "gpt-5.6-sol",
    "gpt-5.6-terra",
    "gpt-5.6-luna",
    "gpt-5.5",
    "gpt-5.4",
];

/// Codex 降智检测应用服务端口
#[async_trait]
pub trait CodexDiagnosticService: Send + Sync {
    /// 获取当前降智检测配置、汇总、历史与流转日志
    async fn get_schedule_state(&self) -> Result<CodexDiagnosticScheduleState, AdminError>;

    /// 更新定时检测配置（开启、暂停、修改 Cron、目标账号与模型等）
    async fn update_schedule_config(
        &self,
        config: CodexDiagnosticScheduleConfig,
    ) -> Result<CodexDiagnosticScheduleState, AdminError>;

    /// 手动上报检测批次与各账号记录，并可选触发分组流转
    async fn report_schedule(
        &self,
        summary: Option<CodexDiagnosticRunSummary>,
        records: Vec<CodexDiagnosticAccountRecord>,
    ) -> Result<CodexDiagnosticScheduleState, AdminError>;

    /// 清空分组流转日志
    async fn clear_switch_logs(&self) -> Result<(), AdminError>;

    /// 获取受支持的降智检测模型列表
    fn supported_models(&self) -> Vec<String>;

    /// 即时执行单账号的降智检测
    async fn run_diagnostic_for_account(
        &self,
        account_id: &str,
        models: Option<Vec<String>>,
    ) -> Result<CodexDiagnosticAccountRecord, AdminError>;

    /// 后台调度循环执行
    async fn run_scheduled_cycle(
        &self,
        cancellation: &CancellationToken,
    ) -> Result<(), WorkerTaskError>;
}

/// 定时单账号探测执行结果
enum ScheduledDiagnosticOutcome {
    Checked(CodexDiagnosticAccountRecord),
    SkippedExhausted,
}

/// 构造配额耗尽时的跳过诊断记录
fn skipped_quota_exhausted_record(
    account_id: &str,
    models: &[String],
) -> CodexDiagnosticAccountRecord {
    let items = models
        .iter()
        .map(|model| CodexDiagnosticRecordItem {
            model: model.clone(),
            status: "skipped".to_owned(),
            predicted_model: None,
            probability: None,
            reason: Some("quota_exhausted".to_owned()),
            error_message: Some("账号配额已耗尽，已跳过检测".to_owned()),
            http_status: None,
            prompt: None,
            response: None,
        })
        .collect();
    CodexDiagnosticAccountRecord {
        account_id: account_id.to_owned(),
        verdict: "skipped".to_owned(),
        checked_at: Utc::now().to_rfc3339(),
        items,
    }
}

/// Codex 降智检测服务默认实现
pub struct DefaultCodexDiagnosticService {
    store: Arc<dyn CodexDiagnosticStore>,
    accounts: Arc<dyn AccountsService>,
    account_store: Arc<dyn AccountStore>,
    account_group_store: Arc<dyn AccountGroupStore>,
}

impl DefaultCodexDiagnosticService {
    #[must_use]
    pub fn new(
        store: Arc<dyn CodexDiagnosticStore>,
        accounts: Arc<dyn AccountsService>,
        account_store: Arc<dyn AccountStore>,
        account_group_store: Arc<dyn AccountGroupStore>,
    ) -> Self {
        Self {
            store,
            accounts,
            account_store,
            account_group_store,
        }
    }

    /// 探测单个账号在指定模型下的输出并评估
    async fn probe_single_model(
        &self,
        account_id_str: &str,
        model_str: &str,
    ) -> CodexDiagnosticRecordItem {
        let challenge = ModelTraceChallenge::new();
        let prompt_text = challenge.prompt.clone();

        let account_id = match ProviderAccountId::new(account_id_str.to_owned()) {
            Ok(id) => id,
            Err(_) => {
                return CodexDiagnosticRecordItem {
                    model: model_str.to_owned(),
                    status: "failed".to_owned(),
                    predicted_model: None,
                    probability: None,
                    reason: Some("invalid_account_id".to_owned()),
                    error_message: Some("账号 ID 不合法".to_owned()),
                    http_status: None,
                    prompt: Some(prompt_text),
                    response: None,
                };
            }
        };

        let upstream_model = match UpstreamModelId::new(model_str.to_owned()) {
            Ok(m) => m,
            Err(_) => {
                return CodexDiagnosticRecordItem {
                    model: model_str.to_owned(),
                    status: "failed".to_owned(),
                    predicted_model: None,
                    probability: None,
                    reason: Some("invalid_model_id".to_owned()),
                    error_message: Some("模型 ID 不合法".to_owned()),
                    http_status: None,
                    prompt: Some(prompt_text),
                    response: None,
                };
            }
        };

        let test_stream = self
            .accounts
            .test_connection_with_input(account_id, upstream_model, prompt_text.clone())
            .await;

        let mut stream = match test_stream {
            Ok(s) => s,
            Err(e) => {
                return CodexDiagnosticRecordItem {
                    model: model_str.to_owned(),
                    status: "failed".to_owned(),
                    predicted_model: None,
                    probability: None,
                    reason: Some("connection_test_error".to_owned()),
                    error_message: Some(e.to_string()),
                    http_status: None,
                    prompt: Some(prompt_text),
                    response: None,
                };
            }
        };

        let mut response = String::new();
        let mut error_message = None;
        let mut http_status = None;

        while let Some(event) = stream.next().await {
            match event {
                AccountConnectionTestEvent::Content { text } => {
                    if response.len() < 128 * 1024 {
                        response.push_str(&text);
                    }
                }
                AccountConnectionTestEvent::Failed {
                    upstream_status,
                    message,
                    ..
                } => {
                    http_status = upstream_status;
                    error_message = Some(message);
                }
                AccountConnectionTestEvent::Completed => break,
                _ => {}
            }
        }

        let response_opt = if response.is_empty() {
            None
        } else {
            Some(response.clone())
        };

        if let Some(err) = error_message {
            return CodexDiagnosticRecordItem {
                model: model_str.to_owned(),
                status: "failed".to_owned(),
                predicted_model: None,
                probability: None,
                reason: Some("upstream_error".to_owned()),
                error_message: Some(err),
                http_status,
                prompt: Some(prompt_text),
                response: response_opt,
            };
        }

        // 调用第一阶段 ModelTrace 决策树算法评判
        let verdict =
            evaluate_codex_diagnostic(model_str, &response, &challenge, default_model_trace_bank());
        CodexDiagnosticRecordItem {
            model: model_str.to_owned(),
            status: verdict.status.as_str().to_owned(),
            predicted_model: verdict.predicted_model,
            probability: verdict.probability,
            reason: verdict.reason,
            error_message: None,
            http_status,
            prompt: Some(prompt_text),
            response: response_opt,
        }
    }

    /// 判断账号当前是否处于配额耗尽状态
    async fn is_account_quota_exhausted(&self, account_id: &str) -> bool {
        matches!(
            self.account_store
                .load_account(account_id, AccountRuntimeSnapshot::default())
                .await,
            Ok(Some(item)) if item.account.quota.is_exhausted()
        )
    }

    /// 执行单账号全量目标模型的诊断
    async fn execute_account_diagnostic(
        &self,
        account_id: &str,
        models: &[String],
    ) -> CodexDiagnosticAccountRecord {
        let mut items = Vec::with_capacity(models.len());
        for model in models {
            let item = self.probe_single_model(account_id, model).await;
            items.push(item);
        }

        let mut has_degraded = false;
        let mut has_uncertain = false;
        let mut all_normal = true;

        for item in &items {
            if item.status == "degraded" {
                has_degraded = true;
            }
            if item.status == "uncertain" {
                has_uncertain = true;
            }
            if item.status != "normal" {
                all_normal = false;
            }
        }

        let account_verdict = if has_degraded {
            "degraded"
        } else if has_uncertain {
            "uncertain"
        } else if all_normal && !items.is_empty() {
            "normal"
        } else {
            "failed"
        };

        CodexDiagnosticAccountRecord {
            account_id: account_id.to_owned(),
            verdict: account_verdict.to_owned(),
            checked_at: Utc::now().to_rfc3339(),
            items,
        }
    }

    /// 根据诊断结论自动流转账号分组
    async fn switch_account_groups(
        &self,
        cfg: &CodexDiagnosticScheduleConfig,
        records: &[CodexDiagnosticAccountRecord],
    ) {
        if !cfg.auto_switch_group
            || (cfg.normal_group_id.is_none() && cfg.degraded_group_id.is_none())
        {
            return;
        }

        // 构建分组 ID 到分组名称的映射
        let mut group_names = HashMap::new();
        let query = AccountGroupListQuery {
            page: 1,
            page_size: PageSize::new(PageSize::MAX).unwrap_or_else(|_| unreachable!()),
            search: None,
            enabled: None,
        };
        if let Ok(groups_page) = self.account_group_store.list_account_groups(query).await {
            for group in groups_page.items {
                group_names.insert(group.id.as_str().to_owned(), group.name);
            }
        }

        let mut new_logs = Vec::new();
        let context = MutationContext {
            actor: MutationActor::System,
            request_id: "codex-diagnostic-auto-switch".to_owned(),
        };

        for record in records {
            let target_group_id = if record.verdict == "normal" {
                cfg.normal_group_id.as_deref()
            } else if record.verdict == "degraded" {
                cfg.degraded_group_id.as_deref()
            } else {
                None
            };

            let Some(target_id) = target_group_id else {
                continue;
            };

            let Ok(target_gid) = AccountGroupId::new(target_id.to_owned()) else {
                continue;
            };

            // 获取账号当前信息
            let Ok(Some(existing_account)) = self
                .account_store
                .load_account(&record.account_id, AccountRuntimeSnapshot::default())
                .await
            else {
                continue;
            };

            let current_group_ids = existing_account.account.groups;
            // 如果已经仅绑定目标分组，不重复变更
            if current_group_ids.len() == 1 && current_group_ids[0].id == target_gid {
                continue;
            }

            let old_id_strings: Vec<String> = current_group_ids
                .iter()
                .map(|g| g.id.as_str().to_owned())
                .collect();
            let old_names: Vec<String> = old_id_strings
                .iter()
                .map(|id| {
                    group_names
                        .get(id)
                        .cloned()
                        .unwrap_or_else(|| format!("#{id}"))
                })
                .collect();
            let to_name = group_names
                .get(target_id)
                .cloned()
                .unwrap_or_else(|| format!("#{target_id}"));

            // 执行批量更新将账号分组流转至目标组
            let update_command = BatchUpdateAccounts {
                quota_settings: None,
                auto_use_quota_credits: None,
                account_ids: vec![record.account_id.clone()],
                enabled: None,
                concurrency_limit: None,
                weight: None,
                model_access: None,
                group_ids: Some(vec![target_gid]),
                outbound_proxy: None,
            };

            match self.accounts.batch_update(&context, update_command).await {
                Ok(_) => {
                    tracing::info!(
                        account_id = %record.account_id,
                        target_group_id = %target_id,
                        verdict = %record.verdict,
                        "账号降智检测完成并自动流转分组成功"
                    );
                    new_logs.push(CodexDiagnosticSwitchLog {
                        id: format!("{}-{}", Utc::now().timestamp_millis(), record.account_id),
                        account_id: record.account_id.clone(),
                        account_name: existing_account.account.name,
                        from_group_ids: old_id_strings,
                        from_group_names: old_names,
                        to_group_id: target_id.to_owned(),
                        to_group_name: to_name,
                        verdict: record.verdict.clone(),
                        switched_at: Utc::now().to_rfc3339(),
                    });
                }
                Err(err) => {
                    tracing::warn!(
                        account_id = %record.account_id,
                        target_group_id = %target_id,
                        error = %err,
                        "账号降智检测流转分组失败"
                    );
                }
            }
        }

        if !new_logs.is_empty() {
            let _ = self
                .store
                .record_codex_diagnostic_switch_logs(new_logs)
                .await;
        }
    }
}

#[async_trait]
impl CodexDiagnosticService for DefaultCodexDiagnosticService {
    async fn get_schedule_state(&self) -> Result<CodexDiagnosticScheduleState, AdminError> {
        self.store
            .get_codex_diagnostic_schedule_state()
            .await
            .map_err(|e| AdminError::internal(e.to_string()))
    }

    async fn update_schedule_config(
        &self,
        config: CodexDiagnosticScheduleConfig,
    ) -> Result<CodexDiagnosticScheduleState, AdminError> {
        self.store
            .update_codex_diagnostic_schedule_config(config)
            .await
            .map_err(|e| AdminError::internal(e.to_string()))
    }

    async fn report_schedule(
        &self,
        summary: Option<CodexDiagnosticRunSummary>,
        records: Vec<CodexDiagnosticAccountRecord>,
    ) -> Result<CodexDiagnosticScheduleState, AdminError> {
        let state = self
            .store
            .report_codex_diagnostic_schedule(summary, records.clone())
            .await
            .map_err(|e| AdminError::internal(e.to_string()))?;

        if !records.is_empty() {
            self.switch_account_groups(&state.config, &records).await;
        }

        Ok(state)
    }

    async fn clear_switch_logs(&self) -> Result<(), AdminError> {
        self.store
            .clear_codex_diagnostic_switch_logs()
            .await
            .map_err(|e| AdminError::internal(e.to_string()))
    }

    fn supported_models(&self) -> Vec<String> {
        SUPPORTED_DIAGNOSTIC_MODELS
            .iter()
            .map(|&s| s.to_owned())
            .collect()
    }

    async fn run_diagnostic_for_account(
        &self,
        account_id: &str,
        models: Option<Vec<String>>,
    ) -> Result<CodexDiagnosticAccountRecord, AdminError> {
        let existing_account = self
            .account_store
            .load_account(account_id, AccountRuntimeSnapshot::default())
            .await
            .map_err(|e| AdminError::internal(e.to_string()))?
            .ok_or_else(|| AdminError::not_found("账号不存在"))?;

        let state = self.get_schedule_state().await?;
        let target_models = match models {
            Some(m) if !m.is_empty() => m,
            _ if !state.config.target_models.is_empty() => state.config.target_models,
            _ => vec!["gpt-6.1-sol".to_owned(), "gpt-5.6-sol".to_owned()],
        };

        if existing_account.account.quota.is_exhausted() {
            tracing::info!(account_id = %account_id, "账号配额已耗尽，跳过降智检测");
            return Ok(skipped_quota_exhausted_record(account_id, &target_models));
        }

        let record = self
            .execute_account_diagnostic(account_id, &target_models)
            .await;
        Ok(record)
    }

    async fn run_scheduled_cycle(
        &self,
        cancellation: &CancellationToken,
    ) -> Result<(), WorkerTaskError> {
        let state = self
            .store
            .get_codex_diagnostic_schedule_state()
            .await
            .map_err(|e| WorkerTaskError::safe("读取降智检测配置失败").with_source(e))?;

        if !state.config.enabled || state.config.target_account_ids.is_empty() {
            return Ok(());
        }

        let mut cfg = state.config;
        let now = Utc::now();
        let now_milli = now.timestamp_millis();

        let next_run = match cfg.next_run_at {
            Some(milli) => milli,
            None => {
                if let Ok(next) = compute_codex_diagnostic_next_run(&cfg.cron_expression, now) {
                    cfg.next_run_at = Some(next.timestamp_millis());
                    let _ = self
                        .store
                        .update_codex_diagnostic_schedule_config(cfg)
                        .await;
                }
                return Ok(());
            }
        };

        // 尚未到达下次触发时间
        if now_milli < next_run {
            return Ok(());
        }

        tracing::info!(
            target_count = cfg.target_account_ids.len(),
            concurrency = cfg.concurrency,
            "开始执行定时 Codex 降智检测计划"
        );

        let concurrency = cfg.concurrency.clamp(1, 10);
        let models = if cfg.target_models.is_empty() {
            vec!["gpt-6.1-sol".to_owned(), "gpt-5.6-sol".to_owned()]
        } else {
            cfg.target_models.clone()
        };

        // 在流内按并发度推进探测，避免 join_all 之前等待信号量造成死锁
        let outcomes: Vec<ScheduledDiagnosticOutcome> =
            futures::stream::iter(cfg.target_account_ids.iter().cloned())
                .map(|acc_id| {
                    let models_clone = models.clone();
                    async move {
                        if cancellation.is_cancelled() {
                            return None;
                        }
                        if self.is_account_quota_exhausted(&acc_id).await {
                            tracing::info!(
                                account_id = %acc_id,
                                "账号配额已耗尽，跳过定时降智检测"
                            );
                            return Some(ScheduledDiagnosticOutcome::SkippedExhausted);
                        }
                        Some(ScheduledDiagnosticOutcome::Checked(
                            self.execute_account_diagnostic(&acc_id, &models_clone)
                                .await,
                        ))
                    }
                })
                .buffer_unordered(concurrency)
                .filter_map(std::future::ready)
                .collect()
                .await;

        if cancellation.is_cancelled() {
            return Ok(());
        }

        let mut records = Vec::new();
        let mut normal_count = 0;
        let mut degraded_count = 0;
        let mut uncertain_count = 0;
        let mut failed_count = 0;
        let mut skipped_count = 0;
        let mut degraded_account_ids = Vec::new();

        for outcome in outcomes {
            match outcome {
                ScheduledDiagnosticOutcome::SkippedExhausted => {
                    skipped_count += 1;
                }
                ScheduledDiagnosticOutcome::Checked(record) => {
                    match record.verdict.as_str() {
                        "normal" => normal_count += 1,
                        "degraded" => {
                            degraded_count += 1;
                            degraded_account_ids.push(record.account_id.clone());
                        }
                        "uncertain" => uncertain_count += 1,
                        _ => failed_count += 1,
                    }
                    records.push(record);
                }
            }
        }

        let summary = CodexDiagnosticRunSummary {
            checked_at: Utc::now().to_rfc3339(),
            total: records.len() + skipped_count,
            normal: normal_count,
            degraded: degraded_count,
            uncertain: uncertain_count,
            failed: failed_count,
            untested: skipped_count,
            degraded_account_ids,
        };

        // 持久化报告与各账号历史记录
        self.store
            .report_codex_diagnostic_schedule(Some(summary), records.clone())
            .await
            .map_err(|e| WorkerTaskError::safe("保存降智检测结果失败").with_source(e))?;

        // 自动流转分组
        self.switch_account_groups(&cfg, &records).await;

        // 读取最新配置后再推进下次运行时间，避免覆盖执行期间的停用或改配操作
        let mut latest_cfg = self
            .store
            .get_codex_diagnostic_schedule_state()
            .await
            .map(|latest| latest.config)
            .unwrap_or(cfg);
        if latest_cfg.enabled {
            if let Ok(next) =
                compute_codex_diagnostic_next_run(&latest_cfg.cron_expression, Utc::now())
            {
                latest_cfg.next_run_at = Some(next.timestamp_millis());
            } else {
                latest_cfg.next_run_at = None;
            }
            self.store
                .update_codex_diagnostic_schedule_config(latest_cfg)
                .await
                .map_err(|e| WorkerTaskError::safe("更新下次降智检测时间失败").with_source(e))?;
        }

        tracing::info!(
            normal = normal_count,
            degraded = degraded_count,
            uncertain = uncertain_count,
            failed = failed_count,
            skipped = skipped_count,
            "定时 Codex 降智检测计划执行完毕"
        );

        Ok(())
    }
}

/// 后台常驻定时任务执行体
pub struct CodexDiagnosticScheduleTask {
    pub service: Arc<dyn CodexDiagnosticService>,
}

impl ScheduledTask for CodexDiagnosticScheduleTask {
    fn run_cycle(
        &self,
        context: WorkerCycleContext,
    ) -> futures::future::BoxFuture<'_, Result<(), WorkerTaskError>> {
        Box::pin(async move {
            self.service
                .run_scheduled_cycle(context.cancellation())
                .await
        })
    }
}
