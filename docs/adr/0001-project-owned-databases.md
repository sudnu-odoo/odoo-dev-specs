# Project databases belong to one project, and client modules are never uninstalled

A database used to be linkable to several projects, and chats picked their own auto database. As a result, a project's client modules were often missing from the database the AI actually used. Now each project database belongs to exactly one project and is only usable by that project's chats, even when two projects share the same client modules. Client modules are installed and updated but never uninstalled, because uninstalling custom modules in Odoo can leave broken data. When a consultant wants a database without them, the app creates a fresh copy instead.

Odoo runs client modules from copies, not from the consultant's folder, because each copy has the customer's business records stripped out of its data files before the AI or Odoo sees it. The copies are refreshed before every AI turn, so they are never staler than the folder.
