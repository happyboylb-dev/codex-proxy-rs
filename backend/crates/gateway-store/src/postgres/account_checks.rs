use async_trait::async_trait;
use chrono::{DateTime, Utc};
use gateway_admin::{
    model::account_checks::{
        AccountCheckPlan, AccountCheckResult, NewAccountCheckPlan, UpdateAccountCheckPlan,
    },
    ports::store::{AccountCheckStore, AdminStoreResult},
};
use sqlx::{FromRow, PgPool};

use crate::{admin_store_error, postgres_unavailable};

const ENTITY: &str = "account check";

#[derive(Debug, FromRow)]
struct PlanRow {
    id: String,
    account_id: String,
    model_id: String,
    input_text: String,
    interval_minutes: i32,
    enabled: bool,
    max_results: i32,
    last_run_at: Option<DateTime<Utc>>,
    next_run_at: Option<DateTime<Utc>>,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
}
#[derive(Debug, FromRow)]
struct ResultRow {
    id: String,
    plan_id: String,
    status: String,
    response_text: Option<String>,
    error_message: Option<String>,
    latency_ms: Option<i64>,
    started_at: DateTime<Utc>,
    finished_at: DateTime<Utc>,
}

#[derive(Clone)]
pub struct PgAccountCheckStore {
    pool: PgPool,
}
impl PgAccountCheckStore {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

fn plan(row: PlanRow) -> AccountCheckPlan {
    AccountCheckPlan {
        id: row.id,
        account_id: row.account_id,
        model_id: row.model_id,
        input_text: row.input_text,
        interval_minutes: row.interval_minutes.max(1) as u32,
        enabled: row.enabled,
        max_results: row.max_results.max(1) as u32,
        last_run_at: row.last_run_at,
        next_run_at: row.next_run_at,
        created_at: row.created_at,
        updated_at: row.updated_at,
    }
}
fn result(row: ResultRow) -> AccountCheckResult {
    AccountCheckResult {
        id: row.id,
        plan_id: row.plan_id,
        status: row.status,
        response_text: row.response_text,
        error_message: row.error_message,
        latency_ms: row.latency_ms.and_then(|v| u64::try_from(v).ok()),
        started_at: row.started_at,
        finished_at: row.finished_at,
    }
}
fn map<T>(result: Result<T, sqlx::Error>, operation: &'static str) -> AdminStoreResult<T> {
    result.map_err(|source| admin_store_error(ENTITY, postgres_unavailable(operation, source)))
}

#[async_trait]
impl AccountCheckStore for PgAccountCheckStore {
    async fn list_account_check_plans(&self) -> AdminStoreResult<Vec<AccountCheckPlan>> {
        map(sqlx::query_as::<_, PlanRow>("select id,account_id,model_id,input_text,interval_minutes,enabled,max_results,last_run_at,next_run_at,created_at,updated_at from account_check_plans order by created_at desc").fetch_all(&self.pool).await, "list account check plans").map(|rows| rows.into_iter().map(plan).collect())
    }
    async fn load_account_check_plan(
        &self,
        id: &str,
    ) -> AdminStoreResult<Option<AccountCheckPlan>> {
        map(sqlx::query_as::<_, PlanRow>("select id,account_id,model_id,input_text,interval_minutes,enabled,max_results,last_run_at,next_run_at,created_at,updated_at from account_check_plans where id=$1").bind(id).fetch_optional(&self.pool).await, "load account check plan").map(|row| row.map(plan))
    }
    async fn create_account_check_plan(
        &self,
        input: NewAccountCheckPlan,
        next_run_at: Option<DateTime<Utc>>,
    ) -> AdminStoreResult<AccountCheckPlan> {
        let id = uuid::Uuid::new_v4().to_string();
        map(sqlx::query_as::<_, PlanRow>("insert into account_check_plans(id,account_id,model_id,input_text,interval_minutes,enabled,max_results,next_run_at) values($1,$2,$3,$4,$5,$6,$7,$8) returning id,account_id,model_id,input_text,interval_minutes,enabled,max_results,last_run_at,next_run_at,created_at,updated_at").bind(&id).bind(input.account_id).bind(input.model_id).bind(input.input_text).bind(i32::try_from(input.interval_minutes).unwrap_or(10080)).bind(input.enabled).bind(i32::try_from(input.max_results.max(1)).unwrap_or(20)).bind(next_run_at).fetch_one(&self.pool).await, "create account check plan").map(plan)
    }
    async fn update_account_check_plan(
        &self,
        id: &str,
        input: UpdateAccountCheckPlan,
        next_run_at: Option<DateTime<Utc>>,
    ) -> AdminStoreResult<AccountCheckPlan> {
        map(sqlx::query_as::<_, PlanRow>("update account_check_plans set model_id=$2,input_text=$3,interval_minutes=$4,enabled=$5,max_results=$6,next_run_at=$7,updated_at=now() where id=$1 returning id,account_id,model_id,input_text,interval_minutes,enabled,max_results,last_run_at,next_run_at,created_at,updated_at").bind(id).bind(input.model_id).bind(input.input_text).bind(i32::try_from(input.interval_minutes).unwrap_or(10080)).bind(input.enabled).bind(i32::try_from(input.max_results.max(1)).unwrap_or(20)).bind(next_run_at).fetch_optional(&self.pool).await, "update account check plan").and_then(|row| row.map(plan).ok_or_else(|| gateway_admin::ports::store::AdminStoreError::new(gateway_admin::ports::store::AdminStoreErrorKind::NotFound, ENTITY, "plan not found")))
    }
    async fn delete_account_check_plan(&self, id: &str) -> AdminStoreResult<()> {
        let result = map(
            sqlx::query("delete from account_check_plans where id=$1")
                .bind(id)
                .execute(&self.pool)
                .await,
            "delete account check plan",
        )?;
        if result.rows_affected() == 0 {
            return Err(gateway_admin::ports::store::AdminStoreError::new(
                gateway_admin::ports::store::AdminStoreErrorKind::NotFound,
                ENTITY,
                "plan not found",
            ));
        }
        Ok(())
    }
    async fn list_due_account_check_plans(
        &self,
        now: DateTime<Utc>,
        limit: u32,
    ) -> AdminStoreResult<Vec<AccountCheckPlan>> {
        map(sqlx::query_as::<_, PlanRow>("select id,account_id,model_id,input_text,interval_minutes,enabled,max_results,last_run_at,next_run_at,created_at,updated_at from account_check_plans where enabled and next_run_at is not null and next_run_at <= $1 order by next_run_at limit $2").bind(now).bind(i64::from(limit)).fetch_all(&self.pool).await, "list due account check plans").map(|rows| rows.into_iter().map(plan).collect())
    }
    async fn complete_account_check(
        &self,
        plan_id: &str,
        next_run_at: DateTime<Utc>,
        item: AccountCheckResult,
    ) -> AdminStoreResult<()> {
        let mut tx = self.pool.begin().await.map_err(|source| {
            admin_store_error(
                ENTITY,
                postgres_unavailable("begin account check result", source),
            )
        })?;
        sqlx::query("insert into account_check_results(id,plan_id,status,response_text,error_message,latency_ms,started_at,finished_at) values($1,$2,$3,$4,$5,$6,$7,$8)").bind(item.id).bind(&item.plan_id).bind(item.status).bind(item.response_text).bind(item.error_message).bind(item.latency_ms.and_then(|v| i64::try_from(v).ok())).bind(item.started_at).bind(item.finished_at).execute(&mut *tx).await.map_err(|source| admin_store_error(ENTITY, postgres_unavailable("insert account check result", source)))?;
        sqlx::query("update account_check_plans set last_run_at=$2,next_run_at=$3,updated_at=now() where id=$1").bind(plan_id).bind(item.finished_at).bind(next_run_at).execute(&mut *tx).await.map_err(|source| admin_store_error(ENTITY, postgres_unavailable("advance account check plan", source)))?;
        sqlx::query("delete from account_check_results where plan_id=$1 and id not in (select id from account_check_results where plan_id=$1 order by finished_at desc limit (select max_results from account_check_plans where id=$1))").bind(plan_id).execute(&mut *tx).await.map_err(|source| admin_store_error(ENTITY, postgres_unavailable("trim account check results", source)))?;
        tx.commit().await.map_err(|source| {
            admin_store_error(
                ENTITY,
                postgres_unavailable("commit account check result", source),
            )
        })
    }
    async fn list_account_check_results(
        &self,
        plan_id: &str,
        limit: u32,
    ) -> AdminStoreResult<Vec<AccountCheckResult>> {
        map(sqlx::query_as::<_, ResultRow>("select id,plan_id,status,response_text,error_message,latency_ms,started_at,finished_at from account_check_results where plan_id=$1 order by finished_at desc limit $2").bind(plan_id).bind(i64::from(limit.min(100))).fetch_all(&self.pool).await, "list account check results").map(|rows| rows.into_iter().map(result).collect())
    }
}
