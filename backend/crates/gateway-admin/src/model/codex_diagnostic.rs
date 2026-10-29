//! Codex 降智检测领域模型与调度配置
//!
//! 提供定时降智检测配置、结果摘要、历史记录、流转日志与 Cron 下次运行时间推算

use std::{
    collections::BTreeMap,
    str::FromStr,
};

use chrono::{DateTime, TimeZone as _, Utc};
use chrono_tz::Tz;
use cron::Schedule;
use serde::{Deserialize, Serialize};

pub fn deserialize_string_or_number<'de, D>(deserializer: D) -> Result<String, D::Error>
where
    D: serde::Deserializer<'de>,
{
    struct StringOrNumberVisitor;

    impl<'de> serde::de::Visitor<'de> for StringOrNumberVisitor {
        type Value = String;

        fn expecting(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
            formatter.write_str("a string or number")
        }

        fn visit_str<E>(self, v: &str) -> Result<Self::Value, E>
        where
            E: serde::de::Error,
        {
            Ok(v.to_owned())
        }

        fn visit_string<E>(self, v: String) -> Result<Self::Value, E>
        where
            E: serde::de::Error,
        {
            Ok(v)
        }

        fn visit_i64<E>(self, v: i64) -> Result<Self::Value, E>
        where
            E: serde::de::Error,
        {
            Ok(v.to_string())
        }

        fn visit_u64<E>(self, v: u64) -> Result<Self::Value, E>
        where
            E: serde::de::Error,
        {
            Ok(v.to_string())
        }

        fn visit_f64<E>(self, v: f64) -> Result<Self::Value, E>
        where
            E: serde::de::Error,
        {
            Ok((v as i64).to_string())
        }
    }

    deserializer.deserialize_any(StringOrNumberVisitor)
}

pub fn deserialize_opt_string_or_number<'de, D>(deserializer: D) -> Result<Option<String>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    struct OptStringOrNumberVisitor;

    impl<'de> serde::de::Visitor<'de> for OptStringOrNumberVisitor {
        type Value = Option<String>;

        fn expecting(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
            formatter.write_str("an optional string or number")
        }

        fn visit_none<E>(self) -> Result<Self::Value, E>
        where
            E: serde::de::Error,
        {
            Ok(None)
        }

        fn visit_some<D2>(self, deserializer: D2) -> Result<Self::Value, D2::Error>
        where
            D2: serde::Deserializer<'de>,
        {
            deserialize_string_or_number(deserializer).map(Some)
        }

        fn visit_unit<E>(self) -> Result<Self::Value, E>
        where
            E: serde::de::Error,
        {
            Ok(None)
        }
    }

    deserializer.deserialize_option(OptStringOrNumberVisitor)
}

pub fn deserialize_vec_string_or_number<'de, D>(deserializer: D) -> Result<Vec<String>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    struct VecVisitor;

    impl<'de> serde::de::Visitor<'de> for VecVisitor {
        type Value = Vec<String>;

        fn expecting(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
            formatter.write_str("a sequence of strings or numbers")
        }

        fn visit_seq<A>(self, mut seq: A) -> Result<Self::Value, A::Error>
        where
            A: serde::de::SeqAccess<'de>,
        {
            let mut list = Vec::new();
            while let Some(elem) = seq.next_element::<serde_json::Value>()? {
                match elem {
                    serde_json::Value::String(s) => list.push(s),
                    serde_json::Value::Number(n) => list.push(n.to_string()),
                    _ => {}
                }
            }
            Ok(list)
        }
    }

    deserializer.deserialize_seq(VecVisitor)
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CodexDiagnosticScheduleConfig {
    pub enabled: bool,
    #[serde(default = "default_cron_expression", alias = "cronExpression")]
    pub cron_expression: String,
    #[serde(default = "default_interval_minutes", alias = "intervalMinutes")]
    pub interval_minutes: u32,
    #[serde(default, alias = "targetAccountIds", deserialize_with = "deserialize_vec_string_or_number")]
    pub target_account_ids: Vec<String>,
    #[serde(default = "default_target_models", alias = "targetModels")]
    pub target_models: Vec<String>,
    #[serde(default = "default_concurrency")]
    pub concurrency: usize,
    #[serde(default, skip_serializing_if = "Option::is_none", alias = "nextRunAt")]
    pub next_run_at: Option<i64>,
    #[serde(default, alias = "autoSwitchGroup")]
    pub auto_switch_group: bool,
    #[serde(default, skip_serializing_if = "Option::is_none", alias = "normalGroupId", deserialize_with = "deserialize_opt_string_or_number")]
    pub normal_group_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none", alias = "degradedGroupId", deserialize_with = "deserialize_opt_string_or_number")]
    pub degraded_group_id: Option<String>,
}

fn default_cron_expression() -> String {
    "0 * * * *".to_owned()
}

fn default_interval_minutes() -> u32 {
    60
}

fn default_target_models() -> Vec<String> {
    vec!["gpt-6.1-sol".to_owned(), "gpt-5.6-sol".to_owned()]
}

fn default_concurrency() -> usize {
    3
}

impl Default for CodexDiagnosticScheduleConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            cron_expression: default_cron_expression(),
            interval_minutes: default_interval_minutes(),
            target_account_ids: Vec::new(),
            target_models: default_target_models(),
            concurrency: default_concurrency(),
            next_run_at: None,
            auto_switch_group: false,
            normal_group_id: None,
            degraded_group_id: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CodexDiagnosticRecordItem {
    pub model: String,
    pub status: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub predicted_model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub probability: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error_message: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub http_status: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub response: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CodexDiagnosticAccountRecord {
    #[serde(rename = "accountId")]
    pub account_id: String,
    pub verdict: String,
    #[serde(rename = "checkedAt")]
    pub checked_at: String,
    pub items: Vec<CodexDiagnosticRecordItem>,
}

impl<'de> Deserialize<'de> for CodexDiagnosticAccountRecord {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let value = serde_json::Value::deserialize(deserializer)?;
        let account_id_val = value
            .get("accountId")
            .or_else(|| value.get("account_id"))
            .ok_or_else(|| serde::de::Error::missing_field("accountId"))?;

        let account_id = match account_id_val {
            serde_json::Value::String(s) => s.clone(),
            serde_json::Value::Number(n) => n.to_string(),
            _ => return Err(serde::de::Error::custom("accountId must be a string or number")),
        };

        let verdict = value
            .get("verdict")
            .and_then(|v| v.as_str())
            .unwrap_or("failed")
            .to_string();

        let checked_at = value
            .get("checkedAt")
            .or_else(|| value.get("checked_at"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();

        let items = match value.get("items") {
            Some(it) => serde_json::from_value(it.clone()).unwrap_or_default(),
            None => Vec::new(),
        };

        Ok(Self {
            account_id,
            verdict,
            checked_at,
            items,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CodexDiagnosticRunSummary {
    pub checked_at: String,
    pub total: usize,
    pub normal: usize,
    pub degraded: usize,
    pub uncertain: usize,
    pub failed: usize,
    pub untested: usize,
    #[serde(default)]
    pub degraded_account_ids: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CodexDiagnosticSwitchLog {
    pub id: String,
    pub account_id: String,
    pub account_name: String,
    #[serde(default)]
    pub from_group_ids: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub from_group_names: Vec<String>,
    pub to_group_id: String,
    #[serde(default)]
    pub to_group_name: String,
    pub verdict: String,
    pub switched_at: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct CodexDiagnosticScheduleState {
    pub config: CodexDiagnosticScheduleConfig,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<CodexDiagnosticRunSummary>,
    #[serde(default)]
    pub history: BTreeMap<String, Vec<CodexDiagnosticAccountRecord>>,
    #[serde(default)]
    pub switch_logs: Vec<CodexDiagnosticSwitchLog>,
}

/// 计算 Cron 表达式在指定时间之后的下一次运行时间点
pub fn compute_codex_diagnostic_next_run(
    cron_expr: &str,
    from: DateTime<Utc>,
    timezone: Tz,
) -> Result<DateTime<Utc>, String> {
    let trimmed = cron_expr.trim();
    let effective = if trimmed.is_empty() {
        "0 * * * *"
    } else {
        trimmed
    };
    // 补齐秒字段支持标准 5 段格式
    let expression = format!("0 {effective}");
    let schedule = Schedule::from_str(&expression).map_err(|e| format!("Cron 解析失败: {e}"))?;

    let local = from.with_timezone(&timezone).naive_local().and_utc();
    schedule
        .after(&local)
        .find_map(|firing| {
            let instant = timezone
                .from_local_datetime(&firing.naive_utc())
                .earliest()?
                .to_utc();
            (instant > from).then_some(instant)
        })
        .ok_or_else(|| "无法根据 Cron 表达式推算下次执行时间".to_owned())
}
