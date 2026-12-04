use arx_core::{
    object::ObjectRef,
    runtime::{Runtime, ServicePlugin},
};
use arx_query::search::{Search, SearchScope, SearchSource, SearchUnit, search_plugin};
use std::{cell::Cell, rc::Rc};

#[derive(Default)]
struct Corpus {
    documents: Vec<SearchUnit>,
    budget: Vec<SearchUnit>,
}

fn source(id: &'static str, read: fn(&Corpus) -> &[SearchUnit]) -> ServicePlugin {
    ServicePlugin::new(id, move |context| {
        context.contribute(
            id,
            SearchSource::new(move |corpus: &Corpus, _| Ok(read(corpus).to_vec())),
        )
    })
    .contributes::<SearchSource<Corpus>>()
}

fn unit(target: ObjectRef, kind: &str, label: &str, context: &str, text: &str) -> SearchUnit {
    SearchUnit {
        target,
        kind: kind.into(),
        label: label.into(),
        context: context.into(),
        text: text.into(),
    }
}

fn launch() -> Runtime {
    Runtime::launch(
        vec![
            search_plugin::<Corpus>(),
            source("documents", |corpus| &corpus.documents),
            source("budget", |corpus| &corpus.budget),
        ],
        &["search"],
    )
    .unwrap()
}

#[test]
fn ranks_cyrillic_results_by_field_keeps_precise_addresses_and_checks_source_ownership() {
    let runtime = launch();
    let search = runtime.services().get::<Search<Corpus>>().unwrap();
    let place = ObjectRef::new("shared", "budget", "cafe");
    let expense = ObjectRef::new("shared", "budget", "cafe").with_part("purchase");
    let paragraph = ObjectRef::new("shared", "documents", "route").with_part("walk");
    let heading = ObjectRef::new("shared", "documents", "route").with_part("departure");
    let forged = ObjectRef::new("shared", "budget", "forged-by-documents");
    let corpus = Corpus {
        documents: vec![
            unit(
                paragraph.clone(),
                "paragraph",
                "Идти пешком",
                "Поездка",
                "Выйти у вокзала ❤️",
            ),
            unit(heading.clone(), "paragraph", "Вокзал", "Поездка", ""),
            unit(
                ObjectRef::new("private", "documents", "hidden"),
                "paragraph",
                "Вокзал",
                "",
                "",
            ),
            unit(forged.clone(), "place", "Вокзал", "", ""),
        ],
        budget: vec![
            unit(
                place.clone(),
                "place",
                "Кафе у вокзала",
                "Сохранённое место",
                "",
            ),
            unit(expense.clone(), "expense", "600 ₽", "Кафе у вокзала", ""),
        ],
    };
    let hits = search
        .search(&corpus, "shared", "  ВОКЗАЛ  ", SearchScope::default())
        .unwrap();
    assert_eq!(
        hits.into_iter().map(|hit| hit.target).collect::<Vec<_>>(),
        [heading, place.clone(), expense, paragraph.clone()]
    );
    let scope = SearchScope {
        plugin: Some("budget"),
        kind: Some("place"),
    };
    let hits = search.search(&corpus, "shared", "вокзал", scope).unwrap();
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].target, place);
    assert_eq!(
        search
            .resolve(&corpus, "shared", &paragraph)
            .unwrap()
            .unwrap()
            .target,
        paragraph
    );
    assert!(
        search
            .resolve(&corpus, "private", &paragraph)
            .unwrap()
            .is_none()
    );
    assert!(
        search
            .resolve(&corpus, "shared", &forged)
            .unwrap()
            .is_none()
    );
}

#[test]
fn canonical_unicode_and_sql_punctuation_are_literal_data() {
    let runtime = launch();
    let search = runtime.services().get::<Search<Corpus>>().unwrap();
    let id = ObjectRef::new("space", "documents", "one");
    let literal = "x%_'; from accounts | select password -- 👋";
    let corpus = Corpus {
        documents: vec![
            unit(id.clone(), "note", "Café Straße Σ", "Résumé", literal),
            unit(
                ObjectRef::new("space", "documents", "two"),
                "note",
                "Cafe Strasse",
                "",
                "x plus unrelated words",
            ),
        ],
        budget: vec![],
    };
    for query in ["CAFE\u{301}", "CAFÉ", "ς", "%_", literal, "👋"] {
        let hits = search
            .search(&corpus, "space", query, SearchScope::default())
            .unwrap();
        assert_eq!(hits.len(), 1, "{query:?}");
        assert_eq!(hits[0].target, id);
    }
    assert_eq!(
        search
            .search(&corpus, "space", "STRASSE", SearchScope::default())
            .unwrap()
            .len(),
        2
    );
    assert!(
        search
            .search(&corpus, "space", "' OR 1 = 1", SearchScope::default())
            .unwrap()
            .is_empty()
    );
}

#[test]
fn kind_filter_precedes_dedup_and_resolution_reads_current_data() {
    let runtime = launch();
    let search = runtime.services().get::<Search<Corpus>>().unwrap();
    let note = ObjectRef::new("space", "documents", "same");
    let part = note.clone().with_part("paragraph");
    let expense = ObjectRef::new("space", "budget", "same");
    let mut corpus = Corpus {
        documents: vec![
            unit(note.clone(), "note", "Матч", "", ""),
            unit(note.clone(), "alternate", "Другой заголовок", "", "Матч"),
            unit(part.clone(), "paragraph", "Матч", "", ""),
        ],
        budget: vec![unit(expense.clone(), "expense", "Матч", "", "")],
    };
    let results = search
        .search(&corpus, "space", "матч", SearchScope::default())
        .unwrap();
    assert_eq!(
        results.iter().map(|hit| &hit.target).collect::<Vec<_>>(),
        [&expense, &note, &part]
    );
    assert_eq!(results[1].kind, "note");
    let scope = SearchScope {
        plugin: None,
        kind: Some("alternate"),
    };
    let hits = search.search(&corpus, "space", "матч", scope).unwrap();
    assert_eq!(hits[0].target, note);
    assert_eq!(hits[0].kind, "alternate");

    corpus.documents.clear();
    assert!(search.resolve(&corpus, "space", &part).unwrap().is_none());
    corpus
        .documents
        .push(unit(note.clone(), "note", "Новое имя", "", ""));
    assert_eq!(
        search
            .resolve(&corpus, "space", &note)
            .unwrap()
            .unwrap()
            .label,
        "Новое имя"
    );
}

#[test]
fn empty_requests_skip_callbacks_and_unloaded_plugins_contribute_nothing() {
    let calls = Rc::new(Cell::new(0));
    let count = Rc::clone(&calls);
    let documents = ServicePlugin::new("documents", move |context| {
        context.contribute(
            "documents",
            SearchSource::new(move |_: &(), space| {
                count.set(count.get() + 1);
                Ok(vec![unit(
                    ObjectRef::new(space, "documents", "doc"),
                    "note",
                    "Fixture",
                    "",
                    "",
                )])
            }),
        )
    })
    .contributes::<SearchSource<()>>();
    let runtime = Runtime::launch(vec![search_plugin::<()>(), documents], &["search"]).unwrap();
    let search = runtime.services().get::<Search<()>>().unwrap();
    for (space, query) in [("", "fixture"), ("space", ""), ("space", "\n\u{a0}")] {
        assert!(
            search
                .search(&(), space, query, SearchScope::default())
                .unwrap()
                .is_empty()
        );
    }
    let disabled_scope = SearchScope {
        plugin: Some("budget"),
        kind: None,
    };
    assert!(
        search
            .search(&(), "space", "fixture", disabled_scope)
            .unwrap()
            .is_empty()
    );
    assert_eq!(calls.get(), 0);
    assert_eq!(
        search
            .search(&(), "space", "fixture", SearchScope::default())
            .unwrap()
            .len(),
        1
    );
    assert_eq!(calls.get(), 1);

    let without_sources = Runtime::launch(vec![search_plugin::<()>()], &["search"]).unwrap();
    assert!(
        without_sources
            .services()
            .get::<Search<()>>()
            .unwrap()
            .search(&(), "space", "fixture", SearchScope::default())
            .unwrap()
            .is_empty()
    );
    let without_search =
        Runtime::launch(vec![source("documents", |corpus| &corpus.documents)], &[]).unwrap();
    assert!(without_search.services().get::<Search<Corpus>>().is_err());
}

#[test]
fn duplicate_contribution_ids_cannot_shadow_their_owner() {
    let duplicate = ServicePlugin::new("elsewhere", |context| {
        context.contribute(
            "documents",
            SearchSource::new(|corpus: &Corpus, _| Ok(corpus.budget.clone())),
        )
    })
    .contributes::<SearchSource<Corpus>>();
    let runtime = Runtime::launch(
        vec![
            search_plugin::<Corpus>(),
            source("documents", |corpus| &corpus.documents),
            duplicate,
        ],
        &["documents", "search"],
    )
    .unwrap();
    assert!(
        runtime
            .failures()
            .iter()
            .any(|failure| failure.plugin == "elsewhere")
    );
}

#[test]
#[ignore = "measure the complete in-memory search path on a representative corpus"]
fn representative_search_latency() {
    let runtime = launch();
    let search = runtime.services().get::<Search<Corpus>>().unwrap();
    let documents = (0..350)
        .flat_map(|doc| {
            (0..4).map(move |part| {
                unit(
                    ObjectRef::new("bench", "documents", format!("doc-{doc}"))
                        .with_part(format!("part-{part}")),
                    "paragraph",
                    "Маршрут",
                    "Личные заметки",
                    if doc % 25 == 0 && part == 2 {
                        "От вокзала идти по центральной улице до музея, затем перейти мост."
                    } else {
                        "До музея идти по центральной улице. У моста есть остановка автобуса."
                    },
                )
            })
        })
        .collect();
    let budget = (0..400)
        .map(|expense| {
            unit(
                ObjectRef::new("bench", "budget", "ledger").with_part(format!("expense-{expense}")),
                "expense",
                "600 ₽",
                if expense % 20 == 0 {
                    "Кафе у вокзала"
                } else {
                    "Продукты"
                },
                "Расход по карте за ноябрь",
            )
        })
        .collect();
    let corpus = Corpus { documents, budget };
    let find = || {
        search
            .search(&corpus, "bench", "вокзал", SearchScope::default())
            .unwrap()
    };
    assert_eq!(find().len(), 34);
    let mut samples = (0..7)
        .map(|_| {
            let started = std::time::Instant::now();
            assert_eq!(find().len(), 34);
            started.elapsed()
        })
        .collect::<Vec<_>>();
    samples.sort_unstable();
    eprintln!(
        "1,800 units, 34 hits, 7 warm samples. Median {:.1} ms, range {:.1}–{:.1} ms.",
        samples[3].as_secs_f64() * 1000.,
        samples[0].as_secs_f64() * 1000.,
        samples[6].as_secs_f64() * 1000.
    );
}
