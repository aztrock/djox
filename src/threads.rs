//! Taking the GIL from djox's own threads, quickly.
//!
//! Python only lets a thread run Python code once the thread is *registered*
//! with it: Python gives the thread a "thread state" (its own frame stack,
//! exception state and so on). Threads that Python started are registered
//! already. djox's database workers are Rust threads, so they are not.
//!
//! `Python::attach` handles that for us, but in the most cautious way: on a
//! thread that isn't registered, it registers the thread, takes the GIL, and
//! *unregisters the thread again* when it is done. A worker answers every
//! query this way, so it paid for a brand new thread state on every query.
//! That cost about 60 µs per query on a small cloud VM, more than a thread
//! round trip and fifteen times the query itself.
//!
//! [`attach`] registers a djox thread once, the first time it needs Python,
//! and keeps it registered for the rest of its life. Each later call only
//! takes the GIL. Python frees the thread state when the interpreter exits.
//!
//! # When the program ends
//!
//! Until version 3.14, once Python is shutting down it kills any other thread
//! that asks for the GIL. Python kills it by unwinding its stack, Rust's code
//! can't be unwound like that, and the whole process aborts: a program that
//! did all its work ends with "Aborted" and an error code. Even an answer
//! already delivered can cause it, as Python lets the GIL go and takes it
//! again on the way out of `call_soon_threadsafe()`.
//!
//! So djox counts its threads that are using Python, and `finish_answers()`,
//! which Python calls right before shutting down (`atexit`, in
//! `djox/_connections.py`), waits for them and keeps others from starting.

use std::cell::Cell;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use pyo3::ffi;
use pyo3::prelude::*;

/// How many of djox's threads are using Python, or waiting for the GIL.
///
/// An "atomic" is a number several threads can change at once without a lock.
/// `SeqCst` (below) is the strictest and simplest order: every thread sees
/// all the changes in the same order.
static USING_PYTHON: AtomicUsize = AtomicUsize::new(0);

/// Whether the program is ending: no more Python for djox's threads.
static ENDING: AtomicBool = AtomicBool::new(false);

/// The longest a program's end waits for djox's threads. Answers take
/// microseconds; only a slow Python function called by SQLite could last.
const LONGEST_WAIT: Duration = Duration::from_secs(1);

/// Lets djox's threads finish what they are doing with Python, and refuses
/// them any more of it. Python calls it when the program ends.
#[pyfunction]
pub fn finish_answers(py: Python<'_>) {
    ENDING.store(true, Ordering::SeqCst);
    // Those threads need the GIL to finish: let go of it meanwhile.
    py.detach(|| {
        let started = Instant::now();
        while USING_PYTHON.load(Ordering::SeqCst) > 0 && started.elapsed() < LONGEST_WAIT {
            std::thread::sleep(Duration::from_micros(100));
        }
    });
}

/// In a forked process: nobody is using Python. The threads that were belong to its parent.
#[pyfunction]
pub fn forget_threads_after_fork() {
    USING_PYTHON.store(0, Ordering::SeqCst);
}

/// Runs `work`, which uses Python, unless the program is ending: then `None`.
fn unless_ending<Output>(work: impl FnOnce() -> Output) -> Option<Output> {
    // Counted first and checked after: `finish_answers()` does the opposite,
    // so either it sees this thread, or this thread sees the end.
    USING_PYTHON.fetch_add(1, Ordering::SeqCst);
    let output = if ENDING.load(Ordering::SeqCst) {
        None
    } else {
        Some(work())
    };
    USING_PYTHON.fetch_sub(1, Ordering::SeqCst);
    output
}

/// Whether Python knows this thread: one of its own, or one [`attach`] registered.
fn is_registered_with_python() -> bool {
    // `unsafe`: see `stay_registered_with_python()`.
    unsafe { !ffi::PyGILState_GetThisThreadState().is_null() }
}

// `threading.local()`, for the threads [`attach`] registered.
thread_local! {
    static REGISTERED_BY_DJOX: Cell<bool> = const { Cell::new(false) };
}

/// Like [`attach`], for a thread that will soon end: it isn't kept registered.
pub fn attach_once<Work, Output>(work: Work) -> Option<Output>
where
    Work: for<'py> FnOnce(Python<'py>) -> Output,
{
    if is_registered_with_python() && !REGISTERED_BY_DJOX.get() {
        return Some(Python::attach(work)); // Python's own thread: Python looks after it
    }
    unless_ending(|| Python::attach(work))
}

/// Runs `work` with the GIL held, like `Python::attach`, but keeps this
/// thread registered with Python afterwards (see the module docs).
///
/// Use it for code that runs on djox's worker threads: answering a query, or
/// a Python function that SQLite calls in the middle of a statement.
///
/// `None` when the program is ending and `work` didn't run (see the module docs).
pub fn attach<Work, Output>(work: Work) -> Option<Output>
where
    // `Work` is any function that takes the GIL token `py` and returns an `Output`.
    Work: for<'py> FnOnce(Python<'py>) -> Output,
{
    if is_registered_with_python() && !REGISTERED_BY_DJOX.get() {
        return Some(Python::attach(work)); // Python's own thread: Python looks after it
    }
    unless_ending(|| {
        stay_registered_with_python();
        Python::attach(work)
    })
}

/// Registers the current thread with Python for good, unless it already is.
fn stay_registered_with_python() {
    // `unsafe` marks calls into Python's C API that Rust can't check. Each
    // one is allowed here, as Python's docs say:
    // - `PyGILState_GetThisThreadState` only reads which thread state belongs
    //   to this thread (none for a thread Python never saw). It doesn't need
    //   the GIL.
    // - `PyGILState_Ensure` registers the thread and takes the GIL.
    // - `PyEval_SaveThread` lets the GIL go but keeps the registration, like
    //   leaving a `with gil:` block without saying goodbye.
    //
    // The check matters: a Python thread (the event loop's, say) can get here
    // too, for example when a query is sent to a database that is already
    // closed. That thread is registered already and may be holding the GIL,
    // which `PyEval_SaveThread` would let go of in the middle of its work.
    if is_registered_with_python() {
        return;
    }
    unsafe {
        ffi::PyGILState_Ensure();
        ffi::PyEval_SaveThread();
    }
    REGISTERED_BY_DJOX.set(true);
}
