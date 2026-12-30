//! What a server remembers must never win from the database. Needs SKIPPER_TEST_PG; skipped
//! otherwise.

use skipper_config::{Changes, ConfigError, ConfigStore};
use skipper_core::DataType::Real;
use skipper_model::{Attribute, EquipmentLevel, Instance, Template};

fn tank(attribute: &str) -> Template {
    Template::new("Tank", EquipmentLevel::Unit)
        .param("db")
        .attr(Attribute::new(attribute, Real).io("DB{db}.DBD0"))
}

fn object(name: &str, parent: &str) -> Instance {
    Instance::new(name, "Tank")
        .in_parent(parent)
        .on_device("PLC1")
        .param("db", 1)
}

fn save(instances: Vec<Instance>) -> Changes {
    Changes {
        instances,
        ..Default::default()
    }
}

fn refused<T: std::fmt::Debug>(r: Result<T, ConfigError>) -> String {
    match r {
        Err(ConfigError::Invalid(e)) => e[0].to_string(),
        other => panic!("{other:?}"),
    }
}

/// Two servers on one database, and a definition that is rewritten in place.
#[tokio::test]
async fn sees_what_others_do() {
    let Ok(base) = std::env::var("SKIPPER_TEST_PG") else {
        return;
    };
    let schema = format!("cache_{}", std::process::id());
    let (c, conn) = tokio_postgres::connect(&base, tokio_postgres::NoTls)
        .await
        .expect("connect");
    tokio::spawn(conn);
    c.batch_execute(&format!(
        "DROP SCHEMA IF EXISTS {schema} CASCADE; CREATE SCHEMA {schema}; SET search_path = {schema};"
    ))
    .await
    .expect("schema");
    let conn = format!("{base} options='-csearch_path={schema}'");
    let a = ConfigStore::connect(&conn).await.expect("a");
    let b = ConfigStore::connect(&conn).await.expect("b");

    let mut first = save(vec![
        Instance::new("Hall", "Area"),
        Instance::new("Yard", "Area"),
        object("TA100100", "Hall"),
    ]);
    first.templates = vec![Template::new("Area", EquipmentLevel::Area), tank("Level")];
    a.save(&first, "eng", None).await.expect("first");
    assert_eq!(b.configured().await.expect("b").instances.len(), 3);

    // The other server removes an area: this one must not put a tank in it.
    let gone = Changes {
        delete_instances: vec!["Yard".into()],
        ..Default::default()
    };
    b.save(&gone, "eng", None).await.expect("gone");
    let e = refused(
        a.save(&save(vec![object("TA100200", "Yard")]), "eng", None)
            .await,
    );
    assert!(e.contains("Yard"), "{e}");

    // A refused save, or only a preview, changes nothing for the next one.
    let wrong = save(vec![object("TA100300", "Hall").param("db", "x")]);
    for _ in 0..2 {
        refused(a.preview(&wrong).await);
        refused(a.save(&wrong, "eng", None).await);
    }
    let fine = save(vec![object("TA100300", "Hall")]);
    a.preview(&fine).await.expect("preview");
    let e = refused(
        a.save(
            &save(vec![Instance::new("YV1", "Tank").in_parent("TA100300")]),
            "eng",
            None,
        )
        .await,
    );
    assert!(!e.is_empty());
    assert_eq!(a.save(&fine, "eng", None).await.expect("save").len(), 1);

    // The other server changes the template: everybody deploys that one.
    let changed = Changes {
        templates: vec![tank("Height")],
        ..Default::default()
    };
    assert_eq!(b.save(&changed, "eng", None).await.expect("b").len(), 3);
    let plan = a.deploy("plc", "eng", None, false).await.expect("deploy");
    assert_eq!(plan.steps.len(), 5, "{plan:?}");
    assert_eq!(
        a.configured().await.expect("a"),
        b.deployed("plc").await.expect("b")
    );
    let again = b.deploy("plc", "eng", None, false).await.expect("again");
    assert!(again.is_empty(), "{again:?}");

    // As a migration does: the same version with another definition.
    c.execute(
        "UPDATE object_version SET definition = jsonb_set(definition, '{description}', '\"new\"')
          WHERE name = 'Hall'",
        &[],
    )
    .await
    .expect("update");
    let hall = |m: Vec<Instance>| m.into_iter().find(|i| i.name == "Hall");
    let read = hall(a.configured().await.expect("a").instances);
    assert_eq!(read.map(|i| i.description), Some("new".to_string()));
    c.batch_execute(&format!("DROP SCHEMA {schema} CASCADE"))
        .await
        .expect("drop");
}
