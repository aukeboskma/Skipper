//! Addresses computed from address strings.
//!
//! Some library templates set the PLC addresses of their attributes from a script at
//! start-up: the object only has strings such as `IOAdr_Status = PLC1.Slow.DB402,DINT1400`
//! and every `InputSource` is empty in the dump. The place of each attribute inside such
//! an area is the same for all objects of a template, so it can be learned from objects
//! whose addresses are filled in (often from another dump file of the same template) and
//! applied to the others. Every address computed this way is listed in the report so
//! that it can be checked.

use super::{Cols, ComputedAddress, Vals};
use crate::dump::Row;
use crate::item::{self, IoRef, Source};
use skipper_core::DataType;
use std::collections::{BTreeMap, BTreeSet};

/// One address string of an object: `IOAdr_Status` -> DB402, byte 1400.
#[derive(Debug, Clone)]
pub(super) struct AddressArea {
    name: String,
    io: IoRef,
}

/// The address strings (`IOAdr_*`, `IOAddr_*`) of one object, status areas included.
pub(super) fn areas(
    cols: &Cols,
    row: &Row,
    attr_names: &BTreeSet<String>,
    col_types: &BTreeMap<String, String>,
) -> Vec<AddressArea> {
    let mut out = Vec::new();
    for a in attr_names {
        let lc = a.to_ascii_lowercase();
        let is_addr = lc.starts_with("ioadr_") || lc.starts_with("ioaddr_");
        let is_string = col_types
            .get(a)
            .is_some_and(|t| t.eq_ignore_ascii_case("MxString"));
        if !is_addr || !is_string {
            continue;
        }
        if let Source::Io(io) = item::parse_source(cols.top(row, a)) {
            if io.address.area == skipper_s7::Area::DataBlock {
                out.push(AddressArea {
                    name: a.clone(),
                    io,
                });
            }
        }
    }
    out
}

/// Where an attribute sits relative to an address string.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Place {
    area: String,
    offset: u32,
    bit: u8,
    data_type: String,
}

/// One attribute of a template: its AVEVA name and its values per object.
pub(super) struct Attr<'a> {
    pub aveva: &'a str,
    pub skipper: &'a str,
    pub vals: &'a mut Vec<Vals>,
}

/// Fills in the addresses that objects lack but can be computed, then resolves bit
/// references (`me.Status.03`) whose base attribute got an address that way.
/// `tags` are the objects' names, in the same order as the values.
pub(super) fn fill(
    attrs: &mut [Attr<'_>],
    areas: &[Vec<AddressArea>],
    tags: &[&str],
    canonical: &mut dyn FnMut(&mut IoRef),
) -> Vec<ComputedAddress> {
    let mut out = Vec::new();
    for a in attrs.iter_mut() {
        // Learn the place from the objects that have an address of their own.
        let mut seen: BTreeMap<Place, (usize, Vec<String>)> = BTreeMap::new();
        for (k, v) in a.vals.iter().enumerate() {
            let Some(io) = v.io.as_ref().filter(|_| v.bit_of.is_none()) else {
                continue;
            };
            if let Some(p) = place_of(io, &areas[k]) {
                let e = seen.entry(p).or_default();
                e.0 += 1;
                if e.1.len() < 3 {
                    e.1.push(tags[k].to_string());
                }
            }
        }
        let Some((place, (count, learned_from))) = seen.into_iter().max_by_key(|(_, (n, _))| *n)
        else {
            continue;
        };
        let Ok(dt) = place.data_type.parse::<DataType>() else {
            continue;
        };
        let mut objects = 0;
        for (k, v) in a.vals.iter_mut().enumerate() {
            if v.io.is_some() || v.reference || v.bit_pending.is_some() {
                continue;
            }
            let Some(area) = areas[k]
                .iter()
                .find(|x| x.name.eq_ignore_ascii_case(&place.area))
            else {
                continue;
            };
            let mut io = area.io.clone();
            io.address.start += place.offset;
            io.address.bit = place.bit;
            io.address.data_type = dt;
            io.typed = true;
            canonical(&mut io);
            v.io = Some(io);
            v.computed = true;
            objects += 1;
        }
        if objects > 0 {
            out.push(ComputedAddress {
                attribute: a.skipper.to_string(),
                area: place.area.clone(),
                offset: place.offset,
                data_type: place.data_type.clone(),
                objects,
                learned_from,
                agreeing: count,
            });
        }
    }

    // `me.Status.03` on objects whose `Status` was computed above.
    let bases: BTreeMap<String, Vec<Option<IoRef>>> = attrs
        .iter()
        .map(|a| {
            let ios = a
                .vals
                .iter()
                .map(|v| v.io.clone().filter(|_| v.computed))
                .collect();
            (a.aveva.to_ascii_lowercase(), ios)
        })
        .collect();
    for a in attrs.iter_mut() {
        let mut objects = 0;
        let mut of_name = String::new();
        for (k, v) in a.vals.iter_mut().enumerate() {
            let Some((of, n)) = v.bit_pending.clone() else {
                continue;
            };
            let base = bases
                .get(&of.to_ascii_lowercase())
                .and_then(|ios| ios.get(k).cloned().flatten());
            if let Some(bit) = base.and_then(|b| b.bit(n)) {
                v.io = Some(bit);
                v.bit_of = Some(of.clone());
                v.bit_pending = None;
                v.reference = false;
                v.computed = true;
                objects += 1;
                of_name = of;
            }
        }
        if objects > 0 {
            out.push(ComputedAddress {
                attribute: a.skipper.to_string(),
                area: format!("bit of {of_name}"),
                offset: 0,
                data_type: "BOOL".into(),
                objects,
                learned_from: Vec::new(),
                agreeing: 0,
            });
        }
    }
    out
}

/// The address string an address lies in: the same PLC connection and DB, starting at
/// or before it (the nearest one when several do).
fn place_of(io: &IoRef, areas: &[AddressArea]) -> Option<Place> {
    let same_plc = |x: &AddressArea| match (&x.io.di_object, &io.di_object) {
        (Some(p), Some(q)) => p.eq_ignore_ascii_case(q),
        _ => true,
    };
    let area = areas
        .iter()
        .filter(|x| {
            same_plc(x)
                && x.io.address.db == io.address.db
                && x.io.address.start <= io.address.start
        })
        .max_by_key(|x| x.io.address.start)?;
    Some(Place {
        area: area.name.clone(),
        offset: io.address.start - area.io.address.start,
        bit: io.address.bit,
        data_type: io.address.data_type.to_string(),
    })
}
