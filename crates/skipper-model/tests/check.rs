//! Checking only what a change touches must say exactly what checking everything says.

use serde_json::json;
use skipper_core::DataType::{Bool, Real};
use skipper_model::check::check;
use skipper_model::deploy::Model;
use skipper_model::{
    Attribute, AttributeOverride, BatchBinding, Calc, Device, EquipmentLevel as L, Instance,
    Script, Template, Trigger,
};

fn device(json: serde_json::Value) -> Device {
    serde_json::from_value(json).unwrap_or_else(|e| panic!("{e}"))
}

fn calc(name: &str, formula: &str) -> Attribute {
    let mut a = Attribute::new(name, Real);
    a.calc = Some(Calc::new(formula));
    a
}

/// Every way in which one object can depend on another.
fn plant() -> Model {
    let mut tank = Template::new("Tank", L::Unit)
        .param("db")
        .attr(Attribute::new("Level", Real).io("DB{db}.DBD0").historize())
        .attr(Attribute::new("Batch", Real).io("DB{db}.DBD4").historize())
        .attr(calc("Double", "Level * 2"));
    let binding = json!({ "batch_id": "Batch", "step": "Level" });
    let binding: BatchBinding = serde_json::from_value(binding).unwrap_or_else(|e| panic!("{e}"));
    tank.batch = Some(binding);
    let mut follower = Template::new("Follower", L::ControlModule).param("tank");
    let trigger = Trigger::Change {
        attribute: "{tank}.Batch".into(),
    };
    follower
        .scripts
        .push(Script::new("Follow", trigger, "pass"));
    Model {
        templates: vec![
            Template::new("Area", L::Area),
            tank,
            Template::new("BigTank", L::Unit).derive_from("Tank"),
            Template::new("Valve", L::ControlModule)
                .param("db")
                .attr(Attribute::new("Open", Bool).io("DB{db}.DBX0.0").historize()),
            follower,
            Template::new("Sum", L::ControlModule).attr(calc("Total", "TA100100.Double + 1")),
            Template::new("Plain", L::ControlModule),
        ],
        instances: vec![
            Instance::new("Hall", "Area"),
            Instance::new("TA100100", "Tank")
                .in_parent("Hall")
                .on_device("PLC1")
                .param("db", 1),
            Instance::new("TA100200", "BigTank")
                .in_parent("Hall")
                .on_device("PLC1")
                .param("db", 2),
            Instance::new("YV100100", "Valve")
                .in_parent("TA100100")
                .on_device("PLC1")
                .param("db", 3),
            Instance::new("FO100100", "Follower")
                .in_parent("TA100100")
                .param("tank", "TA100200"),
            Instance::new("SU100100", "Sum").in_parent("TA100200"),
            Instance::new("XX100100", "Plain").in_parent("TA100100"),
        ],
        devices: vec![device(
            json!({ "name": "PLC1", "kind": "s7", "address": "192.0.2.1", "rack": 0, "slot": 2 }),
        )],
    }
}

fn template<'a>(m: &'a mut Model, name: &str) -> Option<&'a mut Template> {
    m.templates.iter_mut().find(|t| t.name == name)
}

fn change(m: &mut Model, name: &str, f: impl Fn(&mut Template)) {
    if let Some(t) = template(m, name) {
        f(t)
    }
}

fn with(m: &mut Model, name: &str, f: impl Fn(&mut Instance)) {
    m.instances
        .iter_mut()
        .filter(|i| i.name == name)
        .for_each(f);
}

fn swap(t: &mut Template, a: Attribute) {
    t.attributes.retain(|x| x.name != a.name);
    t.attributes.push(a);
}

type Edit = (&'static str, fn(&mut Model));

/// These are allowed; every other edit must be refused.
const FINE: [&str; 2] = ["fine", "device gone"];

const EDITS: [Edit; 25] = [
    ("fine", |m| {
        with(m, "YV100100", |i| i.description = "x".into())
    }),
    ("no parameter", |m| {
        with(m, "YV100100", |i| i.parameters.clear())
    }),
    ("bad address", |m| {
        with(m, "TA100200", |i| {
            _ = i.parameters.insert("db".into(), "x".into())
        })
    }),
    ("no device", |m| with(m, "YV100100", |i| i.device = None)),
    ("parent and trigger gone", |m| {
        m.instances.retain(|i| i.name != "TA100200")
    }),
    ("formula source gone", |m| {
        m.instances.retain(|i| i.name != "TA100100")
    }),
    ("own ancestor", |m| {
        with(m, "Hall", |i| i.parent = Some("TA100100".into()))
    }),
    ("level of a child", |m| {
        change(m, "Plain", |t| t.level = L::Area)
    }),
    ("level of a parent", |m| {
        change(m, "Area", |t| t.level = L::ControlModule)
    }),
    ("attribute gone", |m| {
        change(m, "Tank", |t| t.attributes.retain(|a| a.name != "Level"))
    }),
    ("trigger attribute gone", |m| {
        change(m, "Tank", |t| t.attributes.retain(|a| a.name != "Batch"))
    }),
    ("not logged", |m| {
        change(m, "Tank", |t| {
            t.attributes.iter_mut().for_each(|a| a.historize = false)
        })
    }),
    ("not logged here", |m| {
        with(m, "TA100100", |i| {
            let o = AttributeOverride {
                historize: Some(false),
                ..Default::default()
            };
            i.overrides.insert("Level".into(), o);
        })
    }),
    ("formula in a circle", |m| {
        change(m, "Tank", |t| swap(t, calc("Double", "SU100100.Total")))
    }),
    ("formula", |m| {
        change(m, "Sum", |t| swap(t, calc("Total", "1 +")))
    }),
    ("template gone", |m| {
        m.templates.retain(|t| t.name != "Tank")
    }),
    ("template cycle", |m| {
        change(m, "Tank", |t| t.parent = Some("BigTank".into()))
    }),
    ("other template", |m| {
        with(m, "TA100200", |i| i.template = "Valve".into())
    }),
    ("other kind of device", |m| {
        m.devices = vec![device(
            json!({ "name": "PLC1", "kind": "modbus", "address": "192.0.2.1" }),
        )]
    }),
    ("device gone", |m| m.devices.clear()),
    ("follows nothing", |m| {
        with(m, "FO100100", |i| {
            _ = i.parameters.insert("tank".into(), "TA9".into())
        })
    }),
    ("shared twice", |m| {
        for t in ["Plain", "Valve"] {
            change(m, t, |t| {
                t.scripts.push(Script::new("Fn", Trigger::Shared, "pass"))
            });
        }
    }),
    ("twice", |m| m.instances.push(m.instances[0].clone())),
    ("name", |m| m.instances.push(Instance::new("1 2", "Area"))),
    ("override", |m| {
        with(m, "TA100100", |i| {
            i.overrides
                .insert("Nothing".into(), AttributeOverride::default());
        })
    }),
];

fn told(m: &Model, known: Option<&Model>) -> Vec<String> {
    let errors = check(m, known).err().unwrap_or_default();
    errors.iter().map(ToString::to_string).collect()
}

/// Every change and every pair of changes, after a model that was right.
#[test]
fn says_the_same_as_checking_everything() {
    let known = plant();
    assert_eq!(told(&known, None), Vec::<String>::new());
    for (first, a) in EDITS {
        let mut one = known.clone();
        a(&mut one);
        let all = told(&one, None);
        assert_eq!(told(&one, Some(&known)), all, "{first}");
        assert_eq!(all.is_empty(), FINE.contains(&first), "{first}: {all:?}");
        for (second, b) in EDITS {
            let mut two = one.clone();
            b(&mut two);
            let all = told(&two, None);
            assert_eq!(told(&two, Some(&known)), all, "{first} + {second}");
        }
    }
}

/// The right model may be any other one: other servers save too.
#[test]
fn any_right_model_will_do() {
    let other = Model {
        templates: vec![Template::new("Area", L::Area)],
        instances: vec![Instance::new("Hall", "Area")],
        devices: vec![],
    };
    assert_eq!(told(&other, None), Vec::<String>::new());
    for (name, edit) in EDITS {
        let mut m = plant();
        edit(&mut m);
        assert_eq!(told(&m, Some(&other)), told(&m, None), "{name}");
    }
}
