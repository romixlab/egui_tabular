//! Export of a table as CSV (EXPORT-1, EXPORT-3, EXPORT-4).
//!
//! The crate opens no save dialog: a file dialog would block the frame, and the web has none.
//! The tool column's "Export CSV" button, offered with
//! [`TableViewOptions::export_csv`](crate::TableViewOptions::export_csv), reports
//! [`TableEvent::ExportCsvRequested`](crate::TableEvent::ExportCsvRequested). The app asks for a
//! place and calls [`TableView::save_csv`], or [`TableView::write_csv`] for any other writer. A
//! failure is returned and also shown by the view.
//!
//! The columns are the ones the view shows, in its order; the rows are the model's, in its order.
//! Skipped columns and rows are left out.

use std::error::Error;
use std::fmt;
use std::io::{self, Write};
use std::path::PathBuf;

use tabular_core::{ColumnUid, TableModel};

use crate::util::row_texts;
use crate::{CellUi, TableView};

/// Why a table was not exported.
#[derive(Debug)]
#[non_exhaustive]
pub enum ExportError {
    /// A record was not written.
    Write(csv::Error),
    /// The last bytes did not reach the writer or the disk.
    Finish(io::Error),
    /// The path names no file.
    NoFileName(PathBuf),
    /// The file could not be created.
    Create {
        /// The file that was to be created.
        path: PathBuf,
        /// Why.
        source: io::Error,
    },
    /// The written file could not be renamed over the target.
    Rename {
        /// The target.
        path: PathBuf,
        /// Why.
        source: io::Error,
    },
}

impl fmt::Display for ExportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Write(e) => write!(f, "the table was not written: {e}"),
            Self::Finish(e) => write!(f, "the table was not written: {e}"),
            Self::NoFileName(path) => write!(f, "{} names no file", path.display()),
            Self::Create { path, source } => {
                write!(f, "{} was not created: {source}", path.display())
            }
            Self::Rename { path, source } => {
                write!(f, "{} was not put in place: {source}", path.display())
            }
        }
    }
}

impl Error for ExportError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Write(e) => Some(e),
            Self::Finish(e) => Some(e),
            Self::Create { source, .. } | Self::Rename { source, .. } => Some(source),
            Self::NoFileName(_) => None,
        }
    }
}

/// Writes the columns `cols` of `model` to `writer` as CSV: a line of names, then a line per row.
/// Skipped columns and rows are left out.
///
/// # Errors
///
/// [`ExportError`] when `writer` refuses bytes.
pub fn write_csv<M: TableModel, C: CellUi<M>>(
    model: &M,
    cell_ui: &C,
    cols: &[ColumnUid],
    writer: impl Write,
) -> Result<(), ExportError> {
    let cols: Vec<ColumnUid> = cols
        .iter()
        .copied()
        .filter(|col| !model.column(*col).is_some_and(|c| c.is_skipped))
        .collect();
    let mut wtr = csv::Writer::from_writer(writer);
    let names = cols
        .iter()
        .map(|col| model.column(*col).map_or("", |c| c.name.as_str()));
    wtr.write_record(names).map_err(ExportError::Write)?;
    for row in model.un_skipped_rows() {
        wtr.write_record(row_texts(model, cell_ui, row, &cols))
            .map_err(ExportError::Write)?;
    }
    // dropping the writer would swallow this error
    wtr.flush().map_err(ExportError::Finish)
}

impl TableView {
    /// Writes the table as CSV to `writer`: the columns shown as of the last
    /// [`show`](Self::show), see [`write_csv`].
    ///
    /// # Errors
    ///
    /// [`ExportError`], which the view also shows.
    pub fn write_csv<M: TableModel, C: CellUi<M>>(
        &mut self,
        model: &M,
        cell_ui: &C,
        writer: impl Write,
    ) -> Result<(), ExportError> {
        let written = write_csv(model, cell_ui, self.visible_columns(), writer);
        self.report_export(written)
    }

    /// Like [`write_csv`](Self::write_csv) into the file `path`. It is written beside the target
    /// and renamed over it, so a failed export leaves no half file and keeps the old one.
    ///
    /// # Errors
    ///
    /// [`ExportError`], which the view also shows.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn save_csv<M: TableModel, C: CellUi<M>>(
        &mut self,
        model: &M,
        cell_ui: &C,
        path: impl AsRef<std::path::Path>,
    ) -> Result<(), ExportError> {
        let saved = save(model, cell_ui, self.visible_columns(), path.as_ref());
        self.report_export(saved)
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn save<M: TableModel, C: CellUi<M>>(
    model: &M,
    cell_ui: &C,
    cols: &[ColumnUid],
    path: &std::path::Path,
) -> Result<(), ExportError> {
    use std::sync::atomic::{AtomicU32, Ordering};

    static PART: AtomicU32 = AtomicU32::new(0);
    let Some(name) = path.file_name() else {
        return Err(ExportError::NoFileName(path.to_owned()));
    };
    let mut part_name = std::ffi::OsString::from(".");
    part_name.push(name);
    let n = PART.fetch_add(1, Ordering::Relaxed);
    part_name.push(format!(".{}-{n}.part", std::process::id()));
    let part = path.with_file_name(part_name);

    let mut file = std::fs::File::create_new(&part).map_err(|source| ExportError::Create {
        path: path.to_owned(),
        source,
    })?;
    let written = write_csv(model, cell_ui, cols, &mut file)
        .and_then(|()| file.sync_all().map_err(ExportError::Finish));
    drop(file);
    let kept = written.and_then(|()| {
        std::fs::rename(&part, path).map_err(|source| ExportError::Rename {
            path: path.to_owned(),
            source,
        })
    });
    if kept.is_err()
        && let Err(e) = std::fs::remove_file(&part)
    {
        // the export already fails with the error that matters
        log::warn!("{} was not removed: {e}", part.display());
    }
    kept
}
