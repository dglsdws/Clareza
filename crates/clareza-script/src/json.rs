//! `clareza.json`: a text in JSON to a table and back.

use clareza_i18n::t;
use mlua::{Lua, LuaString, Result, Table, Value as LuaValue};
use serde_json::Value;

use crate::convert::{from_lua, to_lua};
use crate::sandbox::{raising, refuse};

pub fn install(lua: &Lua, clareza: &Table) -> Result<()> {
    let decode = lua.create_function(|lua, text: LuaString| {
        match serde_json::from_slice::<Value>(&text.as_bytes()) {
            Ok(value) => Ok((true, to_lua(lua, &value)?)),
            Err(e) => refuse(lua, &t!("json-bad", e = e)),
        }
    })?;
    // `encode(value, true)`: one field per line, for people to read.
    let encode = lua.create_function(|lua, (value, nice): (LuaValue, Option<bool>)| {
        let written = from_lua(&value).map_err(|e| e.to_string()).and_then(|v| {
            let text = match nice {
                Some(true) => serde_json::to_string_pretty(&v),
                _ => serde_json::to_string(&v),
            };
            text.map_err(|e| e.to_string())
        });
        match written {
            Ok(text) => Ok((true, LuaValue::String(lua.create_string(text)?))),
            Err(why) => refuse(lua, &why),
        }
    })?;
    let json = lua.create_table()?;
    json.raw_set("decode", raising(lua, decode)?)?;
    json.raw_set("encode", raising(lua, encode)?)?;
    clareza.raw_set("json", json)
}
