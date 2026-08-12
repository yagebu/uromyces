#![doc = include_str!("../README.md")]
// enable some stricter lint groups
#![warn(clippy::pedantic)]
#![warn(clippy::cargo)]
// enable some additional lint rules
#![warn(clippy::unwrap_used)]
// allow some rules enabled by the rules above
// Stylistic, sometimes preferred to have the name in some function again.
#![allow(clippy::module_name_repetitions)]
// Warns on Deserialize on pyo3 structs which should be fine.
#![allow(clippy::unsafe_derive_deserialize)]

use pyo3::prelude::*;

pub mod booking;
mod cache;
mod combine;
mod conversions;
pub mod display_precision;
pub mod errors;
mod interning;
pub mod inventory;
mod ledgers;
mod macros;
pub mod options;
pub mod parse;
mod plugins;
pub mod summarize;
#[cfg(test)]
mod test_utils;
mod tolerances;
pub mod types;
mod util;

pub use combine::{load, load_string};
pub use ledgers::Ledger;

/// [pymodule] The uromyces.uromyces Python extension module.
#[pymodule(name = "_uromyces")]
mod uromyces {
    use pyo3::prelude::*;
    use pyo3::types::PyMapping;

    use crate::types::{AbsoluteUTF8Path, Filename};
    use crate::{summarize, types};

    // Base types
    #[pymodule_export]
    use crate::Ledger;
    #[pymodule_export]
    use crate::types::{
        Amount, Booking, Cost, CostSpec, CustomValue, EntryMeta, Posting, PostingMeta, RawAmount,
        RawPosting,
    };
    // Entry types
    #[pymodule_export]
    use crate::display_precision::Precisions;
    #[pymodule_export]
    use crate::options::BeancountOptions;
    #[pymodule_export]
    use crate::types::{
        Balance, Close, Commodity, Custom, Document, Event, Note, Open, Pad, Price, Query,
        RawTransaction, Transaction,
    };

    /// Load the Beancount ledger at the given file path.
    ///
    /// If `cache_dir` is given, parse results for individual Beancount files are
    /// read from and written to that directory.
    #[pyfunction]
    #[pyo3(signature = (filename, cache_dir=None))]
    #[allow(clippy::needless_pass_by_value)]
    fn load_file(
        filename: AbsoluteUTF8Path,
        cache_dir: Option<AbsoluteUTF8Path>,
        py: Python<'_>,
    ) -> Ledger {
        py.detach(|| crate::load(filename, cache_dir.as_ref()))
    }

    /// Load a Beancount ledger from the given string.
    #[pyfunction]
    fn load_string(string: &str, filename: Filename, py: Python<'_>) -> Ledger {
        py.detach(|| crate::load_string(string, filename))
    }

    /// Clamp the entries to the given interval.
    #[pyfunction]
    #[allow(clippy::needless_pass_by_value)]
    fn summarize_clamp(
        entries: Vec<types::Entry>,
        begin_date: types::Date,
        end_date: types::Date,
        options: &BeancountOptions,
        py: Python<'_>,
    ) -> Vec<types::Entry> {
        py.detach(|| {
            summarize::clamp(
                &entries,
                begin_date,
                end_date,
                &options.get_summarization_accounts(),
            )
        })
    }

    #[pymodule_init]
    fn init_uromyces(m: &Bound<'_, PyModule>) -> PyResult<()> {
        pyo3_log::init();

        PyMapping::register::<types::EntryMeta>(m.py())?;

        Ok(())
    }
}
