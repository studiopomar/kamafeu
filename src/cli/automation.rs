use std::io::BufRead;
use std::io::{Error, ErrorKind};
use std::path::PathBuf;

use serde_json::{json, Value};

use kamafeu::project::model::{UNote, UProject};

use super::render_cmd::{render_project_to_file, render_summary_json};
use super::reports::{
    cache_info_json, convert_project, extension_catalog_json, invoke_extension_json,
    project_info_json, project_validation_json, voicebank_catalog_json, voicebank_validation_json,
};
use super::{load_project, save_project, RenderOutputFormat};

#[derive(serde::Deserialize)]
#[serde(tag = "command", rename_all = "snake_case")]
pub(crate) enum AutomationRequest {
    CreateProject {
        output: PathBuf,
        #[serde(default)]
        name: Option<String>,
        #[serde(default)]
        bpm: Option<f64>,
    },
    ProjectInfo {
        path: PathBuf,
    },
    Diff {
        before: PathBuf,
        after: PathBuf,
    },
    ListVoicebanks {
        #[serde(default)]
        paths: Option<Vec<PathBuf>>,
        #[serde(default)]
        include_default: bool,
    },
    ValidateProject {
        path: PathBuf,
        #[serde(default)]
        extensions_path: Option<PathBuf>,
    },
    Convert {
        input: PathBuf,
        output: PathBuf,
    },
    AddNote {
        input: PathBuf,
        output: PathBuf,
        lyric: String,
        pitch: String,
        position_ms: f64,
        duration_ms: f64,
        #[serde(default)]
        track_index: Option<usize>,
    },
    AddAudioPart {
        input: PathBuf,
        output: PathBuf,
        file_path: PathBuf,
        position_ms: f64,
        #[serde(default)]
        track_index: Option<usize>,
        #[serde(default)]
        name: Option<String>,
        #[serde(default)]
        volume_db: Option<f64>,
    },
    SetTempo {
        input: PathBuf,
        output: PathBuf,
        bpm: f64,
    },
    SetNote {
        input: PathBuf,
        output: PathBuf,
        part_index: usize,
        note_index: usize,
        #[serde(default)]
        lyric: Option<String>,
        #[serde(default)]
        pitch: Option<String>,
    },
    RemoveNote {
        input: PathBuf,
        output: PathBuf,
        part_index: usize,
        note_index: usize,
    },
    ApplyLyrics {
        input: PathBuf,
        output: PathBuf,
        part_index: usize,
        text: String,
        /// spaces, hyphens_and_spaces, japanese_syllables or portuguese_syllables
        #[serde(default)]
        mode: Option<String>,
        /// Note index that receives the first lyric token. Subsequent notes follow time order.
        #[serde(default)]
        start_note_index: Option<usize>,
    },
    AddMarker {
        input: PathBuf,
        output: PathBuf,
        name: String,
        position_ms: f64,
        #[serde(default)]
        color: Option<String>,
    },
    RemoveMarker {
        input: PathBuf,
        output: PathBuf,
        marker_index: usize,
    },
    AddSection {
        input: PathBuf,
        output: PathBuf,
        name: String,
        start_ms: f64,
        end_ms: f64,
        #[serde(default)]
        color: Option<String>,
    },
    RemoveSection {
        input: PathBuf,
        output: PathBuf,
        section_index: usize,
    },
    SetPitchBend {
        input: PathBuf,
        output: PathBuf,
        part_index: usize,
        note_index: usize,
        points: Vec<AutomationPitchPoint>,
        #[serde(default)]
        snap_first: Option<bool>,
    },
    SetExpression {
        input: PathBuf,
        output: PathBuf,
        part_index: usize,
        note_index: usize,
        #[serde(default)]
        dynamics: Option<f64>,
        #[serde(default)]
        pitch_delta: Option<f64>,
        #[serde(default)]
        gender: Option<f64>,
        #[serde(default)]
        breathiness: Option<f64>,
        #[serde(default)]
        velocity: Option<f64>,
        #[serde(default)]
        modulation: Option<f64>,
        #[serde(default)]
        volume: Option<f64>,
        #[serde(default)]
        attack: Option<f64>,
        #[serde(default)]
        decay: Option<f64>,
    },
    Render {
        voicebank: PathBuf,
        input: PathBuf,
        output: PathBuf,
        #[serde(default)]
        sample_rate: Option<u32>,
        #[serde(default)]
        venus: bool,
        #[serde(default)]
        vocal_only: bool,
        #[serde(default)]
        dither: bool,
    },
    ValidateVoicebank {
        path: PathBuf,
    },
    Extensions {
        path: Option<PathBuf>,
        #[serde(default)]
        verify_wasm: bool,
        #[serde(default)]
        grant_permissions: Vec<String>,
        #[serde(default)]
        format_filter: Option<String>,
        #[serde(default)]
        phonemizer_filter: Option<String>,
        #[serde(default)]
        invoke_id: Option<String>,
        #[serde(default)]
        invoke_export: Option<String>,
        #[serde(default)]
        invoke_argument: Option<i32>,
        #[serde(default)]
        invoke_bytes: bool,
        #[serde(default)]
        invoke_parameters: serde_json::Map<String, Value>,
    },
    ExtensionsList {
        #[serde(default)]
        path: Option<PathBuf>,
        #[serde(default)]
        verify_wasm: bool,
        #[serde(default)]
        grant_permissions: Vec<String>,
        #[serde(default)]
        format_filter: Option<String>,
        #[serde(default)]
        phonemizer_filter: Option<String>,
    },
    ExtensionsInvoke {
        #[serde(default)]
        path: Option<PathBuf>,
        invoke_id: String,
        #[serde(default)]
        invoke_export: Option<String>,
        #[serde(default)]
        invoke_argument: Option<i32>,
        #[serde(default)]
        invoke_bytes: bool,
        #[serde(default)]
        grant_permissions: Vec<String>,
        #[serde(default)]
        invoke_parameters: serde_json::Map<String, Value>,
    },
    CacheInfo,
    CachePrune {
        days: Option<u32>,
    },
}

#[derive(serde::Deserialize)]
pub(crate) struct AutomationPitchPoint {
    pub(crate) time_offset_ms: f64,
    pub(crate) pitch_offset_cents: f64,
    #[serde(default = "default_pitch_shape")]
    pub(crate) shape: String,
}

fn default_pitch_shape() -> String {
    "s".to_string()
}

fn automation_lyrics_split_mode(
    mode: Option<&str>,
) -> Result<kamafeu::gui::lyrics_dialog::SplitMode, Box<dyn std::error::Error>> {
    use kamafeu::gui::lyrics_dialog::SplitMode;

    match mode
        .unwrap_or("hyphens_and_spaces")
        .trim()
        .to_ascii_lowercase()
        .as_str()
    {
        "spaces" | "space" | "words" => Ok(SplitMode::Spaces),
        "hyphens_and_spaces" | "hyphens" | "hyphen" | "default" => Ok(SplitMode::HyphensAndSpaces),
        "japanese_syllables" | "japanese" | "ja" => Ok(SplitMode::JapaneseSyllables),
        "portuguese_syllables" | "portuguese" | "pt" => Ok(SplitMode::PortugueseSyllables),
        value => Err(Error::new(
            ErrorKind::InvalidInput,
            format!(
                "mode inválido '{value}'; use spaces, hyphens_and_spaces, japanese_syllables ou portuguese_syllables"
            ),
        )
        .into()),
    }
}

/// Serves one JSON object per input line and writes exactly one JSON response
/// per request. Keeping this protocol on stdio makes it usable from scripts,
/// editor integrations and an eventual MCP adapter without opening a network
/// port or granting ambient filesystem access.
pub(crate) fn run_automation() -> Result<(), Box<dyn std::error::Error>> {
    for (line_number, line) in std::io::stdin().lock().lines().enumerate() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        let response = match serde_json::from_str::<AutomationRequest>(&line) {
            Ok(request) => match handle_automation_request(request) {
                Ok(result) => json!({ "ok": true, "result": result }),
                Err(error) => json!({ "ok": false, "error": error.to_string() }),
            },
            Err(error) => json!({
                "ok": false,
                "error": format!("invalid request on line {}: {error}", line_number + 1),
            }),
        };
        println!("{}", serde_json::to_string(&response)?);
    }
    Ok(())
}

/// Runs the MCP server over stdio. stdout is reserved for protocol messages;
/// diagnostics from the application continue to use stderr.
#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
#[tokio::main]
pub(crate) async fn run_mcp(
    workspace_root: Option<PathBuf>,
) -> Result<(), Box<dyn std::error::Error>> {
    use rmcp::ServiceExt;

    let workspace_root = match workspace_root {
        Some(root) => {
            if !root.is_dir() {
                return Err(Error::new(
                    ErrorKind::NotFound,
                    format!(
                        "--workspace-root não existe ou não é um diretório: {}",
                        root.display()
                    ),
                )
                .into());
            }
            Some(root.canonicalize()?)
        }
        None => None,
    };

    let service = KamafeuMcpServer::with_workspace_root(workspace_root)
        .serve(rmcp::transport::stdio())
        .await?;
    service.waiting().await?;
    Ok(())
}

#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
pub(crate) fn mcp_tool_annotations(command: &str) -> (bool, bool) {
    let read_only = matches!(
        command,
        "project_info"
            | "diff"
            | "list_voicebanks"
            | "validate_project"
            | "validate_voicebank"
            | "extensions_list"
            | "cache_info"
    );
    let destructive = !read_only && command != "extensions_invoke";
    (read_only, destructive)
}

#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
#[derive(Clone)]
pub(crate) struct KamafeuMcpServer {
    tool_router: rmcp::handler::server::tool::ToolRouter<Self>,
}

#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
impl KamafeuMcpServer {
    #[cfg(test)]
    pub(crate) fn new() -> Self {
        Self::with_workspace_root(None)
    }

    pub(crate) fn with_workspace_root(workspace_root: Option<PathBuf>) -> Self {
        use rmcp::{
            handler::server::{router::tool::ToolRoute, wrapper::Parameters},
            model::{CallToolResult, ContentBlock, JsonObject, Tool, ToolAnnotations},
        };

        let workspace_root = workspace_root.map(|root| root.canonicalize().unwrap_or(root));
        let mut tool_router = rmcp::handler::server::tool::ToolRouter::new();
        for definition in mcp_tools() {
            let name = definition["name"].as_str().unwrap_or_default().to_string();
            let command = name
                .strip_prefix("kamafeu_")
                .unwrap_or_default()
                .to_string();
            let description = definition["description"]
                .as_str()
                .unwrap_or_default()
                .to_string();
            let schema = serde_json::from_value::<JsonObject>(definition["inputSchema"].clone())
                .expect("MCP tool schemas are valid JSON objects");
            let mut tool = Tool::new(name, description, schema);
            let (read_only, destructive) = mcp_tool_annotations(&command);
            tool.annotations = Some(
                ToolAnnotations::new()
                    .read_only(read_only)
                    .destructive(destructive),
            );
            let route_root = workspace_root.clone();
            let route = ToolRoute::new(
                tool,
                move |Parameters(mut arguments): Parameters<JsonObject>| {
                    let command = command.clone();
                    let route_root = route_root.clone();
                    let args = std::mem::take(&mut arguments);
                    async move {
                        let cmd_for_err = command.clone();
                        match tokio::task::spawn_blocking(move || {
                            execute_mcp_tool_with_root(&command, args, route_root.as_deref())
                        })
                        .await
                        {
                            Ok(result) => result,
                            Err(error) => CallToolResult::error(vec![ContentBlock::text(format!(
                                "internal error executing kamafeu_{cmd_for_err}: {error}"
                            ))]),
                        }
                    }
                },
            );
            tool_router.add_route(route);
        }
        Self { tool_router }
    }
}

#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
#[rmcp::tool_handler(router = self.tool_router)]
impl rmcp::ServerHandler for KamafeuMcpServer {
    fn get_info(&self) -> rmcp::model::ServerConfig {
        rmcp::model::ServerConfig::new(
            rmcp::model::ServerCapabilities::builder()
                .enable_tools()
                .build(),
        )
        .with_server_info(rmcp::model::Implementation::new(
            "kamafeu-studio",
            kamafeu::APP_VERSION,
        ))
    }
}

fn mcp_field_schema(kind: &str) -> Value {
    match kind {
        "number" => json!({ "type": "number" }),
        "integer" => json!({ "type": "integer", "minimum": 0 }),
        "signed_integer" => json!({ "type": "integer" }),
        "boolean" => json!({ "type": "boolean" }),
        "string_array" => json!({ "type": "array", "items": { "type": "string" } }),
        "pitch_points" => json!({
            "type": "array",
            "items": {
                "type": "object",
                "properties": {
                    "time_offset_ms": { "type": "number" },
                    "pitch_offset_cents": { "type": "number" },
                    "shape": { "type": "string", "default": "s" }
                },
                "required": ["time_offset_ms", "pitch_offset_cents"],
                "additionalProperties": false
            }
        }),
        "object_map" => json!({ "type": "object", "additionalProperties": true }),
        _ => json!({ "type": "string" }),
    }
}

pub(crate) fn mcp_tools() -> Vec<Value> {
    let definitions: [(&str, &str, &[(&str, &str)], &[&str]); 22] = [
        (
            "project_info",
            "Read project metadata, tracks, notes and duration.",
            &[("path", "string")],
            &["path"],
        ),
        (
            "diff",
            "Compare two project revisions without modifying either input.",
            &[("before", "string"), ("after", "string")],
            &["before", "after"],
        ),
        (
            "list_voicebanks",
            "Scan singer folders and list UTAU and OpenUTAU voicebanks.",
            &[("paths", "string_array"), ("include_default", "boolean")],
            &[],
        ),
        (
            "validate_project",
            "Check a project for invalid tempo, tracks, notes and audio parts.",
            &[("path", "string"), ("extensions_path", "string")],
            &["path"],
        ),
        (
            "create_project",
            "Create a new project at an explicit output path.",
            &[("output", "string"), ("name", "string"), ("bpm", "number")],
            &["output"],
        ),
        (
            "add_note",
            "Add a vocal note and save to an explicit output path.",
            &[
                ("input", "string"),
                ("output", "string"),
                ("lyric", "string"),
                ("pitch", "string"),
                ("position_ms", "number"),
                ("duration_ms", "number"),
                ("track_index", "integer"),
            ],
            &[
                "input",
                "output",
                "lyric",
                "pitch",
                "position_ms",
                "duration_ms",
            ],
        ),
        (
            "add_audio_part",
            "Add an existing audio file to the arrangement.",
            &[
                ("input", "string"),
                ("output", "string"),
                ("file_path", "string"),
                ("position_ms", "number"),
                ("track_index", "integer"),
                ("name", "string"),
                ("volume_db", "number"),
            ],
            &["input", "output", "file_path", "position_ms"],
        ),
        (
            "set_note",
            "Change lyric and/or pitch of a specific note.",
            &[
                ("input", "string"),
                ("output", "string"),
                ("part_index", "integer"),
                ("note_index", "integer"),
                ("lyric", "string"),
                ("pitch", "string"),
            ],
            &["input", "output", "part_index", "note_index"],
        ),
        (
            "remove_note",
            "Remove one note and save to an explicit output path.",
            &[
                ("input", "string"),
                ("output", "string"),
                ("part_index", "integer"),
                ("note_index", "integer"),
            ],
            &["input", "output", "part_index", "note_index"],
        ),
        (
            "apply_lyrics",
            "Split and distribute lyrics across a vocal part in musical time order.",
            &[
                ("input", "string"),
                ("output", "string"),
                ("part_index", "integer"),
                ("text", "string"),
                ("mode", "string"),
                ("start_note_index", "integer"),
            ],
            &["input", "output", "part_index", "text"],
        ),
        (
            "add_marker",
            "Add a named arrangement marker at an explicit timeline position.",
            &[
                ("input", "string"),
                ("output", "string"),
                ("name", "string"),
                ("position_ms", "number"),
                ("color", "string"),
            ],
            &["input", "output", "name", "position_ms"],
        ),
        (
            "remove_marker",
            "Remove a project marker and save to an explicit output path.",
            &[
                ("input", "string"),
                ("output", "string"),
                ("marker_index", "integer"),
            ],
            &["input", "output", "marker_index"],
        ),
        (
            "add_section",
            "Add a named arrangement section with explicit start and end positions.",
            &[
                ("input", "string"),
                ("output", "string"),
                ("name", "string"),
                ("start_ms", "number"),
                ("end_ms", "number"),
                ("color", "string"),
            ],
            &["input", "output", "name", "start_ms", "end_ms"],
        ),
        (
            "remove_section",
            "Remove a project section and save to an explicit output path.",
            &[
                ("input", "string"),
                ("output", "string"),
                ("section_index", "integer"),
            ],
            &["input", "output", "section_index"],
        ),
        (
            "set_pitch_bend",
            "Replace a note pitch-bend curve with time and cents points.",
            &[
                ("input", "string"),
                ("output", "string"),
                ("part_index", "integer"),
                ("note_index", "integer"),
                ("points", "pitch_points"),
                ("snap_first", "boolean"),
            ],
            &["input", "output", "part_index", "note_index", "points"],
        ),
        (
            "set_expression",
            "Set vocal expressions such as dynamics, breathiness and gender.",
            &[
                ("input", "string"),
                ("output", "string"),
                ("part_index", "integer"),
                ("note_index", "integer"),
                ("dynamics", "number"),
                ("pitch_delta", "number"),
                ("gender", "number"),
                ("breathiness", "number"),
                ("velocity", "number"),
                ("modulation", "number"),
                ("volume", "number"),
                ("attack", "number"),
                ("decay", "number"),
            ],
            &["input", "output", "part_index", "note_index"],
        ),
        (
            "render",
            "Render a project with a voicebank to an explicit WAV, FLAC or RAW path.",
            &[
                ("voicebank", "string"),
                ("input", "string"),
                ("output", "string"),
                ("sample_rate", "integer"),
                ("venus", "boolean"),
                ("vocal_only", "boolean"),
                ("dither", "boolean"),
            ],
            &["voicebank", "input", "output"],
        ),
        (
            "validate_voicebank",
            "Validate UTAU voicebank assets.",
            &[("path", "string")],
            &["path"],
        ),
        (
            "extensions_list",
            "List extensions and optionally verify their WASM modules.",
            &[
                ("path", "string"),
                ("verify_wasm", "boolean"),
                ("grant_permissions", "string_array"),
                ("format_filter", "string"),
                ("phonemizer_filter", "string"),
            ],
            &[],
        ),
        (
            "extensions_invoke",
            "Invoke an exported function on a discovered WASM extension.",
            &[
                ("path", "string"),
                ("invoke_id", "string"),
                ("invoke_export", "string"),
                ("invoke_argument", "signed_integer"),
                ("invoke_bytes", "boolean"),
                ("grant_permissions", "string_array"),
                ("invoke_parameters", "object_map"),
            ],
            &["invoke_id"],
        ),
        (
            "cache_info",
            "Inspect renderer cache location and usage.",
            &[],
            &[],
        ),
        (
            "cache_prune",
            "Remove renderer-cache entries older than the chosen age.",
            &[("days", "integer")],
            &[],
        ),
    ];

    definitions
        .into_iter()
        .map(|(name, description, fields, required)| {
            let properties = fields
                .iter()
                .map(|(field, kind)| ((*field).to_string(), mcp_field_schema(kind)))
                .collect::<serde_json::Map<_, _>>();
            json!({
                "name": format!("kamafeu_{name}"),
                "description": description,
                "inputSchema": {
                    "type": "object",
                    "properties": properties,
                    "required": required,
                    "additionalProperties": false
                }
            })
        })
        .collect()
}

#[cfg(all(test, not(any(target_arch = "wasm32", target_os = "android"))))]
pub(crate) fn execute_mcp_tool(
    command: &str,
    arguments: serde_json::Map<String, Value>,
) -> rmcp::model::CallToolResult {
    execute_mcp_tool_with_root(command, arguments, None)
}

#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
pub(crate) fn execute_mcp_tool_with_root(
    command: &str,
    mut arguments: serde_json::Map<String, Value>,
    workspace_root: Option<&std::path::Path>,
) -> rmcp::model::CallToolResult {
    use rmcp::model::{CallToolResult, ContentBlock};

    let Some(definition) = mcp_tools()
        .into_iter()
        .find(|definition| definition["name"].as_str() == Some(&format!("kamafeu_{command}")))
    else {
        return CallToolResult::error(vec![ContentBlock::text(format!(
            "unknown Kamafeu tool: kamafeu_{command}"
        ))]);
    };
    if let Some(properties) = definition["inputSchema"]["properties"].as_object() {
        if let Some(unknown) = arguments
            .keys()
            .find(|argument| !properties.contains_key(argument.as_str()))
        {
            return CallToolResult::error(vec![ContentBlock::text(format!(
                "unknown argument '{unknown}' for kamafeu_{command}"
            ))]);
        }
    }

    arguments.insert("command".to_string(), Value::String(command.to_string()));
    let request = serde_json::from_value::<AutomationRequest>(Value::Object(arguments));
    match request {
        Ok(mut request) => {
            if let Some(root) = workspace_root {
                if let Err(error) = confine_request_to_workspace(&mut request, root) {
                    return CallToolResult::error(vec![ContentBlock::text(error.to_string())]);
                }
            }
            match handle_automation_request(request) {
                Ok(result) if result.is_object() => CallToolResult::structured(result),
                Ok(result) => CallToolResult::success(vec![ContentBlock::text(
                    serde_json::to_string_pretty(&result).unwrap_or_default(),
                )]),
                Err(error) => CallToolResult::error(vec![ContentBlock::text(error.to_string())]),
            }
        }
        Err(error) => CallToolResult::error(vec![ContentBlock::text(format!(
            "invalid arguments for kamafeu_{command}: {error}"
        ))]),
    }
}

#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
fn confine_path_to_workspace(
    path: &std::path::Path,
    canonical_root: &std::path::Path,
) -> Result<PathBuf, Box<dyn std::error::Error>> {
    use std::path::Component;

    let candidate = if path.is_absolute() {
        path.to_path_buf()
    } else {
        canonical_root.join(path)
    };

    if candidate.exists() {
        let canonical = candidate.canonicalize()?;
        if !canonical.starts_with(canonical_root) {
            return Err(Error::new(
                ErrorKind::PermissionDenied,
                format!(
                    "caminho '{}' está fora de --workspace-root '{}'",
                    path.display(),
                    canonical_root.display()
                ),
            )
            .into());
        }
        return Ok(canonical);
    }

    // Reject broken symlinks outright rather than letting a write follow them outside root.
    if candidate.symlink_metadata().is_ok() {
        return Err(Error::new(
            ErrorKind::PermissionDenied,
            format!(
                "symlink inválido ou quebrado fora de --workspace-root: '{}'",
                path.display()
            ),
        )
        .into());
    }

    let mut existing_ancestor = None;
    for ancestor in candidate.ancestors().skip(1) {
        if ancestor.exists() {
            existing_ancestor = Some(ancestor);
            break;
        }
        if ancestor.symlink_metadata().is_ok() {
            return Err(Error::new(
                ErrorKind::PermissionDenied,
                format!(
                    "symlink inválido ou quebrado fora de --workspace-root: '{}'",
                    path.display()
                ),
            )
            .into());
        }
    }
    let ancestor = existing_ancestor.ok_or_else(|| {
        Error::new(
            ErrorKind::PermissionDenied,
            format!(
                "caminho '{}' está fora de --workspace-root '{}'",
                path.display(),
                canonical_root.display()
            ),
        )
    })?;
    let canonical_ancestor = ancestor.canonicalize()?;
    if !canonical_ancestor.starts_with(canonical_root) {
        return Err(Error::new(
            ErrorKind::PermissionDenied,
            format!(
                "caminho '{}' está fora de --workspace-root '{}'",
                path.display(),
                canonical_root.display()
            ),
        )
        .into());
    }
    let tail = candidate.strip_prefix(ancestor).map_err(|_| {
        Error::new(
            ErrorKind::PermissionDenied,
            format!("caminho inválido: '{}'", path.display()),
        )
    })?;
    if tail.components().any(|component| {
        matches!(
            component,
            Component::ParentDir | Component::RootDir | Component::Prefix(_)
        )
    }) {
        return Err(Error::new(
            ErrorKind::PermissionDenied,
            format!(
                "caminho '{}' contém traversal fora de --workspace-root '{}'",
                path.display(),
                canonical_root.display()
            ),
        )
        .into());
    }
    Ok(canonical_ancestor.join(tail))
}

#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
fn confine_request_to_workspace(
    request: &mut AutomationRequest,
    workspace_root: &std::path::Path,
) -> Result<(), Box<dyn std::error::Error>> {
    let canonical_root = workspace_root.canonicalize()?;
    let confine = |path: &mut PathBuf| -> Result<(), Box<dyn std::error::Error>> {
        *path = confine_path_to_workspace(path, &canonical_root)?;
        Ok(())
    };
    let confine_opt = |path: &mut Option<PathBuf>| -> Result<(), Box<dyn std::error::Error>> {
        if let Some(inner) = path.as_mut() {
            confine(inner)?;
        }
        Ok(())
    };

    match request {
        AutomationRequest::CreateProject { output, .. } => confine(output)?,
        AutomationRequest::ProjectInfo { path } => confine(path)?,
        AutomationRequest::Diff { before, after } => {
            confine(before)?;
            confine(after)?;
        }
        AutomationRequest::ListVoicebanks {
            paths,
            include_default,
        } => {
            if *include_default {
                return Err(Error::new(
                    ErrorKind::PermissionDenied,
                    "include_default não é permitido quando --workspace-root está ativo",
                )
                .into());
            }
            if let Some(paths) = paths.as_mut() {
                for path in paths.iter_mut() {
                    confine(path)?;
                }
            }
        }
        AutomationRequest::ValidateProject {
            path,
            extensions_path,
        } => {
            confine(path)?;
            confine_opt(extensions_path)?;
        }
        AutomationRequest::Convert { input, output }
        | AutomationRequest::AddNote { input, output, .. }
        | AutomationRequest::SetTempo { input, output, .. }
        | AutomationRequest::SetNote { input, output, .. }
        | AutomationRequest::RemoveNote { input, output, .. }
        | AutomationRequest::ApplyLyrics { input, output, .. }
        | AutomationRequest::AddMarker { input, output, .. }
        | AutomationRequest::RemoveMarker { input, output, .. }
        | AutomationRequest::AddSection { input, output, .. }
        | AutomationRequest::RemoveSection { input, output, .. }
        | AutomationRequest::SetPitchBend { input, output, .. }
        | AutomationRequest::SetExpression { input, output, .. } => {
            confine(input)?;
            confine(output)?;
        }
        AutomationRequest::AddAudioPart {
            input,
            output,
            file_path,
            ..
        } => {
            confine(input)?;
            confine(output)?;
            confine(file_path)?;
        }
        AutomationRequest::Render {
            voicebank,
            input,
            output,
            ..
        } => {
            confine(voicebank)?;
            confine(input)?;
            confine(output)?;
            let sidecar =
                kamafeu::renderer::AudioExporter::provenance_sidecar_path(output.as_path());
            confine_path_to_workspace(&sidecar, &canonical_root)?;
        }
        AutomationRequest::ValidateVoicebank { path } => confine(path)?,
        AutomationRequest::Extensions { path, .. }
        | AutomationRequest::ExtensionsList { path, .. }
        | AutomationRequest::ExtensionsInvoke { path, .. } => {
            let target = path.get_or_insert_with(|| canonical_root.join("extensions"));
            confine(target)?;
        }
        AutomationRequest::CacheInfo | AutomationRequest::CachePrune { .. } => {}
    }
    Ok(())
}

pub(crate) fn handle_automation_request(
    request: AutomationRequest,
) -> Result<Value, Box<dyn std::error::Error>> {
    match request {
        AutomationRequest::CreateProject { output, name, bpm } => {
            let mut project = UProject::default();
            if let Some(name) = name.filter(|name| !name.trim().is_empty()) {
                project.name = name;
            }
            if let Some(bpm) = bpm {
                project.set_bpm_preserving_beats(bpm).ok_or_else(|| {
                    Error::new(ErrorKind::InvalidInput, "BPM deve ser um número positivo")
                })?;
            }
            save_project(&project, &output)?;
            Ok(json!({ "output": output, "name": project.name, "bpm": project.bpm }))
        }
        AutomationRequest::ProjectInfo { path } => project_info_json(&path),
        AutomationRequest::Diff { before, after } => {
            let before_project = load_project(&before)?;
            let after_project = load_project(&after)?;
            Ok(serde_json::to_value(
                kamafeu::project::ProjectDiff::between(&before_project, &after_project),
            )?)
        }
        AutomationRequest::ListVoicebanks {
            paths,
            include_default,
        } => Ok(voicebank_catalog_json(
            paths.unwrap_or_default(),
            include_default,
        )),
        AutomationRequest::ValidateProject {
            path,
            extensions_path,
        } => project_validation_json(&path, extensions_path.as_ref()),
        AutomationRequest::Convert { input, output } => convert_project(&input, &output),
        AutomationRequest::AddNote {
            input,
            output,
            lyric,
            pitch,
            position_ms,
            duration_ms,
            track_index,
        } => {
            if !position_ms.is_finite() || position_ms < 0.0 {
                return Err(Error::new(
                    ErrorKind::InvalidInput,
                    "position_ms deve ser um número finito maior ou igual a zero",
                )
                .into());
            }
            if !duration_ms.is_finite() || duration_ms <= 0.0 {
                return Err(Error::new(
                    ErrorKind::InvalidInput,
                    "duration_ms deve ser um número finito maior que zero",
                )
                .into());
            }
            let mut project = load_project(&input)?;
            project.normalize();
            let track_index = track_index.unwrap_or(0);
            while project.tracks.len() <= track_index {
                project.tracks.push(kamafeu::project::UTrack {
                    name: format!("Track {}", project.tracks.len() + 1),
                    ..kamafeu::project::UTrack::default()
                });
            }
            let part_index = project
                .parts
                .iter()
                .position(|part| part.track_index == track_index)
                .unwrap_or_else(|| {
                    project.parts.push(kamafeu::project::UVoicePart::new(
                        format!("Parte Vocal {}", track_index + 1),
                        track_index,
                    ));
                    project.parts.len() - 1
                });
            project.parts[part_index].notes.push(UNote::new(
                lyric,
                pitch,
                position_ms,
                duration_ms,
            ));
            project.parts[part_index].notes.sort_by(|left, right| {
                left.position_ms
                    .partial_cmp(&right.position_ms)
                    .unwrap_or(std::cmp::Ordering::Equal)
            });
            project.normalize();
            save_project(&project, &output)?;
            Ok(json!({
                "input": input,
                "output": output,
                "track_index": track_index,
                "part_index": part_index,
                "note_count": project.parts[part_index].notes.len(),
            }))
        }
        AutomationRequest::AddAudioPart {
            input,
            output,
            file_path,
            position_ms,
            track_index,
            name,
            volume_db,
        } => {
            if !file_path.is_file() {
                return Err(Error::new(
                    ErrorKind::NotFound,
                    format!("arquivo de áudio não encontrado: {}", file_path.display()),
                )
                .into());
            }
            if !position_ms.is_finite() || position_ms < 0.0 {
                return Err(Error::new(
                    ErrorKind::InvalidInput,
                    "position_ms deve ser um número finito maior ou igual a zero",
                )
                .into());
            }
            if volume_db.is_some_and(|value| !value.is_finite()) {
                return Err(Error::new(
                    ErrorKind::InvalidInput,
                    "volume_db deve ser um número finito",
                )
                .into());
            }
            let mut project = load_project(&input)?;
            project.normalize();
            let track_index = track_index.unwrap_or(0);
            while project.tracks.len() <= track_index {
                project.tracks.push(kamafeu::project::UTrack {
                    name: format!("Track {}", project.tracks.len() + 1),
                    ..kamafeu::project::UTrack::default()
                });
            }
            let default_name = file_path
                .file_stem()
                .and_then(|value| value.to_str())
                .unwrap_or("Audio")
                .to_string();
            let file_path_str = file_path.to_string_lossy().to_string();
            let probed_duration = kamafeu::audio::probe_audio_file(&file_path_str)
                .map(|info| info.duration_ms)
                .unwrap_or(0.0);
            let mut wave = kamafeu::project::UWavePart::with_duration(
                name.filter(|name| !name.trim().is_empty())
                    .unwrap_or(default_name),
                file_path_str,
                track_index,
                probed_duration,
            );
            wave.position_ms = position_ms;
            if let Some(volume_db) = volume_db {
                wave.volume_db = volume_db;
            }
            let duration_ms = wave.duration_ms;
            project.wave_parts.push(wave);
            project.normalize();
            save_project(&project, &output)?;
            Ok(json!({
                "input": input,
                "output": output,
                "track_index": track_index,
                "wave_part_count": project.wave_parts.len(),
                "duration_ms": duration_ms,
            }))
        }
        AutomationRequest::SetTempo { input, output, bpm } => {
            let mut project = load_project(&input)?;
            let scale = project.set_bpm_preserving_beats(bpm).ok_or_else(|| {
                Error::new(ErrorKind::InvalidInput, "BPM deve ser um número positivo")
            })?;
            save_project(&project, &output)?;
            Ok(json!({ "input": input, "output": output, "bpm": project.bpm, "time_scale": scale }))
        }
        AutomationRequest::SetNote {
            input,
            output,
            part_index,
            note_index,
            lyric,
            pitch,
        } => {
            let mut project = load_project(&input)?;
            let note = automation_note_mut(&mut project, part_index, note_index)?;
            if let Some(lyric) = lyric {
                note.lyric = lyric;
            }
            if let Some(pitch) = pitch {
                let valid = kamafeu::dsp::pitch::note_name_to_midi(&pitch)
                    .or_else(|| pitch.parse::<u8>().ok())
                    .is_some();
                if !valid {
                    return Err(Error::new(
                        ErrorKind::InvalidInput,
                        "pitch deve ser uma nota como C4 ou uma chave MIDI entre 0 e 127",
                    )
                    .into());
                }
                note.pitch = pitch;
            }
            save_project(&project, &output)?;
            Ok(
                json!({ "input": input, "output": output, "part_index": part_index, "note_index": note_index }),
            )
        }
        AutomationRequest::RemoveNote {
            input,
            output,
            part_index,
            note_index,
        } => {
            let mut project = load_project(&input)?;
            project.normalize();
            let part = project.parts.get_mut(part_index).ok_or_else(|| {
                Error::new(
                    ErrorKind::InvalidInput,
                    format!("parte vocal {part_index} não existe"),
                )
            })?;
            if note_index >= part.notes.len() {
                return Err(Error::new(
                    ErrorKind::InvalidInput,
                    format!("nota {note_index} não existe na parte vocal {part_index}"),
                )
                .into());
            }
            let removed = part.notes.remove(note_index);
            project.normalize();
            save_project(&project, &output)?;
            Ok(json!({
                "input": input,
                "output": output,
                "part_index": part_index,
                "note_index": note_index,
                "removed": {
                    "lyric": removed.lyric,
                    "pitch": removed.pitch,
                    "position_ms": removed.position_ms,
                    "duration_ms": removed.duration_ms,
                },
            }))
        }
        AutomationRequest::ApplyLyrics {
            input,
            output,
            part_index,
            text,
            mode,
            start_note_index,
        } => {
            let split_mode = automation_lyrics_split_mode(mode.as_deref())?;
            let tokens = kamafeu::gui::lyrics_dialog::split_lyrics(&text, split_mode);
            if tokens.is_empty() {
                return Err(Error::new(
                    ErrorKind::InvalidInput,
                    "text deve conter ao menos uma palavra ou sílaba",
                )
                .into());
            }
            let mut project = load_project(&input)?;
            project.normalize();
            let part = project.parts.get_mut(part_index).ok_or_else(|| {
                Error::new(
                    ErrorKind::InvalidInput,
                    format!("parte vocal {part_index} não existe"),
                )
            })?;
            let start_note_index = start_note_index.unwrap_or(0);
            if start_note_index >= part.notes.len() {
                return Err(Error::new(
                    ErrorKind::InvalidInput,
                    format!(
                        "nota inicial {start_note_index} não existe na parte vocal {part_index}"
                    ),
                )
                .into());
            }
            let mut target_indices = (0..part.notes.len()).collect::<Vec<_>>();
            target_indices.sort_by(|left, right| {
                part.notes[*left]
                    .position_ms
                    .partial_cmp(&part.notes[*right].position_ms)
                    .unwrap_or(std::cmp::Ordering::Equal)
            });
            let start_at = target_indices
                .iter()
                .position(|index| *index == start_note_index)
                .expect("the requested note index is already validated");
            let target_indices = &target_indices[start_at..];
            let applied = tokens.len().min(target_indices.len());
            for (token, note_index) in tokens.iter().zip(target_indices.iter()) {
                part.notes[*note_index].lyric = token.clone();
            }
            save_project(&project, &output)?;
            Ok(json!({
                "input": input,
                "output": output,
                "part_index": part_index,
                "start_note_index": start_note_index,
                "mode": mode.unwrap_or_else(|| "hyphens_and_spaces".to_string()),
                "token_count": tokens.len(),
                "applied_count": applied,
                "unassigned_tokens": tokens.len().saturating_sub(applied),
                "unchanged_notes": target_indices.len().saturating_sub(applied),
            }))
        }
        AutomationRequest::AddMarker {
            input,
            output,
            name,
            position_ms,
            color,
        } => {
            if !position_ms.is_finite() || position_ms < 0.0 {
                return Err(Error::new(
                    ErrorKind::InvalidInput,
                    "position_ms deve ser um número finito maior ou igual a zero",
                )
                .into());
            }
            if name.trim().is_empty() {
                return Err(Error::new(
                    ErrorKind::InvalidInput,
                    "name do marcador não pode estar vazio",
                )
                .into());
            }
            let mut project = load_project(&input)?;
            let mut marker = kamafeu::project::UProjectMarker::new(name, position_ms);
            marker.color = color;
            let marker_name = marker.name.trim().to_string();
            project.markers.push(marker);
            project.normalize();
            let marker_index = project
                .markers
                .iter()
                .rposition(|marker| {
                    (marker.position_ms - position_ms).abs() < f64::EPSILON
                        && marker.name == marker_name
                })
                .unwrap_or_else(|| project.markers.len().saturating_sub(1));
            save_project(&project, &output)?;
            Ok(json!({
                "input": input,
                "output": output,
                "marker_index": marker_index,
                "marker": project.markers.get(marker_index).map(|marker| json!({
                    "name": marker.name,
                    "position_ms": marker.position_ms,
                    "color": marker.color,
                })),
            }))
        }
        AutomationRequest::RemoveMarker {
            input,
            output,
            marker_index,
        } => {
            let mut project = load_project(&input)?;
            if marker_index >= project.markers.len() {
                return Err(Error::new(
                    ErrorKind::InvalidInput,
                    format!("marcador {marker_index} não existe"),
                )
                .into());
            }
            let marker = project.markers.remove(marker_index);
            save_project(&project, &output)?;
            Ok(json!({
                "input": input,
                "output": output,
                "marker_index": marker_index,
                "removed": {
                    "name": marker.name,
                    "position_ms": marker.position_ms,
                    "color": marker.color,
                },
            }))
        }
        AutomationRequest::AddSection {
            input,
            output,
            name,
            start_ms,
            end_ms,
            color,
        } => {
            if !start_ms.is_finite() || !end_ms.is_finite() || start_ms < 0.0 || end_ms < start_ms {
                return Err(Error::new(
                    ErrorKind::InvalidInput,
                    "start_ms e end_ms devem ser finitos, com end_ms maior ou igual a start_ms",
                )
                .into());
            }
            if name.trim().is_empty() {
                return Err(Error::new(
                    ErrorKind::InvalidInput,
                    "name da seção não pode estar vazio",
                )
                .into());
            }
            let mut project = load_project(&input)?;
            let mut section = kamafeu::project::UProjectSection::new(name, start_ms, end_ms);
            section.color = color;
            let section_name = section.name.trim().to_string();
            project.sections.push(section);
            project.normalize();
            let section_index = project
                .sections
                .iter()
                .rposition(|section| {
                    section.name == section_name
                        && (section.start_ms - start_ms).abs() < f64::EPSILON
                        && (section.end_ms - end_ms).abs() < f64::EPSILON
                })
                .unwrap_or_else(|| project.sections.len().saturating_sub(1));
            save_project(&project, &output)?;
            Ok(json!({
                "input": input,
                "output": output,
                "section_index": section_index,
                "section": project.sections.get(section_index).map(|section| json!({
                    "name": section.name,
                    "start_ms": section.start_ms,
                    "end_ms": section.end_ms,
                    "color": section.color,
                })),
            }))
        }
        AutomationRequest::RemoveSection {
            input,
            output,
            section_index,
        } => {
            let mut project = load_project(&input)?;
            if section_index >= project.sections.len() {
                return Err(Error::new(
                    ErrorKind::InvalidInput,
                    format!("seção {section_index} não existe"),
                )
                .into());
            }
            let section = project.sections.remove(section_index);
            save_project(&project, &output)?;
            Ok(json!({
                "input": input,
                "output": output,
                "section_index": section_index,
                "removed": {
                    "name": section.name,
                    "start_ms": section.start_ms,
                    "end_ms": section.end_ms,
                    "color": section.color,
                },
            }))
        }
        AutomationRequest::SetPitchBend {
            input,
            output,
            part_index,
            note_index,
            points,
            snap_first,
        } => {
            if points.iter().any(|point| {
                !point.time_offset_ms.is_finite() || !point.pitch_offset_cents.is_finite()
            }) {
                return Err(Error::new(
                    ErrorKind::InvalidInput,
                    "pontos de pitch bend devem conter valores finitos",
                )
                .into());
            }
            let mut project = load_project(&input)?;
            let note = automation_note_mut(&mut project, part_index, note_index)?;
            note.pitch_bend.points = points
                .into_iter()
                .map(|point| kamafeu::project::UPitchBendPoint {
                    time_offset_ms: point.time_offset_ms,
                    pitch_offset_cents: point.pitch_offset_cents,
                    shape: point.shape,
                })
                .collect();
            if let Some(snap_first) = snap_first {
                note.pitch_bend.snap_first = snap_first;
            }
            project.normalize();
            save_project(&project, &output)?;
            Ok(json!({
                "input": input,
                "output": output,
                "part_index": part_index,
                "note_index": note_index,
                "point_count": project.parts[part_index].notes[note_index].pitch_bend.points.len(),
            }))
        }
        AutomationRequest::SetExpression {
            input,
            output,
            part_index,
            note_index,
            dynamics,
            pitch_delta,
            gender,
            breathiness,
            velocity,
            modulation,
            volume,
            attack,
            decay,
        } => {
            let values = [
                dynamics,
                pitch_delta,
                gender,
                breathiness,
                velocity,
                modulation,
                volume,
                attack,
                decay,
            ];
            if values.iter().flatten().any(|value| !value.is_finite()) {
                return Err(Error::new(
                    ErrorKind::InvalidInput,
                    "expressões devem conter apenas valores finitos",
                )
                .into());
            }
            let mut project = load_project(&input)?;
            let note = automation_note_mut(&mut project, part_index, note_index)?;
            if let Some(value) = dynamics {
                note.expressions.dynamics = value;
            }
            if let Some(value) = pitch_delta {
                note.expressions.pitch_delta = value;
            }
            if let Some(value) = gender {
                note.expressions.gender = value;
            }
            if let Some(value) = breathiness {
                note.expressions.breathiness = value;
            }
            if let Some(value) = velocity {
                note.expressions.velocity = value;
            }
            if let Some(value) = modulation {
                note.expressions.modulation = value;
            }
            if let Some(value) = volume {
                note.expressions.volume = value;
            }
            if let Some(value) = attack {
                note.expressions.attack = value;
            }
            if let Some(value) = decay {
                note.expressions.decay = value;
            }
            project.normalize();
            let expressions = &project.parts[part_index].notes[note_index].expressions;
            save_project(&project, &output)?;
            Ok(json!({
                "input": input,
                "output": output,
                "part_index": part_index,
                "note_index": note_index,
                "expressions": {
                    "dynamics": expressions.dynamics,
                    "pitch_delta": expressions.pitch_delta,
                    "gender": expressions.gender,
                    "breathiness": expressions.breathiness,
                    "velocity": expressions.velocity,
                    "modulation": expressions.modulation,
                    "volume": expressions.volume,
                    "attack": expressions.attack,
                    "decay": expressions.decay,
                },
            }))
        }
        AutomationRequest::Render {
            voicebank,
            input,
            output,
            sample_rate,
            venus,
            vocal_only,
            dither,
        } => {
            let summary = render_project_to_file(
                &voicebank,
                &input,
                &output,
                RenderOutputFormat::Auto,
                dither,
                sample_rate.unwrap_or(44_100),
                venus,
                None,
                vocal_only,
            )?;
            Ok(render_summary_json(&summary))
        }
        AutomationRequest::ValidateVoicebank { path } => voicebank_validation_json(&path),
        AutomationRequest::Extensions {
            path,
            verify_wasm,
            grant_permissions,
            format_filter,
            phonemizer_filter,
            invoke_id,
            invoke_export,
            invoke_argument,
            invoke_bytes,
            invoke_parameters,
        } => {
            let path = path.unwrap_or_else(|| PathBuf::from("extensions"));
            if let Some(id) = invoke_id {
                invoke_extension_json(
                    &path,
                    &id,
                    invoke_export.as_deref().unwrap_or("analyze"),
                    invoke_argument.unwrap_or(0),
                    invoke_bytes,
                    &grant_permissions,
                    &invoke_parameters,
                )
            } else {
                Ok(extension_catalog_json(
                    &path,
                    verify_wasm,
                    &grant_permissions,
                    format_filter.as_deref(),
                    phonemizer_filter.as_deref(),
                ))
            }
        }
        AutomationRequest::ExtensionsList {
            path,
            verify_wasm,
            grant_permissions,
            format_filter,
            phonemizer_filter,
        } => {
            let path = path.unwrap_or_else(|| PathBuf::from("extensions"));
            Ok(extension_catalog_json(
                &path,
                verify_wasm,
                &grant_permissions,
                format_filter.as_deref(),
                phonemizer_filter.as_deref(),
            ))
        }
        AutomationRequest::ExtensionsInvoke {
            path,
            invoke_id,
            invoke_export,
            invoke_argument,
            invoke_bytes,
            grant_permissions,
            invoke_parameters,
        } => {
            let path = path.unwrap_or_else(|| PathBuf::from("extensions"));
            invoke_extension_json(
                &path,
                &invoke_id,
                invoke_export.as_deref().unwrap_or("analyze"),
                invoke_argument.unwrap_or(0),
                invoke_bytes,
                &grant_permissions,
                &invoke_parameters,
            )
        }
        AutomationRequest::CacheInfo => Ok(cache_info_json()),
        AutomationRequest::CachePrune { days } => {
            let days = days.unwrap_or(30);
            let removed = kamafeu::renderer::resampler_cache::cleanup_older_than(days)?;
            Ok(json!({ "days": days, "removed": removed }))
        }
    }
}

fn automation_note_mut(
    project: &mut UProject,
    part_index: usize,
    note_index: usize,
) -> Result<&mut UNote, Box<dyn std::error::Error>> {
    let part = project.parts.get_mut(part_index).ok_or_else(|| {
        Error::new(
            ErrorKind::InvalidInput,
            format!("part_index inválido: {part_index}"),
        )
    })?;
    part.notes.get_mut(note_index).ok_or_else(|| {
        Error::new(
            ErrorKind::InvalidInput,
            format!("note_index inválido para a parte {part_index}: {note_index}"),
        )
        .into()
    })
}
