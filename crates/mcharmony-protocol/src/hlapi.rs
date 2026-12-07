//! The hlapi request channel `/sys/hlapi`: the host writes a request, closes the file, and reads
//! the remote's answer from the same path.
//!
//! The steps follow `docs/protocol/HARMONY-TOUCH-PROTOCOL.md`, section "The hlapi channel".

use std::time::Duration;

use serde_json::Value;

use crate::error::Error;
use crate::session::{BurstEnd, Session};
use crate::transport::Transport;

/// Path of the hlapi request channel on the remote.
pub(crate) const HLAPI_PATH: &str = "/sys/hlapi";

/// How long to wait for each answer to a command frame during an hlapi exchange. Logitech's
/// templates for `/sys/hlapi` allow between 25 and 120 seconds for one step, and the remote may
/// work on a request before it answers.
const HLAPI_TIMEOUT: Duration = Duration::from_secs(30);

/// What the remote's answer starts with, before the JSON object.
pub(crate) const RESPONSE_PREFIX: &str = "Response,";

/// The key of the status code in the JSON object of an answer.
pub(crate) const ERROR_CODE_KEY: &str = "errorCode";

/// The key of what an answer carries, such as a file as text, or `null`.
pub(crate) const RESULT_KEY: &str = "result";

/// The status code of a successful request.
pub(crate) const SUCCESS_CODE: &str = "200";

/// Writes `request` to `/sys/hlapi` framed as `end`, then reads the remote's answer.
///
/// Returns the answer as text, unparsed, so that a capture can keep exactly what arrived. Bytes
/// that are not UTF-8 become replacement characters.
///
/// # Errors
///
/// Returns the errors of [`exchange_bytes`].
pub(crate) fn exchange<T: Transport>(
    session: &mut Session<T>,
    request: &str,
    end: BurstEnd,
) -> Result<String, Error> {
    let answer = exchange_bytes(session, request, end)?;
    Ok(String::from_utf8_lossy(&answer).into_owned())
}

/// Writes `request` to `/sys/hlapi` framed as `end`, then reads the remote's answer and returns
/// its bytes exactly as they arrived, also where they are not UTF-8.
///
/// # Errors
///
/// Returns the errors of [`Session::write_file`] and [`Session::read_file_within`].
pub(crate) fn exchange_bytes<T: Transport>(
    session: &mut Session<T>,
    request: &str,
    end: BurstEnd,
) -> Result<Vec<u8>, Error> {
    session.write_file(HLAPI_PATH, request.as_bytes(), end, HLAPI_TIMEOUT)?;
    session.read_file_within(HLAPI_PATH, HLAPI_TIMEOUT)
}

/// Reads the JSON object out of an answer `Response,{...}`.
///
/// NUL bytes and whitespace around the answer are ignored.
///
/// # Errors
///
/// Returns [`Error::HlapiAnswer`] when the answer does not start with [`RESPONSE_PREFIX`] or
/// what follows is not JSON.
pub(crate) fn parse_answer(answer: &str) -> Result<Value, Error> {
    without_padding(answer)
        .strip_prefix(RESPONSE_PREFIX)
        .and_then(|json| serde_json::from_str(json).ok())
        .ok_or(Error::HlapiAnswer)
}

/// Returns `text` without the NUL bytes and whitespace around it, which the remote may leave
/// around a file it sends.
pub(crate) fn without_padding(text: &str) -> &str {
    text.trim_matches(|character: char| character == '\0' || character.is_whitespace())
}

/// Names the form of an answer's [`RESULT_KEY`]: `text`, `object`, `array`, `null`, `scalar`, or
/// `missing` when the answer has none.
pub(crate) const fn form_of(result: Option<&Value>) -> &'static str {
    match result {
        Some(Value::String(_)) => "text",
        Some(Value::Object(_)) => "object",
        Some(Value::Array(_)) => "array",
        Some(Value::Null) => "null",
        Some(Value::Bool(_) | Value::Number(_)) => "scalar",
        None => "missing",
    }
}

/// Checks that the answer `value` carries the status code [`SUCCESS_CODE`] under
/// [`ERROR_CODE_KEY`], as a string or as a number.
///
/// # Errors
///
/// Returns [`Error::HlapiStatus`] with the code the answer carries, or an empty code when it
/// carries none.
pub(crate) fn check_success(value: &Value) -> Result<(), Error> {
    let code = match value.get(ERROR_CODE_KEY) {
        Some(Value::String(code)) => code.clone(),
        Some(Value::Number(code)) => code.to_string(),
        _ => String::new(),
    };
    if code == SUCCESS_CODE {
        Ok(())
    } else {
        Err(Error::HlapiStatus { code })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake::FakeRemote;
    use crate::fixtures::TOUCH_PROVISION_INFO_REQUEST;

    /// An exchange writes the request to `/sys/hlapi` and returns what the remote offers there
    /// after the close.
    #[test]
    fn writes_the_request_and_reads_the_answer() {
        let remote = FakeRemote::default().with_hlapi(|request| {
            format!("Response,{{\"errorCode\":\"200\",\"seen\":\"{request}\"}}")
        });
        let mut session = Session::connect(remote).unwrap();
        let answer = exchange(&mut session, TOUCH_PROVISION_INFO_REQUEST, BurstEnd::Plain).unwrap();
        assert_eq!(
            answer,
            format!(
                "Response,{{\"errorCode\":\"200\",\"seen\":\"{TOUCH_PROVISION_INFO_REQUEST}\"}}"
            )
        );
        assert_eq!(
            session.transport().written,
            [(
                HLAPI_PATH.to_owned(),
                TOUCH_PROVISION_INFO_REQUEST.as_bytes().to_vec()
            )]
        );
    }

    /// The JSON object after the prefix is read, with a trailing NUL and newline ignored.
    #[test]
    fn reads_the_json_object_of_an_answer() {
        let value = parse_answer("Response,{\"errorCode\":\"200\",\"result\":{}}\n\0").unwrap();
        assert_eq!(value["errorCode"], "200");
    }

    /// An answer without the prefix is not an hlapi answer.
    #[test]
    fn refuses_an_answer_without_the_prefix() {
        assert!(matches!(
            parse_answer("{\"errorCode\":\"200\"}"),
            Err(Error::HlapiAnswer)
        ));
    }

    /// An answer whose JSON is cut off is not an hlapi answer.
    #[test]
    fn refuses_an_answer_with_broken_json() {
        assert!(matches!(
            parse_answer("Response,{\"errorCode\":"),
            Err(Error::HlapiAnswer)
        ));
    }

    /// The status code counts as success as a string and as a number.
    #[test]
    fn takes_the_success_code_as_string_or_number() {
        assert!(check_success(&serde_json::json!({"errorCode": "200"})).is_ok());
        assert!(check_success(&serde_json::json!({"errorCode": 200})).is_ok());
    }

    /// Another status code is reported with its value.
    #[test]
    fn reports_another_status_code() {
        let result = check_success(&serde_json::json!({"errorCode": "5500"}));
        assert!(matches!(result, Err(Error::HlapiStatus { code }) if code == "5500"));
    }
}
