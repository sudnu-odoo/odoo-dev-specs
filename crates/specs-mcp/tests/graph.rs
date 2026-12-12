//! Building the Odoo knowledge graph from a source tree.

use std::fs;
use std::path::{Path, PathBuf};

use specs_mcp::graph;

/// A module folder `root/<name>` defining model `model` with one field.
fn module(root: &Path, name: &str, model: &str) {
    let dir = root.join(name);
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("__manifest__.py"), "{'name': 'x'}").unwrap();
    fs::write(
        dir.join("models.py"),
        format!(
            "from odoo import fields, models\n\nclass M(models.Model):\n    _name = '{model}'\n    title = fields.Char()\n"
        ),
    )
    .unwrap();
}

fn models(path: &Path) -> Vec<String> {
    let graph = graph::load(path).unwrap();
    graph["models"]
        .as_object()
        .unwrap()
        .keys()
        .cloned()
        .collect()
}

#[test]
fn concurrent_builds_each_get_their_graph() {
    let tmp = tempfile::tempdir().unwrap();
    let source = tmp.path().join("community");
    module(&source, "sale", "sale.order");
    let outs: Vec<PathBuf> = (0..32).map(|i| tmp.path().join(format!("v{i}"))).collect();
    std::thread::scope(|scope| {
        for out in &outs {
            fs::create_dir_all(out).unwrap();
            let source = source.clone();
            scope.spawn(move || graph::ensure(out, &[source]).unwrap());
        }
    });
    for out in &outs {
        assert_eq!(models(&graph::path_for(out)), ["sale.order"]);
    }
}

#[test]
fn the_graph_is_rebuilt_when_its_sources_change() {
    let tmp = tempfile::tempdir().unwrap();
    let (community, enterprise) = (tmp.path().join("community"), tmp.path().join("enterprise"));
    module(&community, "sale", "sale.order");
    module(&enterprise, "helpdesk", "helpdesk.ticket");
    let out = tmp.path().join("19.0");
    fs::create_dir_all(&out).unwrap();

    let path = graph::ensure(&out, std::slice::from_ref(&community)).unwrap();
    assert_eq!(models(&path), ["sale.order"]);

    // Enterprise arrives.
    let path = graph::ensure(&out, &[community, enterprise]).unwrap();
    assert_eq!(models(&path), ["helpdesk.ticket", "sale.order"]);
}
