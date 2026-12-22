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
The project database a chat in the project uses when the AI first needs Odoo.
_Avoid_: Main database, primary database

**Database outside projects**:
A local Odoo database that belongs to no project. Chats outside projects use it, and it can get its own client modules and Studio customizations.
_Avoid_: Loose database, auto database

**Standard database**:
A database with no client modules or Studio customizations installed.
_Avoid_: Clean database, vanilla database

### Client customizations

**Client modules**:
The client's custom Odoo modules, either from folders or uploaded as files, added to a project or to a database outside projects. Installed exactly as given.
_Avoid_: Custom addons, extra addons

**Studio customizations**:
The client's Odoo Studio export, imported into a project or a database outside projects. Installed exactly as given.
_Avoid_: Studio import, Studio module

### Module states

**Up to date**:
A client module installed on a database and matching its files.

**Update ready**:
A client module installed on a database whose files changed after it was installed. It is updated only when the consultant asks.
_Avoid_: Outdated, stale

**Not installed**:
A client module that the database should get but that is not installed on it yet.
_Avoid_: Missing

**Can't install**:
A client module that cannot be installed on that database, for example because of a missing dependency or a different Odoo version.
_Avoid_: Failed, broken

**Removed from folder**:
A client module still installed on a database but no longer among the client modules.
_Avoid_: Obsolete, orphan
