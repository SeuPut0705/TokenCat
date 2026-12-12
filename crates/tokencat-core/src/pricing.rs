//! List-price cost estimates.
//!
//! Prices are public list prices in USD per million tokens (standard tier, no batch or long-context
//! surcharges). A model that is not in the table, or that runs on a local runtime, has no price: the result
//! is `None`, never a guess. Add a model by appending a [`ModelPrice`] to [`PRICES`]; the longest matching
//! prefix wins, so a specific entry (`gpt-4o-mini`) beats a general one (`gpt-4o`).

use crate::model::{ProviderKind, TokenUsage};

/// Price of one model family, USD per million tokens.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ModelPrice {
    /// Normalized model-id prefix (lowercase, `.` written as `-`).
    pub prefix: &'static str,
    pub input: f64,
    pub output: f64,
    pub cache_read: f64,
    pub cache_write: f64,
}

const fn p(
    prefix: &'static str,
    input: f64,
    output: f64,
    cache_read: f64,
    cache_write: f64,
) -> ModelPrice {
    ModelPrice {
        prefix,
        input,
        output,
        cache_read,
        cache_write,
    }
}

/// The pricing table. Cache-write is the input price where the provider does not charge separately.
pub const PRICES: &[ModelPrice] = &[
    // Anthropic Claude 3.x
    p("claude-3-opus", 15.0, 75.0, 1.5, 18.75),
    p("claude-3-haiku", 0.25, 1.25, 0.03, 0.3),
    p("claude-3-5-haiku", 0.8, 4.0, 0.08, 1.0),
    p("claude-3-5-sonnet", 3.0, 15.0, 0.3, 3.75),
    p("claude-3-7-sonnet", 3.0, 15.0, 0.3, 3.75),
    // Anthropic Claude 4.x
    p("claude-opus-4", 15.0, 75.0, 1.5, 18.75),
    p("claude-opus-4-1", 15.0, 75.0, 1.5, 18.75),
    p("claude-opus-4-5", 5.0, 25.0, 0.5, 6.25),
    p("claude-opus-4-6", 5.0, 25.0, 0.5, 6.25),
    p("claude-opus-4-7", 5.0, 25.0, 0.5, 6.25),
    p("claude-opus-4-8", 5.0, 25.0, 0.5, 6.25),
    p("claude-sonnet-4", 3.0, 15.0, 0.3, 3.75),
    p("claude-haiku-4", 1.0, 5.0, 0.1, 1.25),
    // https://platform.claude.com/docs/en/about-claude/pricing (5 min writes)
    p("claude-opus-5", 5.0, 25.0, 0.5, 6.25),
    p("claude-opus-5-5", 4.0, 20.0, 0.2, 5.0),
    p("claude-sonnet-5-5", 2.0, 10.0, 0.1, 2.5),
    p("claude-fable-5-2", 8.0, 40.0, 0.2, 10.0),
    // OpenAI
    p("gpt-4o", 2.5, 10.0, 1.25, 2.5),
    p("gpt-4o-mini", 0.15, 0.6, 0.075, 0.15),
    p("gpt-4-1", 2.0, 8.0, 0.5, 2.0),
    p("gpt-4-1-mini", 0.4, 1.6, 0.1, 0.4),
    p("gpt-4-1-nano", 0.1, 0.4, 0.025, 0.1),
    p("gpt-5", 1.25, 10.0, 0.125, 1.25),
    p("gpt-5-mini", 0.25, 2.0, 0.025, 0.25),
    p("gpt-5-nano", 0.05, 0.4, 0.005, 0.05),
    // https://developers.openai.com/api/docs/pricing (standard, 30 min writes)
    p("gpt-6-astra", 10.0, 50.0, 1.0, 12.5),
    p("gpt-6-2-astra", 8.0, 40.0, 0.4, 10.0),
    p("gpt-6-3-astra", 8.0, 40.0, 0.4, 10.0),
    p("gpt-6-2-sol", 2.0, 10.0, 0.1, 2.5),
    p("gpt-6-1-terra", 1.0, 5.0, 0.05, 1.25),
    p("gpt-6-luna", 0.1, 0.5, 0.01, 0.125),
    p("o1", 15.0, 60.0, 7.5, 15.0),
    p("o1-mini", 1.1, 4.4, 0.55, 1.1),
    p("o3", 2.0, 8.0, 0.5, 2.0),
    p("o3-mini", 1.1, 4.4, 0.55, 1.1),
    p("o4-mini", 1.1, 4.4, 0.275, 1.1),
    // Google Gemini
    p("gemini-2-0-flash", 0.1, 0.4, 0.025, 0.1),
    p("gemini-2-0-flash-lite", 0.075, 0.3, 0.075, 0.075),
    p("gemini-2-5-pro", 1.25, 10.0, 0.31, 1.25),
    p("gemini-2-5-flash", 0.3, 2.5, 0.075, 0.3),
    p("gemini-2-5-flash-lite", 0.1, 0.4, 0.025, 0.1),
    p("gemini-3-pro", 2.0, 12.0, 0.2, 2.0),
    // https://ai.google.dev/gemini-api/docs/pricing (implicit caching)
    p("gemini-4-carbon", 4.0, 20.0, 0.2, 4.0),
    p("gemini-4-neon", 3.0, 15.0, 0.15, 3.0),
    p("gemini-4-hydrogen", 1.5, 7.5, 0.075, 1.5),
    // DeepSeek
    p("deepseek-chat", 0.27, 1.1, 0.07, 0.27),
    p("deepseek-reasoner", 0.55, 2.19, 0.14, 0.55),
    // Qwen (Alibaba Cloud international)
    p("qwen-max", 1.6, 6.4, 1.6, 1.6),
    p("qwen-plus", 0.4, 1.2, 0.4, 0.4),
    p("qwen-turbo", 0.05, 0.2, 0.05, 0.05),
    p("qwen3-coder-plus", 1.0, 5.0, 1.0, 1.0),
];

/// Lowercases, drops any `vendor/` prefix and writes `.` as `-` so `anthropic/claude-3.5-sonnet` and
/// `claude-3-5-sonnet-20241022` share a prefix.
pub fn normalize_model(model: &str) -> String {
    let base = model.trim().rsplit('/').next().unwrap_or("");
    base.to_ascii_lowercase().replace('.', "-")
}

/// The table entry for a model id, if any.
pub fn lookup(model: &str) -> Option<&'static ModelPrice> {
    let normalized = normalize_model(model);
    if normalized.is_empty() {
        return None;
    }
    PRICES
        .iter()
        .filter(|price| matches_prefix(&normalized, price.prefix))
        .max_by_key(|price| price.prefix.len())
}

/// The prefix must end at the string end or a `-`/`:`/`@` boundary, so `o1` does not match `o10`.
fn matches_prefix(model: &str, prefix: &str) -> bool {
    model
        .strip_prefix(prefix)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with(['-', ':', '@']))
}

/// List-price cost of `usage` for `model`. `None` for unknown models.
pub fn cost_for_model(model: &str, usage: &TokenUsage) -> Option<f64> {
    let price = lookup(model)?;
    let per_token = |count: u64, per_million: f64| count as f64 * per_million / 1_000_000.0;
    Some(
        per_token(usage.input_tokens, price.input)
            + per_token(usage.output_tokens, price.output)
            + per_token(usage.cache_read_tokens, price.cache_read)
            + per_token(usage.cache_write_tokens, price.cache_write),
    )
}

/// Cost of `usage`: the source-reported cost when present, otherwise the list price, otherwise `None`.
/// Local runtimes (Ollama, LM Studio) never get a list price.
pub fn effective_cost(
    provider: &ProviderKind,
    model: Option<&str>,
    usage: &TokenUsage,
) -> Option<f64> {
    if usage.cost_usd.is_some() {
        return usage.cost_usd;
    }
    if provider.is_local_runtime() {
        return None;
    }
    cost_for_model(model?, usage)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn usage(input: u64, output: u64) -> TokenUsage {
        TokenUsage {
            input_tokens: input,
            output_tokens: output,
            ..Default::default()
        }
    }

    #[test]
    fn longest_prefix_wins() {
        assert_eq!(
            lookup("gpt-4o-mini-2024-07-18").unwrap().prefix,
            "gpt-4o-mini"
        );
        assert_eq!(lookup("gpt-4o").unwrap().prefix, "gpt-4o");
        assert_eq!(
            lookup("claude-opus-4-5-20251101").unwrap().prefix,
            "claude-opus-4-5"
        );
        assert_eq!(
            lookup("claude-opus-4-20250514").unwrap().prefix,
            "claude-opus-4"
        );
        assert_eq!(
            lookup("anthropic/claude-3.5-sonnet").unwrap().prefix,
            "claude-3-5-sonnet"
        );
        assert_eq!(
            lookup("gemini-2.5-flash-lite").unwrap().prefix,
            "gemini-2-5-flash-lite"
        );
        assert_eq!(lookup("gpt-4.1-mini").unwrap().prefix, "gpt-4-1-mini");
    }

    #[test]
    fn prefix_respects_boundaries() {
        assert!(lookup("o10").is_none());
        assert_eq!(lookup("o3").unwrap().prefix, "o3");
        assert!(lookup("gpt-50").is_none());
    }

    #[test]
    fn unknown_and_local_models_have_no_cost() {
        assert_eq!(cost_for_model("llama3.1:8b", &usage(1000, 1000)), None);
        assert_eq!(
            effective_cost(&ProviderKind::Ollama, Some("qwen-max"), &usage(1000, 1000)),
            None
        );
        assert_eq!(
            effective_cost(&ProviderKind::Codex, None, &usage(1000, 1000)),
            None
        );
    }

    #[test]
    fn cost_uses_per_million_rates_and_reported_cost_wins() {
        let cost = cost_for_model("claude-sonnet-4-5", &usage(1_000_000, 1_000_000)).unwrap();
        assert!((cost - 18.0).abs() < 1e-9);
        let reported = TokenUsage {
            cost_usd: Some(0.42),
            ..usage(1_000_000, 0)
        };
        assert_eq!(
            effective_cost(
                &ProviderKind::ClaudeCode,
                Some("claude-sonnet-4"),
                &reported
            ),
            Some(0.42)
        );
    }
}
