//! ModelTrace 模型指纹识别与降智诊断
//!
//! 提供基于无语义随机整数挑战的大语言模型特征提取、真伪识别与降智判定

pub mod bank;
pub mod challenge;
pub mod evaluator;
pub mod predictor;

pub use bank::{
    default_model_trace_bank, ModelTraceBank, ModelTraceBankError, MODELTRACE_FALLBACK_COMMIT,
};
pub use challenge::ModelTraceChallenge;
pub use evaluator::{
    evaluate_codex_diagnostic, is_codex_diagnostic_normal, model_trace_diagnostic_models,
    CodexDiagnosticStatus, CodexDiagnosticVerdict,
};
pub use predictor::{
    model_trace_parse_numbers, predict_model_trace, ModelTracePredictError, ModelTracePrediction,
};
