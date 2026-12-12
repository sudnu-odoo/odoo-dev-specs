"""Build the Odoo knowledge graph of one source tree (one Odoo version).

usage: python3 -I - OUT.json SOURCE_DIR [SOURCE_DIR ...] < graph_build.py
   or: python3 -I graph_build.py OUT.json SOURCE_DIR [SOURCE_DIR ...]

Reads every module (a folder with __manifest__.py): Python models (fields, methods,
inheritance) with Python's own parser, and XML views (fields and buttons each view
shows). Writes one JSON file:
  models: {model: {"modules": [...], "fields": {name: [{"module", "type", "relation",
           "string", "compute", "related"}]}, "methods": {name: [module, ...]},
           "views": [{"id", "module", "type", "fields": [...], "buttons": [[name, string]]}]}}
  uses:   {name: [where, ...]}  where a field or method name appears in code or views:
          "module: model.method" or "module: view <xml id>"
Only names that are fields or methods somewhere are kept in `uses`.
"""
import ast
import json
import os
import sys
import xml.etree.ElementTree as ET

MAX_USES = 80


def modules(roots):
    for root in roots:
        for base, dirs, files in os.walk(root):
            dirs[:] = [d for d in dirs if not d.startswith(".") and d not in ("tests", "static", "node_modules", "i18n")]
            if "__manifest__.py" in files:
                yield os.path.basename(base), base


def const(node):
    return node.value if isinstance(node, ast.Constant) and isinstance(node.value, str) else None


def strings(node):
    if node is None:
        return []
    if isinstance(node, (ast.List, ast.Tuple)):
        return [s for s in (const(e) for e in node.elts) if s]
    s = const(node)
    return [s] if s else []


def field_of(call):
    """fields.Many2one('res.partner', string='Customer', compute=...) -> dict"""
    f = call.func
    if not (isinstance(f, ast.Attribute) and isinstance(f.value, ast.Name) and f.value.id == "fields"):
        return None
    kind = f.attr
    kw = {k.arg: k.value for k in call.keywords if k.arg}
    args = [const(a) for a in call.args]
    relation = None
    if kind in ("Many2one", "One2many", "Many2many"):
        relation = const(kw.get("comodel_name")) or (args[0] if args else None)
    string = const(kw.get("string"))
    if string is None and kind not in ("Many2one", "One2many", "Many2many") and args:
        string = args[0]
    if string is None and kind in ("Many2one", "One2many", "Many2many") and len(args) > 1 and kind == "Many2one":
        string = args[1]
    choices = []
    sel = kw.get("selection") or kw.get("selection_add") or (call.args[0] if kind == "Selection" and call.args else None)
    if isinstance(sel, (ast.List, ast.Tuple)):
        for item in sel.elts:
            if isinstance(item, ast.Tuple) and item.elts:
                v = const(item.elts[0])
                if v:
                    choices.append(v)
    return {
        "choices": choices,
        "type": kind.lower(),
        "relation": relation,
        "string": string,
        "compute": bool(kw.get("compute")),
        "related": const(kw.get("related")),
    }


def python_models(module, path, graph, refs):
    try:
        tree = ast.parse(open(path, encoding="utf-8").read())
    except (SyntaxError, UnicodeDecodeError, OSError):
        return
    for cls in ast.walk(tree):
        if not isinstance(cls, ast.ClassDef):
            continue
        name, inherit = None, []
        for st in cls.body:
            if isinstance(st, ast.Assign) and len(st.targets) == 1 and isinstance(st.targets[0], ast.Name):
                t = st.targets[0].id
                if t == "_name":
                    name = const(st.value)
                elif t == "_inherit":
                    inherit = strings(st.value)
        model = name or (inherit[0] if inherit else None)
        if not model:
            continue
        m = graph.setdefault(model, {"modules": [], "fields": {}, "methods": {}, "views": []})
        if module not in m["modules"]:
            m["modules"].append(module)
        for st in cls.body:
            if isinstance(st, ast.Assign) and len(st.targets) == 1 and isinstance(st.targets[0], ast.Name) \
                    and isinstance(st.value, ast.Call):
                fd = field_of(st.value)
                if fd:
                    fd["module"] = module
                    m["fields"].setdefault(st.targets[0].id, []).append(fd)
            elif isinstance(st, (ast.FunctionDef, ast.AsyncFunctionDef)):
                mods = m["methods"].setdefault(st.name, [])
                if module not in mods:
                    mods.append(module)
                where = f"{module}: {model}.{st.name}"
                for node in ast.walk(st):
                    word = node.attr if isinstance(node, ast.Attribute) else const(node)
                    if word and word.isidentifier() and len(word) > 2:
                        refs.setdefault(word, set()).add(where)


def xml_views(module, path, graph, refs):
    try:
        root = ET.parse(path).getroot()
    except (ET.ParseError, OSError):
        return
    for rec in root.iter("record"):
        if rec.get("model") != "ir.ui.view":
            continue
        model, arch = None, None
        for fld in rec.findall("field"):
            if fld.get("name") == "model":
                model = (fld.text or "").strip()
            elif fld.get("name") == "arch":
                arch = fld
        if not model or arch is None:
            continue
        xid = f"{module}.{rec.get('id')}"
        kind = next((c.tag for c in arch if c.tag in ("form", "list", "tree", "kanban", "search", "pivot", "graph", "calendar")), "inherit")
        fields = sorted({e.get("name") for e in arch.iter("field") if e.get("name")})
        buttons = [[e.get("name") or "", e.get("string") or ""] for e in arch.iter("button") if e.get("name") or e.get("string")]
        m = graph.setdefault(model, {"modules": [], "fields": {}, "methods": {}, "views": []})
        m["views"].append({"id": xid, "module": module, "type": "list" if kind == "tree" else kind,
                           "fields": fields[:60], "buttons": buttons[:30]})
        for f in fields:
            refs.setdefault(f, set()).add(f"{module}: view {xid}")
        for b, _ in buttons:
            if b:
                refs.setdefault(b, set()).add(f"{module}: view {xid}")


def main():
    out, roots = sys.argv[1], sys.argv[2:]
    graph, refs = {}, {}
    for module, base in modules(roots):
        for d, dirs, files in os.walk(base):
            dirs[:] = [x for x in dirs if x not in ("tests", "static", "i18n")]
            for f in files:
                p = os.path.join(d, f)
                if f.endswith(".py") and f != "__manifest__.py":
                    python_models(module, p, graph, refs)
                elif f.endswith(".xml"):
                    xml_views(module, p, graph, refs)
    known = set()
    for m in graph.values():
        known.update(m["fields"])
        known.update(m["methods"])
    uses = {k: sorted(v)[:MAX_USES] for k, v in refs.items() if k in known}
    tmp = f"{out}.{os.getpid()}.tmp"
    with open(tmp, "w", encoding="utf-8") as fh:
        json.dump({"models": graph, "uses": uses}, fh, separators=(",", ":"))
    os.replace(tmp, out)
    print(f"{len(graph)} models, {len(uses)} names")


if __name__ == "__main__":
    main()
