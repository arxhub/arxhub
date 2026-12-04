#[cfg(not(target_arch = "wasm32"))]
mod native {
    #[cfg(feature = "budget")]
    use arx_budget::{
        EXPENSE_TOTALS, Ledger, budget_format_plugin, budget_plugin, budget_query_plugin,
    };
    use arx_collaboration::{
        arx_format_plugin, arxs_format_plugin, format_registry_plugin, text_format_plugins,
    };
    use arx_core::runtime::{Runtime, ServicePlugin};
    use arx_foundation::{config_plugin, vfs_plugin};
    #[cfg(feature = "budget")]
    use arx_query::{Query, Value, query_plugin};
    use arx_relay::{ClientProfile, Identity, Member, Response, SpaceId, send};
    use arx_space::{
        Result,
        folder::{Client, FolderSync, Repository, repository_plugin, sync_plugin},
        lfs::{self, LfsQueue, lfs_policy_plugin, lfs_queue_plugin},
        lfs_format::lfs_format_plugin,
        lfs_policy::{LfsPolicy, cached_path},
    };
    use serde::{Deserialize, Serialize, de::DeserializeOwned};
    use std::cell::RefCell;
    use std::rc::Rc;
    use std::{fs, io::Write, path::Path};

    #[derive(Serialize, Deserialize)]
    struct InvitationAddress {
        relay: String,
        space: SpaceId,
    }

    fn json<T: DeserializeOwned>(path: &str) -> Result<T> {
        serde_json::from_slice(&fs::read(path)?).map_err(Into::into)
    }

    fn create_file(path: &Path, value: &impl Serialize) -> Result<()> {
        let dir = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        // NamedTempFile creates a private file. Never replace an existing device identity.
        let mut file = tempfile::NamedTempFile::new_in(dir)?;
        serde_json::to_writer(&mut file, value)?;
        file.flush()?;
        file.as_file().sync_all()?;
        file.persist_noclobber(path)?;
        #[cfg(unix)]
        fs::File::open(dir)?.sync_all()?;
        Ok(())
    }

    fn client(path: &str) -> Result<Client> {
        Ok(Client::new(json(path)?))
    }

    fn owner_profile(url: &str, path: &str) -> Result<Client> {
        if !Path::new(path).try_exists()? {
            let owner = Identity::generate()?;
            create_file(
                Path::new(path),
                &ClientProfile {
                    relay: url.into(),
                    space: SpaceId::generate(owner.member())?,
                    identity: owner.export_secret(),
                },
            )?;
        }
        let owner = client(path)?;
        if owner.url != url {
            return Err("profile already belongs to another endpoint".into());
        }
        Ok(owner)
    }

    fn folder_plugins(root: &str, device: &str) -> Vec<ServicePlugin> {
        let mut plugins = vec![
            vfs_plugin(root, device),
            repository_plugin(),
            format_registry_plugin(),
            arx_format_plugin(),
            arxs_format_plugin(),
            lfs_format_plugin(),
            #[cfg(feature = "budget")]
            budget_format_plugin(),
        ];
        plugins.extend(text_format_plugins());
        plugins
    }

    #[cfg(feature = "search")]
    fn read_workspace(
        op: &str,
        root: &str,
        device: &str,
        value: &str,
        scope: &[&str],
    ) -> Result<()> {
        use arx_collaboration::Replica;
        use arx_query::search::{Search, SearchScope, search_plugin};
        use arx_space::search::*;

        let mut plugins = folder_plugins(root, device);
        plugins.extend([
            arx_query::query_plugin(),
            search_plugin::<Replica>(),
            documents_search_plugin(),
            sheets_search_plugin(),
            attachments_search_plugin(),
        ]);
        #[cfg(feature = "budget")]
        plugins.push(budget_search_plugin());
        let runtime = Runtime::launch(plugins, &["repository", "search"])?;
        if let Some(error) = runtime.failures().first() {
            return Err(error.to_string().into());
        }
        let search = runtime.services().get::<Search<Replica>>()?;
        let mut repo = runtime
            .services()
            .get::<Rc<RefCell<Repository>>>()?
            .try_borrow_mut()?;
        let (space, checkout) = repo.local()?;
        let space = space.address();
        let output = match (op, scope) {
            ("query", []) => {
                let result = runtime.services().get::<arx_query::Query>()?.execute(
                    [search.units(checkout.replica(), &space)?],
                    &fs::read_to_string(value)?,
                )?;
                let rows = result
                    .rows
                    .into_iter()
                    .map(|row| row.into_iter().map(serde_json::Value::try_from).collect())
                    .collect::<std::result::Result<Vec<Vec<_>>, _>>()?;
                serde_json::to_string(&serde_json::json!({"columns":result.columns,"rows":rows}))?
            }
            ("resolve", []) => serde_json::to_string(&search.resolve(
                checkout.replica(),
                &space,
                &serde_json::from_str(value)?,
            )?)?,
            ("search", values) if values.len() <= 2 => serde_json::to_string(&search.search(
                checkout.replica(),
                &space,
                value,
                SearchScope {
                    plugin: values.first().copied(),
                    kind: values.get(1).copied(),
                },
            )?)?,
            _ => return Err(usage().into()),
        };
        println!("{output}");
        Ok(())
    }

    #[cfg(feature = "budget")]
    fn budget_report(path: &Path) -> Result<()> {
        let ledger = Ledger::load_file(&fs::read(path)?)?;
        let runtime = Runtime::launch(
            vec![query_plugin(), budget_query_plugin(), budget_plugin(ledger)],
            &["query", "budget", "budget-query"],
        )?;
        let services = runtime.services();
        let report = services
            .get::<Query>()?
            .execute_registered(services, EXPENSE_TOTALS)?;
        let rows = report.rows.iter().map(|row| match &row[..] {
            [category, Value::Str(currency), Value::I128(total)] => {
                let category = match category { Value::Null => None, Value::Str(value) => Some(value), _ => return Err("unexpected Budget category") };
                Ok(serde_json::json!({"category": category, "currency": currency, "total_minor": total.to_string()}))
            }
            _ => Err("unexpected Budget PRQL result"),
        }).collect::<std::result::Result<Vec<_>, _>>()?;
        println!("{}", serde_json::to_string(&rows)?);
        Ok(())
    }

    fn import_siyuan(profile: &str, root: &str, device: &str, source: &str) -> Result<()> {
        let client = client(profile)?;
        let mut archive = arx_siyuan::read_zip(fs::File::open(source)?)?;
        let mut plugins = folder_plugins(root, device);
        plugins.extend([
            config_plugin(),
            lfs_policy_plugin(),
            lfs_queue_plugin(device.into(), client.space),
        ]);
        let runtime = Runtime::launch(plugins, &["repository", "lfs-transfers"])?;
        if let Some(error) = runtime.failures().first() {
            return Err(error.to_string().into());
        }
        let mut repo = runtime
            .services()
            .get::<Rc<RefCell<Repository>>>()?
            .try_borrow_mut()?;
        let (space, checkout) = repo.local()?;
        if space != client.space {
            return Err("profile belongs to another workspace".into());
        }
        let mut candidate = checkout.replica_mut().fork();
        let applied = archive.plan.apply(&mut candidate)?;
        let staged = arx_space::siyuan::stage_assets(
            &mut archive,
            &candidate,
            runtime.services().get::<LfsQueue>()?,
        )?;
        checkout.import_replica(&mut candidate)?;
        println!(
            "{}",
            serde_json::json!({"archive":archive.plan.report,"applied":applied,"assets_staged":staged})
        );
        Ok(())
    }

    fn usage() -> String {
        let common = "Usage: arx-space create RELAY_URL OWNER_PROFILE | address PROFILE | device PUBLIC_ADDRESS_JSON NEW_PROFILE | member PROFILE | grant OWNER_PROFILE MEMBER_JSON | bind-device ACCOUNT_PROFILE DEVICE_JSON | grant-device OWNER_PROFILE BINDING_JSON | revoke OWNER_PROFILE MEMBER_JSON | sync|watch PROFILE VAULT DEVICE_STATE | lfs-stage PROFILE VAULT DEVICE_STATE SOURCE RELATIVE_POINTER.arxlfs | lfs-fetch PROFILE POINTER OUTPUT DEVICE_STATE [OFFSET LENGTH] | lfs-local PROFILE POINTER DEVICE_STATE | lfs-policy VAULT DEVICE_STATE [MAX_AUTO_DOWNLOAD_BYTES]";
        let mut text = format!(
            "{common} | init-local RELAY_URL OWNER_PROFILE VAULT DEVICE_STATE | import-local LEGACY_DIR [VAULT DEVICE_STATE] | inspect-siyuan EXPORT.sy.zip | import-siyuan PROFILE VAULT DEVICE_STATE EXPORT.sy.zip"
        );
        if cfg!(feature = "search") {
            text.push_str(" | search VAULT DEVICE_STATE TEXT [PLUGIN [KIND]] | query VAULT DEVICE_STATE QUERY.prql | resolve VAULT DEVICE_STATE OBJECT_REF_JSON");
        }
        if cfg!(feature = "budget") {
            text.push_str(" | budget-report LEDGER.arxb | budget-account VAULT DEVICE_STATE LEDGER.arxb ACCOUNT CURRENCY | budget-buy VAULT DEVICE_STATE LEDGER.arxb DRAFT_ID PURCHASE_JSON_FILE");
        }
        text
    }

    pub fn run() -> Result<()> {
        let args: Vec<_> = std::env::args().skip(1).collect();
        let args: Vec<_> = args.iter().map(String::as_str).collect();
        match args.as_slice() {
            ["inspect-siyuan", source] => {
                let archive = arx_siyuan::read_zip(fs::File::open(source)?)
                    .map_err(|_| "SiYuan archive could not be validated")?;
                let report = &archive.plan.report;
                println!(
                    "{}",
                    serde_json::json!({"notes":report.notes,"assets":report.assets,"asset_bytes":report.asset_bytes,"issues":report.issues.len()})
                );
            }
            ["import-siyuan", profile, root, device, source] => {
                import_siyuan(profile, root, device, source)?
            }
            ["import-local", dir, destination @ ..] if matches!(destination, [] | [_, _]) => {
                let Some(mut local) = arx_space::legacy::migrate_dir(dir)? else {
                    return Err("no local workspace found".into());
                };
                if let [root, device] = destination {
                    let app = Runtime::launch(folder_plugins(root, device), &["repository"])?;
                    let mut repo = app
                        .services()
                        .get::<Rc<RefCell<Repository>>>()?
                        .try_borrow_mut()?;
                    let (_, checkout) = repo.local()?;
                    checkout.import_replica(&mut local.replica)?;
                }
                println!(
                    "{}",
                    serde_json::json!({"note":local.note_id,"workbook":local.workbook_id,"sheets_enabled":local.sheets_enabled})
                );
            }
            ["create", url, path] => {
                let owner = owner_profile(url, path)?;
                match send(url, &owner.id.pull(owner.space)?) {
                    Err(arx_relay::Error::NotFound) => {
                        owner.accept(&owner.id.create(owner.space)?.0)?
                    }
                    Ok(Response::Snapshot(_)) => {}
                    Ok(_) => return Err("unexpected relay reply".into()),
                    Err(e) => return Err(e.into()),
                }
            }
            ["init-local", url, profile, root, device] => {
                let app = Runtime::launch(folder_plugins(root, device), &["repository"])?;
                let owner = owner_profile(url, profile)?;
                app.services()
                    .get::<Rc<RefCell<Repository>>>()?
                    .try_borrow()?
                    .init_local(&owner)?;
                println!("{}", owner.space.address());
            }
            #[cfg(feature = "search")]
            [
                op @ ("search" | "query" | "resolve"),
                root,
                device,
                value,
                scope @ ..,
            ] => read_workspace(op, root, device, value, scope)?,
            #[cfg(feature = "budget")]
            [
                op @ ("budget-account" | "budget-buy"),
                root,
                device,
                path,
                id,
                value,
            ] => {
                let app = Runtime::launch(
                    folder_plugins(root, device),
                    &["repository", "budget-format"],
                )?;
                let mut repo = app
                    .services()
                    .get::<Rc<RefCell<Repository>>>()?
                    .try_borrow_mut()?;
                let (_, checkout) = repo.local()?;
                let replica = checkout.replica_mut();
                if *op == "budget-account" {
                    let currency = arx_budget::Currency::new(value)?;
                    if let Some(object) = replica.resolve_path(path)? {
                        arx_space::update_ledger(replica, &object.id, |ledger| {
                            ledger.add_account(id, currency)
                        })?;
                    } else {
                        if !path.ends_with(".arxb") {
                            return Err("ledger path must end in .arxb".into());
                        }
                        let mut ledger = Ledger::new();
                        ledger.add_account(id, currency)?;
                        replica.create(path, &ledger.save_file())?;
                    }
                } else {
                    let object = replica.resolve_path(path)?.ok_or("ledger not found")?;
                    let draft = json(value)?;
                    arx_space::update_ledger(replica, &object.id, |ledger| {
                        ledger.confirm_purchase(id, &draft)
                    })?;
                }
                checkout.materialize()?;
            }
            ["address", path] => {
                let c = client(path)?;
                println!(
                    "{}",
                    serde_json::to_string(&InvitationAddress {
                        relay: c.url,
                        space: c.space
                    })?
                );
            }
            ["device", address, path] => {
                let address: InvitationAddress = json(address)?;
                let id = Identity::generate()?;
                create_file(
                    Path::new(path),
                    &ClientProfile {
                        relay: address.relay,
                        space: address.space,
                        identity: id.export_secret(),
                    },
                )?;
                println!("{}", serde_json::to_string(&id.member())?);
            }
            ["member", path] => println!("{}", serde_json::to_string(&client(path)?.id.member())?),
            #[cfg(feature = "budget")]
            ["budget-report", path] => budget_report(Path::new(path))?,
            ["bind-device", path, who] => {
                let c = client(path)?;
                println!(
                    "{}",
                    serde_json::to_string(&c.id.bind_device(c.space, json(who)?)?)?
                );
            }
            [op @ ("grant" | "grant-device"), path, who] => {
                let c = client(path)?;
                let snapshot = c.pull()?;
                let key = c.id.open_key(c.space, &snapshot)?;
                let grant = if *op == "grant" {
                    c.id.grant(c.space, &key, json(who)?)?
                } else {
                    c.id.grant_device(c.space, &key, json(who)?)?
                };
                c.grant(&snapshot, &key, grant)?;
            }
            ["revoke", path, who] => {
                let c = client(path)?;
                let member: Member = json(who)?;
                c.accept(&c.id.rotate(c.space, &c.pull()?, member)?.0)?;
            }
            ["lfs-stage", path, root, device, source, pointer] => {
                let c = client(path)?;
                let app = Runtime::launch(
                    vec![
                        vfs_plugin(root, device),
                        config_plugin(),
                        lfs_policy_plugin(),
                        lfs_queue_plugin((*device).into(), c.space),
                    ],
                    &["lfs-transfers"],
                )?;
                app.services()
                    .get::<LfsQueue>()?
                    .stage(Path::new(source), pointer)?;
                println!("Staged {pointer}. The next sync will publish this version.");
            }
            ["lfs-fetch", path, reference, output, cache, range @ ..] => {
                let range = match range {
                    [] => None,
                    [offset, length] => Some((offset.parse()?, length.parse()?)),
                    _ => return Err("expected optional OFFSET LENGTH".into()),
                };
                let stats = lfs::fetch(
                    &client(path)?,
                    reference,
                    Path::new(output),
                    &Path::new(cache).join("lfs-cache"),
                    range,
                )?;
                println!(
                    "Fetched {} chunks ({} bytes).",
                    stats.transferred_chunks, stats.transferred_bytes
                );
            }
            ["lfs-policy", root, device, args @ ..] => {
                let app = Runtime::launch(
                    vec![
                        vfs_plugin(root, device),
                        config_plugin(),
                        lfs_policy_plugin(),
                    ],
                    &["lfs-policy"],
                )?;
                let policy = app.services().get::<Rc<LfsPolicy>>()?;
                match args {
                    [] => {}
                    [limit] => {
                        policy.set(arx_space::lfs_format::parse_auto_download_limit(limit)?)?
                    }
                    _ => {
                        return Err("expected optional byte threshold; zero means on demand".into());
                    }
                }
                println!("{}", policy.max_bytes()?);
            }
            ["lfs-local", path, reference, device] => {
                let c = client(path)?;
                let pointer = lfs::read_reference(reference)?;
                let path = cached_path(&Path::new(device).join("lfs-cache"), c.space, pointer)?
                    .ok_or("attachment is available on demand")?;
                println!("{}", path.canonicalize()?.display());
            }
            [mode @ ("sync" | "watch"), path, root, device] => {
                let c = client(path)?;
                let mut plugins = folder_plugins(root, device);
                plugins.extend([
                    config_plugin(),
                    lfs_policy_plugin(),
                    lfs_queue_plugin((*device).into(), c.space),
                    sync_plugin(c),
                ]);
                let app = Runtime::launch(plugins, &["config", "sync"])?;
                let service = app.services().get::<FolderSync>()?;
                let mut last_status = String::new();
                loop {
                    let status = match service.exchange() {
                        Ok((n, total)) => {
                            format!("Delivered {n} local changes. Objects in workspace: {total}.")
                        }
                        Err(error) if *mode == "watch" => format!("Sync pending: {error}"),
                        Err(error) => return Err(error),
                    };
                    if status != last_status {
                        println!("{status}");
                        last_status = status;
                    }
                    if *mode == "sync" {
                        break;
                    }
                    std::thread::sleep(std::time::Duration::from_secs(2));
                }
            }
            _ => return Err(usage().into()),
        }
        Ok(())
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn main() -> arx_space::Result<()> {
    native::run()
}
#[cfg(target_arch = "wasm32")]
fn main() {}
