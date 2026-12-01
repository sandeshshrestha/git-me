use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

use serde_json::{Value, json};

use crate::git;
use crate::i18n::{tr, trf};
use crate::settings::Ai;

const INSTRUCTIONS: &str = "You write git commit messages. Reply with only the commit message: a subject line in \
the imperative mood of at most 72 characters, then, only if it helps, a blank line and a short body that explains \
why the change was made. Follow the style of the recent commit subjects. No code fences, quotes or explanations.";

fn base(ai: &Ai) -> Result<String, String> {
    let url = ai.endpoint.trim().trim_end_matches('/');
    let url = url.strip_suffix("/chat/completions").unwrap_or(url);
    let local = ["http://localhost", "http://127.0.0.1", "http://[::1]"]
        .iter()
        .any(|host| {
            url.strip_prefix(host)
                .is_some_and(|rest| rest.is_empty() || rest.starts_with([':', '/']))
        });
    if !url.starts_with("https://") && !local {
        return Err(tr("Use an https:// URL. Plain http is only allowed for a model running on this computer.").into());
    }
    if url.chars().any(|c| c.is_whitespace() || c.is_control() || c == '"') {
        return Err(tr("The endpoint URL contains characters that are not allowed.").into());
    }
    Ok(url.to_string())
}

fn quoted(value: &str) -> String {
    let mut out = String::from("\"");
    for c in value.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn request(ai: &Ai, url: &str, body: Option<&Value>) -> Result<Value, String> {
    let mut config = format!("url = {}\nheader = \"Accept: application/json\"\n", quoted(url));
    if !ai.api_key.trim().is_empty() {
        config += &format!(
            "header = {}\n",
            quoted(&format!("Authorization: Bearer {}", ai.api_key.trim()))
        );
    }
    if let Some(body) = body {
        config += "header = \"Content-Type: application/json\"\n";
        config += &format!("data-binary = {}\n", quoted(&body.to_string()));
    }
    let mut cmd = Command::new("curl");
    cmd.args([
        "-q",
        "--silent",
        "--show-error",
        "--fail-with-body",
        "--max-time",
        "120",
    ])
    .args(["--proto", "=https,http", "--config", "-"])
    .stdin(Stdio::piped())
    .stdout(Stdio::piped())
    .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let mut child = cmd
        .spawn()
        .map_err(|_| "curl was not found. Install curl to use AI commit messages.".to_string())?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin.write_all(config.as_bytes()).map_err(|e| e.to_string())?;
    }
    let out = child.wait_with_output().map_err(|e| e.to_string())?;
    let text = String::from_utf8_lossy(&out.stdout);
    if !out.status.success() {
        let detail: String = text.trim().chars().take(300).collect();
        let error = String::from_utf8_lossy(&out.stderr).trim().replace("curl: ", "");
        return Err(if detail.is_empty() {
            error
        } else {
            format!("{error}\n{detail}")
        });
    }
    serde_json::from_str(&text).map_err(|_| tr("The endpoint did not answer with JSON.").to_string())
}

pub fn models(ai: &Ai) -> Result<Vec<String>, String> {
    let list = request(ai, &format!("{}/models", base(ai)?), None)?;
    Ok(list["data"]
        .as_array()
        .map(|data| data.iter().filter_map(|m| m["id"].as_str().map(String::from)).collect())
        .unwrap_or_default())
}

pub fn test(ai: &Ai) -> Result<(String, Vec<String>), String> {
    let ids = models(ai)?;
    let model = ai.model.trim();
    if !model.is_empty() && !ids.is_empty() && !ids.iter().any(|id| id == model) {
        return Err(trf(
            "Connected, but the endpoint has no model named \"{model}\". Pick one from the list.",
            &[("model", model)],
        ));
    }
    let message = if ids.len() == 1 {
        tr("Connected. The endpoint offers 1 model.").to_string()
    } else {
        trf(
            "Connected. The endpoint offers {count} models.",
            &[("count", &ids.len().to_string())],
        )
    };
    Ok((message, ids))
}

fn clean(message: &str) -> String {
    let message = message.trim();
    let message = message.strip_prefix("```").map_or(message, |rest| {
        let rest = rest.split_once('\n').map_or(rest, |(_, body)| body);
        rest.strip_suffix("```").unwrap_or(rest)
    });
    message.trim().trim_matches('"').trim().to_string()
}

pub fn commit_message(repo: &Path, ai: &Ai) -> Result<String, String> {
    let files = git::run(repo, &["diff", "--cached", "--name-status"])?;
    if files.trim().is_empty() {
        return Err(tr("Stage the changes you want to commit first.").into());
    }
    let diff = git::run(
        repo,
        &["diff", "--cached", "--no-ext-diff", "--no-textconv", "--no-color"],
    )?;
    let recent = git::run(repo, &["log", "-10", "--format=%s"]).unwrap_or_default();
    let budget = (ai.max_tokens as usize)
        .saturating_mul(4)
        .saturating_sub(4000)
        .max(2000);
    let diff = match diff.char_indices().nth(budget) {
        Some((cut, _)) => format!("{}\n[diff truncated]", &diff[..cut]),
        None => diff,
    };
    let prompt = format!("Recent commit subjects:\n{recent}\nFiles changed:\n{files}\nStaged diff:\n{diff}");
    let model = match ai.model.trim() {
        "" => models(ai)?
            .into_iter()
            .next()
            .ok_or(tr("The endpoint offers no models. Set one in Settings."))?,
        name => name.to_string(),
    };
    let body = json!({
        "model": model,
        "temperature": 0.2,
        "messages": [
            { "role": "system", "content": INSTRUCTIONS },
            { "role": "user", "content": prompt },
        ],
    });
    let reply = request(ai, &format!("{}/chat/completions", base(ai)?), Some(&body))?;
    let message = reply["choices"][0]["message"]["content"]
        .as_str()
        .ok_or(tr("The endpoint answered without a message."))?;
    let message = clean(message);
    if message.is_empty() {
        return Err(tr("The model returned an empty message.").into());
    }
    Ok(message)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with(endpoint: &str) -> Ai {
        Ai {
            endpoint: endpoint.into(),
            model: "m".into(),
            ..Ai::default()
        }
    }

    #[test]
    fn only_https_or_this_computer() {
        assert_eq!(
            base(&with("https://chat.example.com/api/")).unwrap(),
            "https://chat.example.com/api"
        );
        assert_eq!(
            base(&with("https://x.io/v1/chat/completions")).unwrap(),
            "https://x.io/v1"
        );
        assert!(base(&with("http://localhost:11434/v1")).is_ok());
        assert!(base(&with("http://127.0.0.1/v1")).is_ok());
        assert!(base(&with("http://example.com/v1")).is_err());
        assert!(base(&with("http://localhost.example.com")).is_err());
        assert!(base(&with("https://x.io/a\"b")).is_err());
    }

    #[test]
    fn quotes_values_for_curl_config() {
        assert_eq!(quoted("a\"b\\c\nd"), "\"a\\\"b\\\\c\\nd\"");
    }

    #[test]
    fn strips_fences_and_quotes() {
        assert_eq!(clean("```text\nFix login redirect\n```"), "Fix login redirect");
        assert_eq!(clean("\"Add search\""), "Add search");
    }
}
