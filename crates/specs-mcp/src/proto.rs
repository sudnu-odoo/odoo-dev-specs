//! Prototyping: the new fields and models of a spec are really created on the local
//! database (like Studio would, as `x_` data records) just for the screenshots, then
//! removed. So "to be" screens show the new field in its real place.

use anyhow::{ensure, Result};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Field types that can be created as data (what Studio offers).
const TYPES: [&str; 12] = [
    "char",
    "text",
    "html",
    "integer",
    "float",
    "monetary",
    "boolean",
    "date",
    "datetime",
    "selection",
    "many2one",
    "many2many",
];

#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema)]
pub struct Prototype {
    /// New models, e.g. {"model": "x_approval_matrix", "label": "Approval Matrix"}.
    #[serde(default)]
    pub models: Vec<ProtoModel>,
    /// New fields, on existing models or on the new ones.
    #[serde(default)]
    pub fields: Vec<ProtoField>,
    /// New buttons on an existing form: in the header, or a smart button.
    #[serde(default)]
    pub buttons: Vec<ProtoButton>,
    /// Existing fields moved to another place on the form.
    #[serde(default)]
    pub moves: Vec<ProtoMove>,
    /// Existing columns hidden by default (optional), shown for the screenshot, e.g.
    /// {"model": "sale.order", "field": "discount"} for the order lines' Disc.%.
    #[serde(default)]
    pub shows: Vec<ProtoShow>,
}

/// Something in a view that is hidden (optional column, invisible, only for a
/// group), made visible for the screenshot, as Studio would.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ProtoShow {
    /// Model of the form or list that holds it, e.g. "sale.order".
    pub model: String,
    /// The field (or the button's name), e.g. "discount".
    pub field: String,
    /// A button rather than a field.
    #[serde(default)]
    pub button: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct ProtoMove {
    /// Model of the form, e.g. "sale.order".
    pub model: String,
    /// The existing field that moves, e.g. "client_order_ref".
    pub field: String,
    /// The form field it now comes after, e.g. "payment_term_id".
    pub after: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct ProtoButton {
    /// Model of the form, e.g. "sale.order".
    pub model: String,
    /// Text on the button, e.g. "Revise Quotation" or, for a smart button, "Revisions".
    pub label: String,
    /// Header button: the existing button it comes after, e.g. "action_confirm".
    pub after: Option<String>,
    /// A smart button (top right of the form) instead of a header button.
    #[serde(default)]
    pub smart: bool,
    /// Smart button: the example count shown, e.g. "2".
    pub value: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct ProtoModel {
    /// Technical name starting with x_, e.g. "x_approval_matrix". A screen shows its
    /// list with page "model:x_approval_matrix", a new record with "model:x_approval_matrix/new".
    pub model: String,
    /// Name the user sees, e.g. "Approval Matrix".
    pub label: String,
    /// Its real name in the module, written in the spec: e.g. "material.request" on
    /// Odoo.sh. None = the `x_` name above (Odoo Online).
    #[serde(default)]
    pub technical: Option<String>,
    /// Example records, so its list and form are not empty: values by field name, e.g.
    /// {"x_name": "MR/0001", "x_state": "Submitted", "x_project_id": "Office Design"}.
    /// A selection takes its choice's label, a many2one the related record's name, a
    /// many2many a list of names. Shown with page "model:x_name/1" (the first one).
    #[serde(default)]
    pub samples: Vec<serde_json::Map<String, serde_json::Value>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct ProtoField {
    /// Model it goes on, e.g. "sale.order" or a new "x_..." model.
    pub model: String,
    /// Technical name starting with x_, e.g. "x_delivery_deadline".
    pub name: String,
    /// Label the user sees, e.g. "Delivery Deadline".
    pub label: String,
    /// char, text, html, integer, float, monetary, boolean, date, datetime, selection,
    /// many2one or many2many.
    #[serde(rename = "type")]
    pub field_type: String,
    /// For many2one / many2many: the model it points to, e.g. "res.partner".
    pub relation: Option<String>,
    /// For selection: the choices, e.g. ["Draft", "Approved"].
    #[serde(default)]
    pub selection: Vec<String>,
    /// On an existing model: the field it is shown after on the form, e.g. "validity_date".
    pub after: Option<String>,
    /// Also show it as a list column, after this column, e.g. "date_order".
    pub list_after: Option<String>,
}

/// A field type that can be made as data.
pub fn can_make(kind: &str) -> bool {
    TYPES.contains(&kind)
}

impl Prototype {
    pub fn is_empty(&self) -> bool {
        self.models.is_empty()
            && self.fields.is_empty()
            && self.buttons.is_empty()
            && self.moves.is_empty()
            && self.shows.is_empty()
    }

    pub fn validate(&self) -> Result<()> {
        let new_models: Vec<&str> = self.models.iter().map(|m| m.model.as_str()).collect();
        for m in &self.models {
            ensure!(
                is_x_name(&m.model),
                "A new model's name starts with x_ and has only lowercase letters, digits, _ and . (not \"{}\").",
                m.model
            );
        }
        for f in &self.fields {
            ensure!(
                is_x_name(&f.name) && !f.name.contains('.'),
                "A new field's name starts with x_ and has only lowercase letters, digits and _ (not \"{}\").",
                f.name
            );
            ensure!(
                TYPES.contains(&f.field_type.as_str()),
                "Field {} has type \"{}\"; use one of: {}.",
                f.name,
                f.field_type,
                TYPES.join(", ")
            );
            if f.field_type.starts_with("many2") {
                ensure!(f.relation.is_some(), "Field {} needs `relation`.", f.name);
            }
            if f.field_type == "selection" {
                ensure!(
                    !f.selection.is_empty(),
                    "Field {} needs `selection`.",
                    f.name
                );
            }
            let on_new = new_models.contains(&f.model.as_str());
            ensure!(
                on_new || f.after.is_some() || f.list_after.is_some(),
                "Field {} is on an existing model: give `after` (the form field it is shown after) or `list_after`.",
                f.name
            );
            for name in [
                Some(&f.model),
                f.relation.as_ref(),
                f.after.as_ref(),
                f.list_after.as_ref(),
            ]
            .into_iter()
            .flatten()
            {
                ensure!(
                    name.chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '.'),
                    "\"{name}\" is not a technical name."
                );
            }
        }
        for b in &self.buttons {
            for name in [Some(&b.model), b.after.as_ref()].into_iter().flatten() {
                ensure!(
                    name.chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '.'),
                    "\"{name}\" is not a technical name."
                );
            }
        }
        for m in &self.shows {
            for name in [&m.model, &m.field] {
                ensure!(
                    !name.is_empty()
                        && name
                            .chars()
                            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '.'),
                    "\"{name}\" is not a technical name."
                );
            }
        }
        for m in &self.moves {
            for name in [&m.model, &m.field, &m.after] {
                ensure!(
                    !name.is_empty()
                        && name
                            .chars()
                            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '.'),
                    "\"{name}\" is not a technical name."
                );
            }
        }
        Ok(())
    }

    /// Script run in the logged-in Odoo page: creates everything and answers a JSON
    /// string {"pages": {"model:x_..": "/web#..."}, "undo": {...}, "error"?: "..."}.
    pub fn setup_script(&self) -> String {
        let args = serde_json::to_string(self).expect("serializable");
        SETUP_JS.replace("__ARGS__", &args)
    }

    /// Script removing what `setup_script` created, given its answer.
    pub fn undo_script(answer: &str) -> String {
        let undo = serde_json::from_str::<serde_json::Value>(answer)
            .map(|v| v["undo"].clone())
            .unwrap_or_default();
        UNDO_JS.replace("__UNDO__", &undo.to_string())
    }
}

fn is_x_name(name: &str) -> bool {
    name.len() > 2
        && name.starts_with("x_")
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '.')
}

const RPC_JS: &str = r#"
  const rpc = async (model, method, args, kwargs) => {
    const r = await fetch('/web/dataset/call_kw/' + model + '/' + method, {
      method: 'POST', headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ jsonrpc: '2.0', method: 'call',
        params: { model, method, args, kwargs: kwargs || {} } }) });
    const j = await r.json();
    if (j.error) throw new Error((j.error.data && j.error.data.message) || j.error.message);
    return j.result;
  };
"#;

const SETUP_JS: &str = r#"(async () => {
  const P = __ARGS__;
  __RPC__
  const undo = { actions: [], views: [], server: [], access: [], fields: [], models: [] };
  const esc = (t) => String(t).replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;');
  const pages = {};
  // A view type is "list" since Odoo 17 and "tree" before.
  const view = async (vals) => {
    try { return await rpc('ir.ui.view', 'create', [vals]); }
    catch (e) {
      if (vals.type !== 'list') throw e;
      return await rpc('ir.ui.view', 'create', [{ ...vals, type: 'tree',
        arch: vals.arch.replace(/^<list/, '<tree').replace(/list>$/, 'tree>') }]);
    }
  };
  try {
    for (const m of P.models) {
      const id = await rpc('ir.model', 'create', [{ name: m.label, model: m.model, state: 'manual' }]);
      undo.models.push(id);
      // Internal users may use it: "ir.model.access" until Odoo 19, "ir.access" after.
      const group = (await rpc('ir.model.data', 'search_read', [[['module', '=', 'base'],
        ['name', '=', 'group_user']]], { fields: ['res_id'] }))[0].res_id;
      try {
        undo.access.push(['ir.model.access', await rpc('ir.model.access', 'create', [{ name: 'prototype ' + m.model,
          model_id: id, group_id: group, perm_read: true, perm_write: true, perm_create: true, perm_unlink: true }])]);
      } catch (e) {
        undo.access.push(['ir.access', await rpc('ir.access', 'create', [{ name: 'prototype ' + m.model,
          model_id: id, group_id: group, operation: 'crud' }])]);
      }
    }
    for (const f of P.fields) {
      const ids = await rpc('ir.model', 'search', [[['model', '=', f.model]]]);
      if (!ids.length) throw new Error('There is no model ' + f.model + ' on this database (is its module installed?).');
      const vals = { model_id: ids[0], name: f.name, field_description: f.label, ttype: f.type, state: 'manual' };
      if (f.relation) vals.relation = f.relation;
      if (f.type === 'selection')
        vals.selection_ids = f.selection.map((s, i) => [0, 0, { value: s.toLowerCase().replace(/\W+/g, '_'), name: s, sequence: i }]);
      undo.fields.push(await rpc('ir.model.fields', 'create', [vals]));
    }
    const isNew = (model) => P.models.some((m) => m.model === model);
    const parentOf = async (model, type, what) => {
      let parents = [];
      for (const t of type === 'list' ? ['list', 'tree'] : [type]) {
        if (parents.length) break;
        try {
          parents = await rpc('ir.ui.view', 'search', [[['model', '=', model], ['type', '=', t],
            ['mode', '=', 'primary'], ['inherit_id', '=', false]]], { order: 'priority, id', limit: 1 });
        } catch (e) { /* "tree" is not a view type any more */ }
      }
      if (!parents.length) throw new Error('No ' + type + ' view of ' + model + ' to add ' + what + ' to.');
      return parents[0];
    };
    const extend = async (f, type, after) => {
      const parent = await parentOf(f.model, type, f.name);
      undo.views.push(await rpc('ir.ui.view', 'create', [{ name: 'prototype ' + f.name, model: f.model,
        inherit_id: parent, mode: 'extension', priority: 99,
        arch: '<xpath expr="' + (type === 'form'
            // A field inside a row (a date with its reminder): after the whole row,
            // so the new field gets its own line with its label.
            ? '(//field[@name=\'' + after + '\'])[1]/parent::div[parent::group] | (//field[@name=\'' + after + '\'])[1]'
            : '//field[@name=\'' + after + '\']') +
          '" position="after"><field name="' + f.name + '"' +
          (f.type === 'many2many' ? ' widget="many2many_tags"' : '') +
          (type === 'list' ? ' optional="show"' : '') + '/></xpath>' }]));
    };
    for (const f of P.fields.filter((f) => !isNew(f.model))) {
      if (f.after) await extend(f, 'form', f.after);
      if (f.list_after) await extend(f, 'list', f.list_after);
    }
    // An existing field shown somewhere else on the form.
    for (const m of P.moves) {
      undo.views.push(await rpc('ir.ui.view', 'create', [{ name: 'prototype move ' + m.field, model: m.model,
        inherit_id: await parentOf(m.model, 'form', m.field), mode: 'extension', priority: 99,
        arch: '<xpath expr="//field[@name=\'' + m.after + '\']" position="after">' +
          '<xpath expr="//field[@name=\'' + m.field + '\']" position="move"/></xpath>' }]));
    }
    // Something hidden (optional column, invisible in this status, only for a group)
    // made visible, as Studio would, in the form (and its lines) and in the list.
    for (const c of P.shows) {
      const tag = c.button ? 'button' : 'field';
      const paths = c.button
        ? [['form', '//button'], ['list', '//button']]
        : [['form', '//list//field'], ['form', '//tree//field'], ['form', '//field'], ['list', '//field']];
      for (const [type, path] of paths) {
        const lines = type === 'list' || path.startsWith('//list') || path.startsWith('//tree');
        try {
          undo.views.push(await rpc('ir.ui.view', 'create', [{ name: 'prototype show ' + c.field, model: c.model,
            inherit_id: await parentOf(c.model, type, c.field), mode: 'extension', priority: 99,
            arch: '<xpath expr="(' + path + '[@name=\'' + c.field + '\'])[1]" position="attributes">' +
              '<attribute name="invisible">False</attribute>' +
              (tag === 'field' && lines ? '<attribute name="column_invisible">False</attribute>' +
                '<attribute name="optional">show</attribute>' : '') +
              '<attribute name="groups"></attribute></xpath>' }]));
        } catch (e) { /* not in this view */ }
      }
      // Not in any view: nothing to show (the note then says the anchor is missing).
    }
    // A button does nothing: it is only there for the screenshot.
    for (const b of P.buttons.filter((b) => !isNew(b.model))) {
      const ids = await rpc('ir.model', 'search', [[['model', '=', b.model]]]);
      if (!ids.length) throw new Error('There is no model ' + b.model + ' on this database (is its module installed?).');
      const act = await rpc('ir.actions.server', 'create', [{ name: 'prototype ' + b.label, model_id: ids[0],
        state: 'code', code: 'pass' }]);
      undo.server.push(act);
      const arch = b.smart
        ? '<xpath expr="//div[@name=\'button_box\']" position="inside"><button name="' + act +
          '" type="action" class="oe_stat_button" icon="fa-files-o"><div class="o_stat_info">' +
          '<span class="o_stat_value">' + esc(b.value || '') + '</span><span class="o_stat_text">' + esc(b.label) +
          '</span></div></button></xpath>'
        : b.after
        ? '<xpath expr="(//header/button[@name=\'' + b.after + '\'])[last()]" position="after"><button name="' + act +
          '" type="action" string="' + esc(b.label) + '"/></xpath>'
        // No place given: at the end of the header's buttons.
        : '<xpath expr="//header" position="inside"><button name="' + act +
          '" type="action" string="' + esc(b.label) + '"/></xpath>';
      undo.views.push(await rpc('ir.ui.view', 'create', [{ name: 'prototype button ' + b.label, model: b.model,
        inherit_id: await parentOf(b.model, 'form', 'the button ' + b.label), mode: 'extension', priority: 99, arch }]));
    }
    for (const m of P.models) {
      const fields = [{name: 'x_name'}, ...P.fields.filter((f) => f.model === m.model)];
      // A status (a selection named x_state or x_status) is the form's status bar.
      const status = P.fields.find((f) => f.model === m.model && f.type === 'selection' && /^x_(state|status)$/.test(f.name));
      const tags = fields.map((f) => '<field name="' + f.name + '"' +
        (f.type === 'many2many' ? ' widget="many2many_tags"' : '') + '/>').join('');
      const body = fields.filter((f) => f !== status).map((f) => '<field name="' + f.name + '"' +
        (f.type === 'many2many' ? ' widget="many2many_tags"' : '') + '/>').join('');
      // Its buttons: in the header, and smart buttons top right; they do nothing.
      let header = '', box = '';
      for (const b of P.buttons.filter((b) => b.model === m.model)) {
        const act = await rpc('ir.actions.server', 'create', [{ name: 'prototype ' + b.label,
          model_id: (await rpc('ir.model', 'search', [[['model', '=', m.model]]]))[0], state: 'code', code: 'pass' }]);
        undo.server.push(act);
        if (b.smart) box += '<button name="' + act + '" type="action" class="oe_stat_button" icon="fa-files-o">' +
          '<div class="o_stat_info"><span class="o_stat_value">' + esc(b.value || '') + '</span><span class="o_stat_text">' +
          esc(b.label) + '</span></div></button>';
        else header += '<button name="' + act + '" type="action" string="' + esc(b.label) + '"' +
          (header ? '' : ' class="btn-primary"') + '/>';
      }
      if (status) header += '<field name="' + status.name + '" widget="statusbar"/>';
      undo.views.push(await view({ name: 'prototype ' + m.model + ' list', model: m.model, type: 'list',
        arch: '<list>' + tags + '</list>' }));
      undo.views.push(await view({ name: 'prototype ' + m.model + ' form', model: m.model, type: 'form',
        arch: '<form>' + (header ? '<header>' + header + '</header>' : '') + '<sheet>' +
          (box ? '<div class="oe_button_box" name="button_box">' + box + '</div>' : '') +
          '<div class="oe_title"><h1><field name="x_name"/></h1></div><group>' +
          body.replace('<field name="x_name"/>', '') + '</group></sheet></form>' }));
      const action = await rpc('ir.actions.act_window', 'create', [{ name: m.label, res_model: m.model, view_mode: 'list,form' }]);
      undo.actions.push(action);
      pages['model:' + m.model] = '/web#action=' + action + '&model=' + m.model + '&view_type=list';
      pages['model:' + m.model + '/new'] = '/web#action=' + action + '&model=' + m.model + '&view_type=form';
      // Example records, removed with the model.
      const defs = P.fields.filter((f) => f.model === m.model);
      for (const [i, sample] of (m.samples || []).entries()) {
        const vals = {};
        for (const [name, value] of Object.entries(sample)) {
          const f = defs.find((d) => d.name === name);
          const ref = async (n) => ((await rpc(f.relation, 'name_search', [], { name: String(n), limit: 1 }))[0] || [])[0];
          if (f && f.type === 'many2one') { const id = await ref(value); if (id) vals[name] = id; }
          else if (f && f.type === 'many2many') {
            const ids = [];
            for (const n of [].concat(value)) { const id = await ref(n); if (id) ids.push(id); }
            vals[name] = [[6, 0, ids]];
          } else if (f && f.type === 'selection') vals[name] = String(value).toLowerCase().replace(/\W+/g, '_');
          else vals[name] = value;
        }
        let id;
        try { id = await rpc(m.model, 'create', [vals]); }
        catch (e) { id = await rpc(m.model, 'create', [{ x_name: vals.x_name || m.label + ' ' + (i + 1) }]); }
        id = Array.isArray(id) ? id[0] : id;
        pages['model:' + m.model + '/' + (i + 1)] = '/web#action=' + action + '&model=' + m.model + '&view_type=form&id=' + id;
      }
    }
  } catch (e) {
    return JSON.stringify({ pages, undo, error: String((e && e.message) || e) + ' (on ' + location.href + ')' });
  }
  // Odoo 19+ keeps views in a browser cache it only clears for changes made through
  // its own client: clear it, or the screenshots show the views from before.
  try {
    odoo.loader.modules.get('@web/core/network/rpc').rpcBus.trigger('CLEAR-CACHES');
    await new Promise((r) => setTimeout(r, 300));
  } catch (e) { /* older Odoo: no such cache */ }
  return JSON.stringify({ pages, undo });
})()"#;

const UNDO_JS: &str = r#"(async () => {
  const U = __UNDO__ || {};
  __RPC__
  const errors = [];
  const steps = [['ir.actions.act_window', U.actions], ['ir.ui.view', U.views], ['ir.actions.server', U.server],
    ...(U.access || []).map(([model, id]) => [model, [id]]),
    ['ir.model.fields', U.fields], ['ir.model', U.models]];
  for (const [model, ids] of steps) {
    if (!ids || !ids.length) continue;
    try { await rpc(model, 'unlink', [ids.slice().reverse()]); }
    catch (e) { errors.push(String((e && e.message) || e)); }
  }
  return JSON.stringify(errors);
})()"#;

/// The scripts with the RPC helper inlined.
pub fn setup_js(p: &Prototype) -> String {
    p.setup_script().replace("__RPC__", RPC_JS)
}

pub fn undo_js(answer: &str) -> String {
    Prototype::undo_script(answer).replace("__RPC__", RPC_JS)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn field(name: &str, ty: &str) -> ProtoField {
        ProtoField {
            model: "sale.order".into(),
            name: name.into(),
            label: "L".into(),
            field_type: ty.into(),
            relation: None,
            selection: vec![],
            after: Some("validity_date".into()),
            list_after: None,
        }
    }

    #[test]
    fn a_many2many_is_shown_as_tags() {
        let js = setup_js(&Prototype::default());
        assert!(js.contains("f.type === 'many2many' ? ' widget=\"many2many_tags\"'"));
    }

    #[test]
    fn names_must_be_x_and_types_known() {
        let ok = Prototype {
            fields: vec![field("x_deadline", "date")],
            ..Default::default()
        };
        ok.validate().unwrap();
        for bad in [
            field("deadline", "date"),
            field("x_d", "json"),
            field("x_partner", "many2one"),
        ] {
            let p = Prototype {
                fields: vec![bad],
                ..Default::default()
            };
            assert!(p.validate().is_err());
        }
        let mut injected = field("x_d", "date");
        injected.after = Some("a']/..|//x[@n='".into());
        assert!(Prototype {
            fields: vec![injected],
            ..Default::default()
        }
        .validate()
        .is_err());
    }

    #[test]
    fn a_field_on_an_existing_model_says_where_it_goes() {
        let mut f = field("x_d", "date");
        f.after = None;
        let p = Prototype {
            fields: vec![f.clone()],
            ..Default::default()
        };
        assert!(p.validate().unwrap_err().to_string().contains("after"));
        f.model = "x_matrix".into();
        let p = Prototype {
            models: vec![ProtoModel {
                model: "x_matrix".into(),
                label: "Matrix".into(),
                technical: None,
                samples: vec![],
            }],
            fields: vec![f],
            ..Default::default()
        };
        p.validate().unwrap();
    }

    fn button(after: Option<&str>, smart: bool) -> ProtoButton {
        ProtoButton {
            model: "sale.order".into(),
            label: "Revise <Quotation>".into(),
            after: after.map(Into::into),
            smart,
            value: None,
        }
    }

    #[test]
    fn a_button_without_a_place_goes_at_the_end_of_the_header() {
        let p = |b| Prototype {
            buttons: vec![b],
            ..Default::default()
        };
        p(button(Some("action_confirm"), false)).validate().unwrap();
        p(button(None, true)).validate().unwrap();
        p(button(None, false)).validate().unwrap();
        assert!(setup_js(&p(button(None, false))).contains(r#"//header" position="inside"#));
        assert!(p(button(Some("x']|//y"), false)).validate().is_err());
    }

    #[test]
    fn the_browser_view_cache_is_cleared_after_setup() {
        // Odoo 19+ keeps views in the browser and only forgets them when they change
        // through its own client; the prototype changes them directly.
        let js = setup_js(&Prototype {
            fields: vec![field("x_deadline", "date")],
            ..Default::default()
        });
        assert!(js.contains("CLEAR-CACHES"));
    }

    #[test]
    fn a_new_form_field_goes_after_the_row_its_neighbour_is_in() {
        let mut f = field("x_deadline", "date");
        f.after = Some("date_planned".into());
        let js = setup_js(&Prototype {
            fields: vec![f],
            ..Default::default()
        });
        assert!(js.contains("/parent::div[parent::group] | "), "{js}");
    }

    #[test]
    fn a_moved_field_needs_technical_names() {
        let p = |field: &str| Prototype {
            moves: vec![ProtoMove {
                model: "sale.order".into(),
                field: field.into(),
                after: "payment_term_id".into(),
            }],
            ..Default::default()
        };
        p("client_order_ref").validate().unwrap();
        assert!(p("x']|//y").validate().is_err());
        assert!(setup_js(&p("client_order_ref")).contains("position=\"move\""));
    }

    #[test]
    fn button_labels_are_escaped_and_undone() {
        let js = setup_js(&Prototype {
            buttons: vec![button(Some("action_confirm"), false)],
            ..Default::default()
        });
        assert!(js.contains("Revise <Quotation>") && js.contains("esc(b.label)"));
        assert!(undo_js(r#"{"undo":{"server":[4]}}"#).contains("ir.actions.server"));
    }

    #[test]
    fn a_new_models_buttons_and_status_go_in_its_header() {
        let p: Prototype = serde_json::from_value(serde_json::json!({
            "models": [{"model": "x_request", "label": "Request"}],
            "fields": [{"model": "x_request", "name": "x_state", "label": "Status",
                "type": "selection", "selection": ["Draft", "Submitted"]}],
            "buttons": [{"model": "x_request", "label": "Submit"}],
            "shows": [{"model": "sale.order", "field": "discount"}]
        }))
        .unwrap();
        assert!(
            p.validate().is_ok(),
            "a new model's button needs no `after`"
        );
        let js = setup_js(&p);
        assert!(js.contains("widget=\"statusbar\"") && js.contains("<header>"));
        assert!(js.contains("optional") && js.contains("\"discount\""));
    }

    #[test]
    fn hidden_fields_and_buttons_are_made_visible_as_studio_would() {
        let p: Prototype = serde_json::from_value(serde_json::json!({
            "shows": [{"model": "sale.order", "field": "discount"},
                {"model": "sale.order", "field": "action_cancel", "button": true}]
        }))
        .unwrap();
        let js = setup_js(&p);
        assert!(js.contains("<attribute name=\"invisible\">False</attribute>"));
        assert!(js.contains("<attribute name=\"column_invisible\">False</attribute>"));
        assert!(js.contains("<attribute name=\"groups\"></attribute>"));
        assert!(js.contains("['form', '//button']"));
    }

    #[test]
    fn a_new_model_gets_its_example_records() {
        let p: Prototype = serde_json::from_value(serde_json::json!({
            "models": [{"model": "x_request", "label": "Request",
                "samples": [{"x_name": "MR/0001", "x_project_id": "Office Design"}]}],
            "fields": [{"model": "x_request", "name": "x_project_id", "label": "Project",
                "type": "many2one", "relation": "project.project"}]
        }))
        .unwrap();
        let js = setup_js(&p);
        assert!(js.contains("\"x_name\":\"MR/0001\""), "{js}");
        assert!(js.contains("name_search") && js.contains("'/' + (i + 1)"));
    }

    #[test]
    fn scripts_carry_the_plan_and_the_undo_list() {
        let p = Prototype {
            models: vec![],
            fields: vec![field("x_deadline", "date")],
            ..Default::default()
        };
        let js = setup_js(&p);
        assert!(js.contains("\"x_deadline\"") && js.contains("call_kw") && !js.contains("__"));
        let undo = undo_js(r#"{"pages":{},"undo":{"fields":[7],"views":[9]}}"#);
        assert!(undo.contains("\"fields\":[7]") && !undo.contains("__UNDO__"));
        // An unreadable answer undoes nothing rather than failing.
        assert!(undo_js("garbage").contains("const U = null"));
    }
}
