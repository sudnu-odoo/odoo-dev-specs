//! The app's own SSH key for GitHub, so people never touch SSH: made once in the
//! runtime folder (never in `~/.ssh`), added to their GitHub account with their
//! sign-in, and used only by the app's own Git commands.

use super::*;

impl Runtime {
    fn ssh_dir(&self) -> PathBuf {
        self.root.join("ssh")
    }

    /// The private key; its public half is next to it (`.pub`).
    pub fn ssh_key_path(&self) -> PathBuf {
        self.ssh_dir().join("id_ed25519")
    }

    /// The command, for a terminal window, that signs in to GitHub once (allowing
    /// keys to be added) and adds the app's public key to the person's account
    /// ("already in use" just means it was added before).
    pub fn github_connect_command(&self) -> Vec<String> {
        let script = r#"echo "GitHub shows a one-time code below (like ABCD-1234)."
echo "Type it on the GitHub page that opens (github.com/login/device)."
echo "It is not sent by email: it is only shown here."
echo
if gh auth status --hostname github.com >/dev/null 2>&1; then
  gh auth refresh --hostname github.com --scopes admin:public_key
else
  gh auth login --hostname github.com --web --scopes admin:public_key
fi
gh ssh-key add "$1" --title "Odoo Dev Specs ($(hostname))" 2>&1 | grep -v "already in use" || true"#;
        [
            "sh",
            "-c",
            script,
            "sh",
            &self
                .ssh_key_path()
                .with_extension("pub")
                .display()
                .to_string(),
        ]
        .map(String::from)
        .into()
    }

    /// Make the key unless it exists; returns the public key ("ssh-ed25519 ...").
    pub fn ensure_ssh_key(&self) -> Result<String> {
        let key = self.ssh_key_path();
        let public = key.with_extension("pub");
        if !(key.is_file() && public.is_file()) {
            fs::create_dir_all(self.ssh_dir())?;
            let _ = fs::remove_file(&key);
            let _ = fs::remove_file(&public);
            let path = key.display().to_string();
            self.run_to_end(
                &self.tools.ssh_keygen,
                &[
                    "-t",
                    "ed25519",
                    "-N",
                    "",
                    "-C",
                    "odoo-dev-specs",
                    "-q",
                    "-f",
                    &path,
                ],
            )
            .context("Could not make the app's SSH key.")?;
        }
        Ok(fs::read_to_string(&public)
            .context("Could not read the app's SSH key.")?
            .trim()
            .to_string())
    }

    /// `git`, isolated like every tool, using only the app's key (when made) and
    /// never stopping to ask anything.
    pub(super) fn git(&self) -> Command {
        let mut cmd = isolated(&self.tools.git);
        cmd.env("GIT_TERMINAL_PROMPT", "0");
        let key = self.ssh_key_path();
        if key.is_file() {
            cmd.env(
                "GIT_SSH_COMMAND",
                format!(
                    // -F /dev/null: the person's own ~/.ssh/config (other keys, other
                    // hosts) must not change which key is used.
                    "ssh -F /dev/null -i '{}' -o IdentitiesOnly=yes -o BatchMode=yes \
                     -o ConnectTimeout=15 -o StrictHostKeyChecking=accept-new -o UserKnownHostsFile='{}'",
                    key.display(),
                    self.ssh_dir().join("known_hosts").display()
                ),
            );
        }
        cmd
    }
}
