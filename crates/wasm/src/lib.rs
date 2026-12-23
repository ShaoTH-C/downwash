//! What the page calls. One file per group of calls, every call takes its arguments as JSON
//! and answers `[json, array, array, ...]`: big arrays travel beside the JSON, which holds `{"$": index}` in their place.

use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use std::cell::RefCell;
use wasm_bindgen::prelude::*;

mod file;
mod foil;
mod motion;
mod plane;
mod section;

pub(crate) type Reply = Result<JsValue, JsValue>;

thread_local! {
    static ARRAYS: RefCell<Vec<JsValue>> = const { RefCell::new(Vec::new()) };
}

fn park(array: JsValue) -> Value {
    ARRAYS.with(|a| {
        let mut a = a.borrow_mut();
        a.push(array);
        json!({ "$": a.len() - 1 })
    })
}

pub(crate) fn f32s(v: &[f32]) -> Value {
    park(js_sys::Float32Array::from(v).into())
}

pub(crate) fn f64s(v: &[f64]) -> Value {
    park(js_sys::Float64Array::from(v).into())
}

pub(crate) fn u32s(v: &[u32]) -> Value {
    park(js_sys::Uint32Array::from(v).into())
}

pub(crate) fn u8s(v: &[u8]) -> Value {
    park(js_sys::Uint8Array::from(v).into())
}

pub(crate) fn args<T: DeserializeOwned>(text: &str) -> Result<T, JsValue> {
    serde_json::from_str(text).map_err(|e| fail(&json!({ "code": "arguments", "detail": e.to_string() })))
}

pub(crate) fn reply(v: Value) -> Reply {
    let out = js_sys::Array::new();
    out.push(&JsValue::from_str(&v.to_string()));
    ARRAYS.with(|a| {
        for array in a.borrow_mut().drain(..) {
            out.push(&array);
        }
    });
    Ok(out.into())
}

pub(crate) fn fail<E: Serialize>(error: &E) -> JsValue {
    ARRAYS.with(|a| a.borrow_mut().clear());
    JsValue::from_str(&serde_json::to_string(error).unwrap())
}
