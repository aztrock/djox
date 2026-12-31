//! `djox.utils.dateformat`, for Python.
//!
//! `src/djox/utils/dateformat.py` reads the Python value: its numbers and what
//! its time zone says. This gives them to Rust, with Django's translations for
//! the words.

use djox_utils::dateformat::{self, Moment, TimeZoneAtMoment, Words};
use djox_utils::{Date, Time};
use pyo3::intern;
use pyo3::prelude::*;
use pyo3::types::PyString;

/// Adds the functions of this file to `djox._core`.
pub fn add_functions_to_module(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(format_moment, module)?)?;
    Ok(())
}

/// The words of a date, asked to Python. `<'py>` (a "lifetime") says that the
/// references to Python objects live no longer than the call that made this.
struct DjangoWords<'py> {
    /// A Python function `(context, text) -> str`.
    translate: Bound<'py, PyAny>,
    /// The first exception Python raised. A Rust trait can't raise it from
    /// `translate()`, so it is kept and raised when the text is written.
    error: Option<PyErr>,
}

impl DjangoWords<'_> {
    /// The text of a Python answer, or `""` after keeping its exception.
    fn text_of(&mut self, answer: PyResult<Bound<'_, PyAny>>) -> String {
        // `and_then` runs the next step only if the one before worked.
        match answer.and_then(|answer| answer.extract::<String>()) {
            Ok(text) => text,
            Err(error) => {
                // `get_or_insert` only stores it if there is none yet.
                self.error.get_or_insert(error);
                String::new()
            }
        }
    }
}

impl Words for DjangoWords<'_> {
    fn translate(&mut self, context: Option<&str>, text: &str) -> String {
        let answer = self.translate.call1((context, text));
        self.text_of(answer)
    }

    /// Python's own `title()`: its Unicode version decides.
    fn title(&mut self, word: &str) -> String {
        let py = self.translate.py();
        let answer = PyString::new(py, word).call_method0(intern!(py, "title"));
        self.text_of(answer)
    }
}

/// A moment written following `format_string`, or `None` when a specifier needs
/// more than what is given here (then Python asks Django).
///
/// The tuples are `(year, month, day)`, `(hour, minute, second, microsecond)`
/// and `(offset_seconds, name, is_daylight_saving, belongs_to_value)`.
#[pyfunction]
fn format_moment(
    format_string: &str,
    date: Option<(i32, u8, u8)>,
    time: Option<(u8, u8, u8, u32)>,
    time_zone: Option<(i32, String, bool, bool)>,
    translate: Bound<'_, PyAny>,
) -> PyResult<Option<String>> {
    // `map` changes the value inside an `Option`, and leaves `None` as it is.
    let moment = Moment {
        date: date.map(|(year, month, day)| Date { year, month, day }),
        time: time.map(|(hour, minute, second, microsecond)| Time {
            hour,
            minute,
            second,
            microsecond,
        }),
        time_zone: time_zone.map(
            |(offset_seconds, name, is_daylight_saving, belongs_to_value)| TimeZoneAtMoment {
                offset_seconds,
                name,
                is_daylight_saving,
                belongs_to_value,
            },
        ),
    };
    let mut words = DjangoWords { translate, error: None };
    let pieces = dateformat::split_format(format_string);
    let written = dateformat::write_pieces(&pieces, &moment, &mut words);
    if let Some(error) = words.error {
        return Err(error);
    }
    // `ok()` turns a `Result` into an `Option`, dropping which specifier it was.
    Ok(written.ok())
}
