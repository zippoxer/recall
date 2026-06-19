//! Synchronous indexing for CLI mode

use super::indexer::{discover_and_sort_files, index_files, prune_deleted_files, IndexProgress};
use super::schema::default_index_path;
use super::state::IndexState;
use super::SessionIndex;
use anyhow::Result;
use std::io::Write;

/// Ensure index is up-to-date before running CLI queries.
/// Discovers new/modified session files and indexes them synchronously.
/// Progress is printed to stderr.
pub fn ensure_index_fresh(index: &SessionIndex) -> Result<()> {
    // state.json lives alongside the index directory
    let index_path = default_index_path();
    let state_path = index_path
        .parent()
        .map(|p| p.join("state.json"))
        .unwrap_or_else(|| index_path.join("state.json"));

    let mut state = IndexState::load(&state_path)?;

    // Discover all session files
    let files = discover_and_sort_files();

    // Find files that need indexing
    let files_to_index: Vec<_> = files
        .iter()
        .filter(|f| state.needs_reindex(f))
        .cloned()
        .collect();

    let total = files_to_index.len();

    let mut writer = index.writer()?;

    // Drop entries for files that have been deleted/moved since last index.
    let pruned = prune_deleted_files(index, &mut writer, &mut state)?;

    if total == 0 {
        // No new files to index; persist any pruning and we're fresh.
        if pruned > 0 {
            state.save(&state_path)?;
            index.reload()?;
        }
        return Ok(());
    }

    eprintln!(
        "Indexing {} session{}...",
        total,
        if total == 1 { "" } else { "s" }
    );

    // Progress callback prints to stderr
    let on_progress = Box::new(|p: IndexProgress| {
        eprint!("\rIndexing {}/{}...", p.indexed, p.total);
        let _ = std::io::stderr().flush();
    });

    index_files(
        index,
        &mut writer,
        &mut state,
        &files_to_index,
        Some(on_progress),
        None, // No reload callback for sync mode
    )?;

    state.save(&state_path)?;

    // Clear progress line and print completion
    eprintln!(
        "\rIndexed {} session{}.    ",
        total,
        if total == 1 { "" } else { "s" }
    );

    // Reload index to see new data
    index.reload()?;

    Ok(())
}
