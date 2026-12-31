//! Dates for scripts: `clareza.today()`, `clareza.now()` and
//! `clareza.days(from, to)`.

use clareza_i18n::t;
use jiff::ZonedDateTime;
use jiff::civil::Date;
use mlua::{Lua, Result, Table, Value};

use crate::sandbox::{raising, refuse};

pub fn install(lua: &Lua, clareza: &Table) -> Result<()> {
    let today = lua.create_function(|_, ()| Ok(ZonedDateTime::now().date().to_string()))?;
    let now = lua.create_function(|_, ()| {
        let now = ZonedDateTime::now().strftime("%Y-%m-%dT%H:%M:%S");
        Ok(now.to_string())
    })?;
    let days = lua.create_function(|lua, (from, to): (String, String)| {
        match parse(&from).and_then(|from| Ok(from.duration_until(parse(&to)?).as_hours() / 24)) {
            Ok(days) => Ok((true, Value::Integer(days))),
            Err(message) => refuse(lua, &message),
        }
    })?;
    clareza.raw_set("today", today)?;
    clareza.raw_set("now", now)?;
    clareza.raw_set("days", raising(lua, days)?)
}

/// `2026-12-23`, with or without a time, or `23/12/2026`.
fn parse(text: &str) -> std::result::Result<Date, String> {
    let text = text.trim();
    let day = text.split(['T', ' ']).next().unwrap_or_default();
    Date::strptime("%Y-%m-%d", day)
        .or_else(|_| Date::strptime("%d/%m/%Y", day))
        .map_err(|_| t!("script-bad-date", text = text))
}
