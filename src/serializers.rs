//! `djox.SerializerPlan`: turns objects into dicts the way a Django REST
//! framework serializer's `to_representation()` does, for
//! `djox.rest_framework`.
//!
//! DRF does this, for every field of every object:
//!
//! ```python
//! try:
//!     attribute = field.get_attribute(instance)   # getattr, along `source`
//! except SkipField:
//!     continue
//! if attribute is None:
//!     result[field.field_name] = None
//! else:
//!     result[field.field_name] = field.to_representation(attribute)
//! ```
//!
//! Both calls are Python, and each calls more Python. A plan says, field by
//! field, what they would do (its *kind*), so Rust can do it: read the
//! attribute and convert the value. Python chooses the kinds
//! (`djox/rest_framework/_plan.py`) and Rust follows them.
//!
//! Rust only does the ordinary case. Anything unusual (an exception, a method
//! as `source`, a value of an unexpected type) calls the DRF field, which
//! then gives the answer, or raises the error, DRF would.

use std::cell::Cell;
use std::sync::OnceLock;

use pyo3::gc::{PyTraverseError, PyVisit};
use pyo3::intern;
use pyo3::prelude::*;
use pyo3::sync::PyOnceLock;
use pyo3::types::{PyBool, PyDict, PyFloat, PyInt, PyList, PyMapping, PyString, PyTuple};

/// How many serializers inside serializers Rust follows by itself. A deeper
/// one is asked in Python, so data that contains itself ends in Python's
/// `RecursionError`, not in a crash when Rust's stack runs out.
const DEEPEST_NESTING: usize = 50;

// A variable with one value per thread, like `threading.local()`. `Cell`
// lets it be changed: it holds a number that is copied in and out.
thread_local! {
    static NESTING: Cell<usize> = const { Cell::new(0) };
}

/// The Python classes and functions plans use, imported once.
struct Imports {
    /// DRF's exception that leaves a field out of the result.
    skip_field: Py<PyAny>,
    /// DRF's stand-in for a related object that only has its primary key.
    primary_key_only_object: Py<PyAny>,
    /// DRF's test for "a method that needs no arguments", which `source` may name.
    is_simple_callable: Py<PyAny>,
    object_does_not_exist: Py<PyAny>,
    /// The class of `Model.objects` and of related managers, like `author.books`.
    base_manager: Py<PyAny>,
    decimal_class: Py<PyAny>,
    /// `decimal.getcontext()`: the precision and error settings of `Decimal`.
    decimal_context: Py<PyAny>,
    datetime_class: Py<PyAny>,
    date_class: Py<PyAny>,
    time_class: Py<PyAny>,
    uuid_class: Py<PyAny>,
    /// `builtins.int`, `builtins.float`.
    int_class: Py<PyAny>,
    float_class: Py<PyAny>,
}

impl Imports {
    /// The imports, made the first time they are needed (`PyOnceLock` is like `@functools.cache`).
    fn get(py: Python<'_>) -> PyResult<&'static Imports> {
        static IMPORTS: PyOnceLock<Imports> = PyOnceLock::new();
        IMPORTS.get_or_try_init(py, || {
            let import =
                |module: &str, name: &str| -> PyResult<Py<PyAny>> { Ok(py.import(module)?.getattr(name)?.unbind()) };
            Ok(Imports {
                skip_field: import("rest_framework.fields", "SkipField")?,
                primary_key_only_object: import("rest_framework.relations", "PKOnlyObject")?,
                is_simple_callable: import("rest_framework.fields", "is_simple_callable")?,
                object_does_not_exist: import("django.core.exceptions", "ObjectDoesNotExist")?,
                base_manager: import("django.db.models.manager", "BaseManager")?,
                decimal_class: import("decimal", "Decimal")?,
                decimal_context: import("decimal", "getcontext")?,
                datetime_class: import("datetime", "datetime")?,
                date_class: import("datetime", "date")?,
                time_class: import("datetime", "time")?,
                uuid_class: import("uuid", "UUID")?,
                int_class: import("builtins", "int")?,
                float_class: import("builtins", "float")?,
            })
        })
    }
}

/// How one serializer's objects become dicts.
///
/// `frozen`: its fields never change after it is made.
#[pyclass(module = "djox", frozen)]
pub struct SerializerPlan {
    fields: Vec<PlannedField>,
}

/// One readable field of the serializer.
struct PlannedField {
    /// The key of the result.
    name: Py<PyString>,
    /// The DRF field, asked when Rust can't answer.
    field: Py<PyAny>,
    /// `source="author.name"` is `["author", "name"]`: the attributes to read.
    source: Vec<Py<PyString>>,
    kind: Kind,
}

/// What a field does with a value (an `enum`: exactly one of these, each with
/// its own data, like a small class per kind).
enum Kind {
    /// Rust knows nothing about this field: call it, as DRF does.
    Ask,
    /// `ReadOnlyField`: the value as it is.
    AsIs,
    /// `str(value)`: `CharField`, `EmailField`, `UUIDField`...
    Text,
    /// `int(value)`.
    Integer,
    /// `float(value)`.
    Float,
    /// `True` stays `True`; other values go to DRF's field.
    Boolean,
    /// Rounded with `quantize()`, then written as text if `as_text`.
    Decimal {
        smallest_step: Py<PyAny>,
        rounding: Py<PyAny>,
        /// `Option`: a number, or `None`.
        max_digits: Option<u32>,
        as_text: bool,
    },
    /// ISO 8601, in the field's time zone.
    DateTime,
    /// `value.isoformat()`.
    Date,
    /// `value.isoformat()`.
    Time,
    /// `choices.get(str(value), value)`.
    Choice { choices: Py<PyDict> },
    /// A foreign key: the key the object already holds, in `object.__dict__[attribute_name]`.
    PrimaryKey {
        model: Py<PyAny>,
        attribute_name: Py<PyString>,
    },
    /// A serializer inside this one, for one object or (`many`) a list.
    Nested {
        many: bool,
        /// Makes the nested plan, called for the first nested object.
        make_plan: Py<PyAny>,
        /// The plan `make_plan` made (`OnceLock`: set once, then only read).
        plan: OnceLock<Py<SerializerPlan>>,
    },
}

/// What a field needs that can differ from one `.data` to the next (the
/// active time zone, say), so it is looked up once per run and not kept in
/// the plan. `'py` says these values are only used while holding the GIL.
enum Prepared<'py> {
    NotYet,
    TimeZone(Bound<'py, PyAny>),
    DecimalContext(Bound<'py, PyAny>),
    /// The nested plan's own prepared values, one per field.
    Nested(Vec<Prepared<'py>>),
}

/// What Python passes for one field: `(name, field, source, kind)`. (`type`
/// gives a long type a short name, like a type alias in Python.)
type FieldFromPython<'py> = (
    Bound<'py, PyString>,
    Py<PyAny>,
    Vec<Bound<'py, PyString>>,
    Bound<'py, PyTuple>,
);

#[pymethods]
impl SerializerPlan {
    /// The Python constructor, `SerializerPlan(fields)`: one tuple per field,
    /// `(field_name, field, source_attributes, kind)`, where `kind` is a
    /// tuple like `("choice", choices)` (see `kind_from_python`).
    #[new]
    fn new(fields: Vec<FieldFromPython<'_>>) -> PyResult<Self> {
        let mut planned_fields = Vec::with_capacity(fields.len());
        for (name, field, source, kind) in fields {
            planned_fields.push(PlannedField {
                name: name.unbind(),
                field,
                source: source.into_iter().map(Bound::unbind).collect(),
                kind: kind_from_python(&kind)?,
            });
        }
        Ok(SerializerPlan { fields: planned_fields })
    }

    /// The dict of one object, like `to_representation()`.
    fn represent<'py>(&self, py: Python<'py>, instance: &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyDict>> {
        let mut prepared = self.nothing_prepared();
        self.represent_object(py, instance, &mut prepared)
    }

    /// A list with the dict of each object, like a list serializer's `to_representation()`.
    fn represent_many<'py>(&self, py: Python<'py>, objects: &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyList>> {
        let mut prepared = self.nothing_prepared();
        self.represent_each(py, None, objects, &mut prepared)
    }

    /// Python's garbage collector asks which objects the plan holds. The plan
    /// holds fields, the fields know their serializer, and the serializer
    /// holds the plan: a circle the collector can only free if it sees it.
    fn __traverse__(&self, visit: PyVisit<'_>) -> Result<(), PyTraverseError> {
        for planned in &self.fields {
            planned.traverse(&visit)?;
        }
        Ok(())
    }
}

impl SerializerPlan {
    fn nothing_prepared<'py>(&self) -> Vec<Prepared<'py>> {
        let mut prepared = Vec::with_capacity(self.fields.len());
        for _ in &self.fields {
            prepared.push(Prepared::NotYet);
        }
        prepared
    }

    fn represent_object<'py>(
        &self,
        py: Python<'py>,
        instance: &Bound<'py, PyAny>,
        prepared: &mut [Prepared<'py>],
    ) -> PyResult<Bound<'py, PyDict>> {
        // DRF reads a dict (any `Mapping`) with `[name]` and other objects with `getattr`.
        let is_mapping = instance.cast::<PyMapping>().is_ok();
        let result = PyDict::new(py);
        for (planned, prepared) in self.fields.iter().zip(prepared) {
            // `None` here means DRF raised `SkipField`: the key is left out.
            if let Some(value) = planned.represent(py, instance, is_mapping, prepared)? {
                result.set_item(planned.name.bind(py), value)?;
            }
        }
        Ok(result)
    }

    /// The dicts of `first_object`, if the caller already took one out of the
    /// iterator, and of the rest of `objects`.
    fn represent_each<'py>(
        &self,
        py: Python<'py>,
        first_object: Option<Bound<'py, PyAny>>,
        objects: &Bound<'py, PyAny>,
        prepared: &mut [Prepared<'py>],
    ) -> PyResult<Bound<'py, PyList>> {
        let results = PyList::empty(py);
        if let Some(first_object) = first_object {
            results.append(self.represent_object(py, &first_object, prepared)?)?;
        }
        // `try_iter()` is `iter(objects)`: a `QuerySet` runs its query here.
        for instance in objects.try_iter()? {
            results.append(self.represent_object(py, &instance?, prepared)?)?;
        }
        Ok(results)
    }
}

impl PlannedField {
    /// The field's value for `instance`, or `None` to leave the field out.
    /// (`Option<Bound>` is "a Python object, or nothing"; Python's `None` is
    /// an object, `py.None()`.)
    fn represent<'py>(
        &self,
        py: Python<'py>,
        instance: &Bound<'py, PyAny>,
        is_mapping: bool,
        prepared: &mut Prepared<'py>,
    ) -> PyResult<Option<Bound<'py, PyAny>>> {
        let imports = Imports::get(py)?;
        match &self.kind {
            Kind::Ask => return self.ask(py, instance),
            Kind::PrimaryKey { model, attribute_name } => {
                return match read_primary_key(py, instance, model, attribute_name)? {
                    Some(key) => Ok(Some(key)),
                    None => self.ask(py, instance),
                };
            }
            Kind::Nested { .. } if NESTING.get() >= DEEPEST_NESTING => return self.ask(py, instance),
            // `_` is "every other kind", handled below.
            _ => {}
        }
        let attribute = match self.read_source(py, instance, is_mapping)? {
            Some(attribute) => attribute,
            // Unusual: DRF's `get_attribute()` finds the value, the default, or the error.
            None => match self.get_attribute(py, instance)? {
                Some(attribute) => attribute,
                None => return Ok(None),
            },
        };
        if attribute.is_none() {
            return Ok(Some(attribute));
        }
        match self.convert(py, &attribute, imports, prepared)? {
            Some(value) => Ok(Some(value)),
            None => {
                let field = self.field.bind(py);
                Ok(Some(
                    field.call_method1(intern!(py, "to_representation"), (attribute,))?,
                ))
            }
        }
    }

    /// What DRF does for one field, calling the field itself (see the top of this file).
    fn ask<'py>(&self, py: Python<'py>, instance: &Bound<'py, PyAny>) -> PyResult<Option<Bound<'py, PyAny>>> {
        let imports = Imports::get(py)?;
        let Some(attribute) = self.get_attribute(py, instance)? else {
            return Ok(None);
        };
        // A related field may return only the primary key, wrapped: `None` inside is `None`.
        let value_to_check = if attribute.is_instance(imports.primary_key_only_object.bind(py))? {
            attribute.getattr(intern!(py, "pk"))?
        } else {
            attribute.clone()
        };
        if value_to_check.is_none() {
            return Ok(Some(value_to_check));
        }
        let field = self.field.bind(py);
        Ok(Some(
            field.call_method1(intern!(py, "to_representation"), (attribute,))?,
        ))
    }

    /// `field.get_attribute(instance)`, or `None` when it raised `SkipField`.
    fn get_attribute<'py>(&self, py: Python<'py>, instance: &Bound<'py, PyAny>) -> PyResult<Option<Bound<'py, PyAny>>> {
        let field = self.field.bind(py);
        match field.call_method1(intern!(py, "get_attribute"), (instance,)) {
            Ok(attribute) => Ok(Some(attribute)),
            Err(error) if error.is_instance(py, Imports::get(py)?.skip_field.bind(py)) => Ok(None),
            Err(error) => Err(error),
        }
    }

    /// The attribute `source` names, read as DRF's `get_attribute()` reads it,
    /// or `None` for the cases DRF's own method should handle.
    fn read_source<'py>(
        &self,
        py: Python<'py>,
        instance: &Bound<'py, PyAny>,
        instance_is_mapping: bool,
    ) -> PyResult<Option<Bound<'py, PyAny>>> {
        let imports = Imports::get(py)?;
        let mut value = instance.clone();
        let mut is_mapping = instance_is_mapping;
        for (position, name) in self.source.iter().enumerate() {
            if position > 0 {
                is_mapping = value.cast::<PyMapping>().is_ok();
            }
            let read = if is_mapping {
                value.get_item(name.bind(py))
            } else {
                value.getattr(name.bind(py))
            };
            value = match read {
                Ok(read_value) => read_value,
                // A missing related object is `None`, and reading stops there.
                Err(error) if error.is_instance(py, imports.object_does_not_exist.bind(py)) => {
                    return Ok(Some(py.None().into_bound(py)));
                }
                // A missing attribute: DRF's field decides what that means.
                Err(error)
                    if error.is_instance_of::<pyo3::exceptions::PyAttributeError>(py)
                        || error.is_instance_of::<pyo3::exceptions::PyKeyError>(py) =>
                {
                    return Ok(None);
                }
                Err(error) => return Err(error),
            };
            // A method (`source="get_full_name"`) is called by DRF's field.
            if value.is_callable() {
                let is_method = imports.is_simple_callable.bind(py).call1((&value,));
                // `is_ok_and`: it answered, and the answer was `False`.
                if !is_method.is_ok_and(|answer| answer.is_truthy().is_ok_and(|truthy| !truthy)) {
                    return Ok(None);
                }
            }
        }
        Ok(Some(value))
    }

    /// `field.to_representation(value)` done in Rust, or `None` when this
    /// value is one to leave to the field. `value` is never `None` here.
    fn convert<'py>(
        &self,
        py: Python<'py>,
        value: &Bound<'py, PyAny>,
        imports: &Imports,
        prepared: &mut Prepared<'py>,
    ) -> PyResult<Option<Bound<'py, PyAny>>> {
        match &self.kind {
            Kind::AsIs => Ok(Some(value.clone())),
            Kind::Text => {
                if value.is_exact_instance_of::<PyString>() {
                    return Ok(Some(value.clone()));
                }
                Ok(Some(value.str()?.into_any()))
            }
            Kind::Integer => {
                if value.is_exact_instance_of::<PyInt>() {
                    return Ok(Some(value.clone()));
                }
                Ok(Some(imports.int_class.bind(py).call1((value,))?))
            }
            Kind::Float => {
                if value.is_exact_instance_of::<PyFloat>() {
                    return Ok(Some(value.clone()));
                }
                Ok(Some(imports.float_class.bind(py).call1((value,))?))
            }
            Kind::Boolean => {
                if value.is_exact_instance_of::<PyBool>() {
                    return Ok(Some(value.clone()));
                }
                Ok(None)
            }
            Kind::Decimal {
                smallest_step,
                rounding,
                max_digits,
                as_text,
            } => {
                if !value.get_type().is(&imports.decimal_class) {
                    return Ok(None);
                }
                if !matches!(prepared, Prepared::DecimalContext(_)) {
                    // As DRF: the current context, with the field's digits as precision.
                    let current = imports.decimal_context.bind(py).call0()?;
                    let context = current.call_method0(intern!(py, "copy"))?;
                    if let Some(max_digits) = max_digits {
                        context.setattr(intern!(py, "prec"), max_digits)?;
                    }
                    *prepared = Prepared::DecimalContext(context);
                }
                // `let ... else` unpacks the value set just above.
                let Prepared::DecimalContext(context) = prepared else {
                    return Ok(None);
                };
                let arguments = (smallest_step.bind(py), rounding.bind(py), &*context);
                let rounded = value.call_method1(intern!(py, "quantize"), arguments)?;
                if !*as_text {
                    return Ok(Some(rounded));
                }
                // `f"{rounded:f}"`: never in scientific notation.
                let text = rounded.call_method1(intern!(py, "__format__"), (intern!(py, "f"),))?;
                Ok(Some(text))
            }
            Kind::DateTime => {
                if !value.get_type().is(&imports.datetime_class) {
                    return Ok(None);
                }
                if !matches!(prepared, Prepared::TimeZone(_)) {
                    // The field's own time zone, or else Django's current one (`None` without `USE_TZ`).
                    let field = self.field.bind(py);
                    let time_zone = match field.getattr_opt(intern!(py, "timezone"))? {
                        Some(time_zone) => time_zone,
                        None => field.call_method0(intern!(py, "default_timezone"))?,
                    };
                    *prepared = Prepared::TimeZone(time_zone);
                }
                let Prepared::TimeZone(time_zone) = prepared else {
                    return Ok(None);
                };
                iso_8601_datetime(py, value, time_zone)
            }
            Kind::Date => iso_8601(py, value, imports.date_class.bind(py)),
            Kind::Time => iso_8601(py, value, imports.time_class.bind(py)),
            Kind::Choice { choices } => {
                let is_text = value.is_exact_instance_of::<PyString>();
                if !is_text && !value.is_exact_instance_of::<PyInt>() {
                    return Ok(None);
                }
                if is_text && !value.is_truthy()? {
                    return Ok(Some(value.clone())); // `""` stays `""`
                }
                match choices.bind(py).get_item(value.str()?)? {
                    Some(choice) => Ok(Some(choice)),
                    None => Ok(Some(value.clone())),
                }
            }
            Kind::Nested { many, make_plan, plan } => {
                // What to represent: the nested object, or an iterator of them.
                let mut nested = value.clone();
                let mut first_object = None;
                if *many {
                    // A related manager, like `author.books`, gives its `QuerySet` first.
                    if value.is_instance(imports.base_manager.bind(py))? {
                        nested = value.call_method0(intern!(py, "all"))?;
                    }
                    let mut objects = nested.try_iter()?;
                    // An empty list needs no plan, and making one builds the
                    // nested serializer's fields, which DRF wouldn't do.
                    first_object = match objects.next() {
                        Some(object) => Some(object?),
                        None => return Ok(Some(PyList::empty(py).into_any())),
                    };
                    nested = objects.into_any();
                }
                let plan = match plan.get() {
                    Some(plan) => plan,
                    None => {
                        let made = make_plan.bind(py).call0()?.cast_into::<SerializerPlan>()?;
                        // `get_or_init` keeps the first plan if two threads made one.
                        plan.get_or_init(|| made.unbind())
                    }
                };
                // `.get()` reads a frozen Python object's Rust fields.
                let plan = plan.get();
                if !matches!(prepared, Prepared::Nested(_)) {
                    *prepared = Prepared::Nested(plan.nothing_prepared());
                }
                let Prepared::Nested(nested_prepared) = prepared else {
                    return Ok(None);
                };
                NESTING.set(NESTING.get() + 1);
                let result = match first_object {
                    Some(first_object) => plan
                        .represent_each(py, Some(first_object), &nested, nested_prepared)
                        .map(Bound::into_any),
                    None => plan.represent_object(py, &nested, nested_prepared).map(Bound::into_any),
                };
                // Counted back down before `?` can return an error.
                NESTING.set(NESTING.get() - 1);
                Ok(Some(result?))
            }
            // Handled in `represent()`, before reading the attribute.
            Kind::Ask | Kind::PrimaryKey { .. } => Ok(None),
        }
    }

    /// The part of `__traverse__` for one field.
    fn traverse(&self, visit: &PyVisit<'_>) -> Result<(), PyTraverseError> {
        visit.call(&self.field)?;
        match &self.kind {
            Kind::Decimal {
                smallest_step,
                rounding,
                ..
            } => {
                visit.call(smallest_step)?;
                visit.call(rounding)?;
            }
            Kind::Choice { choices } => visit.call(choices)?,
            Kind::PrimaryKey { model, .. } => visit.call(model)?,
            Kind::Nested { make_plan, plan, .. } => {
                visit.call(make_plan)?;
                if let Some(plan) = plan.get() {
                    visit.call(plan)?;
                }
            }
            _ => {}
        }
        Ok(())
    }
}

/// Reads Python's description of a kind: its name, then what that kind needs.
fn kind_from_python(description: &Bound<'_, PyTuple>) -> PyResult<Kind> {
    let name: String = description.get_item(0)?.extract()?;
    match name.as_str() {
        "ask" => Ok(Kind::Ask),
        "as_is" => Ok(Kind::AsIs),
        "text" => Ok(Kind::Text),
        "integer" => Ok(Kind::Integer),
        "float" => Ok(Kind::Float),
        "boolean" => Ok(Kind::Boolean),
        "decimal" => Ok(Kind::Decimal {
            smallest_step: description.get_item(1)?.unbind(),
            rounding: description.get_item(2)?.unbind(),
            max_digits: description.get_item(3)?.extract()?,
            as_text: description.get_item(4)?.extract()?,
        }),
        "datetime" => Ok(Kind::DateTime),
        "date" => Ok(Kind::Date),
        "time" => Ok(Kind::Time),
        "choice" => Ok(Kind::Choice {
            choices: description.get_item(1)?.cast_into::<PyDict>()?.unbind(),
        }),
        "primary_key" => Ok(Kind::PrimaryKey {
            model: description.get_item(1)?.unbind(),
            attribute_name: description.get_item(2)?.cast_into::<PyString>()?.unbind(),
        }),
        "nested" | "nested_many" => Ok(Kind::Nested {
            many: name == "nested_many",
            make_plan: description.get_item(1)?.unbind(),
            plan: OnceLock::new(),
        }),
        _ => Err(pyo3::exceptions::PyValueError::new_err(format!(
            "unknown kind {name:?}"
        ))),
    }
}

/// The key a foreign key holds, like `book.author_id`, or `None` to ask DRF's field.
///
/// Read from `instance.__dict__`: Django's `author_id` attribute is Python
/// code, and a key that isn't there yet (a deferred field) is left to DRF.
fn read_primary_key<'py>(
    py: Python<'py>,
    instance: &Bound<'py, PyAny>,
    model: &Py<PyAny>,
    attribute_name: &Py<PyString>,
) -> PyResult<Option<Bound<'py, PyAny>>> {
    // Another class (a subclass, a dict) may read the key another way.
    if !instance.get_type().is(model) {
        return Ok(None);
    }
    let attributes = instance.getattr(intern!(py, "__dict__"))?.cast_into::<PyDict>()?;
    let Some(key) = attributes.get_item(attribute_name.bind(py))? else {
        return Ok(None);
    };
    let is_plain_key = key.is_none()
        || key.is_exact_instance_of::<PyInt>()
        || key.is_exact_instance_of::<PyString>()
        || key.get_type().is(&Imports::get(py)?.uuid_class);
    if is_plain_key { Ok(Some(key)) } else { Ok(None) }
}

/// `value.isoformat()` for a value of exactly `class` (a date or a time), else `None`.
fn iso_8601<'py>(
    py: Python<'py>,
    value: &Bound<'py, PyAny>,
    class: &Bound<'py, PyAny>,
) -> PyResult<Option<Bound<'py, PyAny>>> {
    if !value.get_type().is(class) {
        return Ok(None);
    }
    Ok(Some(value.call_method0(intern!(py, "isoformat"))?))
}

/// What `DateTimeField` writes for a `datetime`: moved to `time_zone`, in
/// ISO 8601, with `Z` for UTC. `None` leaves DRF's field the rare cases: a
/// naive value with a time zone, an aware one without, or a failed move.
fn iso_8601_datetime<'py>(
    py: Python<'py>,
    value: &Bound<'py, PyAny>,
    time_zone: &Bound<'py, PyAny>,
) -> PyResult<Option<Bound<'py, PyAny>>> {
    // Django's `is_aware()`: a datetime with an offset from UTC.
    let is_aware = !value.call_method0(intern!(py, "utcoffset"))?.is_none();
    if is_aware == time_zone.is_none() {
        return Ok(None);
    }
    let moved = if is_aware {
        // `astimezone()` fails for a year out of range; DRF's field raises its own error then.
        match value.call_method1(intern!(py, "astimezone"), (time_zone,)) {
            Ok(moved) => moved,
            Err(_) => return Ok(None),
        }
    } else {
        value.clone()
    };
    let written = moved.call_method0(intern!(py, "isoformat"))?;
    let text: &str = written.extract()?;
    // `strip_suffix` is `text.removesuffix()`, but says whether the suffix was there.
    match text.strip_suffix("+00:00") {
        Some(start) => Ok(Some(PyString::new(py, &format!("{start}Z")).into_any())),
        None => Ok(Some(written)),
    }
}
