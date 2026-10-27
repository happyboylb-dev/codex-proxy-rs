use chrono::{DateTime, Utc};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccountCheckPlan {
    pub id: String,
    pub account_id: String,
    pub model_id: String,
    pub input_text: String,
    pub interval_minutes: u32,
    pub enabled: bool,
    pub max_results: u32,
    pub last_run_at: Option<DateTime<Utc>>,
    pub next_run_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccountCheckResult {
    pub id: String,
    pub plan_id: String,
    pub status: String,
    pub response_text: Option<String>,
    pub error_message: Option<String>,
    pub latency_ms: Option<u64>,
    pub started_at: DateTime<Utc>,
    pub finished_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewAccountCheckPlan {
    pub account_id: String,
    pub model_id: String,
    pub input_text: String,
    pub interval_minutes: u32,
    pub enabled: bool,
    pub max_results: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateAccountCheckPlan {
    pub model_id: String,
    pub input_text: String,
    pub interval_minutes: u32,
    pub enabled: bool,
    pub max_results: u32,
}
