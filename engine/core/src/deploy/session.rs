//! A deployment's connection to its server: typed remote actions as the deploy user, under the
//! deployment's authority, reconnecting once when the connection was lost.

use std::sync::Arc;

use serde_json::{Map, Value, json};

use super::{Deployment, internal};
use crate::db::Database;
use crate::ipc::jsonrpc::RpcError;
use crate::remote::{self, Authority, Context, LogSink};
use crate::ssh::{Connection, HostKeys, Target};

pub struct Session {
    target: Target,
    pinned: HostKeys,
    key: Arc<russh::keys::PrivateKey>,
    conn: Option<Connection>,
    ctx: Context,
}

impl std::fmt::Debug for Session {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Session")
            .field("target", &self.target)
            .field("ctx", &self.ctx)
            .finish_non_exhaustive()
    }
}

impl Session {
    /// For deployment `job` on `target`; paths must be under `roots`.
    pub fn new(
        target: Target,
        pinned: HostKeys,
        key: Arc<russh::keys::PrivateKey>,
        roots: Vec<String>,
        job: [u8; 16],
    ) -> Self {
        let mut ctx = Context::new(roots);
        ctx.authority = Some(Authority::Deployment(job));
        Self {
            target,
            pinned,
            key,
            conn: None,
            ctx,
        }
    }

    /// For deployment `d`, with its server's deploy key from the vault; `why` goes in the audit
    /// log. It connects at the first action.
    pub async fn open(
        db: &Database,
        vault: Option<&crate::vault::VaultState>,
        d: &Deployment,
        roots: Vec<String>,
        why: &str,
    ) -> Result<Self, RpcError> {
        let server_id = d
            .server
            .ok_or_else(|| internal("this deployment has no server"))?;
        let Some(crate::vault::VaultState::Ready(v)) = vault else {
            return Err(RpcError::veltrix(
                "VAULT_NOT_OPENED",
                "the vault isn't available, and the deploy key lives there",
                json!({}),
            ));
        };
        let server = crate::hostkeys::server(db, server_id).await?;
        let key =
            crate::serverkeys::load_for(db, v, server_id, why, crate::serverkeys::Role::Deploy)
                .await?;
        let pinned = crate::hostkeys::pinned(db, server_id).await?;
        Ok(Self::new(server.target(), pinned, key, roots, d.id))
    }

    /// Masks `secrets` in what actions print and in their errors.
    pub fn mask(&mut self, secrets: Arc<crate::masking::SecretSet>) {
        self.ctx.secrets = Some(secrets);
    }

    /// Sends the actions' (masked) stderr to `log`.
    pub fn log_to(&mut self, log: LogSink) {
        self.ctx.log = Some(log);
    }

    /// Changes the folders paths must be under; the previous ones.
    pub fn roots(&mut self, roots: Vec<String>) -> Vec<String> {
        std::mem::replace(&mut self.ctx.roots, roots)
    }

    /// Runs `action`; its trimmed stdout.
    pub async fn run(
        &mut self,
        action: &str,
        params: &Map<String, Value>,
        stdin: Option<&[u8]>,
    ) -> Result<String, RpcError> {
        let mut tried = false;
        loop {
            let conn = match self.conn.take() {
                Some(c) => c,
                None => {
                    crate::ssh::connect(&self.target, &self.pinned, Arc::clone(&self.key)).await?
                }
            };
            match remote::run(&conn, &mut self.ctx, action, params, false, stdin).await {
                Ok(o) => {
                    self.conn = Some(conn);
                    return Ok(String::from_utf8_lossy(&o.stdout).trim().to_owned());
                }
                // A lost connection is opened again, once.
                Err(e) if !tried && e.data["code"] == "SSH_UNREACHABLE" => tried = true,
                Err(e) => {
                    self.conn = Some(conn);
                    return Err(e);
                }
            }
        }
    }
}
