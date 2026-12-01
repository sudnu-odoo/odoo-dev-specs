# Spec patterns for less common requests

Read this when the request is about a setting, access rights, a printed document (PDF),
a report, or when reports are attached.

## How they are shown

- A new setting: its screenshot with the field outlined and a note on what checked and unchecked do; then one case per value.
- Access rights: the field or setting that drives the rule, the groups as a list ("Hide: all users; Read and edit: Accounting / Administrator"), and the result as a given user (the list showing only what they can see). Then the other screens that follow the same rule.
- PDF: today's PDF (page "/report/html/<report>/<id>") with each change as a note on the spot: label, source field and model; a computed value gets its formula. Rules for the whole document (date format, languages, pagination) go once in the section text.
- A report or list (financial, analysis, export): the source field outlined on its form, linked to where it appears in the report; a new report: the closest screen or its menu, with a note listing each column and where it comes from.

## Attached reports

When a message lists attached reports, the person wants the client's document mapped onto Odoo's standard report:
1. Read the attached `.md` (the report's text, page by page, in its original columns; personal data is replaced by [email], [amount] and the like). Look at its layout picture only for where blocks sit: its words are unreadable on purpose.
2. Find the standard Odoo report for that document in the source (its `ir.actions.report`, e.g. the quotation is `sale.report_saleorder`), and take a screenshot of it on the local Odoo with page "/report/html/<report>/<record id>".
3. Compare them field by field: what the standard report already prints (often under another label), what is missing, and where the client wants it. Prefer what Odoo already has (a field, a setting, the report's options) over new development.
4. Draw it like any report change: the standard report's screenshot with a note for each difference ("Client prints PO Number here: standard field Customer Reference, already printed as Your Reference"). Never copy the client's data into the spec: not their names, numbers or references, also not in test cases; use made-up examples (e.g. "PO-12345").


## Lessons from past specs

- "Empty setting = no restriction" is a clean way to keep head-office users seeing everything.
- Default-type settings (e.g. a user's default warehouse) must stay consistent with a new restriction: add a constraint and a test case.
- Restricting by warehouse with record rules covers: warehouse, location (no warehouse OR allowed), operation type, quant, transfer and move (source OR destination allowed).
- Hiding cost or sales price: check products, pricelists, vendor pricelists, order lines and totals, analysis reports, partner totals, move lines, invoices (may need a record-level block), PDFs, chatter tracking, pivot measures, and list actions (e.g. the price list report).
- Check before calling something a leak: custom Group By does not offer float / monetary fields. Some fixes are configuration, not development: removing the Export right (Allow Export group; check the groups that imply it). Typical accepted SaaS limitations: custom filter, pivot measures, records readable by URL through existing access rights, chatter tracking.
