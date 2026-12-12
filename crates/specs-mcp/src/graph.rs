//! The Odoo knowledge graph of one version: every model with the fields and methods
//! each module adds, the views showing them, and where each field or method name is
//! used. Built once from the local source (Python and XML, see `graph_build.py`), then
//! read in one step instead of many searches through the source.

use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use odoo_runtime::process::run_with_timeout;

use anyhow::{bail, ensure, Context, Result};
use serde_json::Value;

const BUILD: &str = include_str!("graph_build.py");
/// Modules whose fields are listed by name in a model's summary.
const FULL_MODULES: usize = 6;

/// Where the graph of the source in `source_dir` (e.g. `.../sources/19.0`) is kept.
pub fn path_for(source_dir: &Path) -> PathBuf {
    source_dir.join("graph.json")
}

/// The graph of these source folders, built first when missing and again when the
/// folders or their git revisions changed (a source update, Enterprise arriving).
pub fn ensure(source_dir: &Path, roots: &[PathBuf]) -> Result<PathBuf> {
    let out = path_for(source_dir);
    let stamp = source_dir.join("graph.fingerprint");
    if roots.is_empty() {
        ensure!(
            out.is_file(),
            "The Odoo source of this version is not on this computer."
        );
        return Ok(out);
    }
    let fingerprint = fingerprint(roots);
    if out.is_file() && std::fs::read_to_string(&stamp).is_ok_and(|f| f == fingerprint) {
        return Ok(out);
    }
    // The script goes on stdin: a shared temp file would be deleted under a
    // concurrent build.
    let mut child = Command::new("python3")
        .args(["-I", "-"])
        .arg(&out)
        .args(roots)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .context("python3 is needed to read the Odoo source.")?;
    child
        .stdin
        .take()
        .context("python3 took no input")?
        .write_all(BUILD.as_bytes())?;
    let status = child.wait_with_output()?;
    if !status.status.success() {
        bail!(
            "Could not read the Odoo source: {}",
            String::from_utf8_lossy(&status.stderr)
                .lines()
                .last()
                .unwrap_or("")
        );
    }
    std::fs::write(&stamp, fingerprint)?;
    Ok(out)
}

/// The source folders and the git revision each is at.
fn fingerprint(roots: &[PathBuf]) -> String {
    roots
        .iter()
        .map(|root| {
            let revision = run_with_timeout(
                Command::new("git")
                    .arg("-C")
                    .arg(root)
                    .args(["rev-parse", "HEAD"]),
                Duration::from_secs(10),
            )
            .ok()
            .flatten()
            .filter(|out| out.status.success())
            .map(|out| String::from_utf8_lossy(&out.stdout).trim().to_string())
            .unwrap_or_default();
            format!("{}\t{revision}\n", root.display())
        })
        .collect()
}

/// Parsed graphs by file, read again when the file changed (it was rebuilt).
#[derive(Debug, Default)]
pub struct Cache(Mutex<HashMap<PathBuf, (SystemTime, Arc<Value>)>>);

impl Cache {
    /// The graph in `path`, parsed only when it changed since the last call.
    pub fn get(&self, path: &Path) -> Result<Arc<Value>> {
        let modified = std::fs::metadata(path)
            .and_then(|m| m.modified())
            .context("reading the Odoo graph")?;
        if let Some((at, graph)) = self.0.lock().unwrap().get(path) {
            if *at == modified {
                return Ok(graph.clone());
            }
        }
        // Parsed outside the lock: it takes seconds, other versions need not wait.
        let graph = Arc::new(load(path)?);
        self.0
            .lock()
            .unwrap()
            .insert(path.to_path_buf(), (modified, graph.clone()));
        Ok(graph)
    }
}

pub fn load(path: &Path) -> Result<Value> {
    let raw = std::fs::read_to_string(path).context("reading the Odoo graph")?;
    serde_json::from_str(&raw).context("The Odoo graph is damaged: delete it to rebuild it.")
}

/// A model in a few lines: what each module adds (fields), the buttons and
/// statuses, and the methods several modules override. `details` lists fields to
/// describe fully (type, relation, label, computed, choices, module).
pub fn model_text(graph: &Value, model: &str, details: &[String]) -> Result<String> {
    let Some(m) = graph["models"].get(model) else {
        let close: Vec<&String> = graph["models"]
            .as_object()
            .map(|o| {
                o.keys()
                    .filter(|k| k.contains(model) || model.contains(k.as_str()))
                    .take(8)
                    .collect()
            })
            .unwrap_or_default();
        bail!("There is no model {model} in this Odoo version. Close: {close:?}");
    };
    let mut out = format!(
        "Model {model} — defined or extended by {} modules.\n",
        m["modules"].as_array().map_or(0, Vec::len)
    );
    fields_by_module(m, &mut out);
    statuses(m, &mut out);
    buttons(m, &mut out);
    busy_methods(m, &mut out);
    for name in details {
        field_details(m, model, name, &mut out);
    }
    Ok(out)
}

/// The modules adding the most fields in full; the others as a count (their names
/// with `fields`), so a model extended by 60 modules stays a short answer.
fn fields_by_module(m: &Value, out: &mut String) {
    let mut by_module: std::collections::BTreeMap<String, Vec<String>> = Default::default();
    if let Some(fields) = m["fields"].as_object() {
        for (name, defs) in fields {
            for d in defs.as_array().into_iter().flatten() {
                let module = d["module"].as_str().unwrap_or("?").to_string();
                by_module.entry(module).or_default().push(name.clone());
            }
        }
    }
    let mut groups: Vec<(String, Vec<String>)> = by_module
        .into_iter()
        .map(|(module, mut names)| {
            names.sort();
            names.dedup();
            (module, names)
        })
        .collect();
    groups.sort_by_key(|(_, names)| std::cmp::Reverse(names.len()));
    out.push_str("Fields by module:\n");
    for (module, names) in groups.iter().take(FULL_MODULES) {
        out.push_str(&format!("- {module}: {}\n", names.join(", ")));
    }
    if groups.len() > FULL_MODULES {
        let rest: Vec<String> = groups[FULL_MODULES..]
            .iter()
            .map(|(module, names)| format!("{module} ({})", names.len()))
            .collect();
        out.push_str(&format!("- also: {}\n", rest.join(", ")));
    }
}

fn statuses(m: &Value, out: &mut String) {
    if let Some(state) = m["fields"]["state"].as_array() {
        let choices: Vec<&str> = state
            .iter()
            .flat_map(|d| d["choices"].as_array().into_iter().flatten())
            .filter_map(Value::as_str)
            .collect();
        if !choices.is_empty() {
            out.push_str(&format!("Statuses (state): {}\n", choices.join(", ")));
        }
    }
}

fn buttons(m: &Value, out: &mut String) {
    let mut buttons: Vec<String> = m["views"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|v| v["buttons"].as_array().into_iter().flatten())
        .filter_map(|b| {
            let name = b[0].as_str().unwrap_or("");
            let label = b[1].as_str().unwrap_or("");
            (!name.is_empty()).then(|| {
                if label.is_empty() {
                    name.to_string()
                } else {
                    format!("{name} \"{label}\"")
                }
            })
        })
        .collect();
    buttons.sort();
    buttons.dedup();
    if !buttons.is_empty() {
        out.push_str(&format!("Buttons: {}\n", buttons.join(", ")));
    }
}

/// Methods several modules override, the most overridden first.
fn busy_methods(m: &Value, out: &mut String) {
    let mut busy: Vec<(usize, String)> = m["methods"]
        .as_object()
        .into_iter()
        .flatten()
        .filter_map(|(name, mods)| {
            let n = mods.as_array().map_or(0, Vec::len);
            (n > 1 && !name.starts_with("_compute") && !name.starts_with("_onchange"))
                .then(|| (n, format!("{name} ({n})")))
        })
        .collect();
    busy.sort_by_key(|b| std::cmp::Reverse(b.0));
    if !busy.is_empty() {
        let list: Vec<String> = busy.into_iter().take(15).map(|(_, s)| s).collect();
        out.push_str(&format!(
            "Methods overridden by several modules: {}\n",
            list.join(", ")
        ));
    }
}

fn field_details(m: &Value, model: &str, name: &str, out: &mut String) {
    match m["fields"].get(name).and_then(Value::as_array) {
        Some(defs) => {
            for d in defs {
                let mut line = format!("{name}: {}", d["type"].as_str().unwrap_or("?"));
                if let Some(r) = d["relation"].as_str() {
                    line.push_str(&format!(" ({r})"));
                }
                if let Some(s) = d["string"].as_str() {
                    line.push_str(&format!(" \"{s}\""));
                }
                if d["compute"] == true {
                    line.push_str(" computed");
                }
                if let Some(r) = d["related"].as_str() {
                    line.push_str(&format!(" related to {r}"));
                }
                let choices: Vec<&str> = d["choices"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_str)
                    .collect();
                if !choices.is_empty() {
                    line.push_str(&format!(" [{}]", choices.join(", ")));
                }
                line.push_str(&format!(
                    " — added by {}",
                    d["module"].as_str().unwrap_or("?")
                ));
                out.push_str(&format!("{line}\n"));
            }
        }
        None => out.push_str(&format!("{name}: not a field of {model}\n")),
    }
}

/// Where a field or method name is used: the modules that define or override it as
/// a method of `model` (when given), then the code and views using the name.
pub fn uses_text(graph: &Value, name: &str, model: Option<&str>) -> Result<String> {
    let mut out = String::new();
    if let Some(model) = model {
        if let Some(mods) = graph["models"][model]["methods"][name].as_array() {
            let list: Vec<&str> = mods.iter().filter_map(Value::as_str).collect();
            out.push_str(&format!(
                "{model}.{name} is defined or overridden in: {}\n",
                list.join(", ")
            ));
        }
        if let Some(defs) = graph["models"][model]["fields"][name].as_array() {
            let list: Vec<&str> = defs.iter().filter_map(|d| d["module"].as_str()).collect();
            out.push_str(&format!(
                "{model}.{name} is a field added by: {}\n",
                list.join(", ")
            ));
        }
    }
    let uses: Vec<&str> = graph["uses"][name]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    if uses.is_empty() && out.is_empty() {
        bail!("\"{name}\" is not used anywhere in this Odoo version's code or views.");
    }
    if !uses.is_empty() {
        out.push_str(&format!(
            "Used in {} places (code \"module: model.method\", views \"module: view id\"):\n",
            uses.len()
        ));
        for u in uses {
            out.push_str(&format!("- {u}\n"));
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn graph() -> Value {
        json!({
            "models": {"stock.picking": {
                "modules": ["stock", "stock_delivery", "stock_picking_batch"],
                "fields": {
                    "state": [{"type": "selection", "choices": ["draft", "assigned", "done"], "module": "stock", "compute": true}],
                    "partner_id": [{"type": "many2one", "relation": "res.partner", "string": "Contact", "module": "stock", "choices": []}],
                    "carrier_id": [{"type": "many2one", "relation": "delivery.carrier", "module": "stock_delivery", "choices": []}]
                },
                "methods": {"button_validate": ["stock", "stock_delivery", "stock_picking_batch"], "_compute_state": ["stock", "x"]},
                "views": [{"id": "stock.view_picking_form", "module": "stock", "type": "form",
                    "fields": ["state"], "buttons": [["button_validate", "Validate"], ["action_cancel", "Cancel"]]}]
            }},
            "uses": {"button_validate": ["stock_picking_batch: stock.picking.batch.action_done", "stock: view stock.view_picking_form"]}
        })
    }

    #[test]
    fn a_model_in_a_few_lines() {
        let t = model_text(&graph(), "stock.picking", &[]).unwrap();
        assert!(t.contains("- stock_delivery: carrier_id"), "{t}");
        assert!(t.contains("Statuses (state): draft, assigned, done"));
        assert!(t.contains("button_validate \"Validate\""));
        assert!(t.contains("button_validate (3)"), "busy methods listed");
        assert!(!t.contains("_compute_state"), "computes are noise");
    }

    #[test]
    fn details_of_a_field() {
        let t = model_text(
            &graph(),
            "stock.picking",
            &["partner_id".into(), "nope".into()],
        )
        .unwrap();
        assert!(
            t.contains("partner_id: many2one (res.partner) \"Contact\" — added by stock"),
            "{t}"
        );
        assert!(t.contains("nope: not a field"));
    }

    #[test]
    fn where_a_method_is_overridden_and_used() {
        let t = uses_text(&graph(), "button_validate", Some("stock.picking")).unwrap();
        assert!(
            t.contains("overridden in: stock, stock_delivery, stock_picking_batch"),
            "{t}"
        );
        assert!(t.contains("stock_picking_batch: stock.picking.batch.action_done"));
        assert!(uses_text(&graph(), "unknown_thing", None).is_err());
    }

    #[test]
    fn an_unknown_model_suggests_close_ones() {
        let e = model_text(&graph(), "picking", &[])
            .unwrap_err()
            .to_string();
        assert!(e.contains("stock.picking"), "{e}");
    }
}
