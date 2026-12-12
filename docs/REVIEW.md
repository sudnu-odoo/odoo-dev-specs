# Rust review — 2026-12-12

Scope: `crates/specs-mcp`, `crates/specs-core`, `crates/odoo-runtime`, `crates/excalidraw`, `src-tauri`.
Lens: *Clean Code* (CC), *A Philosophy of Software Design* (APOSD), *Refactoring* (RF), *The Pragmatic Programmer* (PP); `AGENTS.md` wins on conflict (no single-impl traits, no service layers, thin Tauri commands, Tauri-free crates).
Line numbers are from `main` at `6233019`.

Two passes: pass 1 verified an earlier list and added N-items; pass 2 read every non-test `.rs` file again with the Clean Code lens and audited comments (T = src-tauri, R = odoo-runtime + excalidraw, C = specs-core, M = specs-mcp). Limit: `specs-mcp/src/plan.rs` was read in part in pass 2 (outline, comments and ~1,100 lines); the rest was covered by pass 1 only.

## Findings

Severity: **bug** = wrong behaviour or data loss reachable today; **design** = change cost / hidden coupling; **minor** = local cleanup.

| ID | Sev | Status | Where | Principle | Problem | Proposed change | Effort | Risk |
|---|---|---|---|---|---|---|---|---|
| 1 | bug | CONFIRMED (broader) | odoo-runtime/src/runtime.rs:447-475, 501-510; runtime/databases.rs:275-291 | PP resource ownership; shared state explicit | `servers.json` is loaded at :451, minutes of venv/spawn later saved at :475; only a per-version setup lock. Two versions starting at once, or `stop_database`/`stop_all` (no lock at all), overwrite each other → untracked live Odoo processes. | Generalise `edit_catalog` (databases.rs:683-698) into a private locked JSON edit and add `edit_state(\|s\| …)` on `state/servers.lock`; insert after spawn, remove in stop paths. | S | Low |
| 2 | bug | CONFIRMED | runtime.rs:477-492, setup lock :447, `START_TIMEOUT` :44 | PP release on failure paths | On timeout or early exit, the entry stays saved and the `Child` is dropped without `killpg`; the process group keeps running untracked. The setup lock is held through the 600 s wait, blocking every DB op for that version. | Guard that kills the group and removes the entry on drop, disarmed on success; release the setup lock after spawn+record. | S-M | Med (waiters must poll a recorded-not-ready entry) |
| 3a | bug | PARTLY | specs-core/src/chat.rs:110 | APOSD information hiding; PP don't parse own output | Memory write / project read grants depend on `text.contains("[Project context")` over the full prompt (incl. user text). If context load fails, grants silently vanish; user text can fake it. | Grant when `project_context::prompt` returned `Some`, not by searching text. | S | Low |
| 3b | design | PARTLY | chat.rs:54-61 (`with_project`), :49 (`with_hosting`) | APOSD hidden coupling | `with_project` splits on the first `"\n\n"`, working only because `with_hosting` writes `"{line}\n\n{text}"`. Not a live bug. | One `Prompt { hosting, project, text }` with `render()`. | S | Low |
| 3c | bug | CONFIRMED | project_context.rs:568-569 | PP keep diagnostic context | `read(..).ok()?` / `dir(..).ok()?`: a corrupt context file silently drops instructions, modules and memory access. | Return `Result<Option<String>>`; surface as warning event. | S | Low |
| 4 | bug | CONFIRMED (broader) | src-tauri/src/commands/sessions.rs:67-72 (`delete_session`), :168-174 (`set_session_database`); projects.rs:29-38 (`delete_project`); registration chat.rs:86-92 | PP temporal coupling / ownership | Check `running`, drop lock, then act: a turn can start between. `delete_project` lists sessions before checking; `move_session`/`rename_session` don't check at all. | `running` holds an enum (`Turn(cancel)` / `Busy`); a reserve helper inserts ids under one lock and returns a guard removed on drop, held across the blocking work. | M | Med |
| 5 | bug | CONFIRMED | runtime/databases.rs:218-233, catalog edit :242 | PP release on failure paths | `CREATE DATABASE … TEMPLATE` then filestore copy fails → orphan Postgres DB + partial filestore, later shown as an "Auto" database. Same if the catalog edit fails. | On error after CREATE: `dropdb --if-exists`, remove the filestore copy. | S | Low |
| 6 | bug | CONFIRMED | chat.rs:93 (addons), :99 (database); project_context.rs:306, :350; workspace.rs:217 | PP fail visibly | `let _ =` hides module sync and project DB link failures (AI reads stale modules / wrong DB). `remove_dir_all(to)` ignored before copy → stale files survive merge. Pinned flag may survive project delete. | Warn via `ChatEvent`/log for the chat ones; ignore only `NotFound` for removes. | S | Low |
| 7a | design | CONFIRMED | workspace.rs:45 (`provider: String`), :71/:328 (`HOSTINGS`); models.rs:95-100 (`EFFORTS`); chat.rs:41,44; sessions.rs `create_session(…, "claude")`; setup.rs:112,233,286,361 (task keys) | RF primitive obsession | Provider/hosting/effort/task keys are strings with membership checks; `Provider` enum exists but not at the storage boundary. | Serde enums `Provider`, `Hosting`, `Effort` in `SessionMeta` and IPC; `TaskKey` enum with `Display`. | M | Med (stored JSON + TS types must match) |
| 7b | design | CONFIRMED | 9 version parsers: runtime.rs:120-125, :181; workspace.rs:464-472; sources.rs:94-104, :107-113, :193-204; databases.rs:88-99, :629, :701; setup.rs:576 | PP DRY | Odoo version parsed/compared as strings in 9 places with different rules (`saas-18.2` → empty version in `version_from_name`). | `OdooVersion` in odoo-runtime (`FromStr`, `Display`, `Ord`, `is_saas`, `major`); specs-core reuses it. | M | Med |
| 7c | design | PARTLY | anchors.rs:58, plan.rs:388, :591 (parse — 3, not 4); built at plan.rs:1326, :1715, views.rs:145 | RF primitive obsession | `kind:name` anchors split/joined by hand in 6 places. | `Anchor { kind, name }` with `FromStr`/`Display` in anchors.rs. | S | Low |
| 7d | design | CONFIRMED | lib.rs:772; browser.rs:478, :515; plan.rs:976, :1481; anchors.rs:86, :162; JS in browser.rs:78 | RF type codes; PP DRY | `Element.kind` string codes, spelled separately in Rust and embedded JS. | Serde `Kind` enum with `#[serde(other)] Unknown`; inject names into JS from one list. | M | Low |
| 7e | design | CONFIRMED | plan.rs:951 `type Rect=(f64,f64,f64,f64)` and ~15 uses; excalidraw lib.rs:647, :696 | RF introduce value object | Tuple rects though `anchors::Area` exists. | Make `Area` the rect type (in excalidraw, re-used by specs-mcp) with `center/intersects/contains`. | M | Low (pure refactor; geometry tests) |
| 8a | design | CONFIRMED | specs-mcp/src/lib.rs:747-751 (parse) vs :665-668 (format) | PP don't parse own output | `header.split(". Place")` recovers the database name from text `shoot` wrote; rewording breaks it silently. | `shoot` returns a struct (version, database, chosen); text rendered from it. | S | Low |
| 8b | bug | CONFIRMED | encode runtime.rs:134-171; decode databases.rs:83-85, :88-99, :536 | PP DRY; APOSD information hiding | DB flags encoded in names, decoded three ways: `contains("_ee_")` false-positives on module names; hashed long names lose suffixes; saas versions decode empty. | One `DbName` encode/decode next to `database_name`; prefer catalog data over parsing; round-trip tests. | S | Low |
| 9a | design | CONFIRMED | src-tauri/src/setup.rs:392-456 (`setup_report`), :459 (`redact`), :515-525 (gh script), :576 (latest saas), :636 (`run_as_root`) | AGENTS thin commands; PP orthogonality | Business rules live in the Tauri layer, untested by crate tests. | Move report, redact, latest-saas rule, gh script, elevation into odoo-runtime (`system`/`setup`). Tauri keeps tasks + events. | M | Low |
| 9b | design | CONFIRMED | specs-core/src/claude/guides.rs; chat.rs:20 (`ClaudeConfig`), :82, :133-158; turn.rs:26 | APOSD names reveal abstractions | Provider-neutral guides under `claude/`; `ClaudeConfig` carries a `provider` and serves Antigravity too. | Move to `specs-core/src/guides.rs`; rename to `AssistantConfig`. | S | Low |
| 9c | design | CONFIRMED | doctor.rs:84, :143-170 vs system.rs:159-209, :220, :488-530; probe built in src-tauri/environment.rs:24-45 | PP DRY | Two Postgres/python/git probes with different verdicts and wording. | `system::report` is the single source; doctor keeps only AI CLI/Chrome/sources. | M | Med (UI depends on both reports) |
| 10a | design | CONFIRMED | specs-mcp/src/plan.rs (2284 lines): `Builder` :1103-1140, `screen` :1307-1682 (~376), `link` :1737-2018 (~282), `check_layout` :2019-2156 | APOSD split by responsibility; RF extract | Schema, validation/heal, layout and geometry in one file; `Builder` has 13 mixed fields. | Plain modules `plan/{schema,geometry,layout,notes}.rs`; split `screen` and `link` into named steps. No traits. | L | Med (layout regressions — rely on bench + plan tests) |
| 10b | design | CONFIRMED | specs-core/src/chat.rs:71-212; src-tauri/src/commands/chat.rs:31-126 | RF long function; AGENTS thin commands | `send_message` does transcript, guides, addon sync, builds a `Runtime` inline, prompt, permissions, provider dispatch, persistence. Tauri side formats attachments and persists provider. | Core: `prepare_context` → `build_invocation` → `run_and_record`; move attachment text + `set_provider` into core. | M | Med |
| 11a | minor | CONFIRMED | runtime.rs:395; databases.rs:219, 507, 555, 579, 597; `installed_apps`/`installed_modules` :577-611 | PP DRY | psql call pattern 6x; two near-identical queries. | `fn psql(&self, db, sql) -> Result<Vec<String>>`. | S | Low |
| 11b | bug-ish design | CONFIRMED | runtime.rs:291, 295, 321-338 vs sources.rs:222-228 | PP DRY | Source paths built twice; `source_dirs` uses a different readiness rule than `source_state` (can list an enterprise folder considered Missing). | Derive from `source_path` + `source_state`. | S | Low |
| 11c | minor | CONFIRMED | excalidraw/src/lib.rs:207-244, 327-370, 391-450 | RF consolidate duplicates | 3 arrow builders, two near line-for-line copies; bind+bump block copied. | Private `arrow(path, color, start, end, rounded)` + `bind`. | S | Low |
| 11d | minor | CONFIRMED | src-tauri/src/setup.rs:221-279 vs 282-337 | PP DRY | `install_tools` / `repair_postgres` identical except script/messages; "success = no failing requirement" rule copied. | `system::apply_and_verify` in odoo-runtime + one private task runner. | S | Low |
| 11e | minor | CONFIRMED | ~14 `.await.map_err(\|e\| e.to_string())`: commands/mod.rs:29, databases.rs, providers.rs, chat.rs:145, setup.rs (10x), update.rs:118,138; `user_error` mod.rs:18-20 | PP DRY; keep diagnostic context | JoinError mapping repeated; `to_string()` vs `{e:#}` mixed, losing anyhow context in some paths. | One `blocking(f)` helper and one error-formatting policy. | S | Low |
| 11f | minor | PARTLY | models.rs:67-72, :95; antigravity/command.rs:62 | PP DRY | Effort knowledge in 3 places (efforts list, model ids with suffixes, suffix list). | Per-model effort field in the `models()` table. | S | Low |
| 11g | bug | CONFIRMED | workspace.rs:273-276 `session_dir(_project, id)`; used in chat.rs:92-112 | APOSD define errors away | `_project` ignored for locating the session but trusted for context, memory write access and DB link → after `move_session` a stale UI project gives the AI the old project's context and memory file. | Derive the project from the session's folder in core; drop the parameter. | M (signature churn) | Med |
| 12 | bug | CONFIRMED | settings.rs:9, 14, 19, 25 (`check_environment` runs processes); setup.rs:202, 339, 352, 511 (`ssh-keygen`), 621 | AGENTS off UI thread | Sync commands do fs/process work on the main thread. | Make async + `blocking` helper (11e). | S | Low |
| N1 | bug | NEW | odoo-runtime/src/runtime.rs:569-574 `load_state` | PP fail visibly | Corrupt/unreadable `servers.json` → empty state; next save erases every entry, orphaning servers. | Ignore only NotFound; propagate the rest (fits with 1). | S | Low |
| N2 | bug | NEW | runtime/databases.rs:287-291 `stop_database` | PP resource ownership | SIGTERM only, no SIGKILL; entry removed before process is dead → `duplicate`/`reset` fail with "database is being accessed". | Escalate to SIGKILL; remove entry once dead. | S | Low |
| N3 | bug | NEW | runtime.rs:435-438; databases.rs:489-497 | PP shared state explicit | `delete_database` takes no setup lock; can drop a DB during `ensure_database`/install in another process. | Take `setup_lock(version)`. | S | Low |
| N4 | bug | NEW | src-tauri/src/lib.rs:50 → runtime.rs:501-510 | PP resource ownership | `stop_all` at app exit kills servers started by the MCP/screenshot process sharing the folder, then saves an empty state unlocked. | With `edit_state`, kill/remove only entries this process owns (record owner pid). | S | Med |
| N5 | design | NEW | sources.rs:535-541 `version_running` | PP DRY | Re-reads state per DB and matches version via catalog only; uncatalogued running DB → `update_if_stale` may rewrite sources under a live server. | Load once; use `DbName` decode as fallback (8b). | S | Low |
| N6 | bug | NEW | specs-core/src/chat.rs:92-103; turn.rs:87-94 | AGENTS off async workers | Async `send_message` does recursive module copies and DB lookups on a tokio worker. | `spawn_blocking` around context preparation. | S | Low |
| N7 | bug | NEW | project_context.rs:298, 302-307, 345-352 | PP release on failure | A failing `copy_module` leaves a partial tree; `addons()` returns at the first `?`, skipping orphan cleanup; the error is discarded (6). | Copy to temp + rename; continue per module and collect errors. | S | Low |
| N8 | minor | NEW | workspace.rs:205-221 `delete_project` | PP failure recovery | Sessions deleted one by one; a mid-way failure leaves a half-deleted project. | Write the removed marker first, then delete best-effort and report leftovers. | S | Low |
| N9 | bug | NEW | specs-core/src/settings.rs:63-67 | PP fail visibly | Corrupt settings → defaults silently; next save overwrites the user's file. | Return error or back up the bad file before defaulting. | S | Low |
| N10 | bug | NEW | specs-mcp/src/lib.rs:493-509, 678-692; graph.rs:33-38, :54 | AGENTS off async workers | `odoo_model`/`odoo_where_used` run the python graph build and re-parse the large JSON synchronously in async handlers, on every call. | `spawn_blocking` + cache parsed graph per version. | S | Low |
| N11 | bug | NEW | specs-mcp/src/graph.rs:31-40 | PP shared state explicit | Temp script named `odoo_graph_build_{pid}.py`: concurrent builds in one server share and delete the same file. | Pipe the script to `python3 -` on stdin (or a unique temp file). | S | Low |
| N12 | bug | NEW | specs-mcp/src/lib.rs:780-790 | APOSD obviousness | `builds` counter never resets: from the 2nd `spec_build` of a session, every later (even unrelated) plan is told "Done: no need to build again". | Key the count to the plan (title/hash) or reset when warnings change. | S | Low |
| N13 | minor | NEW | plan.rs:1078-1088 vs excalidraw/src/png.rs:4 | PP DRY | `shot_size` re-parses PNG headers and silently falls back to 1.0. | Use `png::dimensions`, report the error. | S | Low |
| N14 | minor | NEW | specs-mcp/src/lib.rs:650, 670, 753, 831-838 | AGENTS off async workers | Sync file I/O in async handlers; `edit` holds the tokio mutex across sync load/save. | One `spawn_blocking` around load-change-save. | S | Low |

No item from the starting list turned out WRONG. 3, 7c (3 parsers, not 4; `with_project` split is coupling, not a live bug) and 11f are PARTLY.

### Pass 2 — new findings (Clean Code lens, all files)

Spot-checked in code: T3, R1, C1, C3.

| ID | Sev | Status | Where | Principle | Problem | Proposed change | Effort | Risk |
|---|---|---|---|---|---|---|---|---|
| T3 | bug (security) | NEW | src-tauri/src/update.rs:113-146 | PP don't trust input | `install_update` downloads whatever `release.deb_url` the webview sends and installs it as root via `pkexec apt-get`. | IPC takes only the version; Rust re-fetches the release and requires the asset URL on github.com/`repo()`. | S | Low |
| C3 | bug (privacy) | NEW | specs-core/src/attachments.rs:187-190, :283 | AGENTS + no-customer-data rule | `sql`, `xml`, `yml`, `po` are "code" and sent unredacted: a SQL dump or XML data export reaches the AI with emails and phones. | Keep as-is only real source (py/js/ts/css…); redact the data formats. | S | Low |
| C1 | bug | NEW | project_context.rs:321-354 `sync_module` | PP don't trust coincidence | Stamp = newest file mtime: deleting a file doesn't change it, so the copy keeps deleted views/models (read by the AI, installed in DBs). Doc says "when one of its files changed". | Stamp a hash of (path, size, mtime) of all entries. | S | Low |
| C2 | bug | NEW | attachments.rs:119-122, 234, 294 | PP data integrity | Output names from the stem only: re-attaching `quotation.pdf`, or `report.pdf` + `report.docx`, overwrite each other; older messages point at new text. | Pick a free name (`stem-2.md`). | S | Low |
| C4 | bug (minor) | NEW | attachments.rs:177, 262 | PP fail visibly | Spreadsheet redaction count dropped → UI says "0 removed". | Return and sum the count. | S | Low |
| C5 | bug (minor) | NEW | project_context.rs:505-550 `import` | PP release on failure | Temp unzip dir (client data) leaks on error paths; existing module deleted before a copy that can fail. | `TempDir` guard; copy to tmp + rename. | S | Low |
| C6 | bug (minor) | NEW | project_context.rs:725 | PP fail visibly | Non-UTF-8 xml → `unwrap_or_default()` writes an empty file into the module copy. | Copy bytes or propagate. | S | Low |
| T1 | bug | NEW | src-tauri/src/commands/chat.rs:95-118 | PP finish what you start | `running` entry removed only on normal return: a panic in the turn locks the session until restart, no `Finished` event. | The guard from 4, held inside the spawned task. | S | Low |
| T2 | bug | NEW | commands/chat.rs:78-92 | CC hidden side effects | `set_provider` persisted before the "still answering" check: a rejected send switches the provider mid-turn. | Reserve first, then persist (or move to core, 10b). | S | Low |
| T5 | bug (latent) | NEW | src-tauri/src/environment.rs:96-119 `output_within`; same in odoo-runtime system.rs:451-460, :495, :543 | PP resource handling | stdout piped but read after exit → >64 KB output deadlocks until timeout; child killed without `wait`; psql login probe has no timeout. | One `run_with_timeout` (reader thread, wait after kill) in a crate, used by both. | S | Low |
| T4 | minor | NEW | update.rs:115-127, :87 | AGENTS off workers; PP DRY | Sync fs + whole .deb buffered in an async fn; user agent uses `CARGO_PKG_VERSION` instead of `VERSION`. | Stream to file; use `VERSION`. | S | Low |
| T6 | design | NEW | src-tauri/src/lib.rs:18-45; state.rs:17; chat.rs:47-49 | CC names say what they do | `detect_claude` always returns `Some` and builds the config for all providers; the "not set up" branch is dead. Doc is wrong. | Return `AssistantConfig` (9b), rename `assistant_config`, drop Option. | S | Low |
| T7 | design | NEW | lib.rs:20-22; environment.rs:25-28, 60-63, 124-126; setup.rs:664-665 | PP DRY | Executable lookup written 4 ways; `github_status` uses bare PATH and misses `~/.local/bin/gh` when launched from the desktop. | One `specs_core::locate::locate(name)`. | S | Low |
| T8 | minor | NEW | commands/chat.rs:74-77 | CC don't swallow errors | First `prepare` error dropped; re-probes CLIs on any error. | Retry only on a typed "provider not ready". | S | Low |
| T9 | design | NEW | commands/state.rs:16-30 | APOSD deep modules | `AppState` exposes 5 differently shaped hook closures, two probes for one machine. | After 9c: one probe; group test seams in a `MachineHooks` struct. No trait. | M | Low |
| R1 | bug | NEW | excalidraw/src/lib.rs:770-773 `replace_text` | APOSD define errors away | Arrow labels re-wrapped to the arrow's bounding-box width: on a vertical arrow every word goes on its own line. `is_box` is checked only later (:781). | Wrap only box containers. | S | Low |
| R2 | bug | NEW | excalidraw lib.rs:577-584, `route_arrow` :810-812 | PP no surprises | `move_to` collects start-bound pointers but `route_arrow` returns when `endBinding` is null: moved notes leave pointers behind. | Re-route start-only bound arrows. | S | Low |
| R3 | design | NEW | odoo-runtime/src/runtime/sources.rs:297-302, 223, 275, 283 | PP one representation | On-disk stamp name derived from `{edition:?}`: renaming the variant silently breaks updates; Edition→dir name copied 3x. | `Edition::dir_name()`, explicit stamp name. | S | Low |
| R4 | design | NEW | sources.rs:246-257 `remembered_size` | AGENTS no lock across slow work | `sizes` mutex held while walking GBs of worktree; download threads block. | Measure outside the lock. | S | Low |
| R5 | design | NEW | runtime.rs:134, 414-431, 515; databases.rs:417, 458, 177-190, 432-445, 537-550 | CC few params / no flags; RF parameter object | (version, modules, demo, enterprise) travels as loose args with two bools through 5 fns; `DatabaseInfo` literal spelled 3x. | `DatabaseSpec` with `name()`, `DatabaseInfo::new`. Pairs with 8b. | M | Low |
| R6 | design | NEW | databases.rs:127-148, 502-533 | CC command-query separation | `list_databases` runs psql and writes the catalog (and rewrites `demo_data`) on read. | One-time `adopt_unknown_databases`; listing stays read-only. | S-M | Low |
| R7 | design | NEW | sources.rs:519-532, :400; :144-155 | PP don't parse own output | "Unreachable" detected by `contains("did not answer")` from its own message; bare `"not found"` turns any git failure into "no Enterprise access". | Typed `Timeout` error; match git's exact text. | S | Low |
| R8 | design | NEW | system.rs:220-282 vs 285-316 | PP DRY | `report` and `plan` decide problem→fix separately and disagree (port taken: Manual vs `StartPostgres`). | Derive fixes from one `Cause::fix()`. | M | Med |
| R9 | minor | NEW | system.rs:353-439 `script` (~87 lines); excalidraw lib.rs:185-204 `add_text` (silent push-down); :301-317 `image_scale` (decodes whole PNG) | CC function size, hidden side effects | Long builder; `add_text` moves an explicit `y` without saying; MB decode to read 24 bytes. | Step per `Fix`; explicit `place_note`; decode header only (shares N13). | S | Low-Med (add_text changes drawings: bench) |
| R10 | minor | NEW | `now_ms` x3 (databases.rs:65, sources.rs:115, excalidraw lib.rs:982); live-element filter x3 (lib.rs:511, 661, 673); source-detection rules in sources.rs:233, 588-603, 620, 889-908 | PP DRY | Small repeated knowledge. | One helper each; `Edition::is_source(dir)`. | S | Low |
| C7 | design | NEW | specs-core/src/chat.rs:114-153; antigravity/command.rs:9-21 | CC one term per concept | `claude::TurnSpec` built for every provider then copied into `antigravity::TurnSpec`; `write_files` and `resume` silently dropped for Antigravity while the prompt tells the AI to write memory. | One neutral `TurnSpec`; each adapter states what it ignores. | M | Low |
| C8 | design | NEW | claude/command.rs:91-94 vs antigravity/command.rs:120-123; claude/parse.rs:41-93 vs antigravity/parse.rs:69-90 | PP DRY | MCP server JSON and "finished from result" coded twice, different fallback wording; antigravity imports from `claude`. | Neutral `assistant.rs` (with the guides of 9b). | S | Low |
| C9 | design | NEW | project_context.rs:120-136, 287; workspace.rs:104-106 | CC command-query separation | Path getters create folders; `prompt()` creates dirs on every message; `addons()` both syncs and lists. | Pure getters; `sync_addons()` vs `addons()`. | M | Low |
| C10 | design | NEW | attachments.rs:63-68, 153, 211-216, 396, 386-394; `attach_with` :211-314 (~104 lines) | CC flag args, function size | `keep_amounts: bool` through 4 fns; `redact_personal` misnamed and unused; dispatch + 3 inline `Attachment` builds + redaction note copied 3x. | `enum Redaction`; `enum Kind` dispatch; one constructor. Delete dead API. | M | Low |
| C11 | design | NEW | attachments.rs:28-29; overview.rs:123-141; layout name in 4 places | CC names must not lie; PP don't parse own output | `text_file` is the original for pictures/code; original name recovered by re-reading the `# name` heading. | Rename `stored_file`; small index sidecar; `layout_of(stem)`. | M | Low (TS regen) |
| C12 | minor | NEW | settings.rs:15 vs models.rs:19, 34-55, 106-115 | APOSD cohesion | `Provider` defined in settings, behaviour in models; "provider" means enum / id / display name; unknown id on a started session silently falls back. | Move to providers.rs; error on unknown id. Pairs with 7a. | S | Low |
| C13 | minor | NEW | antigravity/command.rs:26-38 | PP boundaries | ~20 KB prompt + context + memory in one argv entry; Linux caps one arg at 128 KiB → E2BIG on large memory. | Pass via file/stdin if agy allows; else cap with a clear error. | S | Low |
| M1 | bug | NEW | specs-mcp/src/graph.rs:22-26 | PP stale knowledge | The model graph is built once per version and never rebuilt: after a source update or Enterprise arriving, answers stay old/Community-only. | Store a fingerprint (roots + revisions); rebuild when it changes. | S | Low |
| M2 | bug | NEW | browser.rs:449-475; scenario.rs:184 | PP release on every path | Scenario record copy removed only when capture succeeds; on error/timeout it stays in the DB; undo answer ignored. | Undo after the timeout whatever the outcome; warn on leftovers. | S | Low |
| M3 | bug (minor) | NEW | lib.rs:631-635 vs 700-709 | PP DRY of invariants | Only `build_spec` rejects pages with the same file stem; `odoo_screenshots` overwrites. | Check in `shoot`. | S | Low |
| M4 | design | NEW | browser.rs:423, 476-486 → plan.rs:1441; anchors.rs:162 | CC no side channels | Diagnostics travel as `Element{kind:"warning"}` in the saved map, matched by prefix (`"popup-failed"`), and offered as anchors. Sharpens 7d. | `ShotResult { map, problems: Vec<ShotProblem> }`. | M | Low |
| M5 | design | NEW | browser.rs:328-489 `capture_one` (~160); lib.rs:695-803 `build_spec` (~108); graph.rs:61-196 `model_text` (~135) | CC do one thing | Long mixed functions; eval-to-string dance x5. | `eval_string`; extract steps; scenario building into `scenario.rs`. | M | Low |
| M6 | design | NEW | plan.rs:258-289 vs 490-509; 903-907 | RF replace type code | `side`/`place` strings healed then re-validated (dead branch); spelled in 6 places; `Placed::new` accepts values validate forbids. | Serde enums with `Other` fallback. | S | Low |
| M7 | design | NEW | plan.rs:416-517 `heal` | CC hidden side effects | Four unrelated rewrites; operator wording runs via JSON round trip over every string (paths, scenario values); silently no-op on failure; doc lists two. | `complete_prototype` + `operators_in_words` on prose fields only. | S | Med (plan output) |
| M8 | design | NEW | plan.rs:1109, 1185, 1881/1931/1984, 894 | CC flag args, long params | `(bool,bool)` hints, `lane_from(left, outer, …)`, 7-param `Placed::new`. | `Margin`/`Lane` enums, `Direction`, `NoteRequest`. | S | Low |
| M9 | design | NEW | proto.rs:186, 200, 209, 220, 247; plan.rs:380, 595; scenario.rs:106-110 | PP DRY | Technical-name check written 7 ways with different rules. | One `ensure_technical`. | S | Low |
| M10 | design | NEW | proto.rs:233-265, 546-552 vs scenario.rs:214-221; views.rs:238 | PP DRY | Two JSON-RPC JS helpers; public scripts with unreplaced placeholders; a 10th version parser (`starts_with("17")`, wrong for ≤16). | One RPC const; fold `setup_script` into `setup_js`; add to 7b. | S | Low |
| M11 | minor | NEW | lib.rs:309-389; 896-900 vs anchors.rs:164-168; 955-959; plan.rs:956-971 | PP DRY; CC names | Spot resolution copied 3x; anchor formatting twice (sharpens 7c); `write_atomic` temp name/error wrong for json; `through`/`through_box` duplicate. | `resolve_spot`; `Element::anchor()`; fix temp path; `crosses(.., margin)`. | S | Low |

## Comments

All four reviewers audited every comment against the code beside it. The code has about 1,300 comment lines (src-tauri ~135, odoo-runtime + excalidraw ~420, specs-core ~275, specs-mcp ~570). **No commented-out code was found and narration is rare**; most comments are rationale, platform workarounds, concurrency notes or IPC/schemars docs (the latter become tool descriptions the AI reads — they are API, keep them).

About **40 comments should go and ~30 be fixed** (~5% of the total). Comments are not the codebase's problem; the structural findings above matter more.

**Fix (stale or wrong):**
- src-tauri: lib.rs:18 (`detect_claude` doc), commands/chat.rs:128-129 (attach: now any file), update.rs:1 ("like Atoll"), commands/mod.rs:1.
- odoo-runtime: runtime.rs:6, :12 (layout: sources are worktree links, user DBs `specs_db_*`), :49-51 (two stacked docs on one const), :513-514 (goes with R5); setup.rs:1-3 (file now only adjusts requirements); sources.rs:8, :304 (returns `()`).
- excalidraw: lib.rs:184 (`add_text` doesn't mention the push-down, R9).
- specs-core: transcript.rs:59; chat.rs:89-91 (describes code at :104); project_context.rs:9, :322 (C1); attachments.rs:16, :28 (C11), :205-206 (dead ref); models.rs:14, :18; claude/mod.rs:1 (with 9b).
- specs-mcp: lib.rs:863 (doc on the wrong fn; belongs to `file_stem`), plan.rs:519 (belongs to `screens`), :675-676 (belongs to `build`), :413-415 (`heal` lists 2 of 4 effects), :1416-1417 (misplaced trailing comment), :1865-1870; browser.rs:123; proto.rs:545; scenario.rs:183-184 (M2).

**Remove (narration, duplicates, compensating for names):**
- src-tauri: environment.rs:23, :42; setup.rs:633 banner; update.rs:91 (optional).
- odoo-runtime: runtime.rs:257, :303; databases.rs:150, :613; sources.rs:166, :534; system.rs:371, :441 banner, :503.
- excalidraw: lib.rs:690, :527.
- specs-core: claude/command.rs:12 and antigravity/command.rs:7 (go with C7); chat.rs:155, :168 (rename the variable); fsutil.rs:1; claude/command.rs:105-110 (merge two into one); attachments.rs:258; workspace.rs:273-275 (with 11g).
- specs-mcp: lib.rs:591-592; browser.rs:61, :64, :395, :290 (borderline); plan.rs:1318, :1414-1415 and :1100-1109 (go once M8 names the tuples); views.rs:271 (borderline).

**Keep** (examples): SAFETY notes (runtime.rs:504, :618; databases.rs:281; runner.rs:124-125), locking/concurrency (runtime.rs:421-423, :446; state.rs:18-20; databases.rs:682), platform workarounds (pg_hba in system.rs, pkexec exit codes, ETXTBSY, agy leading dash), privacy rationale (settings.rs:6-7, databases.rs:5-6), layout rationale in plan.rs, `#[expect(reason=…)]` attributes.

Many removals disappear naturally with a structural step (C7, M8, 11g, R5). The plan below does those with their step and the rest in one pass per crate at the end.

## Proposed order of work

One commit each, independent unless noted. Every step runs `make check`; listed tests are the ones to add or extend.

### Security and privacy first

1. **Updater accepts only GitHub release assets** (T3, T4). Checks: unit test of the URL check (other host / other repo rejected).
2. **Redact data-like attachment formats** (C3, C4). Checks: attachments tests — an `.sql`/`.xml` with an email is redacted; spreadsheet count is non-zero.

### Bugs

3. **Locked server state** (1, N1). `edit_state` on `servers.lock` reusing the `edit_catalog` lock; `load_state` errors on corrupt files. Checks: odoo-runtime tests — two threads inserting both survive; corrupt file errors.
4. **Clean up failed starts** (2). After 3. Checks: fake `odoo-bin` that exits immediately → no entry, no process.
5. **Stop really stops** (N2, N4). After 3. Checks: process ignoring SIGTERM.
6. **`duplicate_database` rollback; `delete_database` lock** (5, N3). Checks: runtime test forcing filestore failure (live Postgres, outside `make check` if needed).
7. **One `DbName` encode/decode** (8b, N5). Checks: round-trip tests incl. `saas-18.2`, hashed names, module `x_ee_y`.
8. **Session reservation guard, panic-safe** (4, T1, T2). Checks: reserve-helper unit tests (blocks a send, released on drop and on panic).
9. **Project derived from the session folder** (11g; drops the 15 ignored `project` params). Checks: workspace test — move a session, old project name → new project's context.
10. **Prompt struct + grants not by text search** (3a-c). Checks: chat tests — failed context warns; user text with `[Project context` grants nothing.
11. **Module sync correctness** (C1, 6, N7, C5, C6). Checks: project_context tests — deleted file disappears from the copy; failing copy keeps the old module and reports; import failure leaves no temp dir.
12. **Attachment names don't collide** (C2). Checks: attach `a.pdf` twice and `a.pdf` + `a.docx` → distinct files.
13. **Settings / project deletion failure handling** (N9, N8). Checks: corrupt settings test; partial delete test.
14. **Process runner with timeout** (T5). Checks: test with a child writing >64 KB.
15. **Off the UI thread / tokio workers** (12, N6, N10, N14, R4, with the `blocking` helper of 11e). Checks: `make check`; run the app, environment check no longer freezes the window.
16. **MCP correctness** (N11, N12, M1, M2, M3). Checks: specs-mcp tests — concurrent graph builds; graph rebuilt after fingerprint change; second plan's warnings still framed as fixable; duplicate stems rejected in screenshots; scenario undo runs on failure.
17. **Excalidraw arrows** (R1, R2). Checks: excalidraw tests — `set_text` on a vertical arrow keeps one line; moving a note moves its pointer.

### Design (structure)

18. **`psql` helper, source paths, `Edition::dir_name`** (11a, 11b, R3, R10). Checks: sources tests.
19. **`OdooVersion` type** (7b, M10's views.rs:238). After 7. Checks: parse/order/`is_saas`/`list_view_type` tests.
20. **`DatabaseSpec` + read-only listing** (R5, R6). After 7. Checks: databases tests.
21. **Typed git errors** (R7). Checks: sources tests with sample git output.
22. **Serde enums: provider/hosting/effort/task keys** (7a, 11f, C12). Checks: existing `session.json` files load unchanged; TS types.
23. **Neutral assistant module** (9b, C7, C8, T6, T7). Rename `AssistantConfig`, one `TurnSpec`, move guides/MCP JSON/system prompt; one `locate`. Checks: chat + command tests.
24. **Split `send_message`; pure path getters** (10b, C9, T8). After 8-10, 23. Checks: existing chat tests.
25. **Attachments structure** (C10, C11, C13). Checks: attachments tests unchanged.
26. **Move setup logic out of src-tauri; one probe** (9a, 11d, 9c, R8, R9-script, T9). Several commits. Checks: moved tests + redact/latest-saas tests; visual check of setup screens.
27. **MCP structure** (8a, M4, M5, M6, M7, M9, M10, M11). Checks: specs-mcp tests; bench drawings unchanged.
28. **`Anchor`/`Kind` types, one rect, arrow builder** (7c, 7d, 7e, 11c, N13, R9-image). Checks: anchors + excalidraw tests; bench comparison.
29. **Split `plan.rs`** (10a, M8). After 27-28; move first, then extract. Checks: plan tests + bench drawings identical before/after.

### Comments

30. **Comment pass, one commit per crate** (the lists above not already handled by a structural step). Last, so moved code isn't commented twice. Checks: `make check` (doc tests, `cargo doc` warnings); review the diff by eye — AGENTS says linters can't judge prose.
