use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use async_trait::async_trait;
use chrono::Utc;
use futures::StreamExt;
use gateway_core::{
    lifecycle::CancellationToken,
    routing::UpstreamModelId,
    task::{ScheduledTask, WorkerCycleContext, WorkerTaskError},
};

use crate::{
    model::{
        AdminError,
        account_checks::{
            AccountCheckPlan, AccountCheckResult, NewAccountCheckPlan, UpdateAccountCheckPlan,
        },
        accounts::AccountConnectionTestEvent,
    },
    ports::store::{AccountCheckStore, AccountStore},
    use_case::accounts::AccountsService,
};

#[async_trait]
pub trait AccountCheckService: Send + Sync {
    async fn list(&self) -> Result<Vec<AccountCheckPlan>, AdminError>;
    async fn create(&self, plan: NewAccountCheckPlan) -> Result<AccountCheckPlan, AdminError>;
    async fn update(
        &self,
        id: &str,
        plan: UpdateAccountCheckPlan,
    ) -> Result<AccountCheckPlan, AdminError>;
    async fn delete(&self, id: &str) -> Result<(), AdminError>;
    async fn results(&self, id: &str) -> Result<Vec<AccountCheckResult>, AdminError>;
    async fn run_now(&self, id: &str) -> Result<AccountCheckResult, AdminError>;
}

pub struct DefaultAccountCheckService {
    store: Arc<dyn AccountCheckStore>,
    accounts: Arc<dyn AccountsService>,
    account_store: Arc<dyn AccountStore>,
}

impl DefaultAccountCheckService {
    pub fn new(
        store: Arc<dyn AccountCheckStore>,
        accounts: Arc<dyn AccountsService>,
        account_store: Arc<dyn AccountStore>,
    ) -> Self {
        Self {
            store,
            accounts,
            account_store,
        }
    }

    async fn execute(&self, plan: AccountCheckPlan) -> Result<AccountCheckResult, AdminError> {
        if !self
            .account_store
            .account_exists(&plan.account_id)
            .await
            .map_err(|e| AdminError::internal(e.to_string()))?
        {
            return Err(AdminError::not_found("账号不存在"));
        }
        let started_at = Utc::now();
        let instant = Instant::now();
        let model = UpstreamModelId::new(plan.model_id.clone())
            .map_err(|_| AdminError::invalid("模型 ID 不合法"))?;
        let account_id = gateway_core::account::ProviderAccountId::new(plan.account_id.clone())
            .map_err(|_| AdminError::invalid("账号 ID 不合法"))?;
        let mut stream = self
            .accounts
            .test_connection_with_input(account_id, model, plan.input_text.clone())
            .await?;
        let mut response = String::new();
        let mut status = "failed".to_owned();
        let mut error_message = None;
        while let Some(event) = stream.next().await {
            match event {
                AccountConnectionTestEvent::Content { text } => {
                    if response.len() < 64 * 1024 {
                        for character in text.chars() {
                            if response.len() + character.len_utf8() > 64 * 1024 {
                                break;
                            }
                            response.push(character);
                        }
                    }
                }
                AccountConnectionTestEvent::Completed => status = "success".to_owned(),
                AccountConnectionTestEvent::Failed { message, .. } => error_message = Some(message),
                _ => {}
            }
        }
        let finished_at = Utc::now();
        let result = AccountCheckResult {
            id: uuid::Uuid::new_v4().to_string(),
            plan_id: plan.id.clone(),
            status,
            response_text: (!response.is_empty()).then_some(response),
            error_message,
            latency_ms: Some(instant.elapsed().as_millis().min(u128::from(u64::MAX)) as u64),
            started_at,
            finished_at,
        };
        self.store
            .complete_account_check(
                &plan.id,
                finished_at + Duration::from_secs(u64::from(plan.interval_minutes) * 60),
                result.clone(),
            )
            .await
            .map_err(|e| AdminError::internal(e.to_string()))?;
        Ok(result)
    }

    #[allow(dead_code)]
    pub async fn run_due(&self, cancellation: &CancellationToken) -> Result<(), WorkerTaskError> {
        let now = Utc::now();
        let plans = self
            .store
            .list_due_account_check_plans(now, 20)
            .await
            .map_err(|e| WorkerTaskError::safe("账号检测计划读取失败").with_source(e))?;
        for plan in plans {
            if cancellation.is_cancelled() {
                break;
            }
            if let Err(error) = self.execute(plan).await {
                tracing::warn!(error = %error, "账号定时检测执行失败");
            }
        }
        Ok(())
    }
}

#[async_trait]
impl AccountCheckService for DefaultAccountCheckService {
    async fn list(&self) -> Result<Vec<AccountCheckPlan>, AdminError> {
        self.store
            .list_account_check_plans()
            .await
            .map_err(|e| AdminError::internal(e.to_string()))
    }
    async fn create(&self, plan: NewAccountCheckPlan) -> Result<AccountCheckPlan, AdminError> {
        if !(1..=10080).contains(&plan.interval_minutes)
            || plan.input_text.trim().is_empty()
            || plan.input_text.len() > 4096
        {
            return Err(AdminError::invalid("检测间隔或检测内容不合法"));
        }
        UpstreamModelId::new(plan.model_id.clone())
            .map_err(|_| AdminError::invalid("模型 ID 不合法"))?;
        if !self
            .account_store
            .account_exists(&plan.account_id)
            .await
            .map_err(|e| AdminError::internal(e.to_string()))?
        {
            return Err(AdminError::not_found("账号不存在"));
        }
        let next = plan
            .enabled
            .then(|| Utc::now() + Duration::from_secs(u64::from(plan.interval_minutes) * 60));
        self.store
            .create_account_check_plan(plan, next)
            .await
            .map_err(|e| AdminError::internal(e.to_string()))
    }
    async fn update(
        &self,
        id: &str,
        plan: UpdateAccountCheckPlan,
    ) -> Result<AccountCheckPlan, AdminError> {
        if !(1..=10080).contains(&plan.interval_minutes)
            || plan.input_text.trim().is_empty()
            || plan.input_text.len() > 4096
        {
            return Err(AdminError::invalid("检测间隔或检测内容不合法"));
        }
        UpstreamModelId::new(plan.model_id.clone())
            .map_err(|_| AdminError::invalid("模型 ID 不合法"))?;
        let next = plan
            .enabled
            .then(|| Utc::now() + Duration::from_secs(u64::from(plan.interval_minutes) * 60));
        self.store
            .update_account_check_plan(id, plan, next)
            .await
            .map_err(|e| AdminError::internal(e.to_string()))
    }
    async fn delete(&self, id: &str) -> Result<(), AdminError> {
        self.store
            .delete_account_check_plan(id)
            .await
            .map_err(|e| AdminError::internal(e.to_string()))
    }
    async fn results(&self, id: &str) -> Result<Vec<AccountCheckResult>, AdminError> {
        self.store
            .list_account_check_results(id, 50)
            .await
            .map_err(|e| AdminError::internal(e.to_string()))
    }
    async fn run_now(&self, id: &str) -> Result<AccountCheckResult, AdminError> {
        let plan = self
            .store
            .load_account_check_plan(id)
            .await
            .map_err(|e| AdminError::internal(e.to_string()))?
            .ok_or_else(|| AdminError::not_found("检测计划不存在"))?;
        self.execute(plan).await
    }
}

#[allow(dead_code)]
pub struct AccountCheckTask {
    pub service: Arc<DefaultAccountCheckService>,
}
impl ScheduledTask for AccountCheckTask {
    fn run_cycle(
        &self,
        context: WorkerCycleContext,
    ) -> futures::future::BoxFuture<'_, Result<(), WorkerTaskError>> {
        Box::pin(async move { self.service.run_due(context.cancellation()).await })
    }
}
