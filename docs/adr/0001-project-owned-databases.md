# Project databases belong to one project, and client modules are never uninstalled

A database used to be linkable to several projects, and chats picked their own auto database. As a result, a project's client modules were often missing from the database the AI actually used. Now each project database belongs to exactly one project and is only usable by that project's chats, even when two projects share the same client modules. Client modules are installed and updated but never uninstalled, because uninstalling custom modules in Odoo can leave broken data. When a consultant wants a database without them, the app creates a fresh copy instead.

A database is made only when needed: when the AI first uses Odoo in a chat, or when the consultant clicks New. Creating a project or adding client modules never makes one. Client modules are installed when they are added, on the databases that get them. Changed modules are updated only when the consultant asks, never before an AI reply, so a slow Odoo update never delays a chat by surprise.

Odoo runs client modules and Studio exports straight from where they are, exactly as given. They are code, not customer data (confirmed with management, December 2026), so nothing is copied or stripped.

Databases outside projects can get client modules and Studio customizations too, with the same flow and module states. This reverses an earlier rule that only project databases could be customized, because consultants also prototype on loose databases. Such a database keeps its customizations in a hidden store of its own, not in any project, so it still belongs to no project.
