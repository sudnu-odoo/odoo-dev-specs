//! What a model's views hold, read from Odoo's own view definitions.

use serde_json::json;
use specs_mcp::views::catalog;

fn sale_order() -> serde_json::Value {
    json!({
        "views": {
            "form": {"arch": r#"<form>
<header>
  <button name="action_confirm" string="Confirm" type="object" invisible="state not in ('draft', 'sent')"/>
  <button name="action_cancel" type="object" string="Cancel"/>
  <button name="action_view_invoice" type="object" class="oe_stat_button"><field name="invoice_count" widget="statinfo" string="Invoices"/></button>
  <button name="action_preview" type="object"><span>Customer Preview</span></button>
  <field name="state" widget="statusbar"/>
</header>
<sheet>
  <group>
    <field name="partner_id"/>
    <field name="validity_date" invisible="state in ('sale', 'cancel')"/>
    <field name="company_id" invisible="1"/>
  </group>
  <notebook>
    <page string="Order Lines" name="order_lines">
      <field name="order_line">
        <list>
          <field name="product_id"/>
          <field name="discount" optional="hide"/>
          <field name="qty_invoiced" column_invisible="parent.state != 'sale'"/>
          <field name="display_type" column_invisible="True"/>
        </list>
      </field>
    </page>
    <page string="Other Info" name="other_information">
      <field name="client_order_ref"/>
    </page>
  </notebook>
</sheet>
</form>"#},
            "list": {"arch": r#"<list><field name="name"/><field name="amount_total" optional="show"/></list>"#}
        },
        "models": {
            "sale.order": {"fields": {
                "state": {"string": "Status", "type": "selection"},
                "partner_id": {"string": "Customer", "type": "many2one"},
                "validity_date": {"string": "Expiration", "type": "date"},
                "company_id": {"string": "Company", "type": "many2one"},
                "order_line": {"string": "Order Lines", "type": "one2many", "relation": "sale.order.line"},
                "client_order_ref": {"string": "Customer Reference", "type": "char"},
                "name": {"string": "Order Reference", "type": "char"},
                "amount_total": {"string": "Total", "type": "monetary"}
            }},
            "sale.order.line": {"fields": {
                "product_id": {"string": "Product", "type": "many2one"},
                "discount": {"string": "Disc.%", "type": "float"},
                "qty_invoiced": {"string": "Invoiced", "type": "float"},
                "display_type": {"string": "Display Type", "type": "selection"}
            }}
        }
    })
}

#[test]
fn every_field_button_tab_and_column_comes_with_its_label_and_where_it_is() {
    let text = catalog("sale.order", &sale_order(), &[]);
    for line in [
        "button:action_confirm \"Confirm\" (hidden when state not in ('draft', 'sent'))",
        "button:action_cancel \"Cancel\"",
        "button:action_view_invoice \"Invoices\"",
        "button:action_preview \"Customer Preview\"",
        "field:partner_id \"Customer\"",
        "field:validity_date \"Expiration\" (hidden when state in ('sale', 'cancel'))",
        "tab \"Other Info\"",
        "field:client_order_ref \"Customer Reference\" (tab Other Info)",
        "column:product_id \"Product\" (tab Order Lines)",
        "column:discount \"Disc.%\" (tab Order Lines; hidden column, shown only if the user adds it)",
        "column:qty_invoiced \"Invoiced\" (tab Order Lines; hidden when parent.state != 'sale')",
        "column:amount_total \"Total\"",
    ] {
        assert!(text.contains(line), "missing {line:?} in:\n{text}");
    }
    assert!(
        !text.contains("company_id"),
        "always hidden: left out\n{text}"
    );
    assert!(
        !text.contains("display_type"),
        "always hidden: left out\n{text}"
    );
}

#[test]
fn what_only_some_users_or_a_setting_show_is_listed_apart() {
    let gated = [(
        "column:discount".to_string(),
        "Discount on lines".to_string(),
    )];
    let mut views = sale_order();
    // As admin without the setting, Odoo leaves the column out of the view.
    views["views"]["form"]["arch"] = json!(views["views"]["form"]["arch"]
        .as_str()
        .unwrap()
        .replace(r#"<field name="discount" optional="hide"/>"#, ""));
    let text = catalog("sale.order", &views, &gated);
    assert!(
        text.contains("column:discount: not on the screen until the setting or access \"Discount on lines\" is on"),
        "{text}"
    );
}

#[derive(Clone, Default)]
struct Client;
impl rmcp::ClientHandler for Client {
    fn get_info(&self) -> rmcp::model::ClientConfig {
        rmcp::model::ClientConfig::default()
    }
}

/// On the real local Odoo 19 (demo data): run by hand with --ignored.
#[tokio::test]
#[ignore]
async fn real_odoo_views_list_what_the_screens_hold() {
    use odoo_runtime::runtime::{Runtime, Tools};
    use rmcp::ServiceExt;
    let session = tempfile::tempdir().unwrap();
    std::fs::write(
        session.path().join(specs_mcp::SCENE_FILE),
        r#"{"type":"excalidraw","elements":[],"files":{}}"#,
    )
    .unwrap();
    let server = specs_mcp::DiagramServer::new(session.path())
        .with_runtime(Runtime::for_app(Runtime::default_root(), Tools::default()));
    let (server_io, client_io) = tokio::io::duplex(1 << 20);
    tokio::spawn(async move { server.serve(server_io).await.unwrap().waiting().await });
    let client = Client.serve(client_io).await.unwrap();
    let started = std::time::Instant::now();
    let result = client
        .call_tool(
            rmcp::model::CallToolRequestParams::new("odoo_views").with_arguments(
                json!({"models": ["sale.order", "purchase.order"], "version": "19.0",
                    "modules": ["sale_management", "purchase"]})
                .as_object()
                .cloned()
                .unwrap(),
            ),
        )
        .await
        .unwrap();
    let text: String = result
        .content
        .iter()
        .filter_map(|c| c.as_text())
        .map(|t| t.text.clone())
        .collect();
    println!(
        "{text}\n--- {} chars in {:?}",
        text.len(),
        started.elapsed()
    );
    assert!(text.contains("button:action_confirm"), "{text}");
    assert!(
        text.contains("field:client_order_ref \"Customer Reference\" (tab Other Info)"),
        "{text}"
    );
    assert!(text.contains("column:discount"), "{text}");
}

/// On the real local Odoo 19: a new tab, a setting-gated column and a field on a form
/// with sub-forms are all on the screenshots, and admin's access is put back after.
#[tokio::test]
#[ignore]
async fn real_odoo_prototype_shows_new_tabs_setting_fields_and_main_form_fields() {
    use odoo_runtime::runtime::{Runtime, Tools};
    use rmcp::ServiceExt;
    let session = tempfile::tempdir().unwrap();
    std::fs::write(
        session.path().join(specs_mcp::SCENE_FILE),
        r#"{"type":"excalidraw","elements":[],"files":{}}"#,
    )
    .unwrap();
    let server = specs_mcp::DiagramServer::new(session.path())
        .with_runtime(Runtime::for_app(Runtime::default_root(), Tools::default()));
    let (server_io, client_io) = tokio::io::duplex(1 << 20);
    tokio::spawn(async move { server.serve(server_io).await.unwrap().waiting().await });
    let client = Client.serve(client_io).await.unwrap();
    let plan = json!({"title": "T", "need": "N", "version": "19.0", "modules": ["sale_management", "purchase"],
        "sections": [{"title": "R", "screens": [
            {"name": "quote", "page": "/odoo/sales/2", "model": "sale.order",
             "new_fields": [
                {"tab": "Approval", "label": "Approved By", "technical": "x_approved_by", "type": "many2one (res.users)"},
                {"tab": "Approval", "label": "Approved On", "technical": "x_approved_on", "type": "date"}],
             "notes": []},
            {"name": "lines", "page": "/odoo/sales/2", "model": "sale.order",
             "notes": [{"anchor": "column:discount", "lines": ["above 15% needs approval"]}]},
            {"name": "contact", "page": "/odoo/contacts/10", "model": "res.partner",
             "new_fields": [{"near": "credit_limit", "label": "Credit Hold", "technical": "x_credit_hold", "type": "boolean"}]},
            {"name": "settings", "page": "/odoo/action-purchase.action_purchase_configuration", "model": "res.config.settings",
             "new_fields": [{"near": "po_double_validation_amount", "label": "Finance Approver", "technical": "x_finance_approver", "type": "many2one (res.users)"}]}]}]});
    let started = std::time::Instant::now();
    let result = client
        .call_tool(
            rmcp::model::CallToolRequestParams::new("spec_build")
                .with_arguments(plan.as_object().cloned().unwrap()),
        )
        .await
        .unwrap();
    let text: String = result
        .content
        .iter()
        .filter_map(|c| c.as_text())
        .map(|t| t.text.clone())
        .collect();
    println!("{text}\n--- {:?}", started.elapsed());
    let map = |name: &str| {
        std::fs::read_to_string(session.path().join(format!("screenshots/{name}.json")))
            .unwrap_or_default()
    };
    let (quote, lines, contact) = (map("quote"), map("lines"), map("contact"));
    // Fields placed after one hidden with its whole block (credit limit, approval amount).
    assert!(
        map("settings").contains("x_finance_approver"),
        "finance approver not on the settings: {text}"
    );
    for name in ["x_approved_by", "x_approved_on"] {
        assert!(quote.contains(name), "{name} not on the quotation: {text}");
    }
    assert!(
        lines.contains("\"discount\""),
        "discount not on the lines: {text}"
    );
    assert!(
        contact.contains("x_credit_hold"),
        "credit hold not on the contact: {text}"
    );
    assert!(result.is_error != Some(true), "{text}");
}

/// On the real local Odoo 19: new columns on order lines and moves (in their
/// document's form) and an amount on a new model are all on the screenshots.
#[tokio::test]
#[ignore]
async fn real_odoo_prototype_adds_line_columns_and_amounts_on_new_models() {
    use odoo_runtime::runtime::{Runtime, Tools};
    use rmcp::ServiceExt;
    let session = tempfile::tempdir().unwrap();
    std::fs::write(
        session.path().join(specs_mcp::SCENE_FILE),
        r#"{"type":"excalidraw","elements":[],"files":{}}"#,
    )
    .unwrap();
    let server = specs_mcp::DiagramServer::new(session.path())
        .with_runtime(Runtime::for_app(Runtime::default_root(), Tools::default()));
    let (server_io, client_io) = tokio::io::duplex(1 << 20);
    tokio::spawn(async move { server.serve(server_io).await.unwrap().waiting().await });
    let client = Client.serve(client_io).await.unwrap();
    let plan = json!({"title": "T", "need": "N", "version": "19.0", "modules": ["sale_management", "stock"],
        "prototype": {"models": [{"model": "x_advance", "label": "Advance",
            "samples": [{"x_name": "ADV/1", "x_amount": 500}]}],
            "fields": [{"model": "x_advance", "name": "x_amount", "label": "Amount", "type": "monetary"}]},
        "sections": [{"title": "R", "screens": [
            {"name": "quote", "page": "/odoo/sales/2", "model": "sale.order",
             "new_fields": [{"near": "price_unit", "label": "Disc 1", "technical": "x_disc_1", "type": "float on sale.order.line"}]},
            {"name": "picking", "page": "/odoo/inventory/receipts/1", "model": "stock.picking",
             "new_fields": [{"near": "quantity", "label": "On Hand", "technical": "x_on_hand", "type": "float on stock.move"}]},
            {"name": "advance", "page": "model:x_advance/1", "model": "x_advance"}]}]});
    let started = std::time::Instant::now();
    let result = client
        .call_tool(
            rmcp::model::CallToolRequestParams::new("spec_build")
                .with_arguments(plan.as_object().cloned().unwrap()),
        )
        .await
        .unwrap();
    let text: String = result
        .content
        .iter()
        .filter_map(|c| c.as_text())
        .map(|t| t.text.clone())
        .collect();
    println!("{text}\n--- {:?}", started.elapsed());
    let map = |name: &str| {
        std::fs::read_to_string(session.path().join(format!("screenshots/{name}.json")))
            .unwrap_or_default()
    };
    for (shot, name) in [
        ("quote", "x_disc_1"),
        ("picking", "x_on_hand"),
        ("advance", "x_amount"),
    ] {
        assert!(map(shot).contains(name), "{name} not on {shot}: {text}");
    }
    assert!(result.is_error != Some(true), "{text}");
}
