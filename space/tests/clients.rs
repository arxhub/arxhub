#![cfg(not(target_arch = "wasm32"))]

use arx_collaboration::{Checkout, Kind};
use std::fs;
use std::path::Path;
use std::process::{Child, Command, Output, Stdio};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::time::Duration;

struct Server {
    url: String,
    stop: Arc<AtomicBool>,
    worker: Option<std::thread::JoinHandle<()>>,
}
impl Server {
    fn open(store: &Path) -> Self {
        let http = tiny_http::Server::http("127.0.0.1:0").unwrap();
        let url = format!("http://{}/commands", http.server_addr());
        let stop = Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        let mut relay = arx_relay::Relay::open(store).unwrap();
        let worker = std::thread::spawn(move || {
            while !flag.load(Ordering::Acquire) {
                if let Some(req) = http.recv_timeout(Duration::from_millis(50)).unwrap() {
                    relay.respond(req)
                }
            }
        });
        Self {
            url,
            stop,
            worker: Some(worker),
        }
    }
}
impl Drop for Server {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        self.worker.take().unwrap().join().unwrap();
    }
}

fn call(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_arx-space"))
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap()
}
fn ok(dir: &Path, args: &[&str]) -> Vec<u8> {
    let output = call(dir, args);
    assert!(
        output.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    output.stdout
}

struct Watcher(Child);
impl Drop for Watcher {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[test]
fn watch_delivers_external_edits_without_restarting() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let server = Server::open(&dir.join("relay.json"));
    ok(dir, &["create", &server.url, "owner"]);
    fs::create_dir(dir.join("work")).unwrap();
    let watch = Command::new(env!("CARGO_BIN_EXE_arx-space"))
        .current_dir(dir)
        .args(["watch", "owner", "work", "state"])
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut watch = Watcher(watch);
    let rx = {
        let out = watch.0.stdout.take().unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            use std::io::{BufRead, BufReader};
            for line in BufReader::new(out).lines().map_while(Result::ok) {
                if tx.send(line).is_err() {
                    break;
                }
            }
        });
        rx
    };
    assert!(
        rx.recv_timeout(Duration::from_secs(10))
            .unwrap()
            .ends_with("workspace: 0.")
    );
    let note = "Заметка.arx";
    fs::write(
        dir.join("work").join(note),
        include_bytes!("../../editor/fixtures/Заметка.arx"),
    )
    .unwrap();
    assert!(
        rx.recv_timeout(Duration::from_secs(10))
            .unwrap()
            .ends_with("workspace: 1.")
    );
    ok(dir, &["sync", "owner", "readback", "other-state"]);
    let original = include_bytes!("../../editor/fixtures/Заметка.arx");
    assert_eq!(fs::read(dir.join("work").join(note)).unwrap(), original);
    let projected = fs::read(dir.join("readback").join(note)).unwrap();
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&projected).unwrap(),
        serde_json::from_slice::<serde_json::Value>(original).unwrap()
    );
}

#[test]
fn invited_clients_converge_after_disk_rename_offline_text_and_row_edits() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let relay = dir.join("relay.json");
    let server = Server::open(&relay);
    ok(dir, &["create", &server.url, "anna.json"]);
    fs::write(dir.join("space.json"), ok(dir, &["address", "anna.json"])).unwrap();
    fs::write(
        dir.join("boris.pub"),
        ok(dir, &["device", "space.json", "boris.json"]),
    )
    .unwrap();
    assert!(
        !call(dir, &["sync", "boris.json", "b", "b-state"])
            .status
            .success()
    );
    ok(dir, &["grant", "anna.json", "boris.pub"]);
    let a = dir.join("a");
    let b = dir.join("b");
    fs::create_dir(&a).unwrap();
    let note = "Заметка.arx";
    let book = "План.arxs";
    fs::write(
        a.join(note),
        include_bytes!("../../editor/fixtures/Заметка.arx"),
    )
    .unwrap();
    fs::write(
        a.join(book),
        include_bytes!("../../editor/fixtures/План.arxs"),
    )
    .unwrap();
    let sync_a = ["sync", "anna.json", "a", "a-state"];
    let sync_b = ["sync", "boris.json", "b", "b-state"];
    ok(dir, &sync_a);
    ok(dir, &sync_b);
    let mut anna = Checkout::open(&a).unwrap();
    let nid = anna.replica().resolve_path(note).unwrap().unwrap().id;
    let bid = anna.replica().resolve_path(book).unwrap().unwrap().id;
    let row = anna.replica().rows(&bid).unwrap()[1].id.clone();
    anna.replica_mut().set_cell(&bid, &row, "B", "42").unwrap();
    anna.replica_mut().splice_text(&nid, 0, 0, "Анна ").unwrap();
    anna.materialize().unwrap();
    drop(anna);
    fs::rename(a.join(note), a.join("Общая.arx")).unwrap();

    let mut boris = Checkout::open(&b).unwrap();
    let end = boris.replica().text(&nid).unwrap().chars().count();
    boris
        .replica_mut()
        .splice_text(&nid, end, 0, " Борис")
        .unwrap();
    boris.replica_mut().insert_row(&bid, 0).unwrap();
    boris.materialize().unwrap();
    drop(boris);
    ok(dir, &sync_b);
    ok(dir, &sync_a);
    ok(dir, &sync_b);

    for root in [&a, &b] {
        let co = Checkout::open(root).unwrap();
        let model = co.replica();
        let renamed = model.resolve_path("Общая.arx").unwrap().unwrap();
        assert_eq!(
            (renamed.id.as_str(), renamed.kind),
            (nid.as_str(), Kind::Arx)
        );
        let text = model.text(&nid).unwrap();
        assert!(
            text.starts_with("Анна ") && text.ends_with(" Борис"),
            "{text}"
        );
        assert_eq!(model.cell(&bid, &row, "B").unwrap().as_deref(), Some("42"));
        assert_eq!(model.rows(&bid).unwrap()[2].id, row);
        assert!(model.links(&nid).unwrap().contains(&bid));
    }
    assert_eq!(
        fs::read(a.join("Общая.arx")).unwrap(),
        fs::read(b.join("Общая.arx")).unwrap()
    );
    assert_eq!(
        fs::read(a.join(book)).unwrap(),
        fs::read(b.join(book)).unwrap()
    );
    ok(dir, &["revoke", "anna.json", "boris.pub"]);
    assert!(!call(dir, &sync_b).status.success());
    ok(dir, &sync_a);
    assert!(!fs::read_to_string(&relay).unwrap().contains("Анна"));

    fs::write(
        dir.join("carol.pub"),
        ok(dir, &["device", "space.json", "carol.json"]),
    )
    .unwrap();
    ok(dir, &["grant", "anna.json", "carol.pub"]);
    fs::write(
        dir.join("phone.pub"),
        ok(dir, &["device", "space.json", "phone.json"]),
    )
    .unwrap();
    fs::write(
        dir.join("phone.binding"),
        ok(dir, &["bind-device", "carol.json", "phone.pub"]),
    )
    .unwrap();
    ok(dir, &["grant-device", "anna.json", "phone.binding"]);
    let phone = ["sync", "phone.json", "phone", "phone-state"];
    ok(dir, &phone);
    assert_eq!(
        fs::read(a.join("Общая.arx")).unwrap(),
        fs::read(dir.join("phone/Общая.arx")).unwrap()
    );
    ok(dir, &["revoke", "anna.json", "phone.pub"]);
    assert!(!call(dir, &phone).status.success());
    assert!(
        !call(dir, &["sync", "carol.json", "carol", "carol-state"])
            .status
            .success()
    );

    ok(dir, &["create", &server.url, "other.json"]);
    let wrong = call(dir, &["sync", "other.json", "a", "a-state"]);
    assert!(!wrong.status.success());
    assert!(String::from_utf8_lossy(&wrong.stderr).contains("folder belongs to another space"));
}

#[cfg(feature = "budget")]
#[test]
fn budget_file_merges_offline_edits_and_reports_from_two_invited_clients() {
    use arx_budget::{Currency, Ledger, Money, Transaction};
    use serde_json::{Value, json};

    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let relay = dir.join("relay.json");
    let server = Server::open(&relay);
    ok(dir, &["create", &server.url, "alice"]);
    fs::write(dir.join("space.json"), ok(dir, &["address", "alice"])).unwrap();
    fs::write(
        dir.join("bob.pub"),
        ok(dir, &["device", "space.json", "bob"]),
    )
    .unwrap();
    ok(dir, &["grant", "alice", "bob.pub"]);

    let sync_a = ["sync", "alice", "a", "a-state"];
    let sync_b = ["sync", "bob", "b", "b-state"];
    let a = dir.join("a/budget.arxb");
    let b = dir.join("b/budget.arxb");
    fs::create_dir(dir.join("a")).unwrap();
    let rub = Currency::new("RUB").unwrap();
    let eur = Currency::new("EUR").unwrap();
    let category = "Секретное Кафе Маяк";
    let mut seed = Ledger::new();
    seed.add_account("cash", rub.clone()).unwrap();
    seed.add_account("bank", rub.clone()).unwrap();
    seed.add_account("travel", eur.clone()).unwrap();
    fs::write(&a, seed.save_file()).unwrap();
    ok(dir, &sync_a);
    ok(dir, &sync_b);

    let load = |path: &Path| Ledger::load_file(&fs::read(path).unwrap()).unwrap();
    let report = |relative: &str| {
        serde_json::from_slice::<Value>(&ok(dir, &["budget-report", relative])).unwrap()
    };
    let expense = |account: &str, currency: Currency, amount| Transaction::Expense {
        account: account.into(),
        category: category.into(),
        amount: Money::new(amount, currency).unwrap(),
    };
    let transfer = Transaction::Transfer {
        from: "cash".into(),
        to: "bank".into(),
        amount: Money::new(1_000, rub.clone()).unwrap(),
    };

    let mut left = load(&a);
    let mut right = load(&b);
    left.post("coffee", &expense("cash", rub.clone(), 290))
        .unwrap();
    right
        .post("lunch", &expense("cash", rub.clone(), 475))
        .unwrap();
    right.post("travel", &expense("travel", eur, 650)).unwrap();
    assert!(left.post("duplicate-transfer", &transfer).unwrap());
    assert!(right.post("duplicate-transfer", &transfer).unwrap());
    fs::write(&a, left.save_file()).unwrap();
    fs::write(&b, right.save_file()).unwrap();
    assert_eq!(
        report("a/budget.arxb"),
        json!([
            {"category": category, "currency": "RUB", "total_minor": "290"}
        ])
    );

    ok(dir, &sync_a);
    ok(dir, &sync_b);
    ok(dir, &sync_a);
    ok(dir, &sync_b);
    let expected = json!([
        {"category": category, "currency": "EUR", "total_minor": "650"},
        {"category": category, "currency": "RUB", "total_minor": "765"}
    ]);
    assert_eq!(report("a/budget.arxb"), expected);
    assert_eq!(report("b/budget.arxb"), expected);
    for ledger in [load(&a), load(&b)] {
        let tx = ledger.transactions().unwrap();
        assert_eq!(
            tx.keys().map(String::as_str).collect::<Vec<_>>(),
            ["coffee", "duplicate-transfer", "lunch", "travel"]
        );
        let balances = ledger.balances().unwrap();
        assert_eq!(balances[0].minor, 1_000);
        assert_eq!(balances[1].minor, -1_765);
        assert_eq!(balances[2].minor, -650);
    }
    assert!(!fs::read_to_string(&relay).unwrap().contains(category));

    let mut left = load(&a);
    let mut right = load(&b);
    left.post("same-id", &expense("cash", rub.clone(), 1))
        .unwrap();
    right.post("same-id", &expense("cash", rub, 2)).unwrap();
    fs::write(&a, left.save_file()).unwrap();
    fs::write(&b, right.save_file()).unwrap();
    ok(dir, &sync_a);
    ok(dir, &sync_b);
    ok(dir, &sync_a);
    for (path, relative) in [(&a, "a/budget.arxb"), (&b, "b/budget.arxb")] {
        assert_eq!(
            load(path).transaction_candidates("same-id").unwrap().len(),
            2
        );
        let conflict_report = call(dir, &["budget-report", relative]);
        assert!(!conflict_report.status.success());
        assert!(conflict_report.stdout.is_empty());
        assert!(String::from_utf8_lossy(&conflict_report.stderr).contains("same-id"));
    }
}

#[test]
fn compose_upload_caches_the_original_and_a_fresh_installation_can_download_it() {
    use arx_relay::{Identity, LfsClient, Response, SpaceId, send};
    use arx_space::lfs_policy::{cached_path, hydrate_pointer, upload_reader};

    let tmp = tempfile::tempdir().unwrap();
    let server = Server::open(&tmp.path().join("relay.json"));
    let owner = Identity::generate().unwrap();
    let space = SpaceId::generate(owner.member()).unwrap();
    let (create, key) = owner.create(space).unwrap();
    assert!(matches!(
        send(&server.url, &create).unwrap(),
        Response::Accepted
    ));
    let client = LfsClient::new(&server.url, &owner, space);
    let author = tmp.path().join("author-cache");
    let fresh = tmp.path().join("fresh-cache");
    let bytes = b"attachment from the native picker";
    let pointer = upload_reader(&author, space, &client, &key, bytes.as_slice()).unwrap();
    let local = cached_path(&author, space, pointer).unwrap().unwrap();
    assert_eq!(fs::read(local).unwrap(), bytes);
    assert_eq!(cached_path(&fresh, space, pointer).unwrap(), None);
    let (copy, installed) = hydrate_pointer(&fresh, space, pointer, &client, &key).unwrap();
    assert!(installed);
    assert_eq!(fs::read(copy).unwrap(), bytes);
}

#[test]
fn offline_staging_syncs_a_manifest_and_each_installation_chooses_when_to_fetch() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let server = Server::open(&dir.join("relay.json"));
    ok(dir, &["create", &server.url, "owner"]);
    let src = dir.join("video-source");
    let bytes = (0..400_032).map(|i| (i % 251) as u8).collect::<Vec<_>>();
    fs::write(&src, &bytes).unwrap();
    let stage = [
        "lfs-stage",
        "owner",
        "author",
        "desktop-state",
        "video-source",
        "media/clip.mp4.arxlfs",
    ];
    // The staging operation needs no HTTP connection and keeps its own copy of this version.
    let mut offline: serde_json::Value =
        serde_json::from_slice(&fs::read(dir.join("owner")).unwrap()).unwrap();
    offline["relay"] = "http://127.0.0.1:0/commands".into();
    fs::write(dir.join("offline"), serde_json::to_vec(&offline).unwrap()).unwrap();
    let mut no_network = stage;
    no_network[1] = "offline";
    ok(dir, &no_network);
    fs::remove_file(&src).unwrap();

    let publish = ["sync", "owner", "author", "desktop-state"];
    ok(dir, &publish);
    let rel = "media/clip.mp4.arxlfs";
    let first = fs::read_to_string(dir.join("author").join(rel)).unwrap();
    assert!(first.trim().starts_with("arx-lfs-v2:") && first.len() < 150);
    let small = ["sync", "owner", "phone", "phone-state"];
    let roomy = ["sync", "owner", "desk", "desk-state"];
    ok(dir, &["lfs-policy", "phone", "phone-state", "100"]);
    ok(
        dir,
        &["lfs-policy", "desk", "desk-state", &bytes.len().to_string()],
    );
    ok(dir, &small);
    ok(dir, &roomy);
    let desk = "desk/media/clip.mp4.arxlfs";
    let phone = "phone/media/clip.mp4.arxlfs";
    assert_eq!(fs::read_to_string(dir.join(phone)).unwrap(), first);
    assert!(
        !call(dir, &["lfs-local", "owner", phone, "phone-state"])
            .status
            .success()
    );
    assert!(!dir.join("phone-state/lfs-cache/chunks").exists());
    let path = ok(dir, &["lfs-local", "owner", desk, "desk-state"]);
    assert_eq!(
        fs::read(String::from_utf8(path).unwrap().trim()).unwrap(),
        bytes
    );
    ok(
        dir,
        &[
            "lfs-fetch",
            "owner",
            phone,
            "slice",
            "phone-state",
            "20",
            "110",
        ],
    );
    assert_eq!(fs::read(dir.join("slice")).unwrap(), &bytes[20..130]);

    fs::write(&src, [b"new prefix".as_slice(), &bytes].concat()).unwrap();
    ok(dir, &stage);
    ok(dir, &publish);
    ok(dir, &small);
    let second = fs::read_to_string(dir.join(phone)).unwrap();
    assert_ne!(first, second);
    ok(
        dir,
        &[
            "lfs-fetch",
            "owner",
            first.trim(),
            "old-version",
            "phone-state",
        ],
    );
    assert_eq!(fs::read(dir.join("old-version")).unwrap(), bytes);
    assert!(second.trim().starts_with("arx-lfs-v2:") && second.len() < 150);
    ok(
        dir,
        &[
            "lfs-fetch",
            "owner",
            second.trim(),
            "new-version",
            "phone-state",
        ],
    );
    assert_eq!(
        fs::read(dir.join("new-version")).unwrap(),
        fs::read(src).unwrap()
    );
    drop(server);
    ok(
        dir,
        &["lfs-fetch", "owner", desk, "offline-output", "desk-state"],
    );
    assert_eq!(fs::read(dir.join("offline-output")).unwrap(), bytes);
}

#[cfg(feature = "budget")]
#[test]
fn offline_search_opens_the_same_block_and_purchase_after_rename_restart_and_exchange() {
    use serde_json::{Value, json};
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    let server = Server::open(&dir.join("relay.json"));
    let space = ok(
        dir,
        &["init-local", &server.url, "owner", "vault", "device"],
    );
    let namespace = std::str::from_utf8(&space).unwrap().trim();
    let file = dir.join("vault/Поездка.arx");
    let paragraph = |id: &str, text: &str| json!({"type":"paragraph","attrs":{"arxId":id},"content":[{"type":"text","text":text}]});
    let arrival = paragraph("arrival", "Встречаемся у вокзала");
    let later = paragraph("later", "Обратный поезд в восемь");
    let write_note = |path: &Path, blocks: Value| {
        fs::write(
            path,
            serde_json::to_vec(&json!({"version":1,"doc":{"type":"doc","content":blocks}}))
                .unwrap(),
        )
        .unwrap();
    };
    write_note(&file, json!([arrival, later]));
    fs::write(
        dir.join("vault/расписание.pdf.arxlfs"),
        format!("arx-lfs-v2:{}:1:5000000000", "66".repeat(32)),
    )
    .unwrap();
    let mut book: Value =
        serde_json::from_slice(include_bytes!("../../editor/fixtures/План.arxs")).unwrap();
    book["sheets"].as_array_mut().unwrap().push(json!({
        "id":"return:trip", "name":"Обратно", "sheet":{"version":1,"columns":2,"rows":4,"cells":{"B2":"Паром"}}
    }));
    fs::write(
        dir.join("vault/план.arxs"),
        serde_json::to_vec(&book).unwrap(),
    )
    .unwrap();

    ok(
        dir,
        &[
            "budget-account",
            "vault",
            "device",
            "личное.arxb",
            "карта",
            "RUB",
        ],
    );
    fs::write(
        dir.join("purchase.json"),
        serde_json::to_vec(&json!({
            "account":"карта", "amount":{"currency":"RUB","minor":45000}, "date":"2026-12-01",
            "place":{"New":{"id":"station","name":"Кафе у вокзала","category":null}},
            "category":null
        }))
        .unwrap(),
    )
    .unwrap();
    let buy = [
        "budget-buy",
        "vault",
        "device",
        "личное.arxb",
        "receipt-1",
        "purchase.json",
    ];
    ok(dir, &buy);
    ok(dir, &buy);

    let query = |args: &[&str]| serde_json::from_slice::<Value>(&ok(dir, args)).unwrap();
    let search = |term: &str| query(&["search", "vault", "device", term]);
    let hits = search("ВОКЗАЛ");
    let rows = hits.as_array().unwrap();
    assert_eq!(rows.len(), 3, "{rows:?}");
    let target = |kind| rows.iter().find(|r| r["kind"] == kind).unwrap()["target"].clone();
    let block = target("paragraph");
    let purchase = target("purchase");
    assert_eq!(block["space"], namespace);
    assert_eq!(block["part"], "arrival");
    assert_eq!(target("place")["part"], "place:station");
    {
        use arx_collaboration::Replica;
        use arx_core::runtime::Runtime;
        use arx_query::search::{Search, SearchScope, search_plugin};
        let checkout = Checkout::open(dir.join("vault")).unwrap();
        let app = Runtime::launch(
            vec![
                search_plugin::<Replica>(),
                arx_space::search::documents_search_plugin(),
            ],
            &["search"],
        )
        .unwrap();
        let search = app.services().get::<Search<Replica>>().unwrap();
        let hits = search
            .search(
                checkout.replica(),
                namespace,
                "вокзал",
                SearchScope::default(),
            )
            .unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(serde_json::to_value(&hits[0].target).unwrap(), block);
        assert!(
            search
                .resolve(
                    checkout.replica(),
                    namespace,
                    &serde_json::from_value(purchase.clone()).unwrap()
                )
                .unwrap()
                .is_none()
        );
    }
    assert_eq!(purchase["part"], "purchase:receipt-1");
    fs::write(
        dir.join("places.prql"),
        "from units\nfilter (kind == \"place\")\nselect {label, part_id}",
    )
    .unwrap();
    assert_eq!(
        query(&["query", "vault", "device", "places.prql"]),
        json!({"columns":["label","part_id"],"rows":[["Кафе у вокзала","place:station"]]})
    );
    assert_eq!(
        query(&["budget-report", "vault/личное.arxb"]),
        json!([{"category":null, "currency":"RUB", "total_minor":"45000"}])
    );
    let refs = search("расписание");
    assert_eq!(refs[0]["kind"], "attachment");
    assert_eq!(refs[0]["context"], "5000000000 B");
    assert!(!dir.join("device/lfs-cache").exists());
    let cell = query(&["search", "vault", "device", "Редактор", "sheets", "cell"]);
    assert_eq!(cell.as_array().unwrap().len(), 1);
    let other_sheet = query(&["search", "vault", "device", "Паром", "sheets", "cell"]);
    assert_eq!(other_sheet.as_array().unwrap().len(), 1);
    let resolve =
        |vault, device, addr: &Value| query(&["resolve", vault, device, &addr.to_string()]);
    assert_eq!(resolve("vault", "device", &cell[0]["target"]), cell[0]);

    let renamed = dir.join("vault/Маршрут.arx");
    fs::rename(&file, &renamed).unwrap();
    assert_eq!(resolve("vault", "device", &block)["context"], "Маршрут.arx");
    write_note(&renamed, json!([later, arrival]));
    assert_eq!(
        resolve("vault", "device", &block)["label"],
        "Встречаемся у вокзала"
    );

    ok(dir, &["create", &server.url, "owner"]);
    fs::write(dir.join("space.json"), ok(dir, &["address", "owner"])).unwrap();
    fs::write(
        dir.join("reader.pub"),
        ok(dir, &["device", "space.json", "reader"]),
    )
    .unwrap();
    ok(dir, &["grant", "owner", "reader.pub"]);
    ok(dir, &["sync", "owner", "vault", "device"]);
    ok(dir, &["sync", "reader", "phone", "mobile-state"]);
    assert_eq!(
        resolve("phone", "mobile-state", &purchase),
        resolve("vault", "device", &purchase)
    );
    assert_eq!(
        resolve("phone", "mobile-state", &block),
        resolve("vault", "device", &block)
    );
    assert_eq!(
        resolve("phone", "mobile-state", &other_sheet[0]["target"]),
        other_sheet[0]
    );
    assert!(!dir.join("mobile-state/lfs-cache/chunks").exists());

    let id = purchase.clone();
    let mut foreign = id;
    foreign["space"] = json!("another-space");
    assert_eq!(resolve("vault", "device", &foreign), Value::Null);
    write_note(&renamed, json!([later]));
    assert_eq!(resolve("vault", "device", &block), Value::Null);
    assert_eq!(search("вокзал").as_array().unwrap().len(), 2);
}

#[test]
fn legacy_cli_import_is_repeatable_and_keeps_unrelated_files() {
    use serde_json::{Value, json};
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    let old = dir.join("old");
    fs::create_dir(&old).unwrap();
    let envelope = json!({"note":include_str!("../../editor/fixtures/Заметка.arx"),"workbook":include_str!("../../editor/fixtures/План.arxs"),"sheets_enabled":false}).to_string();
    fs::write(old.join("workspace.json"), &envelope).unwrap();
    let ids = ok(dir, &["import-local", "old"]);
    let parsed: Value = serde_json::from_slice(&ids).unwrap();
    assert_eq!(parsed["sheets_enabled"], false);
    ok(
        dir,
        &[
            "init-local",
            "http://127.0.0.1:1/commands",
            "owner",
            "vault",
            "device",
        ],
    );
    let target = dir.join("vault/Заметка.arx");
    fs::write(&target, include_bytes!("../../editor/fixtures/Заметка.arx")).unwrap();
    let copy = ["import-local", "old", "vault", "device"];
    assert!(!call(dir, &copy).status.success());
    assert_eq!(
        fs::read(&target).unwrap(),
        include_bytes!("../../editor/fixtures/Заметка.arx")
    );
    fs::rename(&target, dir.join("vault/Другая.arx")).unwrap();
    assert_eq!(ok(dir, &copy), ids);
    assert_eq!(ok(dir, &copy), ids);
    let checkout = Checkout::open(dir.join("vault")).unwrap();
    let resolved = checkout
        .replica()
        .resolve_path("Заметка.arx")
        .unwrap()
        .unwrap();
    assert_eq!(resolved.id, parsed["note"]);
    assert_eq!(checkout.replica().objects().unwrap().len(), 3);
    drop(checkout);
    fs::rename(&target, dir.join("vault/Перенесена.arx")).unwrap();
    assert_eq!(ok(dir, &copy), ids);
    fs::write(&target, include_bytes!("../../editor/fixtures/Заметка.arx")).unwrap();
    assert_eq!(ok(dir, &copy), ids);
    let checkout = Checkout::open(dir.join("vault")).unwrap();
    assert_eq!(
        checkout.replica().object(&resolved.id).unwrap().path,
        "Перенесена.arx"
    );
    assert_ne!(
        checkout
            .replica()
            .resolve_path("Заметка.arx")
            .unwrap()
            .unwrap()
            .id,
        resolved.id
    );
    assert_eq!(
        fs::read_to_string(old.join("workspace.json")).unwrap(),
        envelope
    );
}
