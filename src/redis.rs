//! `djox._core.Redis`: the `djox-redis` crate, for Python (`djox.cache`).
//!
//! It only runs the usual commands with the usual types. For anything else it
//! raises `CommandNotDoneError`, and `djox.cache` asks `redis-py` instead, so odd
//! values and errors behave exactly as without djox.

use std::time::Duration;

use djox_redis::{Command, Error, Reply, Settings};
use pyo3::IntoPyObjectExt;
use pyo3::exceptions::{PyException, PyValueError};
use pyo3::prelude::*;
use pyo3::types::{PyBytes, PyInt, PyList, PyString, PyTuple};

pyo3::create_exception!(
    djox._core,
    CommandNotDoneError,
    PyException,
    "The command changed nothing in Redis: it wasn't sent, or Redis refused it. It is safe to send it again."
);

/// Adds the class and the exception of this file to `djox._core`.
pub fn add_to_module(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_class::<PythonRedis>()?;
    module.add("CommandNotDoneError", module.py().get_type::<CommandNotDoneError>())
}

/// A Redis server. Any thread may use it; it connects when needed.
// `frozen`: Python can't change its attributes, so threads can share it.
#[pyclass(name = "Redis", module = "djox._core", frozen)]
pub struct PythonRedis {
    redis: djox_redis::Redis,
}

#[pymethods]
impl PythonRedis {
    /// The timeouts are in seconds, as in `redis-py`; `None` waits forever.
    #[new] // Python's `__init__`
    fn new(
        host: String,
        port: u16,
        database: u32,
        username: Option<String>,
        password: Option<String>,
        connect_timeout: Option<f64>,
        answer_timeout: Option<f64>,
    ) -> PyResult<Self> {
        let settings = Settings {
            host,
            port,
            database,
            username,
            password,
            connect_timeout: read_timeout(connect_timeout)?,
            answer_timeout: read_timeout(answer_timeout)?,
        };
        Ok(PythonRedis {
            redis: djox_redis::Redis::new(settings),
        })
    }

    /// Runs a command, like `run("SET", "key", b"value", "EX", 300)`.
    #[pyo3(signature = (name, *arguments))]
    fn run<'py>(&self, py: Python<'py>, name: &str, arguments: &Bound<'py, PyTuple>) -> PyResult<Bound<'py, PyAny>> {
        let mut command = Command::new(name);
        for argument in arguments {
            add_argument(&mut command, &argument)?;
        }
        // Other Python threads run while this one waits for Redis.
        let answer = py.detach(|| self.redis.run(&command));
        match answer {
            Ok(reply) => reply_to_python(py, reply),
            Err(error) => Err(error_to_python(py, error)),
        }
    }
}

/// Seconds to a `Duration`, or a `ValueError` for a time that can't be waited.
fn read_timeout(seconds: Option<f64>) -> PyResult<Option<Duration>> {
    let Some(seconds) = seconds else {
        return Ok(None);
    };
    match Duration::try_from_secs_f64(seconds) {
        Ok(timeout) => Ok(Some(timeout)),
        Err(error) => Err(PyValueError::new_err(error.to_string())),
    }
}

/// Adds a text, bytes or a whole number, written as `redis-py` does.
fn add_argument(command: &mut Command, argument: &Bound<'_, PyAny>) -> PyResult<()> {
    if let Ok(text) = argument.cast::<PyString>() {
        // Fails for half characters ("\ud800"), which UTF-8 can't hold.
        let Ok(text) = text.to_str() else {
            return Err(CommandNotDoneError::new_err("a text that isn't valid Unicode"));
        };
        command.add(text.as_bytes());
    } else if let Ok(bytes) = argument.cast::<PyBytes>() {
        command.add(bytes.as_bytes());
    } else if let Ok(number) = argument.cast_exact::<PyInt>() {
        // "exact": not `True`, which is an `int` for Python but an error for `redis-py`.
        command.add(number.str()?.to_str()?.as_bytes());
    } else {
        return Err(CommandNotDoneError::new_err("an argument of an unusual type"));
    }
    Ok(())
}

/// An answer as `redis-py` gives it: `OK` is `True`, a missing key is `None`.
fn reply_to_python(py: Python<'_>, reply: Reply) -> PyResult<Bound<'_, PyAny>> {
    match reply {
        Reply::Nothing => Ok(py.None().into_bound(py)),
        Reply::Text(text) if text == "OK" => true.into_bound_py_any(py),
        Reply::Text(text) => text.into_bound_py_any(py),
        Reply::Integer(number) => number.into_bound_py_any(py),
        Reply::Bytes(bytes) => Ok(PyBytes::new(py, &bytes).into_any()),
        Reply::List(replies) => {
            let list = PyList::empty(py);
            for reply in replies {
                list.append(reply_to_python(py, reply)?)?;
            }
            Ok(list.into_any())
        }
        // Only inside a list: a refused command is an `Error`.
        Reply::Refused(message) => Err(CommandNotDoneError::new_err(message)),
    }
}

/// `CommandNotDoneError`, or `redis-py`'s own exception if the command may have run.
fn error_to_python(py: Python<'_>, error: Error) -> PyErr {
    let message = error.to_string();
    let class_name = match error {
        Error::NotSent(_) | Error::Refused(_) => return CommandNotDoneError::new_err(message),
        Error::AnswerLost(_) => "ConnectionError",
        Error::TimedOut(_) => "TimeoutError",
    };
    let exception = py
        .import("redis.exceptions")
        .and_then(|exceptions| exceptions.getattr(class_name))
        .and_then(|class| class.call1((message,)));
    match exception {
        Ok(exception) => PyErr::from_value(exception),
        Err(error) => error,
    }
}
