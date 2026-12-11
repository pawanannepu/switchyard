//! `setting.get` and `setting.set` (spec 0006, AC-11).

use std::sync::Arc;

use serde_json::Value;
use sy_core::model::{Actor, JsonValue};
use sy_protocol::{
    RpcError, SettingGetParams, SettingSetParams, SettingValue, is_settable_key, methods,
    notification_line,
};

use super::invalid;
use crate::dispatch::{ok, params, store, store_error};
use crate::engine::Engine;
use crate::wire;

fn check_key(key: &str) -> Result<(), RpcError> {
    if is_settable_key(key) {
        Ok(())
    } else {
        Err(invalid(format!("{key} is not a setting clients may use")))
    }
}

pub async fn get(engine: &Arc<Engine>, raw: Value) -> Result<Value, RpcError> {
    let p: SettingGetParams = params(raw)?;
    check_key(&p.key)?;
    let value = store(engine)?
        .get_setting(&p.key)
        .await
        .map_err(|e| store_error(&e))?;
    ok(&SettingValue {
        key: p.key,
        value: value.as_ref().map_or(Value::Null, wire::json),
    })
}

pub async fn set(engine: &Arc<Engine>, raw: Value) -> Result<Value, RpcError> {
    let p: SettingSetParams = params(raw)?;
    check_key(&p.key)?;
    if p.value.to_string().len() > 64 * 1024 {
        return Err(invalid("a setting value is limited to 64 KiB of JSON"));
    }
    let value: JsonValue =
        serde_json::from_value(p.value.clone()).map_err(|e| invalid(format!("value: {e}")))?;
    store(engine)?
        .set_setting(Actor::User, &p.key, value)
        .await
        .map_err(|e| store_error(&e))?;
    let changed = SettingValue {
        key: p.key,
        value: p.value,
    };
    engine.broadcast(&notification_line(methods::SETTING_CHANGED, &changed));
    if changed.key.starts_with("limits.") {
        crate::queue::pump(engine);
    }
    ok(&changed)
}
