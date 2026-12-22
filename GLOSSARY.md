# Odoo Dev Specs

A desktop app where functional consultants write Odoo specs with an AI that can look at a real local Odoo database.

## Language

### Projects and databases

**Project**:
The workspace for one client, holding its chats, files, client modules, Studio customizations and project databases.
_Avoid_: Workspace, client folder

**Chat**:
One conversation with the AI, inside a project or on its own.
_Avoid_: Session, conversation, thread

**Project database**:
A local Odoo database that belongs to exactly one project and can only be used by that project's chats.
_Avoid_: Linked database, shared database

**Default database**:
The project database that new chats in the project use.
_Avoid_: Main database, primary database

**Standard database**:
A database with no client modules or Studio customizations installed.
_Avoid_: Clean database, vanilla database

### Client customizations

**Client modules**:
The client's custom Odoo modules, either from folders added to a project or uploaded as files.
_Avoid_: Custom addons, extra addons

**Studio customizations**:
The client's Odoo Studio export, imported into a project.
_Avoid_: Studio import, Studio module

### Module states

**Up to date**:
A client module installed on a database and matching the project's copy.

**Update ready**:
A client module installed on a database whose files changed after it was installed.
_Avoid_: Outdated, stale

**Not installed**:
A client module in the project that is not installed on that database.
_Avoid_: Missing

**Can't install**:
A client module that cannot be installed on that database, for example because of a missing dependency or a different Odoo version.
_Avoid_: Failed, broken

**Removed from folder**:
A client module still installed on a database but no longer in the project.
_Avoid_: Obsolete, orphan
