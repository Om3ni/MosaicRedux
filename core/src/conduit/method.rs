//! An Overwatch's methods, each declared once with its params and result. The Overwatch answers a
//! request only through its method's `Method::answer`, so the router can't disagree with the
//! generated TypeScript, where a client indexes `Method`'s `params` and `result` to type
//! its call.

use std::marker::PhantomData;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize, Serializer};
use serde_json::{Map, Value};

use super::{Error, code};

/// The params `P` and result `R` of one method. It holds nothing in Rust; in TypeScript it's
/// `{ params: P, result: R }`.
#[derive(ts_rs::TS)]
#[ts(export, export_to = "core/bindings/")]
pub struct Method<P, R> {
    params: PhantomData<P>,
    result: PhantomData<R>,
}

impl<P, R> Method<P, R> {
    pub const NEW: Self = Method { params: PhantomData, result: PhantomData };
}

impl<P: DeserializeOwned, R: Serialize> Method<P, R> {
    /// Answers one request to the method called `name`: reads `params` as `P`, runs
    /// `handler`, and encodes its `R`.
    pub fn answer(&self, name: &str, params: Value, handler: impl FnOnce(P) -> Result<R, Error>) -> Result<Value, Error> {
        self.result(name, handler(self.params(name, params)?)?)
    }

    /// Reads `params` as `P`, for a handler that must await. Omitted or null params are
    /// read as `{}`, so a method that takes none accepts either.
    pub fn params(&self, name: &str, params: Value) -> Result<P, Error> {
        let params = if params.is_null() { Value::Object(Map::new()) } else { params };
        serde_json::from_value(params).map_err(|error| {
            Error::new(code::INVALID_PARAMS, format!("{name} doesn't take those parameters"))
                .with("method", name)
                .with("detail", error)
        })
    }

    /// Encodes a handler's `R` as the method's result.
    pub fn result(&self, name: &str, result: R) -> Result<Value, Error> {
        serde_json::to_value(result).map_err(|error| {
            Error::new(code::INTERNAL, format!("The Overwatch couldn't encode the result of {name}"))
                .with("method", name)
                .with("detail", error)
        })
    }
}

/// A method table serializes each method as null, so its field names list the methods.
impl<P, R> Serialize for Method<P, R> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_unit()
    }
}

/// The params of a method that takes none.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, ts_rs::TS)]
#[serde(deny_unknown_fields)]
#[ts(export, export_to = "core/bindings/")]
pub struct NoParams {}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const ECHO: Method<NoParams, u32> = Method::NEW;

    #[test]
    fn a_method_without_params_takes_null_or_an_empty_object() {
        for params in [Value::Null, json!({})] {
            assert_eq!(ECHO.answer("echo", params, |NoParams {}| Ok(7)), Ok(json!(7)));
        }
    }

    #[test]
    fn params_that_do_not_fit_are_invalid_params() {
        for params in [json!({"x": 1}), json!([1]), json!("x")] {
            let error = ECHO.answer("echo", params, |NoParams {}| Ok(7)).expect_err("refused");
            assert_eq!(error.code, code::INVALID_PARAMS);
            assert_eq!(error.params.get("method").map(String::as_str), Some("echo"));
        }
    }

    #[test]
    fn a_handler_s_typed_error_passes_through() {
        let error = ECHO.answer("echo", Value::Null, |NoParams {}| Err(Error::new("server_running", "no"))).expect_err("refused");
        assert_eq!(error.code, "server_running");
    }
}
