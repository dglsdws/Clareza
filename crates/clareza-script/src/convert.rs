//! Values between Lua and JSON.
//!
//! The conversion escapes Lua's memory limit, and a small table can turn into a
//! huge JSON (by repeating the same table many times). So it has its own cap,
//! on size and on depth.

use clareza_i18n::t;
use mlua::{Error, Lua, Result, Table, Value as LuaValue};
use serde_json::{Map, Number, Value};

use crate::message::MAX_MESSAGE;

const MAX_DEPTH: usize = 64;
/// Cost of each value, besides the text itself.
const NODE: usize = 16;
/// Up to this point, a floating-point number holds any integer without error.
const EXACT: f64 = 9_007_199_254_740_992.0;

/// The name of the mark, in the metatable, of lists that came from the program:
/// an empty list is still a list on the way back.
const LIST: &str = "__list";

pub fn to_lua(lua: &Lua, value: &Value) -> Result<LuaValue> {
    let marker = lua.create_table()?;
    marker.raw_set(LIST, true)?;
    convert(lua, value, &marker)
}

fn convert(lua: &Lua, value: &Value, marker: &Table) -> Result<LuaValue> {
    Ok(match value {
        Value::Null => LuaValue::NULL,
        Value::Bool(b) => LuaValue::Boolean(*b),
        Value::Number(n) => match n.as_i64() {
            Some(i) => LuaValue::Integer(i),
            None => LuaValue::Number(n.as_f64().unwrap_or(f64::NAN)),
        },
        Value::String(s) => LuaValue::String(lua.create_string(s)?),
        Value::Array(items) => {
            let table = lua.create_table_with_capacity(items.len(), 0)?;
            for (i, item) in items.iter().enumerate() {
                table.raw_set(i + 1, convert(lua, item, marker)?)?;
            }
            table.set_metatable(Some(marker.clone()))?;
            LuaValue::Table(table)
        }
        Value::Object(fields) => {
            let table = lua.create_table_with_capacity(0, fields.len())?;
            // A null field does not exist in Lua, and `if x.field` works.
            for (key, item) in fields.iter().filter(|(_, v)| !v.is_null()) {
                table.raw_set(key.as_str(), convert(lua, item, marker)?)?;
            }
            LuaValue::Table(table)
        }
    })
}

pub fn from_lua(value: &LuaValue) -> Result<Value> {
    let mut room = MAX_MESSAGE;
    read(value, 0, &mut room)
}

fn charge(room: &mut usize, bytes: usize) -> Result<()> {
    *room = room
        .checked_sub(NODE + bytes)
        .ok_or_else(|| Error::runtime(t!("script-data-big")))?;
    Ok(())
}

fn read(value: &LuaValue, depth: usize, room: &mut usize) -> Result<Value> {
    charge(room, 0)?;
    Ok(match value {
        LuaValue::Nil => Value::Null,
        v if v.is_null() => Value::Null,
        LuaValue::Boolean(b) => Value::Bool(*b),
        LuaValue::Integer(i) => Value::from(*i),
        LuaValue::Number(n) => number(*n)?,
        LuaValue::String(s) => {
            charge(room, s.as_bytes().len())?;
            Value::String(s.to_string_lossy())
        }
        LuaValue::Table(t) => {
            if depth == MAX_DEPTH {
                return Err(Error::runtime(t!("script-table-deep")));
            }
            table(t, depth + 1, room)?
        }
        other => {
            return Err(Error::runtime(t!(
                "script-type-out",
                kind = other.type_name()
            )));
        }
    })
}

/// In Lua, `10 / 2` is `5.0`; the receiver expects `5`.
fn number(n: f64) -> Result<Value> {
    if n.fract() == 0.0 && n.abs() < EXACT {
        return Ok(Value::from(n as i64));
    }
    Number::from_f64(n)
        .map(Value::Number)
        .ok_or_else(|| Error::runtime(t!("script-number-out")))
}

fn table(t: &Table, depth: usize, room: &mut usize) -> Result<Value> {
    let len = t.raw_len();
    let marked = || {
        t.metatable()
            .is_some_and(|m| m.raw_get::<bool>(LIST).unwrap_or(false))
    };
    // `#t` alone is not enough: `{nil, "a", x = 1}` says 2 and has two fields.
    let (mut fields, mut items) = (0, 0);
    for pair in t.pairs::<LuaValue, LuaValue>() {
        fields += 1;
        let in_list = |i: i64| usize::try_from(i).is_ok_and(|i| (1..=len).contains(&i));
        items += usize::from(matches!(pair?.0, LuaValue::Integer(i) if in_list(i)));
    }
    if items == len && fields == len && (len > 0 || marked()) {
        let mut items = Vec::new();
        for i in 1..=len {
            items.push(read(&t.raw_get(i)?, depth, room)?);
        }
        return Ok(Value::Array(items));
    }
    let mut fields = Map::new();
    for pair in t.pairs::<LuaValue, LuaValue>() {
        let (key, item) = pair?;
        let key = match &key {
            LuaValue::String(s) => s.to_string_lossy(),
            LuaValue::Integer(i) => i.to_string(),
            other => {
                return Err(Error::runtime(t!(
                    "script-key-out",
                    kind = other.type_name()
                )));
            }
        };
        charge(room, key.len())?;
        fields.insert(key, read(&item, depth, room)?);
    }
    Ok(Value::Object(fields))
}
