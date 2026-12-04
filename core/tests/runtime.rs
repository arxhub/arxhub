#![cfg(not(target_arch = "wasm32"))]

use arx_core::runtime::jobs::{Readiness, State};
use arx_core::runtime::{Runtime, ServicePlugin};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
struct A;
struct B;

#[test]
fn collector_sees_successful_contributions_independent_of_registration_order() {
    let catalogue = ServicePlugin::new("catalogue", |ctx| {
        let entries = ctx
            .contributions::<u32>()?
            .map(|(id, n)| (id, *n))
            .collect::<Vec<_>>();
        ctx.publish(entries)
    })
    .collects::<u32>()
    .provides::<Vec<(&str, u32)>>();
    let good =
        ServicePlugin::new("good", |ctx| ctx.contribute("entry", 1_u32)).contributes::<u32>();
    let bad = ServicePlugin::new("bad", |ctx| {
        ctx.contribute("partial", 2_u32)?;
        Err("could not initialize provider".into())
    })
    .contributes::<u32>();
    let app = Runtime::launch(vec![catalogue, bad, good], &["catalogue"]).unwrap();
    assert_eq!(
        app.services().get::<Vec<(&str, u32)>>().unwrap(),
        &[("entry", 1)]
    );
    assert_eq!(app.failures()[0].plugin, "bad");
}

#[test]
fn attributes_a_failed_required_dependency_to_its_provider() {
    let app = ServicePlugin::new("app", |_| Ok(())).requires::<A>();
    let provider =
        ServicePlugin::new("provider", |_| Err("invalid configuration".into())).provides::<A>();
    let failure = Runtime::launch(vec![app, provider], &["app"])
        .err()
        .unwrap();
    assert_eq!(failure.plugin, "provider");
    assert_eq!(failure.cause.to_string(), "invalid configuration");
}
#[test]
fn rejects_broken_graph_before_effects() {
    fn never(_: &mut arx_core::runtime::Context<'_>) -> arx_core::PluginResult {
        panic!("factory ran before validation")
    }
    for (specs, detail) in [
        (
            vec![ServicePlugin::new("a", never).requires::<B>()],
            "missing provider",
        ),
        (
            vec![
                ServicePlugin::new("a", never).provides::<A>(),
                ServicePlugin::new("b", never).provides::<A>(),
            ],
            "already provided",
        ),
        (
            vec![
                ServicePlugin::new("a", never)
                    .provides::<A>()
                    .requires::<B>(),
                ServicePlugin::new("b", never)
                    .provides::<B>()
                    .requires::<A>(),
            ],
            "a -> b -> a",
        ),
    ] {
        assert!(
            Runtime::launch(specs, &["a"])
                .err()
                .unwrap()
                .to_string()
                .contains(detail)
        );
    }
}
#[test]
fn isolates_failure_and_joins_background_resource_before_returning() {
    let closed = Arc::new(AtomicBool::new(false));
    let finished = closed.clone();
    let live = ServicePlugin::new("live", move |ctx| {
        let status = ctx.background("open", move |worker| {
            worker.ready();
            worker.wait_for_stop();
            finished.store(true, Ordering::Release);
            Ok(())
        })?;
        ctx.publish(status)
    })
    .provides::<Readiness>();
    let bad = ServicePlugin::new("bad", |ctx| {
        ctx.publish(A)?;
        ctx.contribute("broken", 123_u32)?;
        panic!("intentional")
    })
    .contributes::<u32>()
    .provides::<A>();
    let skipped =
        ServicePlugin::new("skipped", |_| panic!("missing runtime dependency")).requires::<A>();
    let app = Runtime::launch(vec![skipped, live, bad], &["live"]).unwrap();
    let ready = app.services().get::<Readiness>().unwrap().clone();
    assert_eq!(ready.wait(), State::Ready);
    assert!(app.services().get::<A>().is_err());
    assert!(app.services().contribution::<u32>("broken").is_none());
    assert_eq!(app.failures().len(), 2);
    app.stop();
    assert!(closed.load(Ordering::Acquire));
    assert_eq!(ready.state(), State::Stopped);
}
