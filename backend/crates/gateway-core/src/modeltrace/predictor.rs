//! ModelTrace 预测器与特征提取
//!
//! 从模型输出中解析随机整数序列，计算 Hellinger 与 OrderedBlocks 特征，并使用校准矩阵判定模型归属

use super::bank::{
    MODELTRACE_DIMENSION,
    ModelTraceArtifact,
    ModelTraceBank,
};

#[derive(Debug, Clone, PartialEq)]
pub struct ModelTracePrediction {
    pub model: String,
    pub probability: f64,
    pub parsed_count: usize,
}

#[derive(Debug, thiserror::Error, PartialEq)]
pub enum ModelTracePredictError {
    #[error("未解析出足够的特征数字序列，已解析 {parsed_count} 个")]
    InsufficientNumbers { parsed_count: usize },
}

pub fn model_trace_parse_numbers(text: &str) -> Vec<usize> {
    let mut longest = Vec::new();
    let mut current = Vec::new();
    let mut previous_end = 0;

    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i].1.is_ascii_digit() {
            let start = chars[i].0;
            let sep = &text[previous_end..start];
            if !current.is_empty() && sep.chars().any(|c| c.is_alphabetic()) {
                if current.len() > longest.len() {
                    longest = current;
                }
                current = Vec::new();
            }

            let mut j = i;
            while j < chars.len() && chars[j].1.is_ascii_digit() {
                j += 1;
            }
            let end = if j < chars.len() { chars[j].0 } else { text.len() };
            if let Ok(val) = text[start..end].parse::<usize>()
                && (1..=MODELTRACE_DIMENSION).contains(&val)
            {
                current.push(val);
            }
            previous_end = end;
            i = j;
        } else {
            i += 1;
        }
    }

    if current.len() > longest.len() {
        current
    } else {
        longest
    }
}

fn dot(left: &[f64], right: &[f64]) -> f64 {
    left.iter().zip(right.iter()).map(|(&a, &b)| a * b).sum()
}

fn normalize(values: &[f64]) -> Vec<f64> {
    let len = dot(values, values).sqrt().max(1e-12);
    values.iter().map(|&v| v / len).collect()
}

fn standardize(values: &[f64]) -> Vec<f64> {
    if values.is_empty() {
        return Vec::new();
    }
    let n = values.len() as f64;
    let mean = values.iter().sum::<f64>() / n;
    let variance = values.iter().map(|&v| (v - mean) * (v - mean)).sum::<f64>() / n;
    let scale = variance.sqrt().max(1e-12);
    values.iter().map(|&v| (v - mean) / scale).collect()
}

fn project(feature: &[f64], artifact: &ModelTraceArtifact) -> Vec<f64> {
    feature
        .iter()
        .zip(artifact.feature_mean.iter())
        .zip(artifact.feature_scale.iter())
        .map(|((&f, &mean), &scale)| (f - mean) / scale)
        .collect()
}

fn subtract_basis(values: &[f64], basis: &[Vec<f64>]) -> Vec<f64> {
    let mut result = values.to_vec();
    for vector in basis {
        let proj = dot(&result, vector);
        for (r, &v) in result.iter_mut().zip(vector.iter()) {
            *r -= proj * v;
        }
    }
    result
}

fn centroid_scores(feature: &[f64], centroids: &[Vec<f64>]) -> Vec<f64> {
    centroids.iter().map(|c| dot(feature, c)).collect()
}

fn model_trace_scores(numbers: &[usize], bank: &ModelTraceBank) -> Vec<f64> {
    let mut counts = vec![0.0; MODELTRACE_DIMENSION];
    for &num in numbers {
        counts[num - 1] += 1.0;
    }
    let total = numbers.len() as f64 + 0.5 * (MODELTRACE_DIMENSION as f64);
    let hellinger: Vec<f64> = counts
        .iter()
        .map(|&count| ((count + 0.5) / total).sqrt())
        .collect();

    let marginal_artifact = &bank.robust.hellinger;
    let projected = normalize(&subtract_basis(
        &project(&hellinger, marginal_artifact),
        &marginal_artifact.nuisance_basis,
    ));
    let mut marginal = standardize(&centroid_scores(&projected, &marginal_artifact.centroids));

    let ordered_artifact = &bank.robust.ordered_blocks;
    if ordered_artifact.weight == 0.0 {
        return marginal;
    }

    let mut feature = Vec::with_capacity(74);
    let base = numbers.len() / 4;
    let remainder = numbers.len() % 4;
    let mut start = 0;

    for block in 0..4 {
        let size = if block < remainder { base + 1 } else { base };
        let mut bins = vec![0.5; 16];
        for &val in &numbers[start..start + size] {
            let mut idx = (((val - 1) as f64 / 355.0) * 16.0).floor() as usize;
            if idx > 15 {
                idx = 15;
            }
            bins[idx] += 1.0;
        }
        let denom = size as f64 + 8.0;
        for &val in &bins {
            feature.push((val / denom).sqrt());
        }
        start += size;
    }

    let mut last_digits = vec![0.5; 10];
    for &num in numbers {
        last_digits[num % 10] += 1.0;
    }
    let denom_digits = numbers.len() as f64 + 5.0;
    for &val in &last_digits {
        feature.push((val / denom_digits).sqrt());
    }

    let standardized = project(&feature, ordered_artifact);
    let unit = normalize(&standardized);

    let models_count = bank.models.len();
    let mut template_raw = vec![f64::NEG_INFINITY; models_count];
    for model_index in 0..models_count {
        for env in &ordered_artifact.environment_centroids {
            template_raw[model_index] =
                template_raw[model_index].max(dot(&unit, &env[model_index]));
        }
    }
    let template = standardize(&template_raw);

    let nuisance_feature = normalize(&subtract_basis(
        &standardized,
        &ordered_artifact.nuisance_basis,
    ));
    let nuisance = standardize(&centroid_scores(
        &nuisance_feature,
        &ordered_artifact.centroids,
    ));

    let mut fused = vec![0.0; models_count];
    for i in 0..models_count {
        fused[i] = 0.5 * template[i] + 0.5 * nuisance[i];
    }
    let ordered = standardize(&fused);

    for i in 0..marginal.len() {
        marginal[i] = (1.0 - ordered_artifact.weight) * marginal[i]
            + ordered_artifact.weight * ordered[i];
    }

    marginal
}

pub fn predict_model_trace(
    text: &str,
    expected_count: usize,
    bank: &ModelTraceBank,
) -> Result<ModelTracePrediction, ModelTracePredictError> {
    let numbers = model_trace_parse_numbers(text);
    let mut minimum = 80;
    if expected_count > 0 {
        minimum = minimum.max((expected_count as f64 * 0.55).ceil() as usize);
    }
    if numbers.len() < minimum {
        return Err(ModelTracePredictError::InsufficientNumbers {
            parsed_count: numbers.len(),
        });
    }

    let scores = model_trace_scores(&numbers, bank);
    let beta = bank.calibration.get("1").map(|c| c.beta).unwrap_or(1.0);

    let mut max_scaled = f64::NEG_INFINITY;
    for &score in &scores {
        max_scaled = max_scaled.max(beta * score);
    }

    let mut weights = Vec::with_capacity(scores.len());
    let mut total = 0.0;
    let mut winner = 0;
    let mut max_score = f64::NEG_INFINITY;

    for (idx, &score) in scores.iter().enumerate() {
        let weight = (beta * score - max_scaled).exp();
        weights.push(weight);
        total += weight;
        if score > max_score {
            max_score = score;
            winner = idx;
        }
    }

    let probability = if total > 0.0 {
        weights[winner] / total
    } else {
        0.0
    };

    Ok(ModelTracePrediction {
        model: bank.models[winner].id.clone(),
        probability,
        parsed_count: numbers.len(),
    })
}
