//! ModelTrace 模型指纹库定义与解析校验
//!
//! 负责从嵌入的 JSON 资源或外部数据反序列化指纹模型库并校验特征维度与权重有效性

use std::{
    collections::BTreeMap,
    sync::OnceLock,
};

use serde::Deserialize;

pub const MODELTRACE_FALLBACK_COMMIT: &str = "55a2e4a55170423b484d701e9a82ab62b268c811";
pub const MODELTRACE_DIMENSION: usize = 355;
pub const MODELTRACE_ORDERED_DIMENSION: usize = 74;

pub static EMBEDDED_MODEL_TRACE_BANK: &str =
    include_str!("modeltrace_unified_bank.json");

#[derive(Debug, Clone, Deserialize)]
pub struct ModelTraceModel {
    pub id: String,
    pub family: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ModelTraceArtifact {
    #[serde(default)]
    pub weight: f64,
    pub feature_mean: Vec<f64>,
    pub feature_scale: Vec<f64>,
    pub nuisance_basis: Vec<Vec<f64>>,
    pub centroids: Vec<Vec<f64>>,
    #[serde(default)]
    pub environment_centroids: Vec<Vec<Vec<f64>>>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ModelTraceRobust {
    pub model_order: Vec<String>,
    pub hellinger: ModelTraceArtifact,
    pub ordered_blocks: ModelTraceArtifact,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ModelTraceCalibrationItem {
    pub beta: f64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ModelTraceBank {
    pub schema: String,
    pub models: Vec<ModelTraceModel>,
    pub robust: ModelTraceRobust,
    pub calibration: BTreeMap<String, ModelTraceCalibrationItem>,
}

#[derive(Debug, thiserror::Error)]
pub enum ModelTraceBankError {
    #[error("json 反序列化失败: {0}")]
    Json(#[from] serde_json::Error),
    #[error("无效的指纹库结构: {0}")]
    InvalidSchema(&'static str),
}

impl ModelTraceBank {
    pub fn parse(raw: &[u8]) -> Result<Self, ModelTraceBankError> {
        let bank: Self = serde_json::from_slice(raw)?;
        if bank.schema != "robust-number-fingerprint-bank"
            || bank.models.is_empty()
            || bank.models.len() != bank.robust.model_order.len()
        {
            return Err(ModelTraceBankError::InvalidSchema(
                "schema 或模型数量不匹配",
            ));
        }

        for (index, model) in bank.models.iter().enumerate() {
            if model.id.is_empty() || model.id != bank.robust.model_order[index] {
                return Err(ModelTraceBankError::InvalidSchema(
                    "模型 ID 顺序与 model_order 不一致",
                ));
            }
        }

        validate_artifact(&bank.robust.hellinger, MODELTRACE_DIMENSION, bank.models.len())?;
        validate_artifact(
            &bank.robust.ordered_blocks,
            MODELTRACE_ORDERED_DIMENSION,
            bank.models.len(),
        )?;

        for environment in &bank.robust.ordered_blocks.environment_centroids {
            if environment.len() != bank.models.len() {
                return Err(ModelTraceBankError::InvalidSchema(
                    "环境分类模型数量不匹配",
                ));
            }
            for centroid in environment {
                if centroid.len() != MODELTRACE_ORDERED_DIMENSION {
                    return Err(ModelTraceBankError::InvalidSchema(
                        "环境中心点维度不匹配",
                    ));
                }
            }
        }

        if bank.robust.ordered_blocks.environment_centroids.is_empty() {
            return Err(ModelTraceBankError::InvalidSchema("缺失环境分类中心点"));
        }

        let beta = bank
            .calibration
            .get("1")
            .map(|c| c.beta)
            .unwrap_or(0.0);
        if beta <= 0.0 {
            return Err(ModelTraceBankError::InvalidSchema("校准参数 beta 必须大于 0"));
        }

        Ok(bank)
    }

    pub fn gpt_models(&self) -> Vec<String> {
        self.models
            .iter()
            .filter(|m| m.family == "gpt")
            .map(|m| m.id.clone())
            .collect()
    }
}

fn validate_artifact(
    artifact: &ModelTraceArtifact,
    expected_dim: usize,
    models_count: usize,
) -> Result<(), ModelTraceBankError> {
    if artifact.feature_mean.len() != expected_dim
        || artifact.feature_scale.len() != expected_dim
        || artifact.centroids.len() != models_count
    {
        return Err(ModelTraceBankError::InvalidSchema("特征维度与模型数量不符"));
    }
    for &scale in &artifact.feature_scale {
        if scale <= 0.0 || !scale.is_finite() {
            return Err(ModelTraceBankError::InvalidSchema("缩放尺度非法"));
        }
    }
    for centroid in &artifact.centroids {
        if centroid.len() != expected_dim {
            return Err(ModelTraceBankError::InvalidSchema("中心点维度不符"));
        }
    }
    for basis in &artifact.nuisance_basis {
        if basis.len() != expected_dim {
            return Err(ModelTraceBankError::InvalidSchema("基底维度不符"));
        }
    }
    Ok(())
}

static DEFAULT_BANK: OnceLock<ModelTraceBank> = OnceLock::new();

pub fn default_model_trace_bank() -> &'static ModelTraceBank {
    DEFAULT_BANK.get_or_init(|| {
        ModelTraceBank::parse(EMBEDDED_MODEL_TRACE_BANK.as_bytes())
            .expect("内置 ModelTrace 指纹库解析失败")
    })
}
