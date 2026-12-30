//! What is in the repository and in the environment, in a form that can be compared.
//!
//! A file counts when it is one of the two kinds that Skipper itself imports and exports:
//! `{"templates": [], "instances": [], "devices": []}` or `{"documents": [{kind, name, doc}]}`.
//! Both can have `text_lists` as well, and a file with only those counts too.
//! Other JSON files are left alone, and the screen says which.

use super::git::{Failure, File, Git};
use super::parallel::{compute, width};
use crate::hmi::DocKind;
use crate::texts::TextList;
use futures_util::stream::{self, StreamExt, TryStreamExt};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use skipper_config::Changes;
use skipper_model::deploy::Model;
use skipper_model::Device;
use std::collections::BTreeMap;
use std::sync::Arc;

/// In the order in which they are saved: what others refer to first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Device,
    /// A list of texts, see [`crate::texts`].
    TextList,
    Template,
    Instance,
    Symbol,
    Faceplate,
    Display,
    Layout,
}

impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Device => "device",
            Kind::Template => "template",
            Kind::TextList => "text_list",
            Kind::Instance => "instance",
            Kind::Symbol => "symbol",
            Kind::Faceplate => "faceplate",
            Kind::Display => "display",
            Kind::Layout => "layout",
        }
    }

    pub fn parse(s: &str) -> Option<Kind> {
        serde_json::from_value(Value::from(s)).ok()
    }

    /// In the model, and saved with [`Changes`].
    pub fn is_object(self) -> bool {
        matches!(self, Kind::Device | Kind::Template | Kind::Instance)
    }

    /// `None` for an object or a text list.
    pub fn doc(self) -> Option<DocKind> {
        match self {
            Kind::Device | Kind::Template | Kind::Instance | Kind::TextList => None,
            Kind::Symbol => Some(DocKind::Symbol),
            Kind::Faceplate => Some(DocKind::Faceplate),
            Kind::Display => Some(DocKind::Display),
            Kind::Layout => Some(DocKind::Layout),
        }
    }
}

impl From<DocKind> for Kind {
    fn from(k: DocKind) -> Kind {
        match k {
            DocKind::Symbol => Kind::Symbol,
            DocKind::Faceplate => Kind::Faceplate,
            DocKind::Display => Kind::Display,
            DocKind::Layout => Kind::Layout,
        }
    }
}

pub type Key = (Kind, String);
pub type Hashes = BTreeMap<Key, String>;

#[derive(Debug, Deserialize)]
pub struct Document {
    pub kind: DocKind,
    pub name: String,
    pub doc: Value,
}

#[derive(Debug, Deserialize)]
struct Documents {
    documents: Vec<Document>,
}

/// One file: its text lists, and the hashes of the rest.
struct Read {
    lists: Vec<TextList>,
    rest: Rest,
}

enum Rest {
    Objects(Box<Changes>, Hashes),
    Documents(Vec<(Key, String)>),
    Other,
}

fn read(path: &str, bytes: &[u8]) -> Result<Read, String> {
    let (content, lists) = parse(path, bytes)?;
    let rest = match content {
        Content::Objects(mut c) => {
            let m = Model {
                templates: std::mem::take(&mut c.templates),
                instances: std::mem::take(&mut c.instances),
                devices: std::mem::take(&mut c.devices),
            };
            let hashes = hashes_of(&m);
            (c.templates, c.instances, c.devices) = (m.templates, m.instances, m.devices);
            Rest::Objects(c, hashes)
        }
        Content::Documents(l) => {
            let key = |d: Document| ((Kind::from(d.kind), d.name), hash(&d.doc));
            Rest::Documents(l.into_iter().map(key).collect())
        }
        Content::Other => Rest::Other,
    };
    Ok(Read { lists, rest })
}

enum Content {
    Objects(Box<Changes>),
    Documents(Vec<Document>),
    Other,
}

#[derive(Deserialize)]
struct Lists {
    #[serde(default)]
    text_lists: Vec<TextList>,
}

fn parse(path: &str, bytes: &[u8]) -> Result<(Content, Vec<TextList>), String> {
    let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
    let mut v: Value = serde_json::from_slice(bytes).map_err(|e| format!("{path}: {e}"))?;
    let lists = v.as_object_mut().and_then(|m| m.remove("text_lists"));
    let lists = match lists {
        Some(l) => {
            let l: Lists = serde_json::from_value(serde_json::json!({ "text_lists": l }))
                .map_err(|e| format!("{path}: {e}"))?;
            let l = l.text_lists.into_iter().map(TextList::tidy);
            l.collect::<Result<_, _>>()
                .map_err(|e| format!("{path}: {e}"))?
        }
        None => Vec::new(),
    };
    let list = |k: &str| v.get(k).is_some_and(Value::is_array);
    let content = if list("documents") {
        let d: Documents = serde_json::from_value(v).map_err(|e| format!("{path}: {e}"))?;
        Content::Documents(d.documents)
    } else if ["templates", "instances", "devices"].into_iter().any(list) {
        let c = serde_json::from_value(v).map_err(|e| format!("{path}: {e}"))?;
        Content::Objects(Box::new(c))
    } else {
        Content::Other
    };
    Ok((content, lists))
}

/// The repository at one commit. Displays can be large, so only where they are is kept.
#[derive(Default)]
pub struct There {
    pub model: Model,
    pub hashes: Hashes,
    pub documents: BTreeMap<Key, Arc<File>>,
    pub text_lists: BTreeMap<String, TextList>,
    /// JSON files that hold something else.
    pub other: Vec<String>,
    /// Points of the I/O list in the files, which are not compared.
    pub io_points: usize,
}

impl There {
    pub async fn read(
        git: &Git,
        commit: &str,
        folder: &str,
        mut progress: impl FnMut(usize, usize),
    ) -> Result<There, Failure> {
        let files = git.files(commit, folder).await?;
        let (mut out, mut errors, all) = (There::default(), Vec::new(), files.len());
        // Several files at once, but in the order of the list.
        let mut files = stream::iter(files)
            .map(|f| async move {
                let bytes = git.read(&f).await?;
                let path = f.path.clone();
                let content = compute(move || read(&path, &bytes)).await?;
                Ok::<_, Failure>((Arc::new(f), content))
            })
            .buffered(width());
        let mut n = 0;
        while let Some((f, content)) = files.try_next().await? {
            progress(n, all);
            n += 1;
            let mut add = |key: Key, hash: String| {
                if out.hashes.get(&key).is_some_and(|h| *h != hash) {
                    let (kind, name) = (key.0.as_str(), &key.1);
                    errors.push(format!(
                        "{}: {kind} `{name}` is also in another file, with other content",
                        f.path
                    ));
                }
                out.hashes.insert(key, hash);
            };
            let rest = content.map(|r| {
                let any = !r.lists.is_empty();
                for l in r.lists {
                    add((Kind::TextList, l.name.clone()), hash_list(&l));
                    out.text_lists.insert(l.name.clone(), l);
                }
                (r.rest, any)
            });
            match rest {
                Ok((Rest::Objects(c, hashes), _)) => {
                    for (key, hash) in hashes {
                        add(key, hash);
                    }
                    out.io_points += c.io.upsert.len();
                    out.model.templates.extend(c.templates);
                    out.model.instances.extend(c.instances);
                    out.model.devices.extend(c.devices);
                }
                Ok((Rest::Documents(l), _)) => {
                    for (key, hash) in l {
                        add(key.clone(), hash);
                        out.documents.insert(key, f.clone());
                    }
                }
                Ok((Rest::Other, true)) => {}
                Ok((Rest::Other, false)) => out.other.push(f.path.clone()),
                // Leaving it out would make what is in it look removed.
                Err(e) => errors.push(e),
            }
        }
        if errors.is_empty() {
            Ok(out)
        } else {
            errors.truncate(50);
            Err(Failure {
                code: "content",
                errors,
            })
        }
    }

    pub async fn document(&self, git: &Git, key: &Key) -> Result<Value, Failure> {
        let gone = || Failure::new("content", format!("`{}` is not in the repository", key.1));
        let f = self.documents.get(key).ok_or_else(gone)?;
        match parse(&f.path, &git.read(f).await?) {
            Ok((Content::Documents(l), _)) => l
                .into_iter()
                .find(|d| Kind::from(d.kind) == key.0 && d.name == key.1)
                .map(|d| d.doc)
                .ok_or_else(gone),
            Ok(_) => Err(gone()),
            Err(e) => Err(Failure::new("content", e)),
        }
    }
}

pub fn hash_list(l: &TextList) -> String {
    hash(&serde_json::to_value(l).unwrap_or_default())
}

/// Every object without its version: each environment counts for itself.
pub fn hashes_of(m: &Model) -> Hashes {
    fn put<T: Serialize>(out: &mut Hashes, kind: Kind, name: &str, v: &T) {
        let mut v = serde_json::to_value(v).unwrap_or_default();
        if let Some(m) = v.as_object_mut() {
            m.remove("version");
            if kind == Kind::Device {
                PASSWORDS.iter().for_each(|p| drop(m.remove(*p)));
            }
        }
        out.insert((kind, name.to_string()), hash(&v));
    }
    let mut out = Hashes::new();
    m.templates
        .iter()
        .for_each(|t| put(&mut out, Kind::Template, &t.name, t));
    m.instances
        .iter()
        .for_each(|i| put(&mut out, Kind::Instance, &i.name, i));
    m.devices
        .iter()
        .for_each(|d| put(&mut out, Kind::Device, &d.name, d));
    out
}

/// Fields of a device that are a password. They are left out of the comparison.
const PASSWORDS: &[&str] = &["password", "privacy_password", "community"];

/// `new` from the repository, with the passwords that this environment has already where the
/// repository holds none.
pub fn keep_passwords(new: &Device, old: Option<&Device>) -> Device {
    let Ok(Value::Object(mut v)) = serde_json::to_value(new) else {
        return new.clone();
    };
    let old = old.and_then(|o| serde_json::to_value(o).ok());
    for p in PASSWORDS {
        let given = v.get(*p).and_then(Value::as_str).unwrap_or_default();
        if !matches!(given, "" | LEFT_OUT) {
            continue;
        }
        match old.as_ref().and_then(|o| o.get(*p)) {
            Some(had) => v.insert((*p).to_string(), had.clone()),
            None if given == LEFT_OUT => v.insert((*p).to_string(), "".into()),
            None => None,
        };
    }
    serde_json::from_value(Value::Object(v)).unwrap_or_else(|_| new.clone())
}

/// What the copy on the git server of Skipper has instead of a password.
const LEFT_OUT: &str = "(left out)";

/// The same for the same content, whatever the order of the fields and however a number is
/// written: the database gives `1.0` back where the file had `1e0`.
pub fn hash(v: &Value) -> String {
    fn walk(v: &Value, h: &mut Sha256) {
        match v {
            Value::Object(m) => {
                let mut fields: Vec<_> = m.iter().collect();
                fields.sort_by_key(|(k, _)| k.as_str());
                h.update(b"{");
                for (k, v) in fields {
                    text(k, h);
                    walk(v, h);
                }
                h.update(b"}");
            }
            Value::Array(a) => {
                h.update(b"[");
                a.iter().for_each(|v| walk(v, h));
                h.update(b"]");
            }
            Value::String(s) => text(s, h),
            Value::Number(n) => {
                let whole = n.as_f64().filter(|f| f.fract() == 0.0 && f.abs() < 9e15);
                #[allow(clippy::cast_possible_truncation)]
                let s = whole.map_or_else(|| n.to_string(), |f| (f as i64).to_string());
                h.update(b"#");
                text(&s, h);
            }
            other => h.update(other.to_string()),
        }
    }
    fn text(s: &str, h: &mut Sha256) {
        h.update((s.len() as u64).to_le_bytes());
        h.update(s);
    }
    let mut h = Sha256::new();
    walk(v, &mut h);
    h.finalize()[..16]
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_hash_is_about_the_content() {
        let a: Value = serde_json::from_str(r#"{"a": 1.0, "b": [1e2, "x"]}"#).expect("json");
        let b: Value = serde_json::from_str(r#"{"b": [100, "x"], "a": 1}"#).expect("json");
        assert_eq!(hash(&a), hash(&b));
        for (x, y) in [
            (json!(["ab", "c"]), json!(["a", "bc"])),
            (json!(1), json!("1")),
            (json!(1.5), json!(1)),
            (json!([[], 1]), json!([[1]])),
            (json!(null), json!("null")),
        ] {
            assert_ne!(hash(&x), hash(&y), "{x} {y}");
        }
    }

    #[test]
    fn other_files_are_left_alone_and_broken_ones_are_not() {
        assert!(matches!(
            parse("a", b"{\"name\": \"x\"}"),
            Ok((Content::Other, _))
        ));
        assert!(matches!(parse("a", b"[1]"), Ok((Content::Other, _))));
        assert!(parse("a.json", b"{").is_err_and(|e| e.starts_with("a.json: ")));
        assert!(parse("a", br#"{"instances": [{"name": 1}]}"#).is_err());
        let bom = b"\xef\xbb\xbf{\"documents\": []}";
        assert!(matches!(parse("a", bom), Ok((Content::Documents(_), _))));
    }

    #[test]
    fn text_lists_can_be_in_any_file() {
        let lists = br#""text_lists": [{"name": "Reasons", "texts": {"2": {"EN": " Empty "}}}]"#;
        let file = |more: &str| [b"{", more.as_bytes(), lists, b"}"].concat();
        let of = |more: &str| parse("a", &file(more)).unwrap_or_else(|e| panic!("{e}"));
        let (rest, l) = of("");
        assert!(matches!(rest, Content::Other));
        assert_eq!(l[0].texts[&2]["en"], "Empty");
        assert!(matches!(of(r#""templates": [],"#).0, Content::Objects(_)));
        assert!(matches!(of(r#""documents": [],"#).0, Content::Documents(_)));
        let wrong = br#"{"text_lists": [{"name": "Reasons", "texts": {"x": {"en": "a"}}}]}"#;
        assert!(parse("a", wrong).is_err());
    }

    fn device(password: &str) -> Device {
        serde_json::from_value(json!({
            "name": "PLC1", "kind": "opcua", "address": "192.0.2.1", "user": "u", "password": password
        }))
        .unwrap_or_else(|e| panic!("{e}"))
    }

    #[test]
    fn passwords_are_not_a_difference_and_stay() {
        let of = |d: &Device| {
            hashes_of(&Model {
                devices: vec![d.clone()],
                ..Default::default()
            })
        };
        let (here, there) = (device("enc1:x:y"), device(""));
        assert_eq!(of(&here), of(&there));
        assert_eq!(keep_passwords(&there, Some(&here)), here);
        assert_eq!(keep_passwords(&device("(left out)"), Some(&here)), here);
        assert_eq!(keep_passwords(&device("(left out)"), None), there);
        assert_eq!(keep_passwords(&device("new"), Some(&here)), device("new"));
    }
}
