//! Maps free-form provider / service names onto [`ProviderKind`].

use tokencat_core::{ProviderKind, sanitize_label};

/// Maximum characters kept for a [`ProviderKind::Custom`] name.
const MAX_CUSTOM_PROVIDER_CHARS: usize = 48;

/// Maps a provider or OTLP `service.name` such as `"claude-code"`, `"codex_exec"` or `"Gemini CLI"` onto a
/// known [`ProviderKind`]. Unknown names become [`ProviderKind::Custom`]; blank names and generic aliases
/// (`"generic"`, `"ai"`, `"unknown"`) become [`ProviderKind::GenericLlm`].
pub fn parse_provider_name(raw: &str) -> ProviderKind {
    let trimmed = raw.trim();
    let key: String = trimmed
        .chars()
        .map(|c| match c {
            '-' | ' ' | '.' => '_',
            c => c.to_ascii_lowercase(),
        })
        .collect();
    match key.as_str() {
        "" | "generic" | "generic_llm" | "ai" | "llm" | "unknown" => ProviderKind::GenericLlm,
        "claude" | "claude_code" | "claudecode" | "claude_code_desktop" | "claude_desktop" => {
            ProviderKind::ClaudeCode
        }
        k if k.starts_with("codex") || k == "openai_codex" => ProviderKind::Codex,
        "omp" => ProviderKind::Omp,
        "momo" => ProviderKind::Momo,
        "antigravity" => ProviderKind::Antigravity,
        "opencode" | "open_code" => ProviderKind::OpenCode,
        "cursor" | "cursor_agent" => ProviderKind::Cursor,
        "gemini" | "gemini_cli" => ProviderKind::Gemini,
        "qwen" | "qwen_code" => ProviderKind::Qwen,
        "cline" => ProviderKind::Cline,
        "ollama" => ProviderKind::Ollama,
        "lmstudio" | "lm_studio" => ProviderKind::LmStudio,
        _ => {
            let label = sanitize_label(trimmed);
            let name: String = label.chars().take(MAX_CUSTOM_PROVIDER_CHARS).collect();
            ProviderKind::Custom(name)
        }
    }
}

/// Lowercase slug (`[a-z0-9-]`) used in derived session ids.
pub(crate) fn slug(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for c in raw.trim().chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        } else if !out.ends_with('-') {
            out.push('-');
        }
        if out.len() >= 64 {
            break;
        }
    }
    let out = out.trim_matches('-').to_owned();
    if out.is_empty() {
        "unknown".to_owned()
    } else {
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_names_map_to_providers() {
        assert_eq!(parse_provider_name("claude-code"), ProviderKind::ClaudeCode);
        assert_eq!(parse_provider_name("Codex Desktop"), ProviderKind::Codex);
        assert_eq!(parse_provider_name("codex_exec"), ProviderKind::Codex);
        assert_eq!(parse_provider_name("gemini-cli"), ProviderKind::Gemini);
        assert_eq!(parse_provider_name("qwen-code"), ProviderKind::Qwen);
        assert_eq!(parse_provider_name("LM Studio"), ProviderKind::LmStudio);
        assert_eq!(parse_provider_name("  "), ProviderKind::GenericLlm);
        assert_eq!(
            parse_provider_name("my-agent"),
            ProviderKind::Custom("my-agent".into())
        );
    }

    #[test]
    fn slugs_are_id_safe() {
        assert_eq!(slug("My Service/v2"), "my-service-v2");
        assert_eq!(slug("--"), "unknown");
    }
}
