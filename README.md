<p align="center">
  <img src="docs/logo.png" width="96" alt="">
</p>

<h1 align="center">Odoo Dev Specs</h1>

**Turn an Odoo requirement into a visual development specification.**

Describe what your client needs in a chat. The assistant checks how Odoo
already works, opens the relevant screens in a local demo database, and
builds an editable specification with screenshots, annotations, business
rules, and test cases. You review it and share it with the development team.

For example: _“Add a delivery deadline to quotations, show it in the list,
and print it on the quotation PDF.”_ The result shows the screens that need
to change, where the new field belongs, and how the finished feature should
behave.

<p align="center">
  <img src="docs/screenshots/app.png" width="1100" alt="The updated Odoo Dev Specs app with a requirement conversation beside an editable Excalidraw specification built on Odoo screenshots">
</p>

## How it works

1. **Give the project some context.** Create a project for your client and
   a session for each feature. Add shared instructions, reference files, an
   Odoo Studio export, or a local folder of custom modules when needed.
2. **Choose the client's Odoo version and hosting.** The assistant uses
   that version's source code—the files that define Odoo's existing
   features, screens, and behavior. It looks for standard functionality
   before proposing development, taking Odoo Online or Odoo.sh constraints
   into account.
3. **Use real Odoo screens as the starting point.** The app runs Odoo on
   your computer from that source code. Local databases can contain the
   apps and demo records needed for the feature. Pick a database for the
   session, or let the app choose or create one for the selected version.
4. **Discuss the requirement and build the spec.** Your chosen AI
   assistant reads relevant code and uses tools to capture Odoo screens and
   add fields, arrows, notes, rules, and test cases to the drawing. You can
   answer its questions or ask it to revise the result.
5. **Review and share.** The drawing opens in Excalidraw, a visual editor
   built into the app. Edit it by hand, open it in a separate window, or
   export a PNG or `.excalidraw` file for your team.

The four main pieces have different jobs:

| Piece                   | What it contributes                                                                                                                              |
| ----------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------ |
| **Odoo source code**    | A reference for what the selected Odoo version supports and how it works. Use an existing checkout or download a version during setup.           |
| **Local Odoo database** | A working Odoo environment for exploring screens and taking screenshots with demo data.                                                          |
| **AI assistant**        | Helps clarify the requirement, inspect the code, and write and draw the specification through your connected Claude Code or Antigravity service. |
| **Excalidraw**          | The editable canvas holding the screenshots and proposed changes.                                                                                |

## Workspace features

- **Projects and sessions:** keep each client's work together, pin useful
  items, and drag projects or sessions into your preferred order. Opening an
  item keeps its position; a newly created project starts at the top.
- **Shared project context:** manage instructions, files, assistant memory,
  Studio exports, and custom module folders from the project page.
- **Database management:** search by name, app, or database ID; filter by
  version or status; sort and browse 20 databases per page. Open, stop,
  rename, duplicate, reset, or delete a database from the same workspace.
- **Model choice:** use your connected Claude Code or Antigravity models
  and the available reasoning effort settings.
- **Setup and source management:** detect existing Odoo source folders or
  download versions from GitHub. Manage downloaded versions later in
  Settings; Enterprise requires repository access.
- **Editable drawings:** switch between the conversation and specification,
  review them side by side, and export the result.

<p align="center">
  <img src="docs/screenshots/databases.png" width="1000" alt="The updated database manager with search, version and status filters, sorting, and compact database rows">
</p>

## Install

**You need:**

- Ubuntu 22.04 or 24.04, 64-bit, with admin rights (you type your password
  once during the setup).
- Odoo's source code on your computer, e.g. the worktrees odev makes. (Or
  download versions from GitHub during setup or in Settings; Enterprise
  needs a GitHub account with access.)
- An AI assistant installed on your computer: [Claude
  Code](https://code.claude.com/docs) or Antigravity.
- About 2 GB of free space for each Odoo version.

Then:

1. Go to the [latest release](../../releases/latest) and download the file
   ending in **`.deb`**.
2. Double-click it and choose **Install** in App Center. If App Center
   won't open it, run this in a terminal from your Downloads folder:
   ```bash
   sudo apt install ./odoo-dev-specs_*.deb
   ```
3. Open **Odoo Dev Specs** from your apps. The setup opens by itself.

### The first setup

<p align="center">
  <img src="docs/screenshots/setup.png" width="900" alt="The current first-run setup with detected tools, Odoo source folders, an AI assistant, and the source download option">
</p>

Click **Set up everything**:

1. **Tools**: Ubuntu asks for your password once. The app installs and
   starts what is missing (PostgreSQL, Python, Git, Chrome) and creates your
   database user.
2. **Odoo source**: the app shows the versions it found on your computer
   (odev's worktrees and the usual folders) and uses them where they are:
   your folders are never changed. You can also choose an existing folder.
   Nothing found? Open **Download Odoo source** in the setup, connect GitHub,
   and choose your version and editions. Progress and retries stay in the setup.
   These controls are also available later in **Settings → Odoo versions**.
3. **AI assistant**: click **Log in** if you are not logged in yet. A window
   opens for it.

Open the setup again any time from **Settings → General → Open setup**.

## Using it

1. Click **+** next to **Projects** in the sidebar and name the project
   after your client. The new project opens immediately at the top of the
   project list. Click **New session** to start a feature specification.
2. Choose where the client's Odoo runs under the message box: **Odoo
   Online** (the latest version is picked for you) or **Odoo.sh** and its
   version. New sessions of the same client start with the same choice.
3. Describe the feature in the chat, for example: _"On quotations, add a
   Delivery deadline date next to the Expiration date, and show it as a
   column in the quotations list."_
4. The assistant asks what is unclear. If part of it can't be done that way
   on the client's hosting, it tells you why and suggests the Odoo way;
   otherwise it draws the spec. Click **Spec** (or press **Ctrl+B**) to
   show the canvas beside the chat. Edit it there, or ask the assistant to
   change it.

Under the message box:

| Chip         | What it does                                                                                                                                                                                                                                              |
| ------------ | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **Model**    | Pick the AI service, then the model, and for Claude the effort (Low to Max). A session keeps the AI service of its first message.                                                                                                                         |
| **Hosting**  | Where the client's Odoo runs and its version: _Odoo Online · 19.2_ or _Odoo.sh · 19.0_.                                                                                                                                                                   |
| **Database** | The Odoo database this session's screenshots use, of the session's version: **Automatic** (an existing one, or a new `db-19-1` if there is none), one of yours, or **New database…**. **Open** opens it in your browser (user `admin`, password `admin`). |

Under it, with Claude, your 5-hour and weekly limits; click them for when
they reset. (Antigravity doesn't publish its usage, so nothing shows there.)

Use **Databases** in the sidebar to find and manage your local databases.
Search by name, app, or database ID; filter by Odoo version and running
status; or sort by recent use, name, or version. Large lists are split into
pages of 20. **New database** suggests a name like `db-19-3`; **⋯** has
Rename, Duplicate, Reset to fresh, and Delete.

**Settings** (⚙ in the sidebar):

| Page              | What you can change                                                                                                                                                             |
| ----------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **General**       | The Odoo version and demo data for new databases, the app's theme (Light, Dark or System), text size, and **Open setup**.                                                       |
| **Odoo versions** | Review downloaded versions, update or remove them, and download another version from GitHub. Connect GitHub first if needed. To choose an existing source folder, reopen setup. |
| **AI services**   | Which AI services are connected, and **Log in** for the others.                                                                                                                 |

## Updates

When a new version is out, a banner at the top says so. Click **What's new**
to see what changed, then **Update now**: Ubuntu asks for your password and
the app restarts on the new version.

To remove the app, run `sudo apt remove odoo-dev-specs`. Your specs stay in
`~/OdooSpecs`, and the Odoo sources and databases in
`~/.local/share/odoo-dev-specs` (delete the databases from the **Databases**
page first if you want them gone).

## Your files and AI services

- **Local Odoo:** screenshots are taken from databases on your computer.
  Create them with demo data to illustrate requirements; the app does not
  offer a client-backup import workflow.
- **AI services:** messages, relevant Odoo code, screenshots, and project
  reference material can be processed by the AI service you choose through
  Claude Code or Antigravity. What you type or attach can include client
  information, so choose reference material accordingly.
- **Saved work:** projects, conversations, drawings, and their files live
  under `~/OdooSpecs/`. You can export drawings as PNG or `.excalidraw`.
- **Other downloads:** setup may download system tools and Odoo source.
  GitHub is also used for app update checks and source updates. Existing
  source folders you link are used in place and are not updated by the app.

<details>
<summary><b>Build it yourself</b></summary>

You need Rust, Node.js 22 and Tauri's system libraries:

```bash
sudo apt install libwebkit2gtk-4.1-dev libsoup-3.0-dev libjavascriptcoregtk-4.1-dev \
  librsvg2-dev libxdo-dev libssl-dev libayatana-appindicator3-dev patchelf
cargo install tauri-cli --version "^2" --locked
```

```bash
make install    # UI dependencies
make dev        # run the app with live reload
make check      # format, lint, type check, unit and integration tests
make test-live  # end to end with the real Claude Code, Antigravity and Odoo (costs a few cents)
make build      # target/release/bundle/deb/*.deb
```

**CI/CD.** Every push and pull request runs `make check`. Every push to
`main` (or `master`) that passes is released automatically: the version goes
up by one patch (`0.1.4` → `0.1.5`), or put `[minor]` or `[major]` in a
commit message for a bigger step. The `.deb` is built on Ubuntu 22.04, so it
installs on 22.04 and 24.04. The release notes are the commit titles since
the last release, and they're what the app shows as "What's new".

</details>

<details>
<summary><b>Architecture and local files</b></summary>

| Path                   | What                                                                                                                                |
| ---------------------- | ----------------------------------------------------------------------------------------------------------------------------------- |
| `src-tauri/`           | The desktop app (Rust): commands, the first-run setup, updates                                                                      |
| `crates/specs-core/`   | Sessions on disk, the AI CLIs (Claude Code, Antigravity), the spec-writing instructions (`spec_skill.md`)                           |
| `crates/specs-mcp/`    | The assistant's tools: drawing on the diagram, and Odoo screenshots with a map of what is on them, so notes point at fields by name |
| `crates/excalidraw/`   | Reading and editing `.excalidraw` documents                                                                                         |
| `crates/odoo-runtime/` | Local Odoo: system checks and the install script, Odoo sources, Python environments, databases, servers                             |
| `ui/`                  | The interface (React + TypeScript): sidebar, chat, Excalidraw canvas, setup, Databases, Settings                                    |

Odoo runs straight from its source with `odoo-bin`, one server per database,
on a free port; servers stop when the app closes. Everything lives in
`~/.local/share/odoo-dev-specs/runtime/`:

| Folder                                           | What                                                                                                                                                        |
| ------------------------------------------------ | ----------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `sources/repos/odoo`, `sources/repos/enterprise` | One shared Git repository per edition, like odev's, but holding only the latest commit of each version used (no history: a few hundred MB instead of 17 GB) |
| `sources/<version>/odoo`, `…/enterprise`         | A worktree per version (`19.0`, `saas-19.2`…), or a link to a folder you chose                                                                              |
| `venvs/<version>`                                | The version's Python environment                                                                                                                            |
| `ssh/`                                           | The app's own SSH key, used only by the app's Git commands (your `~/.ssh` and its config are ignored)                                                       |
| `data/`, `state/`                                | Filestores; the running servers and the database list                                                                                                       |

The app only lists or deletes PostgreSQL databases whose name starts with
`specs_`.

The assistant runs with read-only tools (read and search the Odoo source),
without your personal Claude settings or hooks, plus the diagram and
screenshot tools of the session.

</details>
