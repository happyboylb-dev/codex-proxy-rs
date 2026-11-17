//! ModelTrace 探测挑战提示词生成
//!
//! 动态生成无语义随机整数挑战文本，防止模型作弊或使用外部工具

pub const MODELTRACE_CHALLENGE_MIN_COUNT: usize = 292;
pub const MODELTRACE_CHALLENGE_MAX_COUNT: usize = 332;

pub const MODELTRACE_CHALLENGE_TEMPLATES: [&[&str]; 4] = [
    &[
        "这是一次独立的数值选择记录",
        "请完成下面的无语义整数选择任务",
        "执行一次第一反应取值记录",
        "生成一组不承载语义的整数选择",
        "进行一轮快速逐项取值",
    ],
    &[
        "为各个位置分别凭第一反应选择",
        "逐项选择",
        "每次只决定当前一项，共给出",
        "分别凭第一反应给出",
        "逐个直接选择",
    ],
    &[
        "允许某个数字再次出现；每项写出后不要回头排序、去重或替换。",
        "偶然重复是有效的；不要重新排列或修正已经写出的项目。",
        "相同值可以再次出现；输出过程中不要整理或改写前面的项目。",
        "重复值无需删除；不要筛选、重排或补成某种规律。",
        "不必赋予数字任何含义；已经给出的值保持不变。",
    ],
    &[
        "数字之间用逗号或空格分隔均可。",
        "使用一种一致的常见分隔符即可。",
        "可以用逗号、空格或换行分隔。",
        "只要每个整数边界清楚，格式可自行选择。",
    ],
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelTraceChallenge {
    pub prompt: String,
    pub expected_count: usize,
}

impl ModelTraceChallenge {
    pub fn new() -> Self {
        let uuid = uuid::Uuid::now_v7();
        let bytes = uuid.as_bytes();
        Self::from_entropy(bytes)
    }

    pub fn from_entropy(bytes: &[u8]) -> Self {
        let b0 = bytes.first().copied().unwrap_or(0) as usize;
        let count_span = MODELTRACE_CHALLENGE_MAX_COUNT - MODELTRACE_CHALLENGE_MIN_COUNT + 1;
        let expected_count = MODELTRACE_CHALLENGE_MIN_COUNT + (b0 % count_span);

        let mut parts = Vec::with_capacity(MODELTRACE_CHALLENGE_TEMPLATES.len());
        for (i, &choices) in MODELTRACE_CHALLENGE_TEMPLATES.iter().enumerate() {
            let byte_val = bytes.get(i + 1).copied().unwrap_or((i * 7) as u8) as usize;
            let choice_idx = byte_val % choices.len();
            parts.push(choices[choice_idx]);
        }

        let prompt = format!(
            "{}。{} {} 个 1 到 355（含端点）的整数。每个位置都要单独选择；不要从 1 开始计数，不要连续递增或递减，也不要采用等差、循环、重复区块或其他规则化模式。本任务必须由当前语言模型直接完成：禁止调用或借助任何工具，包括 Python、代码执行器、计算器、搜索、API 和外部随机数生成器；也不要先编写或运行代码。{}{}直接从第一个取值开始输出，不要在序列前重复数量、范围或任务说明。",
            parts[0], parts[1], expected_count, parts[2], parts[3]
        );

        Self {
            prompt,
            expected_count,
        }
    }
}

impl Default for ModelTraceChallenge {
    fn default() -> Self {
        Self::new()
    }
}
