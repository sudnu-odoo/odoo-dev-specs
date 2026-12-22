//! Fake `git`, `python`, `psql`, `dropdb` and `ssh-keygen` programs that behave
//! like the real ones as far as the runtime uses them: no network, PostgreSQL or
//! real Odoo needed. The fake Odoo "server" is Python's static web server.
//!
//! Marker files in the folder change their behaviour: `deny` (no GitHub access),
//! `slow` (GitHub does not answer), `broken-imports`, `stubborn`, `crash`, and
//! `empty-<db>` (a database without Odoo in it).

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use crate::runtime::Tools;

/// Write the fake programs into `d/bin` and return them as [`Tools`].
/// `existing`: databases PostgreSQL already has. `fail_create`: odoo-bin fails to
/// initialize a database. Every call is logged; read the log with [`calls`].
///
/// # Panics
/// The folder cannot be written.
#[must_use]
pub fn fake_tools(d: &Path, existing: &[&str], fail_create: bool) -> Tools {
    let (log, dbs, bin) = (d.join("calls.log"), d.join("databases.txt"), d.join("bin"));
    fs::create_dir_all(&bin).unwrap();
    fs::write(
        &dbs,
        existing
            .iter()
            .map(|n| format!("{n}\n"))
            .collect::<String>(),
    )
    .unwrap();
    let log = log.display();
    let dbs = dbs.display();

    // git, as the runtime uses it: a shared bare repository per edition, a shallow
    // fetch per version (refused while `deny` exists), a worktree per version
    // (a tiny "Odoo" checkout), the branch list, and updates.
    script(
        &bin.join("git"),
        &format!(
            r#"echo "git $*" >> '{log}'
[ -n "$GIT_SSH_COMMAND" ] && echo "ssh: $GIT_SSH_COMMAND" >> '{d}/ssh.log'
case "$*" in
  *"init --bare"*) for last; do :; done; mkdir -p "$last"; exit 0;;
  *ls-remote*)
    [ -f '{d}/slow' ] && sleep 30
    [ -f '{d}/deny' ] && {{ echo 'git@github.com: Permission denied (publickey).' >&2; exit 128; }}
    printf 'a\trefs/heads/16.0\na\trefs/heads/17.0\na\trefs/heads/saas-17.4\na\trefs/heads/18.0\na\trefs/heads/saas-18.4\na\trefs/heads/19.0\na\trefs/heads/saas-19.1\na\trefs/heads/saas-19.2\na\trefs/heads/master\na\trefs/heads/19.0-fix-something\n'
    exit 0;;
  *" fetch "*)
    [ -f '{d}/deny' ] && {{ echo 'git@github.com: Permission denied (publickey).' >&2; echo 'fatal: Could not read from remote repository.' >&2; exit 128; }}
    printf 'Receiving objects:  50%% (5/10)\r' >&2
    printf 'Receiving objects: 100%% (10/10), done.\n' >&2
    printf 'Resolving deltas: 100%% (3/3), done.\n' >&2
    exit 0;;
  *"worktree add"*)
    prev=""; target=""; for a in "$@"; do [ "$prev" = "--force" ] && target="$a"; prev="$a"; done
    mkdir -p "$target/addons" "$target/odoo/addons" "$target/web_enterprise"
    echo '#!/bin/sh' > "$target/odoo-bin"
    echo 'version_info = (19, 0, 0, FINAL, 0)' > "$target/odoo/release.py"
    printf 'psycopg2==2.9.9\npython-ldap==3.4.4\nlxml==5.2.1\n' > "$target/requirements.txt"
    echo ".git" > "$target/.git"
    exit 0;;
  *"worktree remove"*)
    prev=""; for a in "$@"; do [ "$prev" = "--force" ] && rm -rf "$a"; prev="$a"; done; exit 0;;
  *"worktree prune"*) exit 0;;
  *"reset --hard"*) exit 0;;
esac
exit 0"#,
            d = d.display()
        ),
    );
    // python: -m venv DIR | -m pip install -r FILE | <odoo-bin> args...
    let fail = if fail_create { "exit 1" } else { ":" };
    script(
        &bin.join("python3"),
        &format!(
            r#"echo "env PYTHONPATH=$PYTHONPATH PYTHONHOME=$PYTHONHOME NOUSERSITE=$PYTHONNOUSERSITE" >> '{d}/env.log'
if [ "$1" = "-c" ]; then
  echo "python -c $2" >> '{log}'
  [ -f '{d}/broken-imports' ] && {{ echo "ModuleNotFoundError: No module named 'babel'" >&2; exit 1; }}
  exit 0
fi
if [ "$1" = "-m" ] && [ "$2" = "venv" ]; then
  echo "python -m venv" >> '{log}'
  mkdir -p "$3/bin"; ln -sf "$0" "$3/bin/python"; exit 0
fi
if [ "$1" = "-m" ] && [ "$2" = "pip" ]; then
  echo "pip $*" >> '{log}'
  for last; do :; done
  cp "$last" '{d}/pip-requirements.txt'; exit 0
fi
echo "odoo $*" >> '{log}'
db=""; port=""; init=""; prev=""
for a in "$@"; do
  [ "$prev" = "-d" ] && db="$a"; [ "$prev" = "--http-port" ] && port="$a"
  [ "$a" = "--stop-after-init" ] && init=1; prev="$a"
done
if [ -n "$init" ]; then
  # Like odoo-bin: the database exists as soon as it starts, ready only at the end.
  grep -qx "$db" '{dbs}' || echo "$db" >> '{dbs}'
  sleep 0.3
  {fail}
  touch '{d}/ready-'"$db"
  # Remember what is installed, for the installed-apps query.
  prev=""; for a in "$@"; do [ "$prev" = "-i" ] && echo "$a" | tr ',' '\n' >> '{d}/modules-'"$db"; prev="$a"; done
  exit 0
fi
# A server that ignores the polite stop (ignored signals stay ignored across exec).
[ -f '{d}/stubborn' ] && trap '' TERM
if [ -f '{d}/crash' ]; then
  # A worker left in the server's process group, then the server dies.
  sleep 60 & echo $! > '{d}/worker.pid'; exit 3
fi
exec /usr/bin/python3 -m http.server "$port" --bind 127.0.0.1"#,
            d = d.display()
        ),
    );
    // psql -d DB -At -c SQL: copies a database, lists installed apps, or lists databases.
    script(
        &bin.join("psql"),
        &format!(
            r#"echo "psql" >> '{log}'
db="$2"; for last; do :; done
case "$last" in
  *"CREATE DATABASE"*)
    echo "psql $last" >> '{log}'
    new=$(echo "$last" | cut -d'"' -f2); old=$(echo "$last" | cut -d'"' -f4)
    echo "$new" >> '{dbs}'; cp '{d}/modules-'"$old" '{d}/modules-'"$new" 2>/dev/null; exit 0;;
  *ir_module_module*)
    # A database with no Odoo in it has no such table.
    [ -e '{d}/empty-'"$db" ] && {{ echo 'ERROR:  relation "ir_module_module" does not exist' >&2; exit 1; }}
    cat '{d}/modules-'"$db" 2>/dev/null; exit 0;;
esac
cat '{dbs}'"#,
            d = d.display()
        ),
    );
    script(
        &bin.join("dropdb"),
        &format!(
            r#"echo "dropdb $*" >> '{log}'
for last; do :; done
grep -vx "$last" '{dbs}' > '{dbs}.tmp'; mv '{dbs}.tmp' '{dbs}'"#
        ),
    );

    // ssh-keygen -t ed25519 -N "" -C ... -f KEY: a fake key pair.
    script(
        &bin.join("ssh-keygen"),
        &format!(
            r#"echo "ssh-keygen $*" >> '{log}'
for last; do :; done
echo PRIVATE > "$last"; echo "ssh-ed25519 AAAAfake odoo-dev-specs" > "$last.pub""#
        ),
    );
    Tools {
        git: bin.join("git"),
        python: bin.join("python3"),
        psql: bin.join("psql"),
        dropdb: bin.join("dropdb"),
        ssh_keygen: bin.join("ssh-keygen"),
    }
}

/// The calls the fake programs received, oldest first.
#[must_use]
pub fn calls(d: &Path) -> Vec<String> {
    fs::read_to_string(d.join("calls.log"))
        .unwrap_or_default()
        .lines()
        .map(String::from)
        .collect()
}

fn script(path: &Path, body: &str) {
    fs::write(path, format!("#!/bin/sh\n{body}\n")).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}
