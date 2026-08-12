//! Load files and combine multiple parse results into one (raw) ledger.

use std::collections::VecDeque;
use std::fs;

use hashbrown::HashSet;

use crate::booking;
use crate::cache::DiskCacheKey;
use crate::display_precision::DisplayPrecisions;
use crate::errors::UroError;
use crate::ledgers::{Ledger, RawLedger};
use crate::parse;
use crate::parse::ParsedFile;
use crate::types::{AbsoluteUTF8Path, Filename, Plugin, RawDirective};
use crate::util::paths;
use crate::util::timer::SimpleTimer;

struct PathAndResult {
    path: Filename,
    result: ParsedFile,
}

impl PathAndResult {
    fn new(path: Filename, result: ParsedFile) -> Self {
        Self { path, result }
    }
}

/// Load a Beancount file.
///
/// Takes a path and tries to load the given Beancount file, producing a completely
/// booked list of entries.
///
/// This does not run any user-specified plugins or the built-in validations, those
/// should be orchestrated from the calling Python code.
///
/// If `cache_dir` is given, parse results are read from and written to that
/// directory - it is up to the caller to decide whether to use a cache and where to
/// put it.
#[must_use]
pub fn load(main_path: AbsoluteUTF8Path, cache_dir: Option<&AbsoluteUTF8Path>) -> Ledger {
    let paths_and_results = load_beancount_file(main_path, cache_dir);
    let raw_ledger = combine_files(paths_and_results);
    let (mut ledger, _) = booking::book_entries(raw_ledger);
    crate::plugins::run_pre(&mut ledger);
    ledger
}

/// Load a Beancount string.
///
/// Takes a string and tries parse it as a Beancount file, producing a completely
/// booked list of entries.
///
/// This does not run any user-specified plugins or the built-in validations, those
/// should be orchestrated from the calling Python code.
#[must_use]
pub fn load_string(string: &str, filename: Filename) -> Ledger {
    let result = parse::parse_string(string, &filename);
    let paths_and_results = vec![PathAndResult::new(filename, result)];
    let raw_ledger = combine_files(paths_and_results);
    let (mut ledger, _) = booking::book_entries(raw_ledger);
    crate::plugins::run_pre(&mut ledger);
    ledger
}

/// Parse `content`, identified by `filename`, consulting and updating the cache
/// directory `cache_dir` (if given) using `filename` as the cache key.
fn parse_with_cache(
    filename: &Filename,
    content: &str,
    cache_dir: Option<&AbsoluteUTF8Path>,
) -> ParsedFile {
    let mut t = SimpleTimer::new();
    let cache_key = cache_dir.map(|d| DiskCacheKey::new(d.as_ref(), filename, content));
    if let Some(cache_key) = &cache_key {
        if let Some(result) = cache_key.read() {
            log::info!("{}", t.elapsed(&format!("{filename}: parse cache hit")));
            return result;
        }
        log::info!("{}", t.elapsed(&format!("{filename}: parse cache miss")));
    }
    let result = parse::parse_string(content, filename);
    log::info!("{}", t.elapsed(&format!("{filename}: parsing")));
    if let Some(cache_key) = &cache_key {
        cache_key.write(&result);
    }
    result
}

/// Load and parse a single Beancount file.
fn load_single_beancount_file(
    path: &AbsoluteUTF8Path,
    cache_dir: Option<&AbsoluteUTF8Path>,
) -> Result<ParsedFile, UroError> {
    let string = fs::read_to_string(path).map_err(|io_error| {
        UroError::new(format!("Could not read file due to IO error: {io_error}"))
            .with_filename(path.clone().into())
    })?;

    Ok(parse_with_cache(&path.clone().into(), &string, cache_dir))
}

/// Load and parse a Beancount file and all includes.
fn load_beancount_file(
    main_path: AbsoluteUTF8Path,
    cache_dir: Option<&AbsoluteUTF8Path>,
) -> Vec<PathAndResult> {
    let mut path_queue = VecDeque::new();
    path_queue.push_back(main_path);
    // keep track of loaded files to avoid doing them twice
    let mut loaded = HashSet::new();
    let mut results = Vec::new();

    while let Some(path) = path_queue.pop_front() {
        // Check if that we have not seen this file.
        if loaded.insert(path.clone()) {
            let mut result = match load_single_beancount_file(&path, cache_dir) {
                Ok(res) => res,
                Err(err) => ParsedFile::from_error(err),
            };
            for directive in &result.directives {
                if let RawDirective::Include { pattern } = directive {
                    match paths::glob_include(&path, pattern) {
                        Ok(included_paths) => path_queue.extend(included_paths),
                        Err(glob_include_error) => result.errors.push(
                            UroError::new(format!(
                                "Include pattern '{pattern}' failed: {glob_include_error}"
                            ))
                            .with_filename(path.clone().into()),
                        ),
                    }
                }
            }
            results.push(PathAndResult::new(path.into(), result));
        }
    }
    results
}

/// Combine the parsed results from multiple files.
///
/// With all files at hand, we can:
/// - Get the complete options for this ledger.
/// - Combine raw entries and options into one Vec each
fn combine_files(result: Vec<PathAndResult>) -> RawLedger {
    let all_includes = result.iter().map(|r| r.path.clone()).collect::<Vec<_>>();
    let entry_count = result.iter().map(|r| r.result.entries.len()).sum();
    let mut combined =
        RawLedger::from_filename_and_includes(result[0].path.clone(), all_includes, entry_count);
    let mut t = SimpleTimer::new();

    // Merge all ledgers
    for PathAndResult {
        path: _,
        mut result,
    } in result
    {
        combined
            .options
            .update_from_raw_directives(&result.directives);
        combined.entries.append(&mut result.entries);
        combined.errors.append(&mut result.errors);
        combined.plugins.append(
            &mut result
                .directives
                .into_iter()
                .filter_map(|d| {
                    if let RawDirective::Plugin { name, config } = d {
                        Some(Plugin { name, config })
                    } else {
                        None
                    }
                })
                .collect(),
        );
    }
    log::info!("{}", t.elapsed("combining options and entries"));

    combined.entries.sort();
    log::info!("{}", t.elapsed("sorting entries"));

    combined.options.display_precisions = DisplayPrecisions::from_raw_entries(&combined.entries);
    log::info!("{}", t.elapsed("compute display context"));

    combined
}
