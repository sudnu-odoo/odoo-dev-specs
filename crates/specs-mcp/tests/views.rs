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
