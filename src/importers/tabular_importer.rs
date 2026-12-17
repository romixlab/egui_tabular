use super::csv::CsvImporter;
use crate::backends::variant::VariantTable;
use crate::table_view::{TableViewConfig, TableViewOutput};
use crate::{RequiredColumns, TableView, TableViewOptions, VariantCellUi};
use egui::{Button, RichText, Slider, Ui};
use serde::{Deserialize, Serialize};
use std::fs::File;
use std::io::BufReader;
use std::path::{Path, PathBuf};
use strum::IntoEnumIterator;
use tabular_core::{CsvImporterConfig, Separator};

pub struct TabularImporter {
    csv: CsvImporter,
    pub table: VariantTable,
    pub table_view: TableView,
    open_error: Option<String>,
    load_rows_limit: Option<usize>,
}

// #[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Serialize, Deserialize)]
pub struct TabularImporterConfig {
    pub view_config: TableViewConfig,
    pub importer_config: CsvImporterConfig,
    picked_file: Option<PathBuf>,
}

impl Default for TabularImporterConfig {
    fn default() -> Self {
        TabularImporterConfig {
            view_config: Default::default(),
            importer_config: Default::default(),
            picked_file: None,
        }
    }
}

impl TabularImporter {
    pub fn new(required_columns: RequiredColumns) -> Self {
        let mut table = VariantTable::new([]);
        for (uid, r) in required_columns.required_columns.iter() {
            table.insert_column(Some(*uid), r.column_def());
        }
        TabularImporter {
            csv: CsvImporter::new(required_columns),
            table,
            table_view: TableView::new(TableViewOptions::default()),
            open_error: None,
            load_rows_limit: None,
        }
    }

    /// File and CSV options above the table. View options (id, height) are in
    /// `table_view.options_mut()`.
    pub fn show(&mut self, config: &mut TabularImporterConfig, ui: &mut Ui) -> TableViewOutput {
        ui.horizontal(|ui| {
            let label = if let Some(limit) = self.load_rows_limit {
                RichText::new(format!("Preview file ({limit} rows):"))
            } else {
                RichText::new("File:")
            };
            ui.label(label.strong().monospace());
            if let Some(path) = &config.picked_file {
                ui.label(
                    path.to_str()
                        .unwrap_or("Path contains invalid Unicode, but load should work anyway"),
                );
            } else {
                ui.label("Not selected");
            }
            if let Some(e) = &self.open_error {
                ui.colored_label(ui.visuals().warn_fg_color, e);
            }
            // no file dialog without the `file-dialogs` feature or on wasm (EXPORT-4): a path comes
            // through `config.picked_file` there
            #[cfg(all(feature = "file-dialogs", not(target_arch = "wasm32")))]
            if ui.button("Open").clicked() {
                if let Some(path) = rfd::FileDialog::new().pick_file() {
                    config.picked_file = Some(path.clone());

                    self.reload(config);
                }
            }
            if ui
                .add_enabled(config.picked_file.is_some(), Button::new("Reload"))
                .clicked()
            {
                self.reload(config);
            }
        });
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("CSV Options").strong().monospace());

            ui.add_enabled_ui(config.picked_file.is_some(), |ui| {
                ui.label("Separator:");
                let delim_changed = egui::ComboBox::from_label("")
                    .selected_text(format!("{}", config.importer_config.separator))
                    .show_ui(ui, |ui| {
                        let mut changed = false;
                        for s in Separator::iter() {
                            changed |= ui
                                .selectable_value(
                                    &mut config.importer_config.separator,
                                    s,
                                    s.to_string(),
                                )
                                .changed();
                        }
                        changed
                    })
                    .inner;
                if let Some(true) = delim_changed {
                    self.reload(config);
                }
                if ui
                    .checkbox(&mut config.importer_config.has_headers, "Has header row")
                    .changed()
                {
                    self.reload(config);
                }

                ui.separator();
                ui.label("Skip first rows:");
                if ui
                    .add(Slider::new(
                        &mut config.importer_config.skip_first_rows,
                        0..=10,
                    ))
                    .on_hover_text("If file contains additional rows before header row, skip them")
                    .changed()
                {
                    self.reload(config);
                }
            });
        });
        if self.csv.status().is_error() {
            // error_label(csv_table.status(), ui);
            ui.label(format!("{:?}", self.csv.status()));
        }
        ui.separator();
        self.table_view.show(
            ui,
            &mut self.table,
            &mut VariantCellUi,
            &mut config.view_config,
        )
    }

    pub fn load(&mut self, path: PathBuf, config: &mut TabularImporterConfig) {
        config.picked_file = Some(path.clone());
        self.reload(config);
    }

    pub fn reload(&mut self, config: &mut TabularImporterConfig) {
        let Some(path) = &config.picked_file else {
            self.open_error = None;
            return;
        };
        let file = match File::open(path) {
            Ok(file) => {
                self.open_error = None;
                file
            }
            Err(e) => {
                self.open_error = Some(format!("{e}"));
                return;
            }
        };
        let mut rdr = BufReader::new(file);
        self.csv.load(
            &mut config.importer_config,
            &mut rdr,
            &mut self.table,
            self.load_rows_limit,
        );
    }

    pub fn has_warnings(&self) -> bool {
        self.open_error.is_some()
    }

    pub fn table(&self) -> &VariantTable {
        &self.table
    }

    pub fn table_mut(&mut self) -> &mut VariantTable {
        &mut self.table
    }

    pub fn set_max_lines(&mut self, max_lines: usize) {
        self.load_rows_limit = Some(max_lines);
    }
}

impl TabularImporterConfig {
    pub fn picked_file(&self) -> Option<PathBuf> {
        self.picked_file.clone()
    }

    pub fn picked_file_ref(&self) -> Option<&Path> {
        self.picked_file.as_ref().map(|p| p.as_path())
    }
}
