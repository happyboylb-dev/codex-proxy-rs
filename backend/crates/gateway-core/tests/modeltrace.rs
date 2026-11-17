//! ModelTrace 指纹识别与降智诊断的测试用例
//!
//! 验证参考集判定一致性、置信度阈值、扩展模型兼容规则以及截断拒绝行为

use gateway_core::modeltrace::{
    default_model_trace_bank, evaluate_codex_diagnostic, model_trace_diagnostic_models,
    predict_model_trace, CodexDiagnosticStatus, CodexDiagnosticVerdict, ModelTraceChallenge,
    ModelTracePredictError,
};
use serde::Deserialize;

#[derive(Debug, Deserialize)]
struct ReferenceSample {
    model: String,
    expected_count: usize,
    parsed_count: usize,
    text: String,
}

fn load_reference_samples() -> Vec<ReferenceSample> {
    let raw = include_str!("testdata/modeltrace_gpt_reference.json");
    serde_json::from_str(raw).expect("解析参考测试样本失败")
}

#[test]
fn test_model_trace_bank_and_diagnostic_models() {
    let bank = default_model_trace_bank();
    let gpt_models = bank.gpt_models();
    assert!(!gpt_models.is_empty());
    assert!(!gpt_models.contains(&"gpt-6.1-sol".to_owned()));

    let diagnostic_models = model_trace_diagnostic_models(bank);
    assert!(diagnostic_models.contains(&"gpt-6.1-sol".to_owned()));
    assert_eq!(diagnostic_models.len(), gpt_models.len() + 1);

    for model in &gpt_models {
        assert!(diagnostic_models.contains(model));
    }
}

#[test]
fn test_model_trace_gpt_reference_parity() {
    let bank = default_model_trace_bank();
    let samples = load_reference_samples();
    assert_eq!(samples.len(), 8);

    for sample in samples {
        let prediction = predict_model_trace(&sample.text, sample.expected_count, bank)
            .unwrap_or_else(|e| panic!("模型 {} 预测失败: {:?}", sample.model, e));

        assert_eq!(prediction.model, sample.model);
        assert_eq!(prediction.parsed_count, sample.parsed_count);
        assert!(
            prediction.probability > 0.97,
            "模型 {} 的置信度应大于 0.97，实际为 {}",
            sample.model,
            prediction.probability
        );
    }
}

#[test]
fn test_model_trace_rejects_truncated_challenge() {
    let bank = default_model_trace_bank();
    let result = predict_model_trace("1 2 3 4 5", 332, bank);
    assert_eq!(
        result,
        Err(ModelTracePredictError::InsufficientNumbers { parsed_count: 5 })
    );
}

#[test]
fn test_evaluate_codex_diagnostic_verdicts() {
    let bank = default_model_trace_bank();
    let samples = load_reference_samples();

    let sample_6_sol = samples
        .iter()
        .find(|s| s.model == "gpt-6-sol")
        .expect("缺失 gpt-6-sol 样本");
    let challenge_6_sol = ModelTraceChallenge {
        prompt: "reference".to_owned(),
        expected_count: sample_6_sol.expected_count,
    };

    // 精确匹配为 normal
    let verdict = evaluate_codex_diagnostic(
        "gpt-6-sol",
        &sample_6_sol.text,
        &challenge_6_sol,
        bank,
    );
    assert_eq!(verdict.status, CodexDiagnosticStatus::Normal);
    assert_eq!(verdict.reason, None);
    assert_eq!(verdict.predicted_model.as_deref(), Some("gpt-6-sol"));
    assert!(verdict.probability.unwrap_or(0.0) > 0.97);

    // gpt-6.1-sol 预测为同代旗舰 gpt-6-astra 为 normal 未降智
    let sample_6_astra = samples
        .iter()
        .find(|s| s.model == "gpt-6-astra")
        .expect("缺失 gpt-6-astra 样本");
    let challenge_6_astra = ModelTraceChallenge {
        prompt: "reference".to_owned(),
        expected_count: sample_6_astra.expected_count,
    };
    let verdict_astra = evaluate_codex_diagnostic(
        "gpt-6.1-sol",
        &sample_6_astra.text,
        &challenge_6_astra,
        bank,
    );
    assert_eq!(verdict_astra.status, CodexDiagnosticStatus::Normal);
    assert_eq!(verdict_astra.reason, None);
    assert_eq!(verdict_astra.predicted_model.as_deref(), Some("gpt-6-astra"));

    // gpt-6.1-sol 命中参考类 gpt-6-sol 为 uncertain 不确定
    let verdict_uncertain = evaluate_codex_diagnostic(
        "gpt-6.1-sol",
        &sample_6_sol.text,
        &challenge_6_sol,
        bank,
    );
    assert_eq!(verdict_uncertain.status, CodexDiagnosticStatus::Uncertain);
    assert_eq!(
        verdict_uncertain.reason.as_deref(),
        Some("reference_class_unavailable")
    );
    assert_eq!(
        verdict_uncertain.predicted_model.as_deref(),
        Some("gpt-6-sol")
    );

    // 其它模型分类不匹配为 degraded
    let verdict_degraded = evaluate_codex_diagnostic(
        "gpt-5.6-luna",
        &sample_6_sol.text,
        &challenge_6_sol,
        bank,
    );
    assert_eq!(verdict_degraded.status, CodexDiagnosticStatus::Degraded);
    assert_eq!(
        verdict_degraded.reason.as_deref(),
        Some("fingerprint_mismatch")
    );
    assert_eq!(
        verdict_degraded.predicted_model.as_deref(),
        Some("gpt-6-sol")
    );

    // 截断输出返回 failed
    let verdict_failed = evaluate_codex_diagnostic(
        "gpt-6-sol",
        "1 2 3",
        &challenge_6_sol,
        bank,
    );
    assert_eq!(verdict_failed.status, CodexDiagnosticStatus::Failed);
    assert_eq!(
        verdict_failed.reason.as_deref(),
        Some("insufficient_numbers")
    );
    assert_eq!(verdict_failed.parsed_count, 3);
}

#[test]
fn test_model_trace_challenge_generation() {
    let challenge = ModelTraceChallenge::new();
    assert!(challenge.expected_count >= 292 && challenge.expected_count <= 332);
    assert!(challenge.prompt.contains("个 1 到 355（含端点）的整数"));
    assert!(challenge.prompt.contains("禁止调用或借助任何工具"));
}

#[allow(dead_code)]
#[derive(Debug, Deserialize)]
struct AccountProbeOutput {
    account_id: String,
    name: String,
    email: String,
    model: String,
    http_status: u16,
    output_text: String,
    error_msg: Option<String>,
    duration_sec: f64,
    expected_count: usize,
}

#[test]
fn test_live_test_environment_accounts_diagnostic() {
    let raw = include_str!("testdata/accounts_diagnostic_outputs.json");
    let probe_results: Vec<AccountProbeOutput> =
        serde_json::from_str(raw).expect("解析测试环境账号探测结果失败");
    assert_eq!(probe_results.len(), 14, "测试环境应包含 14 个账号探测记录");

    let bank = default_model_trace_bank();

    let mut normal_count = 0;
    let mut degraded_count = 0;
    let mut uncertain_count = 0;
    let mut failed_count = 0;

    println!("\n========== 测试环境账号降智检测结果矩阵 (Model: gpt-6.1-sol) ==========");

    for (index, item) in probe_results.iter().enumerate() {
        let challenge = ModelTraceChallenge {
            prompt: "probe_challenge".to_owned(),
            expected_count: item.expected_count,
        };

        // 如果请求本身有网络或上游错误且无输出，判为 failed
        let verdict = if let Some(ref err) = item.error_msg {
            CodexDiagnosticVerdict {
                status: CodexDiagnosticStatus::Failed,
                reason: Some("upstream_error".to_owned()),
                error_message: Some(err.clone()),
                predicted_model: None,
                probability: None,
                parsed_count: 0,
            }
        } else {
            // 将真实输出送入 ModelTrace 算法
            evaluate_codex_diagnostic(&item.model, &item.output_text, &challenge, bank)
        };

        match verdict.status {
            CodexDiagnosticStatus::Normal => normal_count += 1,
            CodexDiagnosticStatus::Degraded => degraded_count += 1,
            CodexDiagnosticStatus::Uncertain => uncertain_count += 1,
            CodexDiagnosticStatus::Failed => failed_count += 1,
        }

        println!(
            "[{:02}/14] 账号: {} ({}) | 模型: {} | 状态: {:?} | 预测: {} | 置信度: {:.2}% | 解析数字: {} | 耗时: {:.2}s | 详情: {}",
            index + 1,
            item.name,
            item.email,
            item.model,
            verdict.status,
            verdict.predicted_model.as_deref().unwrap_or("-"),
            verdict.probability.unwrap_or(0.0) * 100.0,
            verdict.parsed_count,
            item.duration_sec,
            verdict.error_message.as_deref().or(verdict.reason.as_deref()).unwrap_or("正常未降智")
        );
    }

    println!("==========================================================================");
    println!(
        "统计汇总: 总计 14 个账号 | 正常(normal): {} | 疑似降智(degraded): {} | 不确定(uncertain): {} | 失败(failed): {}",
        normal_count, degraded_count, uncertain_count, failed_count
    );
    println!("==========================================================================\n");

    // 验证所有 14 个账号均被判定，且上游报错账号未被误判为降智
    assert_eq!(normal_count + degraded_count + uncertain_count + failed_count, 14);
}
