use anyhow::{anyhow, bail, Context, Result};
use clap::Parser;
use reqwest::blocking::Client;
use reqwest::Method;
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::time::Duration;

#[derive(Parser)]
#[command(name = "zed-http-client")]
#[command(about = "Run the HTTP request under the current cursor line")]
struct Args {
    #[arg(long)]
    install_zed_task: bool,

    #[arg(long)]
    file: Option<String>,

    #[arg(long)]
    line: Option<usize>,
}

#[derive(Debug)]
struct HttpRequest {
    name: Option<String>,
    method: Method,
    url: String,
    headers: Vec<(String, String)>,
    body: Option<String>,
}

fn main() -> Result<()> {
    let args = Args::parse();
    if args.install_zed_task {
        return install_zed_task();
    }

    let file = args
        .file
        .ok_or_else(|| anyhow!("missing --file. Use --file <path> --line <line>"))?;
    let line = args
        .line
        .ok_or_else(|| anyhow!("missing --line. Use --file <path> --line <line>"))?;

    let source = fs::read_to_string(&file)
        .with_context(|| format!("failed to read {file}"))?;
    let variables = parse_variables(&source);
    let request = request_at_line(&source, line, &variables)?;
    send_request(request)
}

fn install_zed_task() -> Result<()> {
    let home = std::env::var("HOME").context("HOME environment variable is not set")?;
    let config_dir = PathBuf::from(home).join(".config").join("zed");
    let tasks_path = config_dir.join("tasks.json");
    fs::create_dir_all(&config_dir).with_context(|| {
        format!(
            "failed to create Zed config directory at {}",
            config_dir.display()
        )
    })?;

    let executable = std::env::current_exe().context("failed to resolve current executable path")?;
    let task = serde_json::json!({
        "label": "Send HTTP Request",
        "command": executable,
        "args": ["--file", "$ZED_FILE", "--line", "$ZED_ROW"],
        "tags": ["http-request"],
        "reveal": "no_focus",
        "save": "current"
    });

    let mut tasks = if tasks_path.exists() {
        let content = fs::read_to_string(&tasks_path)
            .with_context(|| format!("failed to read {}", tasks_path.display()))?;
        serde_json::from_str::<Vec<serde_json::Value>>(&content).with_context(|| {
            format!(
                "{} must be a JSON array to install the task automatically",
                tasks_path.display()
            )
        })?
    } else {
        Vec::new()
    };

    tasks.retain(|task| task.get("label").and_then(|label| label.as_str()) != Some("Send HTTP Request"));
    tasks.push(task);

    let content = serde_json::to_string_pretty(&tasks).context("failed to serialize tasks.json")?;
    fs::write(&tasks_path, format!("{content}\n"))
        .with_context(|| format!("failed to write {}", tasks_path.display()))?;

    println!("Installed Zed task at {}", tasks_path.display());
    println!("Reload Zed and run `task: spawn` -> `Send HTTP Request`.");

    Ok(())
}

fn parse_variables(source: &str) -> HashMap<String, String> {
    source
        .lines()
        .filter_map(|line| {
            let line = line.trim();
            let declaration = line.strip_prefix('@')?;
            let (name, value) = declaration.split_once('=')?;
            let name = name.trim();
            if name.is_empty() {
                return None;
            }
            Some((name.to_string(), value.trim().to_string()))
        })
        .collect()
}

fn request_at_line(
    source: &str,
    cursor_line: usize,
    variables: &HashMap<String, String>,
) -> Result<HttpRequest> {
    if cursor_line == 0 {
        bail!("--line must be 1-based");
    }

    let lines: Vec<&str> = source.lines().collect();
    if lines.is_empty() {
        bail!("empty HTTP file");
    }

    let cursor_index = cursor_line.saturating_sub(1).min(lines.len().saturating_sub(1));
    let mut start = 0;
    let mut end = lines.len();

    for index in (0..=cursor_index).rev() {
        if is_separator(lines[index]) {
            start = index;
            break;
        }
    }

    for (index, line) in lines.iter().enumerate().skip(cursor_index + 1) {
        if is_separator(line) {
            end = index;
            break;
        }
    }

    parse_request(&lines[start..end], variables)
}

fn parse_request(lines: &[&str], variables: &HashMap<String, String>) -> Result<HttpRequest> {
    let mut name = None;
    let mut index = 0;

    while index < lines.len() {
        let line = lines[index].trim();
        if is_separator(line) {
            let title = line.trim_start_matches('#').trim();
            if !title.is_empty() {
                name = Some(title.to_string());
            }
            index += 1;
            continue;
        }

        if line.is_empty() || is_comment(line) || is_variable_declaration(line) {
            index += 1;
            continue;
        }

        break;
    }

    let request_line = lines
        .get(index)
        .map(|line| line.trim())
        .filter(|line| !line.is_empty())
        .ok_or_else(|| anyhow!("no request line found"))?;

    let mut parts = request_line.split_whitespace();
    let method = parts
        .next()
        .ok_or_else(|| anyhow!("missing HTTP method"))?
        .parse::<Method>()
        .context("invalid HTTP method")?;
    let url = parts
        .next()
        .ok_or_else(|| anyhow!("missing request URL"))?
        .to_string();
    let url = resolve_variables(&url, variables)?;

    index += 1;

    let mut headers = Vec::new();
    while index < lines.len() {
        let line = lines[index].trim();
        if line.is_empty() {
            index += 1;
            break;
        }
        if is_comment(line) || is_variable_declaration(line) {
            index += 1;
            continue;
        }
        let (key, value) = line
            .split_once(':')
            .ok_or_else(|| anyhow!("invalid header: {line}"))?;
        headers.push((
            key.trim().to_string(),
            resolve_variables(value.trim(), variables)?,
        ));
        index += 1;
    }

    let body = lines[index..]
        .join("\n")
        .trim()
        .to_string();
    let body = if body.is_empty() {
        None
    } else {
        Some(resolve_variables(&body, variables)?)
    };

    Ok(HttpRequest {
        name,
        method,
        url,
        headers,
        body,
    })
}

fn resolve_variables(input: &str, variables: &HashMap<String, String>) -> Result<String> {
    let mut output = String::with_capacity(input.len());
    let mut rest = input;

    while let Some(start) = rest.find("{{") {
        output.push_str(&rest[..start]);
        let after_start = &rest[start + 2..];
        let Some(end) = after_start.find("}}") else {
            bail!("unclosed variable expression in `{input}`");
        };

        let name = after_start[..end].trim();
        if name.is_empty() {
            bail!("empty variable expression in `{input}`");
        }

        let value = variables
            .get(name)
            .cloned()
            .or_else(|| std::env::var(name).ok())
            .ok_or_else(|| anyhow!("missing variable `{name}`"))?;
        output.push_str(&value);
        rest = &after_start[end + 2..];
    }

    output.push_str(rest);
    Ok(output)
}

fn send_request(request: HttpRequest) -> Result<()> {
    if let Some(name) = &request.name {
        println!("### {name}");
    }
    println!("> {} {}", request.method, request.url);

    let client = Client::builder()
        .timeout(Duration::from_secs(60))
        .build()
        .context("failed to create HTTP client")?;

    let mut builder = client.request(request.method, &request.url);
    for (key, value) in request.headers {
        builder = builder.header(key, value);
    }
    if let Some(body) = request.body {
        builder = builder.body(body);
    }

    let response = builder.send().context("request failed")?;
    println!("\nHTTP {}", response.status());
    let is_json = response
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| value.contains("application/json") || value.ends_with("+json"));

    for (key, value) in response.headers() {
        println!("{}: {}", key, value.to_str().unwrap_or("<binary>"));
    }

    let text = response.text().context("failed to read response body")?;
    if !text.is_empty() {
        println!("\n{}", format_body(&text, is_json));
    }

    Ok(())
}

fn format_body(text: &str, prefer_json: bool) -> String {
    if prefer_json || looks_like_json(text) {
        if let Ok(value) = serde_json::from_str::<serde_json::Value>(text) {
            if let Ok(pretty) = serde_json::to_string_pretty(&value) {
                return pretty;
            }
        }
    }

    text.to_string()
}

fn looks_like_json(text: &str) -> bool {
    let text = text.trim_start();
    text.starts_with('{') || text.starts_with('[')
}

fn is_separator(line: &str) -> bool {
    line.trim_start().starts_with("###")
}

fn is_comment(line: &str) -> bool {
    line.starts_with('#') || line.starts_with("//")
}

fn is_variable_declaration(line: &str) -> bool {
    line.starts_with('@') && line.contains('=')
}
