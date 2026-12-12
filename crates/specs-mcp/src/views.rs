//! What a model's screens hold, read from Odoo's own view definitions (`get_views`)
//! rather than guessed or seen on one screenshot: every field, button, tab and list
//! column with its label, the tab it is in, and when it is hidden.

use serde_json::Value;

use crate::anchors::Anchor;
use crate::browser::Kind;

/// Always hidden: never on any screen, so not worth listing.
fn always(expr: Option<&str>) -> bool {
    matches!(expr.map(str::trim), Some("1" | "True" | "true"))
}

/// The label Odoo shows for a field: the view's `string`, else the field's own.
fn label(views: &Value, model: &str, node: roxmltree::Node, name: &str) -> String {
    node.attribute("string")
        .map(String::from)
        .or_else(|| {
            views["models"][model]["fields"][name]["string"]
                .as_str()
                .map(String::from)
        })
        .unwrap_or_else(|| name.to_string())
}

fn tab_of(node: roxmltree::Node) -> Option<String> {
    node.ancestors()
        .find(|a| a.has_tag_name("page"))
        .and_then(|p| p.attribute("string").map(String::from))
}

/// Inside a one2many's own list or form: its fields are columns, listed with it.
fn in_subview(node: roxmltree::Node, root: roxmltree::Node) -> bool {
    node.ancestors()
        .skip(1)
        .take_while(|a| *a != root)
        .any(|a| a.has_tag_name("field"))
}

fn line(anchor: String, label: &str, notes: &[String]) -> String {
    if notes.is_empty() {
        format!("{anchor} \"{label}\"")
    } else {
        format!("{anchor} \"{label}\" ({})", notes.join("; "))
    }
}

fn columns(
    views: &Value,
    model: &str,
    list: roxmltree::Node,
    tab: Option<&str>,
    out: &mut Vec<String>,
) {
    for col in list.children().filter(|c| c.has_tag_name("field")) {
        let Some(name) = col.attribute("name") else {
            continue;
        };
        if always(col.attribute("column_invisible")) || always(col.attribute("invisible")) {
            continue;
        }
        let mut notes: Vec<String> = tab.map(|t| format!("tab {t}")).into_iter().collect();
        if col.attribute("optional") == Some("hide") {
            notes.push("hidden column, shown only if the user adds it".into());
        }
        if let Some(expr) = col.attribute("column_invisible") {
            notes.push(format!("hidden when {expr}"));
        }
        out.push(line(
            Anchor::Of(Kind::Column, name.into()).to_string(),
            &label(views, model, col, name),
            &notes,
        ));
    }
}

/// The screens of `model` from a `get_views` answer, one line per thing a note can
/// point at (its anchor first). `gated` lists anchors Odoo left out because they
/// are only for some users or need a setting, with the setting's name.
pub fn catalog(model: &str, views: &Value, gated: &[(String, String)]) -> String {
    let mut out: Vec<String> = Vec::new();
    for kind in ["form", "list"] {
        let Some(arch) = views["views"][kind]["arch"].as_str() else {
            continue;
        };
        let Ok(doc) = roxmltree::Document::parse(arch) else {
            continue;
        };
        let root = doc.root_element();
        out.push(format!("{model} {kind}:"));
        if kind == "list" {
            columns(views, model, root, None, &mut out);
            continue;
        }
        for node in root.descendants().filter(|n| n.is_element()) {
            if in_subview(node, root) {
                continue;
            }
            let hidden = node.attribute("invisible");
            if always(hidden) {
                continue;
            }
            let tab = tab_of(node);
            let mut notes: Vec<String> = tab.iter().map(|t| format!("tab {t}")).collect();
            if let Some(expr) = hidden {
                notes.push(format!("hidden when {expr}"));
            }
            match node.tag_name().name() {
                "page" => {
                    let name = node.attribute("string").unwrap_or_default();
                    let extra: Vec<String> = hidden
                        .map(|e| format!("hidden when {e}"))
                        .into_iter()
                        .collect();
                    out.push(if extra.is_empty() {
                        format!("tab \"{name}\"")
                    } else {
                        format!("tab \"{name}\" ({})", extra.join("; "))
                    });
                }
                "button" => {
                    let Some(name) = node.attribute("name") else {
                        continue;
                    };
                    // A smart button says what it counts, in a field or text inside it.
                    let inner = || {
                        let words: Vec<&str> = node
                            .descendants()
                            .filter(|d| d.is_text())
                            .filter_map(|d| d.text())
                            .map(str::trim)
                            .filter(|t| !t.is_empty())
                            .collect();
                        let field = node
                            .descendants()
                            .find(|d| d.has_tag_name("field"))
                            .map(|f| {
                                label(views, model, f, f.attribute("name").unwrap_or_default())
                            });
                        field.or_else(|| (!words.is_empty()).then(|| words.join(" ")))
                    };
                    let text = node
                        .attribute("string")
                        .map(String::from)
                        .or_else(inner)
                        .unwrap_or_default();
                    out.push(line(
                        Anchor::Of(Kind::Button, name.into()).to_string(),
                        &text,
                        &notes,
                    ));
                }
                "field" => {
                    let Some(name) = node.attribute("name") else {
                        continue;
                    };
                    out.push(line(
                        Anchor::Of(Kind::Field, name.into()).to_string(),
                        &label(views, model, node, name),
                        &notes,
                    ));
                    let sub = node
                        .children()
                        .find(|c| c.has_tag_name("list") || c.has_tag_name("tree"));
                    if let (Some(list), Some(rel)) = (
                        sub,
                        views["models"][model]["fields"][name]["relation"].as_str(),
                    ) {
                        columns(views, rel, list, tab.as_deref(), &mut out);
                    }
                }
                _ => {}
            }
        }
    }
    for (anchor, setting) in gated {
        let listed = out.iter().any(|l| l.starts_with(&format!("{anchor} ")));
        if !listed {
            out.push(format!(
                "{anchor}: not on the screen until the setting or access \"{setting}\" is on"
            ));
        }
    }
    out.join("\n")
}

/// Calls on the local Odoo through its standard `/jsonrpc` endpoint, as admin of
/// the session's demo database.
pub struct Rpc {
    url: String,
    db: String,
    uid: i64,
}

impl Rpc {
    pub fn login(url: &str, db: &str) -> anyhow::Result<Self> {
        let mut rpc = Rpc {
            url: format!("{url}/jsonrpc"),
            db: db.to_string(),
            uid: 0,
        };
        let uid = rpc.call("common", "login", serde_json::json!([db, "admin", "admin"]))?;
        rpc.uid = uid
            .as_i64()
            .ok_or_else(|| anyhow::anyhow!("Could not log in to the local Odoo ({db})."))?;
        Ok(rpc)
    }

    fn call(&self, service: &str, method: &str, args: Value) -> anyhow::Result<Value> {
        let body = serde_json::json!({"jsonrpc": "2.0", "method": "call", "id": 1,
            "params": {"service": service, "method": method, "args": args}});
        let answer: Value = ureq::post(&self.url)
            .timeout(std::time::Duration::from_secs(60))
            .send_json(body)?
            .into_json()?;
        if let Some(e) = answer.get("error") {
            let why = e["data"]["message"]
                .as_str()
                .or(e["message"].as_str())
                .unwrap_or("error");
            anyhow::bail!("Odoo answered: {why}");
        }
        Ok(answer["result"].clone())
    }

    pub fn execute(
        &self,
        model: &str,
        method: &str,
        args: Value,
        kwargs: Value,
    ) -> anyhow::Result<Value> {
        self.call(
            "object",
            "execute_kw",
            serde_json::json!([self.db, self.uid, "admin", model, method, args, kwargs]),
        )
    }
}

/// The form and list of `model` as Odoo shows them to admin, plus what its views
/// keep for some users or behind a setting, as one catalog.
pub fn read(rpc: &Rpc, model: &str, version: &str) -> anyhow::Result<String> {
    let list = version
        .parse::<odoo_runtime::version::OdooVersion>()
        .map_or("list", |v| v.list_view_type());
    let mut views = rpc.execute(
        model,
        "get_views",
        serde_json::json!([[[false, "form"], [false, list]]]),
        serde_json::json!({}),
    )?;
    if list == "tree" {
        views["views"]["list"] = views["views"]["tree"].clone();
    }
    let archs = rpc.execute(
        "ir.ui.view",
        "search_read",
        serde_json::json!([[["model", "=", model], ["type", "in", ["form", list]]]]),
        serde_json::json!({"fields": ["arch_db"]}),
    )?;
    let mut gated: Vec<(String, String)> = Vec::new();
    for arch in archs
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|v| v["arch_db"].as_str())
    {
        for (anchor, group) in grouped(arch) {
            if gated.iter().all(|(a, _)| a != &anchor) {
                gated.push((anchor, group));
            }
        }
    }
    // The setting or access each group is, by its name.
    for (_, group) in gated.iter_mut() {
        if let Some((module, name)) = group.split_once('.') {
            let found = rpc
                .execute(
                    "ir.model.data",
                    "search_read",
                    serde_json::json!([[
                        ["model", "=", "res.groups"],
                        ["module", "=", module],
                        ["name", "=", name]
                    ]]),
                    serde_json::json!({"fields": ["res_id"], "limit": 1}),
                )
                .ok()
                .and_then(|r| r[0]["res_id"].as_i64());
            if let Some(id) = found {
                if let Ok(g) = rpc.execute(
                    "res.groups",
                    "read",
                    serde_json::json!([[id]]),
                    serde_json::json!({"fields": ["name"]}),
                ) {
                    if let Some(n) = g[0]["name"].as_str() {
                        *group = n.to_string();
                    }
                }
            }
        }
    }
    Ok(catalog(model, &views, &gated))
}

/// Anchors a view keeps for some groups only, with the first group's XML id.
fn grouped(arch: &str) -> Vec<(String, String)> {
    let Ok(doc) = roxmltree::Document::parse(arch) else {
        return Vec::new();
    };
    doc.descendants()
        .filter(|n| n.is_element())
        .filter_map(|n| {
            let group = n
                .attribute("groups")?
                .split(',')
                .map(str::trim)
                .find(|g| !g.starts_with('!'))?;
            let name = n.attribute("name")?;
            let column = n
                .ancestors()
                .skip(1)
                .any(|a| a.has_tag_name("list") || a.has_tag_name("tree"));
            let kind = match n.tag_name().name() {
                "field" if column => Kind::Column,
                "field" => Kind::Field,
                "button" => Kind::Button,
                _ => return None,
            };
            Some((Anchor::Of(kind, name.into()).to_string(), group.to_string()))
        })
        .collect()
}
