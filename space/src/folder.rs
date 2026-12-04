//! Native services for materializing and exchanging a working folder.
use crate::{RemoteSpace, Result};
use arx_collaboration::{Checkout, FormatRegistry};
use arx_core::runtime::ServicePlugin;
use arx_foundation::{Directory, Vfs};
use arx_relay::{
    ClientProfile, Identity, Response, SignedRequest, Snapshot, SpaceId, SpaceKey, send,
};
use std::{cell::RefCell, io, rc::Rc};

pub struct Repository {
    vault: Directory,
    workspace: Checkout,
}

const SPACE_MARKER: &str = ".arxhub/space-id.json";

impl Repository {
    fn bound_space(&self) -> Result<Option<SpaceId>> {
        match self.vault.read(SPACE_MARKER) {
            Ok(data) => Ok(Some(serde_json::from_slice(&data)?)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error.into()),
        }
    }

    fn bind(&self, space: SpaceId) -> Result<()> {
        Ok(self
            .vault
            .write(SPACE_MARKER, &serde_json::to_vec(&space)?)?)
    }

    /// An owner can create their working folder before the first network connection.
    pub fn init_local(&self, profile: &Client) -> Result<()> {
        if profile.space.owner() != profile.id.member() {
            return Err("only a space owner can initialize an offline workspace".into());
        }
        match self.bound_space()? {
            Some(space) if space != profile.space => Err("folder belongs to another space".into()),
            Some(_) => Ok(()),
            None => self.bind(profile.space),
        }
    }

    pub fn local(&mut self) -> Result<(SpaceId, &mut Checkout)> {
        let space = self
            .bound_space()?
            .ok_or("initialize the workspace with init-local or sync first")?;
        self.reconcile()?;
        Ok((space, &mut self.workspace))
    }

    fn reconcile(&mut self) -> Result<()> {
        let conflicts = self.workspace.reconcile()?;
        if !conflicts.is_empty() {
            return Err(format!("external changes need reconciliation: {conflicts:?}").into());
        }
        Ok(())
    }
}

pub fn repository_plugin() -> ServicePlugin {
    ServicePlugin::new("repository", |ctx| {
        let vfs = ctx.get::<Vfs>()?;
        let formats = ctx.get::<FormatRegistry>()?.clone();
        let vault = vfs.vault.clone();
        let workspace = Checkout::open_with_formats(vfs.working_folder(), formats)?;
        ctx.publish(Rc::new(RefCell::new(Repository { vault, workspace })))
    })
    .requires::<Vfs>()
    .requires::<FormatRegistry>()
    .provides::<Rc<RefCell<Repository>>>()
}

pub struct FolderSync {
    repository: Rc<RefCell<Repository>>,
    client: Client,
    transfers: Vec<Rc<dyn FolderTransfer>>,
}

/// A transfer plugin publishes lightweight references into the checkout after exchanging document edits.
pub trait FolderTransfer {
    fn flush(&self, client: &Client, workspace: &mut Checkout) -> Result<bool>;
}

impl FolderSync {
    pub fn exchange(&self) -> Result<(usize, usize)> {
        let mut repository = self.repository.try_borrow_mut()?;
        let (delivered, objects) = self.client.sync(&mut repository)?;
        let mut published = false;
        for transfer in &self.transfers {
            published |= transfer.flush(&self.client, &mut repository.workspace)?;
        }
        if published {
            let (extra, objects) = self.client.sync(&mut repository)?;
            return Ok((delivered + extra, objects));
        }
        Ok((delivered, objects))
    }
}

pub fn sync_plugin(client: Client) -> ServicePlugin {
    ServicePlugin::new("sync", move |ctx| {
        let repository = ctx.get::<Rc<RefCell<Repository>>>()?.clone();
        let transfers = ctx
            .contributions::<Rc<dyn FolderTransfer>>()?
            .map(|(_, item)| item.clone())
            .collect();
        ctx.publish(FolderSync {
            repository,
            client,
            transfers,
        })
    })
    .requires::<Rc<RefCell<Repository>>>()
    .collects::<Rc<dyn FolderTransfer>>()
    .provides::<FolderSync>()
}

pub struct Client {
    pub url: String,
    pub space: SpaceId,
    pub id: Identity,
}

impl Client {
    pub fn new(profile: ClientProfile) -> Self {
        Self {
            url: profile.relay,
            space: profile.space,
            id: Identity::import_secret(profile.identity),
        }
    }
    pub fn accept(&self, req: &SignedRequest) -> Result<()> {
        match send(&self.url, req)? {
            Response::Accepted => Ok(()),
            _ => Err("relay did not acknowledge write".into()),
        }
    }
    pub fn pull(&self) -> Result<Snapshot> {
        match send(&self.url, &self.id.pull(self.space)?)? {
            Response::Snapshot(s) => Ok(s),
            _ => Err("expected space snapshot".into()),
        }
    }
    pub fn grant(&self, snapshot: &Snapshot, key: &SpaceKey, grant: SignedRequest) -> Result<()> {
        if snapshot.epoch > 1 {
            // New devices receive the current key. Re-encrypt missing causal history before admission.
            let mut remote = RemoteSpace::open(&self.id, self.space, snapshot)?;
            let mut epoch = arx_collaboration::Replica::new();
            for change in snapshot.changes.iter().filter(|c| c.epoch() == key.epoch()) {
                epoch.absorb(&arx_relay::decrypt_change(self.space, key, change)?)?;
            }
            for raw in remote.replica.changes_since(&epoch.heads()) {
                self.accept(&self.id.push(self.space, key, &raw)?)?;
            }
        }
        self.accept(&grant)
    }
    fn sync(&self, repository: &mut Repository) -> Result<(usize, usize)> {
        let first_snapshot = match repository.bound_space()? {
            Some(space) if space != self.space => {
                return Err("folder belongs to another space".into());
            }
            Some(_) => None,
            None => {
                let snapshot = self.pull()?;
                self.id.open_key(self.space, &snapshot)?;
                repository.bind(self.space)?;
                Some(snapshot)
            }
        };
        repository.reconcile()?;
        let workspace = &mut repository.workspace;
        let snapshot = match first_snapshot {
            Some(snapshot) => snapshot,
            None => self.pull()?,
        };
        let mut remote = RemoteSpace::open_with_formats(
            &self.id,
            self.space,
            &snapshot,
            workspace.replica().formats().clone(),
        )?;
        let changes = remote.pending(workspace.replica_mut(), &self.id, self.space)?;
        workspace.materialize()?;
        for req in &changes {
            self.accept(req)?;
        }
        Ok((changes.len(), workspace.replica().objects()?.len()))
    }
}
