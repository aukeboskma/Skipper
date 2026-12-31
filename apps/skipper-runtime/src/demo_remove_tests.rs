use super::*;
use serde_json::from_value;

const NEW: &str = include_str!("../../../deploy/examples/demo-plant/demo-plant.json");
const OLD: &str = include_str!("../../../deploy/examples/demo-plant-old/demo-plant.json");

fn model(text: &str) -> Model {
    serde_json::from_str(text).unwrap()
}

fn add(m: &mut Model, instance: Value) {
    m.instances.push(from_value(instance).unwrap());
}

/// `m` as it is after the changes; it must still be a valid model.
fn after(m: &Model, c: &Changes) -> Model {
    let mut m = m.clone();
    m.instances
        .retain(|i| !c.delete_instances.contains(&i.name));
    m.templates
        .retain(|t| !c.delete_templates.contains(&t.name));
    for i in &c.instances {
        *m.instances.iter_mut().find(|x| x.name == i.name).unwrap() = i.clone();
    }
    m.devices.retain(|d| !c.delete_devices.contains(&d.name));
    skipper_model::Resolver::new(&m.templates, &m.instances)
        .unwrap()
        .validate()
        .unwrap();
    m
}

#[test]
fn only_the_demo_leaves_an_empty_model() {
    for text in [NEW, OLD] {
        let m = model(text);
        let left = after(&m, &plan(&m, &[model(NEW), model(OLD)]));
        assert_eq!(left, Model::default());
    }
}

#[test]
fn what_is_not_of_the_demo_stays() {
    let mut m = model(NEW);
    // An own tank in an area of the demo, with a template of the demo, on a real PLC.
    let mut own = m.devices[0].clone();
    own.name = "PLC9".into();
    if let DeviceKind::S7 { address, .. } = &mut own.kind {
        *address = "192.0.2.9:102".into();
    }
    m.devices.push(own);
    let mut tank =
        serde_json::to_value(m.instances.iter().find(|i| i.name == "PV100101").unwrap()).unwrap();
    tank["name"] = json!("PV990101");
    tank["device"] = json!("PLC9");
    tank["parent"] = json!("Intake");
    add(&mut m, tank);
    let left = after(&m, &plan(&m, &[model(NEW)]));
    let own: Vec<_> = left
        .instances
        .iter()
        .map(|i| (&*i.name, &i.parent))
        .collect();
    assert_eq!(own, [("PV990101", &None)]);
    assert!(left.templates.iter().any(|t| t.name == "Demo_Valve"));
    assert_eq!(left.devices.len(), 1);
}

#[test]
fn a_real_plc_with_the_same_names_stays() {
    let mut m = model(&NEW.replace("127.0.0.1:1010", "192.0.2.1:10"));
    for d in &mut m.devices {
        if let DeviceKind::S7 { address, .. } = &mut d.kind {
            *address = "192.0.2.1:102".into();
        }
    }
    let c = plan(&m, &[model(NEW), model(OLD)]);
    assert!(c.delete_devices.is_empty());
    assert!(!c.delete_instances.iter().any(|n| n == "TA100100"));
}

/// Needs SKIPPER_TEST_PG; skipped otherwise. Runs in a schema of its own.
#[tokio::test]
async fn changed_visuals_and_own_accounts_stay() {
    let Ok(conn) = std::env::var("SKIPPER_TEST_PG") else {
        return;
    };
    let mut c = skipper_historian::connect(&conn).await.unwrap();
    let schema = format!("demo_remove_test_{}", std::process::id());
    c.batch_execute(&format!(
        "CREATE SCHEMA {schema}; SET search_path = {schema}"
    ))
    .await
    .unwrap();
    crate::hmi::migrate(&mut c).await.unwrap();
    crate::users::migrate(&mut c).await.unwrap();
    crate::rights::migrate(&mut c).await.unwrap();
    let docs: Vec<_> = ["A", "B", "C", "D"]
        .map(|n| (DocKind::Symbol, n.to_string(), json!({ "n": 1 })))
        .into();
    // B was changed, C was pulled by somebody without a change, D is on an own display.
    for (kind, name, n, by, minor) in [
        ("symbol", "A", 0, USER, 0),
        ("symbol", "B", 1, USER, 0),
        ("symbol", "B", 2, "x", 1),
        ("symbol", "C", 1, "x", 0),
        ("symbol", "D", 1, USER, 0),
        ("display", "Own", 1, "x", 0),
    ] {
        c.execute(
            "INSERT INTO hmi_doc (kind, name, major, minor, patch, doc, comment, saved_by)
             VALUES ($1, $2, 1, $5, 0, $3, '', $4)",
            &[
                &kind,
                &name,
                &json!({ "n": n, "symbol": if name == "Own" { "D" } else { "" } }),
                &by,
                &minor,
            ],
        )
        .await
        .unwrap();
    }
    let docs: Vec<_> = docs
        .into_iter()
        .map(|(k, n, _)| (k, n, json!({ "n": 1, "symbol": "", "home": true })))
        .collect();
    let (gone, kept) = remove_docs(&mut c, &docs, &BTreeSet::new()).await.unwrap();
    assert_eq!(gone, ["symbol A", "symbol C"]);
    assert_eq!(kept, ["symbol B", "symbol D"]);

    let hash = |p: &str| crate::auth::hash_password(p).unwrap();
    let add = "INSERT INTO app_user (name, password_hash, role, created_by, changed_by)
               VALUES ($1, $2, $3, 'x', 'x')";
    for (name, password, role) in [
        ("engineer", "engineer", "engineer"),
        ("operator", "own", "operator"),
        ("kijker", "kijker", "viewer"),
    ] {
        c.execute(add, &[&name, &hash(password), &role])
            .await
            .unwrap();
    }
    let got = remove_users(&c, false).await.unwrap();
    assert_eq!(got, (vec!["kijker".to_string()], true));
    c.execute(add, &[&"own", &hash("own"), &"engineer"])
        .await
        .unwrap();
    let got = remove_users(&c, false).await.unwrap();
    assert_eq!(got, (vec!["engineer".to_string()], false));
    c.batch_execute(&format!("DROP SCHEMA {schema} CASCADE"))
        .await
        .unwrap();
}
