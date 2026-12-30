//! The model as only what changed. Needs SKIPPER_TEST_PG; skipped otherwise.

use skipper_config::{Changes, ConfigStore};
use skipper_model::{Attribute, EquipmentLevel, Instance, Template};

async fn store() -> Option<ConfigStore> {
    let base = std::env::var("SKIPPER_TEST_PG").ok()?;
    let schema = format!("since_{}", std::process::id());
    let (c, conn) = tokio_postgres::connect(&base, tokio_postgres::NoTls)
        .await
        .expect("connect");
    tokio::spawn(conn);
    c.batch_execute(&format!(
        "DROP SCHEMA IF EXISTS {schema} CASCADE; CREATE SCHEMA {schema};"
    ))
    .await
    .expect("schema");
    let conn = format!("{base} options='-csearch_path={schema}'");
    Some(ConfigStore::connect(&conn).await.expect("store"))
}

fn motor(min: &str) -> Template {
    Template::new("Motor", EquipmentLevel::ControlModule)
        .attr(Attribute::new(min, skipper_core::DataType::Bool))
}

#[tokio::test]
async fn only_what_changed_and_what_is_gone() {
    let Some(s) = store().await else { return };
    let mut pump = Template::new("Pump", EquipmentLevel::ControlModule);
    pump.parent = Some("Motor".into());
    let first = Changes {
        templates: vec![
            motor("Running"),
            pump,
            Template::new("Valve", EquipmentLevel::ControlModule),
        ],
        instances: vec![
            Instance::new("PU100100", "Pump"),
            Instance::new("YV100100", "Valve"),
        ],
        ..Default::default()
    };
    s.save(&first, "eng", None).await.expect("save");
    let all = s.model_since("plc", None).await.expect("all");
    assert_eq!((all.model.instances.len(), all.deployment), (2, 0));
    assert!(all.removed.is_none() && all.deployed.is_some());

    // Far enough past the overlap, as if nothing was saved for a while.
    let later = Some((all.mark + 3600.0, 0));
    let none = s.model_since("plc", later).await.expect("none");
    assert!(none.model.instances.is_empty() && none.model.templates.is_empty());
    assert!(none.removed.is_some_and(|r| r.instances.is_empty()));
    assert!(none.deployed.is_none());

    // A changed template gives the objects of templates below it a version, and no others.
    let changes = Changes {
        templates: vec![motor("Runs")],
        ..Default::default()
    };
    let saved = s.save(&changes, "eng", None).await.expect("save");
    let names: Vec<&str> = saved.iter().map(|x| x.name.as_str()).collect();
    assert_eq!(names, ["Motor", "PU100100"]);

    let changes = Changes {
        delete_instances: vec!["YV100100".into()],
        ..Default::default()
    };
    s.save(&changes, "eng", None).await.expect("delete");
    s.deploy("plc", "eng", None, false).await.expect("deploy");
    let now = s
        .model_since("plc", Some((all.mark, 0)))
        .await
        .expect("now");
    assert_eq!(now.removed.expect("removed").instances, ["YV100100"]);
    let names: Vec<&str> = now
        .model
        .instances
        .iter()
        .map(|i| i.name.as_str())
        .collect();
    assert_eq!(names, ["PU100100"]);
    let deployed = now.deployed.expect("another deployment");
    assert_eq!(deployed.instances["PU100100"], "2.0.0");
    let again = s.model_since("plc", Some((all.mark, now.deployment))).await;
    assert!(again.expect("again").deployed.is_none());

    // Made again: it is there, and no longer gone.
    let changes = Changes {
        instances: vec![Instance::new("YV100100", "Valve")],
        ..Default::default()
    };
    s.save(&changes, "eng", None).await.expect("again");
    let now = s
        .model_since("plc", Some((all.mark, 0)))
        .await
        .expect("now");
    assert!(now.removed.expect("removed").instances.is_empty());
    assert_eq!(now.model.instances.len(), 2);
}
