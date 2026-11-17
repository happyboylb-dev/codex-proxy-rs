//! Codex 降智诊断评估器
//!
//! 将模型探测输出与预期请求模型进行特征比对，输出正常、疑似降智、不确定或失败判定

use serde::{Deserialize, Serialize};

use super::{
    bank::ModelTraceBank,
    challenge::ModelTraceChallenge,
    predictor::predict_model_trace,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CodexDiagnosticStatus {
    Normal,
    Degraded,
    Uncertain,
    Failed,
}

impl CodexDiagnosticStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Normal => "normal",
            Self::Degraded => "degraded",
            Self::Uncertain => "uncertain",
            Self::Failed => "failed",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CodexDiagnosticVerdict {
    pub status: CodexDiagnosticStatus,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error_message: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub predicted_model: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub probability: Option<f64>,
    pub parsed_count: usize,
}

pub fn is_codex_diagnostic_normal(requested_model: &str, predicted_model: &str) -> bool {
    if requested_model == predicted_model {
        return true;
    }
    if requested_model == "gpt-6.1-sol" && predicted_model == "gpt-6-astra" {
        return true;
    }
    false
}

pub fn model_trace_reference_class(requested_model: &str) -> Option<&'static str> {
    match requested_model {
        "gpt-6.1-sol" => Some("gpt-6-sol"),
        _ => None,
    }
}

pub fn model_trace_extra_diagnostic_models() -> &'static [&'static str] {
    &["gpt-6.1-sol"]
}

pub fn model_trace_diagnostic_models(bank: &ModelTraceBank) -> Vec<String> {
    let mut models = bank.gpt_models();
    for &extra in model_trace_extra_diagnostic_models() {
        if !models.iter().any(|m| m == extra) {
            models.push(extra.to_owned());
        }
    }
    models
}

pub fn evaluate_codex_diagnostic(
    requested_model: &str,
    output: &str,
    challenge: &ModelTraceChallenge,
    bank: &ModelTraceBank,
) -> CodexDiagnosticVerdict {
    let prediction = match predict_model_trace(output, challenge.expected_count, bank) {
        Ok(res) => res,
        Err(super::predictor::ModelTracePredictError::InsufficientNumbers { parsed_count }) => {
            return CodexDiagnosticVerdict {
                status: CodexDiagnosticStatus::Failed,
                reason: Some("insufficient_numbers".to_owned()),
                error_message: Some(format!(
                    "未解析出足够的特征数字序列 (已解析 {}/{} 个)，可能回答被截断或模型拒绝回答",
                    parsed_count, challenge.expected_count
                )),
                predicted_model: None,
                probability: None,
                parsed_count,
            };
        }
    };

    let predicted = &prediction.model;
    let prob = prediction.probability;
    let parsed_count = prediction.parsed_count;

    if is_codex_diagnostic_normal(requested_model, predicted) {
        return CodexDiagnosticVerdict {
            status: CodexDiagnosticStatus::Normal,
            reason: None,
            error_message: None,
            predicted_model: Some(predicted.clone()),
            probability: Some(prob),
            parsed_count,
        };
    }

    if let Some(reference) = model_trace_reference_class(requested_model)
        && predicted == reference
    {
        return CodexDiagnosticVerdict {
            status: CodexDiagnosticStatus::Uncertain,
            reason: Some("reference_class_unavailable".to_owned()),
            error_message: Some("预测结果命中参考类基准，暂无法明确区分".to_owned()),
            predicted_model: Some(predicted.clone()),
            probability: Some(prob),
            parsed_count,
        };
    }

    CodexDiagnosticVerdict {
        status: CodexDiagnosticStatus::Degraded,
        reason: Some("fingerprint_mismatch".to_owned()),
        error_message: Some(format!(
            "模型指纹不匹配: 期望 {}，实际判定为 {} (置信度 {:.2}%)",
            requested_model,
            predicted,
            prob * 100.0
        )),
        predicted_model: Some(predicted.clone()),
        probability: Some(prob),
        parsed_count,
    }
}
