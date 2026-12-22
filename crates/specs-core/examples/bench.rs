//! Test bench: runs example requests through the app's real pipeline (prompt, guides,
//! example cards, Odoo source, diagram tools) and keeps the specs it makes, with how
//! long each took and how many tokens it used, so changes can be compared.
//!
//! ```text
//! cargo build -p specs-mcp
//! cargo run -p specs-core --example bench -- ~/odoo-specs-bench/cases ~/odoo-specs-bench/runs/<name> [one case]
//! ```
//! Each case is a folder holding `case.json`:
//! `{"prompt": "…", "hosting": "sh" | "online", "version": "19.0"}`
//! (and a `rubric.md` for the judge). An optional `"context"` gives the case its own
//! project with a context, paths relative to the case folder:
//! `{"instructions": "…", "files": ["policy.xlsx"], "studio": "studio.zip", "modules": "addons"}`. Cases stay outside the repository: they come
//! from client projects. The judge (`bench_judge`) then scores each result.

use std::path::{Path, PathBuf};
use std::time::Instant;

use anyhow::{bail, Context as _, Result};
use odoo_runtime::runtime::{Runtime, Tools};
use serde::Deserialize;
use serde_json::json;
use specs_core::assistant::AssistantConfig;
use specs_core::chat::send_message;
use specs_core::events::ChatEvent;
use specs_core::providers::Provider;
use specs_core::workspace::Workspace;

#[derive(Deserialize)]
struct Case {
    prompt: String,
    hosting: specs_core::workspace::Hosting,
    version: String,
    #[serde(default)]
    context: Option<Context>,
    /// A second request, in a new session of the same project (to test memory).
    next: Option<String>,
}

#[derive(Deserialize, Default)]
struct Context {
    #[serde(default)]
    instructions: String,
    #[serde(default)]
    files: Vec<String>,
    studio: Option<String>,
    modules: Option<String>,
    /// Give the project its own database (the client's modules installed).
    #[serde(default)]
    database: bool,
}

/// The case's own project with its context, or the shared "bench" project.
fn project_for(
    workspace: &Workspace,
    runtime: &Runtime,
    dir: &Path,
    name: &str,
    case: &Case,
) -> Result<String> {
    use specs_core::project_context as pc;
    let Some(ctx) = &case.context else {
        return Ok("bench".into());
    };
    let project = format!("ctx-{name}");
    workspace.create_project(&project).ok();
    pc::set_instructions(workspace, &project, &ctx.instructions)?;
    for f in &ctx.files {
        pc::add_file(workspace, &project, &dir.join(f))?;
    }
    if let Some(studio) = &ctx.studio {
        pc::import_studio(workspace, &project, &dir.join(studio))?;
    }
    if let Some(modules) = &ctx.modules {
        pc::add_module_folder(workspace, &project, &dir.join(modules))?;
    }
    if ctx.database {
        let label = format!("bench {name}");
        let db = match runtime
            .list_databases()?
            .into_iter()
            .find(|d| d.label == label)
        {
            Some(db) => db,
            None => runtime.create_database(&odoo_runtime::runtime::NewDatabase {
                label,
                version: case.version.clone(),
                modules: vec!["sale_management".into(), "account".into()],
                demo_data: true,
                enterprise: runtime.enterprise_available(&case.version),
            })?,
        };
        pc::link_database(workspace, &project, &db.name)?;
        specs_core::project_databases::install_on_all(workspace, &project, runtime)?;
        println!("database {} ready with the project's modules", db.name);
    }
    Ok(project)
}

/// Said once when the assistant asks instead of drawing.
const GO_AHEAD: &str = "Go ahead with your recommendation and draw the spec.";

#[tokio::main]
async fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (cases, out, only) = match args.as_slice() {
        [cases, out] => (cases, out, None),
        [cases, out, only] => (cases, out, Some(only.as_str())),
        _ => bail!("usage: bench <cases folder> <output folder> [one case]"),
    };
    let out = PathBuf::from(out);
    std::fs::create_dir_all(&out)?;
    let workspace = Workspace::new(out.join("workspace"));
    workspace.create_project("bench").ok();
    let mcp = std::env::current_exe()?
        .parent()
        .and_then(Path::parent)
        .map(|debug| debug.join("specs-mcp"))
        .filter(|p| p.is_file())
        .context("Build the diagram tools first: cargo build -p specs-mcp")?;
    let runtime_root = Runtime::default_root();
    let runtime = Runtime::for_app(runtime_root.clone(), Tools::default());

    let mut names: Vec<_> = std::fs::read_dir(cases)?
        .filter_map(|e| e.ok())
        .filter(|e| e.path().join("case.json").is_file())
        .filter(|e| only.is_none_or(|o| e.file_name() == o))
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    for name in names {
        let case: Case = serde_json::from_str(&std::fs::read_to_string(
            Path::new(cases).join(&name).join("case.json"),
        )?)
        .with_context(|| format!("reading {name}/case.json"))?;
        println!("── {name}");
        let project = project_for(
            &workspace,
            &runtime,
            &Path::new(cases).join(&name),
            &name,
            &case,
        )?;
        let project = project.as_str();
        let runs: Vec<(String, String)> = std::iter::once((name.clone(), case.prompt.clone()))
            .chain(case.next.clone().map(|p| (format!("{name}-next"), p)))
            .collect();
        for (name, prompt) in runs {
            let session = workspace.create_session(
                project,
                &name,
                specs_core::providers::Provider::Claude,
            )?;
            workspace.set_hosting(&session.id, Some(case.hosting))?;
            workspace.set_version(&session.id, Some(&case.version))?;
            let config = AssistantConfig {
                program: which("claude")?,
                provider: Provider::Claude,
                read_dirs: runtime.source_dirs_for(&case.version),
                model: None,
                effort: None,
                diagram_tools: Some(mcp.clone()),
                runtime_dir: Some(runtime_root.clone()),
                demo_data: true,
                default_version: "19.0".into(),
            };
            let started = Instant::now();
            let (mut input, mut output, mut turns, mut failed) = (0u64, 0u64, 0, None);
            for text in [prompt.as_str(), GO_AHEAD] {
                turns += 1;
                let mut on_event = |e: ChatEvent| {
                    if let ChatEvent::Usage {
                        input_tokens,
                        output_tokens,
                    } = e
                    {
                        input += input_tokens;
                        output += output_tokens;
                    }
                };
                let (_stop, cancel) = tokio::sync::oneshot::channel();
                let end = send_message(
                    &workspace,
                    &session.id,
                    text,
                    &config,
                    &mut on_event,
                    cancel,
                )
                .await?;
                if let ChatEvent::Finished {
                    is_error: true,
                    message,
                } = end
                {
                    failed = message.or(Some("failed".into()));
                    break;
                }
                if drawn(&workspace.read_scene(&session.id)?) {
                    break;
                }
            }
            let scene = workspace.read_scene(&session.id)?;
            // How many steps of each kind it took: every step resends the conversation.
            let mut tools = std::collections::BTreeMap::<String, u32>::new();
            for e in workspace.read_transcript(&session.id)? {
                if let specs_core::transcript::TranscriptEntry::Tool { name, .. } = e {
                    *tools
                        .entry(name.rsplit("__").next().unwrap_or(&name).to_string())
                        .or_default() += 1;
                }
            }
            std::fs::write(out.join(format!("{name}.excalidraw")), &scene)?;
            let result = json!({
                "case": name,
                "seconds": started.elapsed().as_secs(),
                "turns": turns,
                "input_tokens": input,
                "output_tokens": output,
                "drawn": drawn(&scene),
                "steps": tools.values().sum::<u32>(),
                "tools": tools,
                "error": failed,
            });
            println!("{result}");
            std::fs::write(
                out.join(format!("{name}.json")),
                serde_json::to_string_pretty(&result)?,
            )?;
            let memory = specs_core::project_context::read(&workspace, project)
                .map(|c| c.memory)
                .unwrap_or_default();
            if !memory.is_empty() {
                println!("memory after {name}:\n{memory}");
            }
        }
    }
    Ok(())
}

/// The diagram has something on it.
fn drawn(scene: &str) -> bool {
    serde_json::from_str::<serde_json::Value>(scene)
        .ok()
        .and_then(|v| v["elements"].as_array().map(|e| !e.is_empty()))
        .unwrap_or(false)
}

fn which(program: &str) -> Result<PathBuf> {
    std::env::var_os("PATH")
        .into_iter()
        .flat_map(|p| std::env::split_paths(&p).collect::<Vec<_>>())
        .map(|dir| dir.join(program))
        .find(|p| p.is_file())
        .with_context(|| format!("{program} is not installed"))
}
