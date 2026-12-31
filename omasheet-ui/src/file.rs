// Copyright (c) 2026 Stephen Roe

//! The `File` object the QML window talks to.

use crate::clip::Clip;
use crate::{json, theme};
use core::pin::Pin;
use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::{QString, QUrl};
use omasheet_engine::datefmt::Names;
use omasheet_engine::doc::{BLANK, PAGED_ROWS, entry_hint, format_suggestions, unit_spec};
use omasheet_engine::omx::date::Style;
use omasheet_engine::omx::style::{Align, Style as CellStyle};
use omasheet_engine::{Document, Options, locale};
use omasheet_interop::parquet;
use omasheet_interop::{Exported, Imported};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::OnceLock;

/// The pages written for the browser, to be taken away as the app quits.
static PAGES: std::sync::Mutex<Vec<PathBuf>> = std::sync::Mutex::new(Vec::new());

/// Remove the reports opened in the browser.
pub fn remove_pages() {
    for path in PAGES.lock().map(|mut p| p.split_off(0)).unwrap_or_default() {
        // One already gone needs no taking away.
        let _ = std::fs::remove_file(path);
    }
}

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
        include!("cxx-qt-lib/qurl.h");
        type QUrl = cxx_qt_lib::QUrl;
    }

    #[auto_cxx_name]
    unsafe extern "RustQt" {
        #[qobject]
        #[qml_element]
        #[qproperty(QString, file_name)]
        #[qproperty(QString, file_path)]
        #[qproperty(bool, modified)]
        #[qproperty(i32, revision)]
        #[qproperty(QString, status)]
        #[qproperty(QString, notes)]
        /// What the exchange rates are as of, where the file has money in it:
        /// `rates 2026-11-18 (live)`; empty where it has none.
        #[qproperty(QString, rates_note)]
        #[qproperty(bool, can_undo)]
        #[qproperty(bool, can_redo)]
        #[qproperty(bool, dark_mode)]
        #[qproperty(QString, theme_background)]
        #[qproperty(QString, theme_foreground)]
        #[qproperty(QString, theme_accent)]
        #[qproperty(QString, theme_selection)]
        #[qproperty(QString, theme_muted)]
        #[qproperty(QString, theme_error)]
        #[qproperty(QString, theme_warning)]
        #[qproperty(QString, export_warning)]
        /// Why the last save wrote nothing, where the open file is no longer
        /// as it was opened or last saved: `changed`, `missing` or
        /// `unreadable`; empty otherwise.
        #[qproperty(QString, outside)]
        #[qproperty(QString, snapshot_path)]
        /// Whether something is being read in the background, for the
        /// spinner in the status bar.
        #[qproperty(bool, working)]
        type File = super::FileRust;

        /// The whole file as JSON: sheets, constants and problems.
        #[qinvokable]
        fn snapshot_json(self: &File) -> QString;
        /// The file's notes as JSON, `[{"target": "Sales.Revenue", "text": "..."}]`,
        /// in the order written.
        #[qinvokable]
        fn notes_json(self: &File) -> QString;

        /// The file's prompts, as `notes_json` gives its notes.
        #[qinvokable]
        fn prompts_json(self: &File) -> QString;

        /// A note's Markdown as the blocks the notes pane draws: `{t}` its
        /// Markdown, `{t, h}` a heading of level `h`, `{c}` code as HTML.
        #[qinvokable]
        fn note_blocks(self: &File, text: &QString) -> QString;
        /// Give what `target` says as a note, or take it out with an empty
        /// `text`. The problem, or empty.
        #[qinvokable]
        fn set_note(self: Pin<&mut File>, target: &QString, text: &QString) -> QString;
        /// Give a sheet its prompt, as `set_note` does a note.
        #[qinvokable]
        fn set_prompt(self: Pin<&mut File>, target: &QString, text: &QString) -> QString;
        /// The names of the file's plots, as a JSON list of strings.
        #[qinvokable]
        fn plots_json(self: &File) -> QString;
        /// The Markdown of the file's report, empty where it has none.
        #[qinvokable]
        fn report_text(self: &File) -> QString;
        /// The report as JSON: `{"html"}`, a whole page, or `{"error"}`.
        #[qinvokable]
        fn report_html(self: &File) -> QString;
        /// Write the report as a page to a temporary file: its URL, or empty
        /// where it cannot be written.
        #[qinvokable]
        fn report_page(self: &File) -> QString;
        /// Save the report to `url` as its suffix says: `.md` with the
        /// values filled in, `.html` or `.pdf`. The problem, or empty.
        #[qinvokable]
        fn save_report(self: &File, url: &QUrl) -> QString;

        /// The plot as an SVG file of its own, drawn at this size: its ink
        /// `currentColor`, not the theme's. Why, where it cannot be drawn.
        #[qinvokable]
        fn plot_source(self: &File, name: &QString, width: i32, height: i32) -> QString;

        /// Write `plot_source` to the file. Why, where it cannot be.
        #[qinvokable]
        fn save_plot(self: &File, url: &QUrl, name: &QString, width: i32, height: i32) -> QString;

        /// `plot_source` in a temporary file, for another app to open.
        #[qinvokable]
        fn plot_page(self: &File, name: &QString, width: i32, height: i32) -> QString;
        /// Replace the Markdown of the report. The problem, or empty.
        #[qinvokable]
        fn set_report(self: Pin<&mut File>, text: &QString) -> QString;
        /// The sheet each of those reads, in the same order, as a JSON list.
        #[qinvokable]
        fn plot_parents_json(self: &File) -> QString;
        /// The cell the mark of plot `name` at pixel (`x`, `y`) stands for, as
        /// JSON `{"sheet", "row", "col"}`, or empty where there is no mark.
        #[qinvokable]
        fn plot_cell_at(
            self: &File,
            name: &QString,
            width: i32,
            height: i32,
            x: f64,
            y: f64,
        ) -> QString;
        /// Zoom contour plot `name` by `factor` about the pixel (`x`, `y`) of
        /// a drawing `width` by `height`, which has a title if `titled`.
        #[qinvokable]
        fn plot_zoom(
            self: Pin<&mut File>,
            name: &QString,
            factor: f64,
            x: f64,
            y: f64,
            width: i32,
            height: i32,
            titled: bool,
        );
        /// Zoom contour plot `name` by `factor` about the middle of its frame.
        #[qinvokable]
        fn plot_zoom_middle(self: Pin<&mut File>, name: &QString, factor: f64);
        /// Move contour plot `name`, as zoomed in, by a drag of (`dx`, `dy`) pixels.
        #[qinvokable]
        fn plot_drag(self: Pin<&mut File>, name: &QString, dx: f64, dy: f64);
        /// Show contour plot `name` whole again.
        #[qinvokable]
        fn plot_reset_view(self: Pin<&mut File>, name: &QString);
        /// How many times it is zoomed in: 1 when whole.
        #[qinvokable]
        fn plot_zoom_of(self: &File, name: &QString) -> f64;
        /// What the pane shows of plot `name`, as JSON: its `controls` as
        /// written, and the `columns` of its data.
        #[qinvokable]
        fn plot_info_json(self: &File, name: &QString) -> QString;
        /// Put a plot of the sheet `data` gives at the end of the file. The
        /// problem, or empty.
        #[qinvokable]
        fn add_plot(
            self: Pin<&mut File>,
            name: &QString,
            kind: &QString,
            data: &QString,
        ) -> QString;
        /// Set control `key` of plot `name`; an empty `value` takes the
        /// control out. The problem, or empty.
        #[qinvokable]
        fn set_plot_control(
            self: Pin<&mut File>,
            name: &QString,
            key: &QString,
            value: &QString,
        ) -> QString;
        /// Give plot `name` the name `renamed`. The problem, or empty.
        #[qinvokable]
        fn rename_plot(self: Pin<&mut File>, name: &QString, renamed: &QString) -> QString;
        /// Take plot `name` out of the file. The problem, or empty.
        #[qinvokable]
        fn delete_plot(self: Pin<&mut File>, name: &QString) -> QString;
        /// The SVG of plot `name` for a pane `width` by `height` pixels, in
        /// the theme's foreground color and the font family `family`; or,
        /// where it cannot be drawn, the reason, which does not start with
        /// `<svg`.
        #[qinvokable]
        fn plot_svg(
            self: &File,
            name: &QString,
            width: i32,
            height: i32,
            family: &QString,
        ) -> QString;
        /// `count` rows of sheet `sheet` from row `from`, as JSON in the
        /// shape of a sheet's `rows`: how the grid reads a paged sheet,
        /// whose rows the snapshot does not hold.
        #[qinvokable]
        fn rows_json(self: &File, sheet: i32, from: i32, count: i32) -> QString;
        /// The file as it is written, for the source view: every sheet's
        /// lines aligned, as editing it there will leave them.
        #[qinvokable]
        fn source_text(self: &File) -> QString;
        /// Take `text` as the file: the source as edited by hand.
        #[qinvokable]
        fn set_source_text(self: Pin<&mut File>, text: &QString);

        #[qinvokable]
        fn new_document(self: Pin<&mut File>);
        /// The path of a file URL, as the file system names it.
        #[qinvokable]
        fn local_path(self: &File, url: &QUrl) -> QString;
        #[qinvokable]
        fn open_path(self: Pin<&mut File>, path: &QString) -> bool;
        #[qinvokable]
        fn open_url(self: Pin<&mut File>, url: &QUrl) -> bool;
        /// Save to the current file. False if there is none yet, or on failure,
        /// or if another program has changed the file since: `outside` says so.
        #[qinvokable]
        fn save(self: Pin<&mut File>) -> bool;
        /// Save to the current file, whatever another program did to it.
        #[qinvokable]
        fn overwrite(self: Pin<&mut File>) -> bool;
        /// Whether the file on disk is now other than what was opened or
        /// saved here, and not already kept over by `keep_current`.
        #[qinvokable]
        fn disk_changed(self: &File) -> bool;
        /// Read the file again from disk, dropping any edits here.
        #[qinvokable]
        fn reload_from_disk(self: Pin<&mut File>) -> bool;
        /// Keep what is here over the disk version, as it is now: not asked
        /// about again until the file on disk changes once more.
        #[qinvokable]
        fn keep_current(self: Pin<&mut File>);
        #[qinvokable]
        fn save_url(self: Pin<&mut File>, url: &QUrl) -> bool;
        /// Write the calculated file as `kind`: a workbook, `xlsx`, or
        /// `json`, or the sheet named as `csv` or `parquet`. A file named
        /// `.xlsx`, `.csv`, `.json` or `.parquet` is written as that. What
        /// could not be written exactly is left in `notes`.
        ///
        /// An export that would write a number as a null because no Parquet
        /// decimal holds it writes nothing: the warning is left in
        /// `export_warning` for the app to put to the user, who answers it
        /// by asking again with `force`.
        #[qinvokable]
        fn export_url(
            self: Pin<&mut File>,
            url: &QUrl,
            kind: &QString,
            sheet: &QString,
            force: bool,
        ) -> bool;
        /// Where an export would go unless told otherwise: beside the file
        /// and under its name, or in `folder` if the file is not saved yet.
        #[qinvokable]
        fn export_suggestion(self: &File, kind: &QString, sheet: &QString, folder: &QUrl) -> QUrl;

        #[qinvokable]
        fn set_cell(self: Pin<&mut File>, sheet: i32, row: i32, col: i32, text: &QString);
        /// The sources of a block of cells as tab-separated text.
        #[qinvokable]
        fn copy_cells(
            self: &File,
            sheet: i32,
            row0: i32,
            col0: i32,
            row1: i32,
            col1: i32,
        ) -> QString;
        /// Copy a block of cells as `copy_cells` does, to be cleared when it
        /// is next pasted. Pasted in the same sheet, the cells are moved:
        /// formulas go on reading what they read.
        #[qinvokable]
        fn cut_cells(
            self: Pin<&mut File>,
            sheet: i32,
            row0: i32,
            col0: i32,
            row1: i32,
            col1: i32,
        ) -> QString;
        /// Leave the cells that were cut where they are: a paste copies them.
        #[qinvokable]
        fn forget_cut(self: Pin<&mut File>);
        /// Copy a block of cells as `copy_cells` does, remembering what was
        /// copied.
        #[qinvokable]
        fn copy_block(
            self: Pin<&mut File>,
            sheet: i32,
            row0: i32,
            col0: i32,
            row1: i32,
            col1: i32,
        ) -> QString;
        /// Copy whole rows, or whole columns, picked one by one: `lines` is
        /// their indexes in order, `3,5,6`, and they are put together as one
        /// block. Rows the filter hides are left out.
        #[qinvokable]
        fn copy_lines(self: Pin<&mut File>, sheet: i32, rows: bool, lines: &QString) -> QString;
        /// Cells as they are written, as they go to the clipboard: what they
        /// showed, for another program to paste.
        #[qinvokable]
        fn clip_out(self: Pin<&mut File>, text: &QString) -> QString;
        /// The clipboard's text as a paste here takes it: the cells last
        /// cut or copied here with their formulas, and other text as it is.
        #[qinvokable]
        fn clip_in(self: Pin<&mut File>, text: &QString) -> QString;
        /// Paste as `paste_cells` does, but what the copied cells showed and
        /// not their formulas.
        #[qinvokable]
        fn paste_values(
            self: Pin<&mut File>,
            sheet: i32,
            row0: i32,
            col0: i32,
            row1: i32,
            col1: i32,
            text: &QString,
        ) -> QString;
        /// Paste a live reference to the cells last copied here, as formulas
        /// (D210). Empty on success, which says what it wrote in the status
        /// bar; otherwise why it could not.
        #[qinvokable]
        fn paste_reference(
            self: Pin<&mut File>,
            sheet: i32,
            row0: i32,
            col0: i32,
            row1: i32,
            col1: i32,
            text: &QString,
            by_row: bool,
            by_col: bool,
        ) -> QString;
        /// Paste as `paste_cells` does, but turned about: each copied row
        /// goes down a column.
        #[qinvokable]
        fn paste_transposed(
            self: Pin<&mut File>,
            sheet: i32,
            row0: i32,
            col0: i32,
            row1: i32,
            col1: i32,
            text: &QString,
        ) -> QString;
        /// Paste tab-separated text at a block; a single value fills the block.
        #[qinvokable]
        fn paste_cells(
            self: Pin<&mut File>,
            sheet: i32,
            row0: i32,
            col0: i32,
            row1: i32,
            col1: i32,
            text: &QString,
        ) -> QString;
        #[qinvokable]
        fn clear_cells(
            self: Pin<&mut File>,
            sheet: i32,
            row0: i32,
            col0: i32,
            row1: i32,
            col1: i32,
        );
        #[qinvokable]
        fn insert_rows(self: Pin<&mut File>, sheet: i32, at: i32, count: i32);
        #[qinvokable]
        fn delete_rows(self: Pin<&mut File>, sheet: i32, first: i32, count: i32);
        // Style a column from its header cell, and rows from their leftmost
        // cells. `bits` is bold, italic and the heading level, as the
        // snapshot gives them; `align` is `l`, `c`, `r` or empty.
        #[qinvokable]
        fn set_column_style(self: Pin<&mut File>, sheet: i32, col: i32, align: &QString, bits: i32);
        #[qinvokable]
        fn set_row_style(self: Pin<&mut File>, sheet: i32, first: i32, count: i32, bits: i32);
        // A column's width in characters, the length of its `---`; 0 for auto.
        #[qinvokable]
        fn set_columns_width(self: Pin<&mut File>, sheet: i32, first: i32, count: i32, width: i32);

        // These return an error message, or an empty string on success.
        #[qinvokable]
        fn add_column(self: Pin<&mut File>, sheet: i32, name: &QString) -> QString;
        #[qinvokable]
        fn add_computed(
            self: Pin<&mut File>,
            sheet: i32,
            name: &QString,
            expr: &QString,
        ) -> QString;
        /// Add an empty column as column `at`.
        #[qinvokable]
        fn insert_column(self: Pin<&mut File>, sheet: i32, at: i32, name: &QString) -> QString;
        /// Make data column `col` a formula column, its cells given up.
        #[qinvokable]
        fn set_column_as_formula(
            self: Pin<&mut File>,
            sheet: i32,
            col: i32,
            name: &QString,
            expr: &QString,
        ) -> QString;
        /// Add a formula column as column `at`.
        #[qinvokable]
        fn insert_computed(
            self: Pin<&mut File>,
            sheet: i32,
            at: i32,
            name: &QString,
            expr: &QString,
        ) -> QString;
        #[qinvokable]
        fn rename_column(self: Pin<&mut File>, sheet: i32, col: i32, name: &QString) -> QString;
        /// Delete `count` columns from `first`.
        #[qinvokable]
        fn delete_columns(self: Pin<&mut File>, sheet: i32, first: i32, count: i32) -> QString;
        /// Declare `count` columns from `first` as the types and units they
        /// have, shown by `general`. Empty, or why not.
        #[qinvokable]
        fn set_columns_general(self: Pin<&mut File>, sheet: i32, first: i32, count: i32)
        -> QString;
        /// Declare the type of `count` columns from `first` as `ty`, or with
        /// no `ty` leave them to take their type from their cells.
        #[qinvokable]
        fn set_column_types(self: Pin<&mut File>, sheet: i32, first: i32, count: i32, ty: &QString);
        /// Show the values of `count` columns from `first` by `format`,
        /// `'.2f` or `%d %b %Y`, or with an empty one as before. Empty, or
        /// why not.
        #[qinvokable]
        fn set_column_format(
            self: Pin<&mut File>,
            sheet: i32,
            first: i32,
            count: i32,
            format: &QString,
        ) -> QString;
        /// Whether every column of a sheet that takes `general` shows by it.
        #[qinvokable]
        fn sheet_general(self: &File, sheet: i32) -> bool;
        /// Show every column of a sheet that takes it by `general`, keeping
        /// its unit, or with `on` false take it off. Empty, or why not.
        #[qinvokable]
        fn set_sheet_general(self: Pin<&mut File>, sheet: i32, on: bool) -> QString;
        /// What to ask of the cells a change of type, unit or format leaves
        /// to be rewritten, or empty.
        #[qinvokable]
        fn unit_question(self: &File) -> QString;
        /// Rewrite them.
        #[qinvokable]
        fn rewrite_units(self: Pin<&mut File>, sheet: i32);
        /// How the constants' values are shown, or empty.
        #[qinvokable]
        fn const_format(self: &File) -> QString;
        /// Show the constants' values by `format`, or as before with an empty
        /// one. Empty, or why not.
        #[qinvokable]
        fn set_const_format(self: Pin<&mut File>, format: &QString) -> QString;
        /// What is wrong with this as the format of the constants, or empty.
        #[qinvokable]
        fn check_const_format(self: &File, format: &QString) -> QString;
        /// Move `count` rows from `first` so the first becomes row `to`.
        #[qinvokable]
        fn move_rows(self: Pin<&mut File>, sheet: i32, first: i32, count: i32, to: i32) -> QString;
        /// Move `count` columns from `first` so the first becomes column `to`.
        /// Filter sheet `sheet`, and say how many rows it shows: -1 where
        /// nothing is filtered and every row shows, and -2 where a filter
        /// fails, which [`filter_problem`](Self::filter_problem) then says,
        /// and the filter before stays in force. `filters` is each filtered
        /// column's name and its expression, separated by U+001F, the
        /// columns by U+001E (filter-by-expression D172). The rows are kept
        /// here, for [`row_at`](Self::row_at) and [`pos_of`](Self::pos_of)
        /// to answer from: a big table's would be millions, too many to
        /// hand to QML.
        #[qinvokable]
        fn filter_rows(self: &File, sheet: i32, filters: &QString) -> i32;
        /// Why the last filter failed, as `Column: why`.
        #[qinvokable]
        fn filter_problem(self: &File) -> QString;

        // Close the blocks of rows headed by the rows in `heads` (numbers
        // with commas between), as `filter_rows` hides rows: the count of
        // the rows left, or -1 while every row shows.
        #[qinvokable]
        fn fold_rows(self: &File, sheet: i32, heads: &QString) -> i32;
        /// Take the rows in `rows` (numbers with commas between) out of
        /// sheet `sheet`'s grid, as the reader hid them; the next
        /// `filter_rows` or `fold_rows` applies it.
        #[qinvokable]
        fn hide_rows(self: &File, sheet: i32, rows: &QString);
        /// What is wrong with `expr` as a filter of column `col` of sheet
        /// `sheet`, or nothing: checked as it is typed, and no row read.
        #[qinvokable]
        fn check_filter(self: &File, sheet: i32, col: i32, expr: &QString) -> QString;
        /// The row shown at place `pos` of the filtered list, or -1 past its
        /// ends; `pos` itself where nothing is filtered.
        #[qinvokable]
        fn row_at(self: &File, pos: i32) -> i32;
        /// The place in the filtered list of row `row`, or -1 where it is
        /// hidden; `row` itself where nothing is filtered.
        #[qinvokable]
        fn pos_of(self: &File, row: i32) -> i32;
        /// Whether any row from `top` to `bottom` is hidden by the filter.
        #[qinvokable]
        fn hides_between(self: &File, top: i32, bottom: i32) -> bool;
        /// The rows of sheet `sheet` rearranged in the order of column
        /// `col`, descending or not.
        #[qinvokable]
        fn sort_rows(self: Pin<&mut File>, sheet: i32, col: i32, descending: bool) -> QString;
        /// A filter worked out on a worker has been: `count` rows shown,
        /// or -2 where it failed (see `filter_problem`).
        #[qsignal]
        fn filtered(self: Pin<&mut File>, count: i32);
        /// The summary asked for as number `asked` by `ask_summary`, worked
        /// out on a worker.
        #[qsignal]
        fn summarized(self: Pin<&mut File>, asked: i32, text: QString);
        /// `selection_summary`, or for a big selection "…" now and the
        /// text by `summarized` once a worker has added it up.
        #[qinvokable]
        fn ask_summary(
            self: Pin<&mut File>,
            asked: i32,
            sheet: i32,
            row0: i32,
            col0: i32,
            row1: i32,
            col1: i32,
        ) -> QString;
        /// A sort done on a worker has been, with what went wrong if
        /// anything.
        #[qsignal]
        fn sorted(self: Pin<&mut File>, col: i32, descending: bool, problem: QString);
        /// Whether this is an Omarchy desktop with a theme in use, whose
        /// colors can be loaded as a sheet and made a new theme.
        #[qinvokable]
        fn omarchy_available(self: &File) -> bool;
        /// Whether a color can be picked from the screen, on Omarchy.
        #[qinvokable]
        fn can_pick_color(self: &File) -> bool;
        /// The colors of the Omarchy theme in use as a new sheet, put in
        /// before sheet `at`: what went wrong, or nothing.
        #[qinvokable]
        fn load_omarchy_theme(self: Pin<&mut File>, at: i32) -> QString;
        /// What to call a theme made from a sheet of the one in use.
        #[qinvokable]
        fn suggested_theme_name(self: &File) -> QString;
        /// Pick a color from the screen, on a worker: `color_picked` says
        /// what it was.
        #[qinvokable]
        fn pick_color(self: Pin<&mut File>);
        /// A color picked, as `#rrggbb`: empty where the pick was given
        /// up, with what went wrong if anything.
        #[qsignal]
        fn color_picked(self: Pin<&mut File>, hex: QString, problem: QString);
        /// Make sheet `sheet`'s colors the new Omarchy theme `name` and put
        /// it in use, on a worker: `theme_applied` says how it went.
        #[qinvokable]
        fn apply_omarchy_theme(self: Pin<&mut File>, sheet: i32, name: &QString);
        /// A theme applied, or what went wrong; `notes` say what was left out.
        #[qsignal]
        fn theme_applied(self: Pin<&mut File>, name: QString, problem: QString, notes: QString);
        #[qinvokable]
        fn move_columns(
            self: Pin<&mut File>,
            sheet: i32,
            first: i32,
            count: i32,
            to: i32,
        ) -> QString;
        #[qinvokable]
        fn add_sheet(self: Pin<&mut File>, name: &QString, formula: &QString) -> QString;
        /// A new sheet before sheet `at`, or last if there is none there.
        #[qinvokable]
        fn insert_sheet(
            self: Pin<&mut File>,
            at: i32,
            name: &QString,
            formula: &QString,
        ) -> QString;
        /// A new view of the Parquet or CSV file `url`, before sheet `at`.
        #[qinvokable]
        fn insert_view(self: Pin<&mut File>, at: i32, name: &QString, url: &QUrl) -> QString;
        /// A copy of sheet `sheet` put in just after it.
        #[qinvokable]
        fn duplicate_sheet(self: Pin<&mut File>, sheet: i32) -> QString;
        #[qinvokable]
        fn rename_sheet(self: Pin<&mut File>, sheet: i32, name: &QString) -> QString;
        #[qinvokable]
        fn delete_sheet(self: Pin<&mut File>, sheet: i32) -> QString;
        /// Replace table `sheet`, which reads a file, by the file's rows
        /// written into the document, to be edited. The problem, or empty.
        #[qinvokable]
        fn copy_into_document(self: Pin<&mut File>, sheet: i32) -> QString;
        /// Sheet `from` moved to be sheet `to`.
        #[qinvokable]
        fn move_sheet(self: Pin<&mut File>, from: i32, to: i32) -> QString;
        /// Sheet `to` made a copy of sheet `from`, under its name copied.
        #[qinvokable]
        fn paste_sheet(self: Pin<&mut File>, from: i32, to: i32) -> QString;
        /// The whole text of a sheet, for the clipboard, to be pasted into
        /// this file or another; empty if there is no such sheet.
        #[qinvokable]
        fn sheet_text(self: &File, sheet: i32) -> QString;
        /// Whether `text` is one sheet, as `sheet_text` gives it.
        #[qinvokable]
        fn is_sheet_text(self: &File, text: &QString) -> bool;
        /// Add the sheet written in `text` after sheet `after`. Empty on
        /// success; `warning:` and what its formulas need that this file lacks,
        /// if it lacks any; or what went wrong.
        #[qinvokable]
        fn paste_sheet_text(self: Pin<&mut File>, text: &QString, after: i32) -> QString;
        #[qinvokable]
        fn add_const(self: Pin<&mut File>, name: &QString, expr: &QString) -> QString;
        #[qinvokable]
        fn set_const(self: Pin<&mut File>, index: i32, expr: &QString);
        #[qinvokable]
        fn delete_const(self: Pin<&mut File>, index: i32) -> QString;
        #[qinvokable]
        fn delete_all_consts(self: Pin<&mut File>);
        /// Put in a function of the file's own: how it is called,
        /// `Margin(revenue, cost)`, and what it stands for.
        #[qinvokable]
        fn add_function(self: Pin<&mut File>, head: &QString, expr: &QString) -> QString;
        /// Take the file's own function `name` out.
        #[qinvokable]
        fn delete_function(self: Pin<&mut File>, name: &QString) -> QString;

        #[qinvokable]
        fn undo(self: Pin<&mut File>);
        /// How many steps there are to undo, and every step since then
        /// made one.
        #[qinvokable]
        fn undo_mark(&self) -> i32;
        /// How many edits have been made, undo and redo not being edits.
        #[qinvokable]
        fn edit_count(&self) -> i32;
        #[qinvokable]
        fn join_since(self: Pin<&mut File>, mark: i32);
        #[qinvokable]
        fn redo(self: Pin<&mut File>);
        /// The filters in force, as written down by `set_filters`; undo and
        /// redo bring them back with the steps.
        #[qinvokable]
        fn filters_state(self: &File) -> QString;
        /// Put the filters in force as these, as a step to undo.
        #[qinvokable]
        fn set_filters(self: Pin<&mut File>, filters: &QString);
        /// Take back the step `set_filters` just made, as its filter failed.
        #[qinvokable]
        fn retract_filters(self: Pin<&mut File>);
        /// Fetch the latest exchange rates on a worker, and calculate the
        /// file again with them when they come. Nothing happens if a fetch
        /// is already under way.
        #[qinvokable]
        fn update_rates(self: Pin<&mut File>);
        #[qinvokable]
        fn reload_theme(self: Pin<&mut File>);
        /// Take the theme from now on: Omarchy's as it changes, and without
        /// one the colors for a dark or a light system.
        #[qinvokable]
        fn follow_theme(self: Pin<&mut File>, system_dark: bool);

        /// The locale and how it writes a date and a time.
        #[qinvokable]
        fn locale_hint(self: &File) -> QString;
        /// The keyboard help, from `help.txt`, with the locale and the
        /// version filled in.
        #[qinvokable]
        fn help_text(self: &File) -> QString;
        /// The function directory as JSON.
        #[qinvokable]
        fn functions_json(self: &File) -> QString;
        /// Whether the file defines functions of its own.
        #[qinvokable]
        fn has_custom_functions(self: &File) -> bool;
        /// What the function directory says first.
        #[qinvokable]
        fn functions_intro(self: &File) -> QString;
        /// What can be typed into a column of the named type.
        #[qinvokable]
        fn entry_hint(self: &File, ty: &QString) -> QString;
        /// The formats to offer a column of this type and unit, a line each:
        /// the format, a tab, what it shows.
        #[qinvokable]
        fn format_choices(self: &File, ty: &QString, unit: &QString) -> QString;
        /// The format with each unit named in words, `week`, as its symbol,
        /// `wk`.
        #[qinvokable]
        fn unit_words(self: &File, ty: &QString, format: &QString) -> QString;
        /// What is wrong with this as the format of these columns, or empty if
        /// it reads (or is empty, for none); nothing is changed.
        #[qinvokable]
        fn check_column_format(
            self: &File,
            sheet: i32,
            first: i32,
            count: i32,
            format: &QString,
        ) -> QString;
        /// The names of the kinds of quantity a column may be declared as,
        /// `Quantity` first, one to a line.
        #[qinvokable]
        fn quantity_types(self: &File) -> QString;
        /// The kinds of quantity for a menu, one to a line: the group they
        /// are filed in, a tab, the name, a tab and the unit they hold.
        #[qinvokable]
        fn quantity_kinds(self: &File) -> QString;
        /// The units for a menu, one to a line: group, tab, unit, tab, a name.
        #[qinvokable]
        fn unit_choices(self: &File) -> QString;
        /// The prefixes for a help box, one to a line: symbol, name, base and
        /// exponent, tab-separated, the SI ones from large to small and then
        /// the binary ones.
        #[qinvokable]
        fn prefix_table(self: &File) -> QString;
        /// The scale words for a help box, one to a line: word, name and
        /// the exponent of ten, tab-separated, in the order of the file.
        #[qinvokable]
        fn scale_table(self: &File) -> QString;
        /// The legend of the Formats panel for a column type: `#`, a tab and a
        /// title for each section, and under it `symbol`, `meaning`, `example`
        /// tab-separated, one to a line.
        #[qinvokable]
        fn format_help(self: &File, ty: &QString) -> QString;
        /// The group of formats a column type is shown, the name in the
        /// Formats panel's title: `Real`, `Quantity`, `Currency`, ...
        #[qinvokable]
        fn format_group(self: &File, ty: &QString) -> QString;
        /// The legend of the Operators panel of the filter box for a column
        /// type, in the same form as `format_help`.
        #[qinvokable]
        fn filter_help(self: &File, ty: &QString) -> QString;
        /// A unit of one term taken apart: the prefix symbol and name, a tab,
        /// the unit symbol and name, `GiB` as `Gi gibi B byte`. The prefix is
        /// empty for `B`; the whole is empty for a compound unit (`m.s^-1`).
        #[qinvokable]
        fn unit_parts(self: &File, unit: &QString) -> QString;
        /// The column type for quantities in this unit, `Mass[g]`, or empty
        /// where it is not a unit; see `unit_problem`.
        #[qinvokable]
        fn unit_spec(self: &File, unit: &QString) -> QString;
        /// What is wrong with this text as a unit, or empty.
        #[qinvokable]
        fn unit_problem(self: &File, unit: &QString) -> QString;
        /// The text size the desktop is set to, in pixels; 0 where the
        /// desktop does not say.
        #[qinvokable]
        fn desktop_font_size(self: &File) -> i32;
        /// The text size the user last zoomed to, in pixels; 0 if none.
        #[qinvokable]
        fn saved_font_size(self: &File) -> i32;
        /// Keep a zoomed text size for the next launch; 0 forgets it.
        #[qinvokable]
        fn save_font_size(self: &File, size: i32);
        /// Whether the plot settings pane is shown: unless it was put away.
        #[qinvokable]
        fn saved_plot_settings(self: &File) -> bool;
        /// Keep whether the plot settings pane is shown.
        #[qinvokable]
        fn save_plot_settings(self: &File, shown: bool);
        /// Whether the plot settings stand under the plot, not beside it.
        #[qinvokable]
        fn saved_plot_settings_below(self: &File) -> bool;
        /// Keep where the plot settings stand.
        #[qinvokable]
        fn save_plot_settings_below(self: &File, below: bool);
        /// Where the notes stand: `left`, `top` or `bottom`.
        #[qinvokable]
        fn saved_notes_place(self: &File) -> QString;
        /// Keep where the notes stand.
        #[qinvokable]
        fn save_notes_place(self: &File, place: &QString);
        /// The file last opened or saved, if it is still there; empty if not.
        #[qinvokable]
        fn last_file(self: &File) -> QString;
        /// Keep the file last opened or saved, for the next launch's Open.
        #[qinvokable]
        fn keep_last_file(self: &File, path: &QString);
        /// The windows open last time, as `width,height` pairs joined by
        /// `;`; empty if none were kept.
        #[qinvokable]
        fn saved_windows(self: &File) -> QString;
        /// Keep the windows that are open, in the form `saved_windows`
        /// gives; empty forgets them.
        #[qinvokable]
        fn save_windows(self: &File, windows: &QString);
        /// The count, sum and average of a block of cells, for the footer.
        #[qinvokable]
        fn selection_summary(
            self: &File,
            sheet: i32,
            row0: i32,
            col0: i32,
            row1: i32,
            col1: i32,
        ) -> QString;
    }

    // The theme is watched from a thread of its own.
    impl cxx_qt::Threading for File {}
}

/// The rows a filter shows, by number, and the place each row has among
/// them, -1 for one it hides.
struct Shown {
    rows: Vec<usize>,
    pos: Vec<i32>,
}

pub struct FileRust {
    file_name: QString,
    file_path: QString,
    modified: bool,
    revision: i32,
    status: QString,
    /// What the last import or export changed or left behind, a line each.
    notes: QString,
    rates_note: QString,
    /// Is a fetch of the rates under way, and did the last one fail?
    rates_updating: std::cell::Cell<bool>,
    rates_failed: bool,
    can_undo: bool,
    can_redo: bool,
    dark_mode: bool,
    theme_background: QString,
    theme_foreground: QString,
    theme_accent: QString,
    theme_selection: QString,
    theme_muted: QString,
    theme_error: QString,
    theme_warning: QString,
    /// Whether the system's color scheme is dark, for where Omarchy has no say.
    system_dark: bool,
    /// Whether the Omarchy theme is being watched.
    watching: bool,
    /// What an export would lose, asked before it is written.
    export_warning: QString,
    /// What another program did to the open file, found by a save.
    outside: QString,
    /// Development aid: where to save a picture of the window, then quit.
    snapshot_path: QString,
    working: bool,

    doc: Document,
    path: Option<PathBuf>,
    /// The workbook or CSV file the file was imported from, until it is saved.
    origin: Option<PathBuf>,
    /// The text as last opened or saved, to tell whether there are changes.
    saved: String,
    /// How far each contour plot is zoomed in and panned; not saved.
    plot_views: std::collections::HashMap<String, omasheet_plot::View>,
    /// The text on disk when its change was last kept over, so the same
    /// change is asked about once.
    seen: String,
    /// What was last cut or copied here.
    clip: Clip,
    /// Why the last filter failed. See [`qobject::File::filter_problem`].
    filter_problem: RefCell<String>,
    /// The rows the filter in force shows, and each row's place among them;
    /// `None` while every row shows. See [`qobject::File::filter_rows`].
    shown: RefCell<Option<Shown>>,
    /// The rows the reader hid, by sheet: out of the grid like a filtered
    /// row, and still in the file.
    reader_hidden: RefCell<HashMap<i32, Vec<usize>>>,
    /// The tables' files being read whole on a worker (D157).
    reading: HashSet<PathBuf>,
    /// The CSV files being copied to Parquet on a worker (open-a-big-csv
    /// D153), shown from their samples meanwhile.
    converting: HashSet<PathBuf>,
    /// The number of the last filter asked for: one worked out on a worker
    /// and overtaken by another is dropped.
    filter_asked: std::cell::Cell<u64>,
    /// Whether a filter or a sort is being worked out on a worker.
    busy_jobs: std::cell::Cell<usize>,
    /// The files already said to be too big to hold, so that it is said
    /// once rather than with every edit.
    told: HashSet<PathBuf>,
}

impl FileRust {
    /// `text` is now what the file holds, as opened or saved. A version kept
    /// over before this is forgotten: found on disk again, it is asked about.
    fn set_saved(&mut self, text: String) {
        self.saved = text;
        self.seen.clear();
    }
}

impl Default for FileRust {
    fn default() -> Self {
        let theme = theme::load(true);
        FileRust {
            file_name: QString::from("Untitled"),
            file_path: QString::default(),
            modified: false,
            revision: 0,
            status: QString::default(),
            notes: QString::default(),
            rates_note: QString::default(),
            rates_updating: std::cell::Cell::new(false),
            rates_failed: false,
            export_warning: QString::default(),
            outside: QString::default(),
            can_undo: false,
            can_redo: false,
            dark_mode: theme.dark,
            theme_background: QString::from(&theme.background),
            theme_foreground: QString::from(&theme.foreground),
            theme_accent: QString::from(&theme.accent),
            theme_selection: QString::from(&theme.selection),
            theme_muted: QString::from(&theme.muted),
            theme_error: QString::from(&theme.error),
            theme_warning: QString::from(&theme.warning),
            system_dark: true,
            watching: false,
            snapshot_path: QString::from(std::env::var("OMASHEET_UI_SNAPSHOT").unwrap_or_default()),
            working: false,
            doc: document(BLANK),
            path: None,
            origin: None,
            saved: BLANK.to_string(),
            seen: String::new(),
            plot_views: std::collections::HashMap::new(),
            clip: Clip::default(),
            filter_problem: RefCell::new(String::new()),
            shown: RefCell::new(None),
            reader_hidden: RefCell::new(HashMap::new()),
            reading: HashSet::new(),
            converting: HashSet::new(),
            filter_asked: std::cell::Cell::new(0),
            busy_jobs: std::cell::Cell::new(0),
            told: HashSet::new(),
        }
    }
}

/// How the user's locale writes dates, times and numbers, with numbers
/// grouped in threes, `12,345.5`.
fn style() -> Style {
    static STYLE: OnceLock<Style> = OnceLock::new();
    *STYLE.get_or_init(|| {
        let (point, sep) = locale::os_numbers();
        locale::os_style().numbers(point, sep)
    })
}

/// What the status bar says of a selection.
fn summary_text(summary: Option<omasheet_engine::doc::Summary>) -> String {
    let Some(summary) = summary else {
        return String::new();
    };
    let mut text = format!("Count {}", summary.count);
    if let Some((sum, mean)) = summary.numbers {
        text.push_str(&format!("   Sum {sum}   Mean {mean}"));
    }
    text
}

/// The rows above which a filter or a sort is worked out on a worker, so
/// that the window goes on answering the desktop, which takes a window
/// that stops answering for a few seconds to be hung.
const WORKER_ROWS: usize = 200_000;

fn document(text: &str) -> Document {
    static NAMES: OnceLock<Names> = OnceLock::new();
    let names = NAMES.get_or_init(locale::os_names);
    Document::on_screen(text, style(), names.clone())
}

/// Bold, italic and a heading level from the number the snapshot gives.
fn style_of(bits: i32) -> CellStyle {
    CellStyle {
        bold: bits & 1 != 0,
        italic: bits & 2 != 0,
        level: ((bits >> 2) & 7).min(6) as u8,
        summary: bits & 32 != 0,
        ..CellStyle::default()
    }
}

fn index(n: i32) -> usize {
    n.max(0) as usize
}

/// What the app asks before an export writes a null in place of a number
/// held at a scale no Parquet decimal names.
const WIDE_WARNING: &str = "values too large/small for Polars Decimal128, click to export anyway";

/// Notes or prompts as JSON, `[{"target", "text"}]`.
fn targeted(list: &[(String, String)]) -> QString {
    let mut out = String::from("[");
    for (i, (target, text)) in list.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        out.push_str("{\"target\":");
        json::string(&mut out, target);
        out.push_str(",\"text\":");
        json::string(&mut out, text);
        out.push('}');
    }
    out.push(']');
    QString::from(&out)
}

impl qobject::File {
    /// Publish the document's state after it changed.
    fn refresh(mut self: Pin<&mut Self>, status: &str) {
        let (modified, can_undo, can_redo) = {
            let rust = self.rust();
            (
                rust.doc.text() != rust.saved,
                rust.doc.can_undo(),
                rust.doc.can_redo(),
            )
        };
        self.as_mut().set_modified(modified);
        self.as_mut().set_can_undo(can_undo);
        self.as_mut().set_can_redo(can_redo);
        let copying = self.as_mut().convert_tables();
        let note = self.as_mut().hold_tables();
        let note = if note.is_empty() { copying } else { note };
        let status = if status.is_empty() {
            note.as_str()
        } else {
            status
        };
        self.as_mut().set_status(QString::from(status));
        self.as_mut().show_rates();
        let next = self.rust().revision.wrapping_add(1);
        self.as_mut().set_revision(next);
    }

    fn set_path(mut self: Pin<&mut Self>, path: Option<PathBuf>) {
        let name = path
            .as_ref()
            .and_then(|p| p.file_name())
            .map_or("Untitled".to_string(), |n| n.to_string_lossy().into_owned());
        let full = path
            .as_ref()
            .map_or(String::new(), |p| p.to_string_lossy().into_owned());
        self.as_mut().set_file_name(QString::from(&name));
        self.as_mut().set_file_path(QString::from(&full));
        self.as_mut().rust_mut().path = path;
        self.as_mut().rust_mut().origin = None;
        // A `table` names its Parquet beside the file, so where the rows
        // are read from changes with the file's own place.
        let dir = match self.rust().path.as_ref().and_then(|p| p.parent()) {
            Some(dir) => dir.to_path_buf(),
            None => PathBuf::new(),
        };
        self.as_mut().rust_mut().doc.set_base(dir);
    }

    fn notes_json(&self) -> QString {
        targeted(&self.rust().doc.notes())
    }

    fn prompts_json(&self) -> QString {
        targeted(&self.rust().doc.prompts())
    }

    fn note_blocks(&self, text: &QString) -> QString {
        use omasheet_md::note::Block;
        let mut out = String::from("[");
        for (i, block) in omasheet_md::note::blocks(&text.to_string())
            .iter()
            .enumerate()
        {
            if i > 0 {
                out.push(',');
            }
            match block {
                Block::Text(t) => {
                    out.push_str("{\"t\":");
                    json::string(&mut out, t);
                }
                Block::Heading(level, t) => {
                    out.push_str(&format!("{{\"h\":{level},\"t\":"));
                    json::string(&mut out, t);
                }
                Block::Code(html) => {
                    out.push_str("{\"c\":");
                    json::string(&mut out, html);
                }
            }
            out.push('}');
        }
        out.push(']');
        QString::from(&out)
    }

    fn set_note(self: Pin<&mut Self>, target: &QString, text: &QString) -> QString {
        let (target, text) = (target.to_string(), text.to_string());
        self.try_edit(|doc| doc.set_note(&target, &text))
    }

    fn set_prompt(self: Pin<&mut Self>, target: &QString, text: &QString) -> QString {
        let (target, text) = (target.to_string(), text.to_string());
        self.try_edit(|doc| doc.set_prompt(&target, &text))
    }

    fn plots_json(&self) -> QString {
        QString::from(&json::strings(&self.rust().doc.plots()))
    }

    fn view_of(&self, name: &str) -> omasheet_plot::View {
        self.rust()
            .plot_views
            .get(name)
            .copied()
            .unwrap_or_default()
    }

    fn plot_zoom(
        mut self: Pin<&mut Self>,
        name: &QString,
        factor: f64,
        x: f64,
        y: f64,
        width: i32,
        height: i32,
        titled: bool,
    ) {
        let name = name.to_string();
        let (mx, my) = omasheet_plot::contour_middle(f64::from(width), f64::from(height), titled);
        let view = self.view_of(&name).zoomed(factor, (x - mx, y - my));
        self.as_mut().rust_mut().plot_views.insert(name, view);
    }

    fn plot_zoom_middle(mut self: Pin<&mut Self>, name: &QString, factor: f64) {
        let name = name.to_string();
        let view = self.view_of(&name).zoomed(factor, (0.0, 0.0));
        self.as_mut().rust_mut().plot_views.insert(name, view);
    }

    fn plot_drag(mut self: Pin<&mut Self>, name: &QString, dx: f64, dy: f64) {
        let name = name.to_string();
        let view = self.view_of(&name).dragged((dx, dy));
        self.as_mut().rust_mut().plot_views.insert(name, view);
    }

    fn plot_reset_view(mut self: Pin<&mut Self>, name: &QString) {
        self.as_mut()
            .rust_mut()
            .plot_views
            .remove(&name.to_string());
    }

    fn plot_zoom_of(&self, name: &QString) -> f64 {
        self.view_of(&name.to_string()).zoom
    }

    fn plot_cell_at(&self, name: &QString, width: i32, height: i32, x: f64, y: f64) -> QString {
        let size = (
            width.clamp(100, 4000) as u32,
            height.clamp(100, 4000) as u32,
        );
        let view = self.view_of(&name.to_string());
        match self
            .rust()
            .doc
            .plot_cell_at_view(&name.to_string(), size, view, x, y)
        {
            Some((sheet, row, col)) => {
                let mut out = String::from("{\"sheet\":");
                json::string(&mut out, &sheet);
                out.push_str(&format!(",\"row\":{row},\"col\":{col}}}"));
                QString::from(&out)
            }
            None => QString::default(),
        }
    }

    fn plot_parents_json(&self) -> QString {
        QString::from(&json::strings(&self.rust().doc.plot_parents()))
    }

    fn plot_info_json(&self, name: &QString) -> QString {
        let name = name.to_string();
        let doc = &self.rust().doc;
        let controls = doc.plot_controls(&name).unwrap_or_default();
        QString::from(&json::plot_info(
            &controls,
            &doc.plot_columns(&name),
            &doc.plot_drawn_columns(&name),
            &doc.plot_numeric_columns(&name),
            &doc.plot_unit_columns(&name),
            &doc.plot_color_columns(&name),
            &doc.plot_point_columns(&name),
            &doc.plot_altitude_column(&name),
            &doc.plot_fit(&name),
            doc.plot_origin_in(&name),
        ))
    }

    fn report_text(&self) -> QString {
        QString::from(&self.rust().doc.report())
    }

    fn report_html(&self) -> QString {
        let (key, value) = match self.rendered(omasheet_md::Format::Html) {
            Ok(html) => ("html", html),
            Err(why) => ("error", why),
        };
        let mut out = format!("{{\"{key}\":");
        json::string(&mut out, &value);
        out.push('}');
        QString::from(&out)
    }

    fn report_page(&self) -> QString {
        let Ok(page) = self.rendered(omasheet_md::Format::Html) else {
            return QString::default();
        };
        self.temporary("report.html", &page)
    }

    fn plot_source(&self, name: &QString, width: i32, height: i32) -> QString {
        let svg = self.drawn(&name.to_string(), width, height);
        QString::from(&svg.unwrap_or_else(|why| why))
    }

    fn save_plot(&self, url: &QUrl, name: &QString, width: i32, height: i32) -> QString {
        let path = url.to_local_file_or_default().to_string();
        let written = self
            .drawn(&name.to_string(), width, height)
            .and_then(|svg| {
                std::fs::write(&path, svg).map_err(|why| format!("cannot write {path}: {why}"))
            });
        written
            .err()
            .map_or_else(QString::default, |why| QString::from(&why))
    }

    fn plot_page(&self, name: &QString, width: i32, height: i32) -> QString {
        let name = name.to_string();
        let Ok(svg) = self.drawn(&name, width, height) else {
            return QString::default();
        };
        // A plot's name is not held to what a file's may be.
        let safe = name.replace(['/', '\\', ':', '*', '?', '"', '<', '>', '|'], "-");
        self.temporary(&format!("{safe}.svg"), &svg)
    }

    fn save_report(&self, url: &QUrl) -> QString {
        let path = url.to_local_file_or_default().to_string();
        let suffix = std::path::Path::new(&path)
            .extension()
            .map(|e| e.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();
        let format = match suffix.as_str() {
            "md" => omasheet_md::Format::Markdown,
            "html" | "pdf" => omasheet_md::Format::Html,
            _ => return QString::from("save a report as .pdf, .html or .md"),
        };
        let written = self.rendered(format).and_then(|out| {
            let done = if suffix == "pdf" {
                crate::pdf::write(&out, &path)
            } else {
                std::fs::write(&path, out).is_ok()
            };
            done.then_some(())
                .ok_or_else(|| format!("cannot write {path}"))
        });
        written
            .err()
            .map_or_else(QString::default, |why| QString::from(&why))
    }

    /// The plot as `plot_source` gives it.
    fn drawn(&self, name: &str, width: i32, height: i32) -> Result<String, String> {
        let size = (
            width.clamp(100, 4000) as u32,
            height.clamp(100, 4000) as u32,
        );
        let view = self.view_of(name);
        self.rust().doc.plot_svg_view(name, size, view)
    }

    /// Write what is to be opened elsewhere beside the file, as
    /// `~budget.report.html`, the `~` saying it is only for now, as a lock
    /// file's does; in the temporary folder for a file never saved, or in a
    /// folder that cannot be written. Its URL, empty where neither takes it.
    fn temporary(&self, ending: &str, content: &str) -> QString {
        let beside = self.rust().path.as_ref().and_then(|p| {
            let stem = p.file_stem()?.to_string_lossy();
            Some(p.with_file_name(format!("~{stem}.{ending}")))
        });
        let spare = std::env::temp_dir().join(format!("~omasheet-{}.{ending}", std::process::id()));
        let Some(path) = beside
            .into_iter()
            .chain([spare])
            .find(|path| std::fs::write(path, content).is_ok())
        else {
            return QString::default();
        };
        if let Ok(mut pages) = PAGES.lock() {
            pages.push(path.clone());
        }
        let url = QUrl::from_local_file(&QString::from(&*path.to_string_lossy()));
        url.to_qstring()
    }

    /// The report rendered, or what is wrong with it.
    fn rendered(&self, format: omasheet_md::Format) -> Result<String, String> {
        let doc = &self.rust().doc;
        let file = self.rust().path.as_ref().and_then(|p| p.file_name());
        let file = file.map_or_else(|| "file.omx".into(), |f| f.to_string_lossy().into_owned());
        let outcome = omasheet_md::render_report(&file, doc.text(), format, doc.options());
        if outcome.ok() {
            Ok(outcome.output)
        } else {
            Err(outcome.errors.join("\n"))
        }
    }

    fn set_report(self: Pin<&mut Self>, text: &QString) -> QString {
        let text = text.to_string();
        self.try_edit(|doc| doc.set_report(&text))
    }

    fn add_plot(self: Pin<&mut Self>, name: &QString, kind: &QString, data: &QString) -> QString {
        let (name, kind, data) = (name.to_string(), kind.to_string(), data.to_string());
        self.try_edit(|doc| doc.add_plot(&name, &kind, &data))
    }

    fn set_plot_control(
        self: Pin<&mut Self>,
        name: &QString,
        key: &QString,
        value: &QString,
    ) -> QString {
        let (name, key, value) = (name.to_string(), key.to_string(), value.to_string());
        self.try_edit(|doc| doc.set_plot_control(&name, &key, Some(&value)))
    }

    fn rename_plot(self: Pin<&mut Self>, name: &QString, renamed: &QString) -> QString {
        let (name, renamed) = (name.to_string(), renamed.to_string());
        self.try_edit(|doc| doc.rename_plot(&name, &renamed))
    }

    fn delete_plot(self: Pin<&mut Self>, name: &QString) -> QString {
        let name = name.to_string();
        self.try_edit(|doc| doc.delete_plot(&name))
    }

    fn plot_svg(&self, name: &QString, width: i32, height: i32, family: &QString) -> QString {
        let size = (
            width.clamp(100, 4000) as u32,
            height.clamp(100, 4000) as u32,
        );
        let view = self.view_of(&name.to_string());
        let shown = match self.rust().doc.plot_svg_view(&name.to_string(), size, view) {
            // The ink follows the theme: Qt's `Image` does not resolve
            // `currentColor`.
            // And the app's own font: the SVG's `sans-serif` is looked up by
            // Qt as a family of that name, which is not there, and finding
            // that out costs the window a moment.
            Ok(svg) => {
                let family: String = family
                    .to_string()
                    .chars()
                    .filter(|c| !matches!(c, '\'' | '"' | '<' | '>' | '&'))
                    .collect();
                // The note under the title is said in the bar, as the `desc` of the drawing.
                let svg = match svg.find("<text class=\"note\"").and_then(|at| {
                    svg[at..]
                        .find("</text>")
                        .map(|end| (at, at + end + "</text>".len()))
                }) {
                    Some((at, end)) => format!("{}{}", &svg[..at], &svg[end..]),
                    None => svg,
                };
                svg.replace("currentColor", &self.theme_foreground().to_string())
                    .replace(
                        "font-family=\"sans-serif\"",
                        &format!("font-family=\"{family}\""),
                    )
            }
            Err(why) => why,
        };
        QString::from(&shown)
    }

    fn snapshot_json(&self) -> QString {
        QString::from(&json::snapshot(self.rust().doc.snapshot()))
    }

    fn rows_json(&self, sheet: i32, from: i32, count: i32) -> QString {
        let rows = self
            .rust()
            .doc
            .rows(index(sheet), index(from), index(count));
        QString::from(&json::rows(&rows))
    }

    fn source_text(&self) -> QString {
        QString::from(&self.rust().doc.aligned_text())
    }

    fn set_source_text(self: Pin<&mut Self>, text: &QString) {
        let text = text.to_string();
        self.edit(|doc| doc.set_text(&text));
    }

    fn local_path(&self, url: &QUrl) -> QString {
        url.to_local_file_or_default()
    }

    fn new_document(mut self: Pin<&mut Self>) {
        {
            let mut rust = self.as_mut().rust_mut();
            rust.doc = document(BLANK);
            rust.set_saved(BLANK.to_string());
        }
        self.as_mut().set_notes(QString::default());
        self.as_mut().set_path(None);
        self.refresh("");
    }

    /// Open a big Parquet file as a new file, not yet saved, of one `table`
    /// that reads it where it is: copied into the text, as an import does,
    /// a file of millions of rows would never be shown. `false` for a file
    /// of no more rows than a sheet is formatted whole at, which is
    /// imported to be edited, and for one that cannot be read, which the
    /// import then says why of.
    ///
    /// The file is named by its whole path, so that the `.omx` saved from
    /// this reads it wherever it is saved.
    fn open_table(mut self: Pin<&mut Self>, path: &std::path::Path) -> bool {
        // The `view` lines that read the file where it is: one, or for a JSON
        // object of lists one for each sheet.
        let Ok(text) = omasheet_interop::table_source(path) else {
            return false;
        };
        let mut doc = document(&text);
        // So that formulas can name the file's columns.
        doc.declare_view_columns();
        // A CSV or JSON file is read through a copy, which `convert_tables`
        // writes.
        let csv = omasheet_engine::table::is_converted(path);
        let rows = doc.row_count(0);
        if !csv && (rows <= PAGED_ROWS || !doc.snapshot().sheets[0].paged) {
            return false;
        }
        // A CSV that cannot be read as one is imported, which says why.
        if csv && !doc.snapshot().problems.is_empty() {
            return false;
        }
        {
            let mut rust = self.as_mut().rust_mut();
            rust.doc = doc;
            rust.set_saved(String::new());
        }
        let file = path.file_name().unwrap_or_default().to_string_lossy();
        // No notes, and so no dialog: the table is there to be seen. The
        // status bar says what it is; for a CSV, that its first rows are
        // shown while the rest is read, which `convert_tables` says.
        self.as_mut().set_notes(QString::default());
        self.as_mut().set_path(None);
        self.as_mut().rust_mut().origin = Some(path.to_path_buf());
        let status = if csv {
            String::new()
        } else {
            format!("Opened {file} as a read-only view ({rows} rows)")
        };
        self.refresh(&status);
        true
    }

    /// Open a workbook, a CSV file or JSON as a new file, not yet saved.
    fn import_file(mut self: Pin<&mut Self>, path: PathBuf, kind: &str) -> bool {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let imported = std::fs::read(&path)
            .map_err(|e| e.to_string())
            .and_then(|bytes| {
                let stem = path.file_stem().unwrap_or_default().to_string_lossy();
                match kind {
                    // The app overrides neither the clock nor the zone, so the
                    // machine's own are what a formula is checked under, as
                    // they are for its exports.
                    "xlsx" => omasheet_interop::xlsx::import(&bytes, Options::default()),
                    "json" => omasheet_interop::json::import(&stem, &bytes),
                    "parquet" => omasheet_interop::parquet::import(&stem, &bytes),
                    _ => omasheet_interop::csv::import(&stem, &bytes),
                }
            });
        match imported {
            Ok(Imported { source, notices }) => {
                {
                    let mut rust = self.as_mut().rust_mut();
                    rust.doc = document(&source);
                    // Nothing of it is saved yet.
                    rust.set_saved(String::new());
                }
                self.as_mut().set_notes(QString::from(&notices.join("\n")));
                self.as_mut().set_path(None);
                self.as_mut().rust_mut().origin = Some(path.clone());
                self.refresh(&format!("Imported {name}"));
                true
            }
            Err(why) => {
                let message = format!("Could not import {name}: {why}");
                self.as_mut().set_status(QString::from(&message));
                false
            }
        }
    }

    fn open_file(mut self: Pin<&mut Self>, path: PathBuf) -> bool {
        let kind = path.extension().unwrap_or_default().to_string_lossy();
        let kind = kind.to_ascii_lowercase();
        if kind == "parquet" && self.as_mut().open_table(&path) {
            return true;
        }
        // A CSV, JSON or XLSX file too big to import as text (open-a-big-csv
        // D146). A workbook with a formula in it is not opened so, since a
        // table has values and no formulas, and is imported below.
        if matches!(kind.as_str(), "csv" | "json" | "xlsx")
            && std::fs::metadata(&path).is_ok_and(|m| m.len() > omasheet_engine::table::BIG_FILE)
            && self.as_mut().open_table(&path)
        {
            return true;
        }
        if matches!(kind.as_str(), "xlsx" | "csv" | "json" | "parquet") {
            return self.import_file(path, &kind);
        }
        match std::fs::read_to_string(&path) {
            Ok(text) => {
                {
                    let mut rust = self.as_mut().rust_mut();
                    rust.doc = document(&text);
                    rust.set_saved(text);
                }
                self.as_mut().set_notes(QString::default());
                self.as_mut().set_path(Some(path));
                self.refresh("");
                true
            }
            Err(e) => {
                let message = format!("Could not open {}: {e}", path.display());
                self.as_mut().set_status(QString::from(&message));
                false
            }
        }
    }

    fn open_path(self: Pin<&mut Self>, path: &QString) -> bool {
        self.open_file(PathBuf::from(path.to_string()))
    }

    fn open_url(self: Pin<&mut Self>, url: &QUrl) -> bool {
        self.open_file(PathBuf::from(url.to_local_file_or_default().to_string()))
    }

    fn save_file(self: Pin<&mut Self>, path: PathBuf) -> bool {
        let text = self.rust().doc.text().to_string();
        let wrote = std::fs::write(&path, &text);
        self.wrote(path, text, wrote)
    }

    /// Take `text` as saved at `path`, or say why it is not.
    fn wrote(
        mut self: Pin<&mut Self>,
        path: PathBuf,
        text: String,
        wrote: std::io::Result<()>,
    ) -> bool {
        match wrote {
            Ok(()) => {
                self.as_mut().rust_mut().set_saved(text);
                let message = format!("Saved {}", path.display());
                self.as_mut().set_path(Some(path));
                self.refresh(&message);
                true
            }
            Err(e) => {
                let message = format!("Could not save {}: {e}", path.display());
                self.as_mut().set_status(QString::from(&message));
                false
            }
        }
    }

    fn save(mut self: Pin<&mut Self>) -> bool {
        self.as_mut().set_outside(QString::default());
        let Some(path) = self.rust().path.clone() else {
            return false;
        };
        let text = self.rust().doc.text().to_string();
        let known = [self.rust().saved.as_str(), self.rust().seen.as_str()];
        match save_over(&path, known, &text) {
            Ok(wrote) => self.wrote(path, text, wrote),
            Err(outside) => {
                let status = format!("Not saved: {} {}", file_name(&path), outside.note());
                self.as_mut().set_status(QString::from(&status));
                self.set_outside(QString::from(outside.kind()));
                false
            }
        }
    }

    fn overwrite(self: Pin<&mut Self>) -> bool {
        match self.rust().path.clone() {
            Some(path) => self.save_file(path),
            None => false,
        }
    }

    fn disk_changed(&self) -> bool {
        let rust = self.rust();
        let Some(path) = rust.path.as_ref() else {
            return false;
        };
        std::fs::read_to_string(path).is_ok_and(|text| text != rust.saved && text != rust.seen)
    }

    fn reload_from_disk(self: Pin<&mut Self>) -> bool {
        let path = self.rust().path.clone();
        match path {
            Some(path) => self.open_file(path),
            None => false,
        }
    }

    fn keep_current(mut self: Pin<&mut Self>) {
        let text = self
            .rust()
            .path
            .as_ref()
            .and_then(|path| std::fs::read_to_string(path).ok())
            .unwrap_or_default();
        self.as_mut().rust_mut().seen = text;
    }

    fn save_url(self: Pin<&mut Self>, url: &QUrl) -> bool {
        let mut path = PathBuf::from(url.to_local_file_or_default().to_string());
        if path.as_os_str().is_empty() {
            return false;
        }
        if path.extension().is_none() {
            path.set_extension("omx");
        }
        self.save_file(path)
    }

    fn export_url(
        mut self: Pin<&mut Self>,
        url: &QUrl,
        kind: &QString,
        sheet: &QString,
        force: bool,
    ) -> bool {
        self.as_mut().set_export_warning(QString::default());
        let mut path = PathBuf::from(url.to_local_file_or_default().to_string());
        if path.as_os_str().is_empty() {
            return false;
        }
        let named = path
            .extension()
            .map(|e| e.to_string_lossy().to_ascii_lowercase());
        let kind = match named {
            Some(named) if matches!(named.as_str(), "xlsx" | "csv" | "json" | "parquet") => named,
            _ => {
                let kind = kind.to_string();
                path.as_mut_os_string().push(format!(".{kind}"));
                kind
            }
        };
        let sheet = sheet.to_string();
        if matches!(kind.as_str(), "csv" | "parquet") && sheet.is_empty() {
            let message = "one sheet to a file: show the sheet to export first";
            self.as_mut().set_status(QString::from(message));
            return false;
        }
        let name = self.rust().file_name.to_string();
        let text = self.rust().doc.text().to_string();
        let exported = match kind.as_str() {
            "csv" => omasheet_interop::csv::export(&name, &text, Some(&sheet), Options::default()),
            "json" => omasheet_interop::json::export(&name, &text, None, Options::default()),
            "parquet" => {
                omasheet_interop::parquet::export(&name, &text, Some(&sheet), Options::default())
            }
            _ => omasheet_interop::xlsx::export(&name, &text, None, Options::default()),
        };
        let written = exported
            .map_err(|_| "the file has problems to put right first".to_string())
            .and_then(|Exported { files, notices }| {
                // Nothing is written until the loss is answered for: the
                // export was run to find it, and is run again to keep it.
                if !force && notices.iter().any(|n| n.starts_with(parquet::WIDE)) {
                    return Ok(None);
                }
                let bytes = files.first().map_or(&[][..], |f| &f.bytes);
                std::fs::write(&path, bytes).map_err(|e| e.to_string())?;
                Ok(Some(notices))
            });
        match written {
            Ok(None) => {
                self.as_mut()
                    .set_export_warning(QString::from(WIDE_WARNING));
                false
            }
            Ok(Some(notices)) => {
                self.as_mut().set_notes(QString::from(&notices.join("\n")));
                let message = format!("Exported {}", path.display());
                self.as_mut().set_status(QString::from(&message));
                true
            }
            Err(why) => {
                let message = format!("Could not export {}: {why}", path.display());
                self.as_mut().set_status(QString::from(&message));
                false
            }
        }
    }

    fn export_suggestion(&self, kind: &QString, sheet: &QString, folder: &QUrl) -> QUrl {
        let rust = self.rust();
        let from = rust.path.as_ref().or(rust.origin.as_ref());
        let mut name = from
            .and_then(|p| p.file_stem())
            .map_or("Untitled".to_string(), |s| s.to_string_lossy().into_owned());
        let kind = kind.to_string();
        // As the command line names them: budget.Sales.csv, unless the
        // file has the one sheet.
        if matches!(kind.as_str(), "csv" | "parquet") && rust.doc.snapshot().sheets.len() > 1 {
            name.push('.');
            name.push_str(&sheet.to_string());
        }
        name.push('.');
        name.push_str(&kind);
        let folder = from
            .and_then(|p| p.parent())
            .map(PathBuf::from)
            .or_else(|| {
                let folder = folder.to_local_file_or_default().to_string();
                (!folder.is_empty()).then(|| PathBuf::from(folder))
            })
            .or_else(|| std::env::current_dir().ok())
            .unwrap_or_default();
        QUrl::from_local_file(&QString::from(&*folder.join(name).to_string_lossy()))
    }

    /// Run an edit and publish the result if it changed anything.
    fn edit(mut self: Pin<&mut Self>, change: impl FnOnce(&mut Document) -> bool) {
        let changed = change(&mut self.as_mut().rust_mut().doc);
        if changed {
            self.refresh("");
        }
    }

    /// Edit sheet `sheet`, and say why in the status bar when it takes no
    /// edit at all: a `view` is read-only over its Parquet file.
    fn edit_sheet(
        mut self: Pin<&mut Self>,
        sheet: i32,
        change: impl FnOnce(&mut Document) -> bool,
    ) {
        let changed = change(&mut self.as_mut().rust_mut().doc);
        if changed {
            self.refresh("");
            return;
        }
        if let Some(why) = self.rust().doc.read_only(index(sheet)) {
            self.as_mut().set_status(QString::from(&why));
        }
    }

    /// Run an edit that can be refused, returning the reason.
    fn try_edit(
        mut self: Pin<&mut Self>,
        change: impl FnOnce(&mut Document) -> Result<(), String>,
    ) -> QString {
        let result = change(&mut self.as_mut().rust_mut().doc);
        match result {
            Ok(()) => {
                self.refresh("");
                QString::default()
            }
            Err(message) => QString::from(&message),
        }
    }

    fn set_cell(self: Pin<&mut Self>, sheet: i32, row: i32, col: i32, text: &QString) {
        let text = text.to_string();
        self.edit_sheet(sheet, |doc| {
            doc.set_cell(index(sheet), index(row), index(col), &text)
        });
    }

    /// Cut, copy or paste: with what was last cut or copied, and the document.
    fn clip<T>(mut self: Pin<&mut Self>, act: impl FnOnce(&mut Clip, &mut Document) -> T) -> T {
        let mut rust = self.as_mut().rust_mut();
        let rust = &mut *rust;
        act(&mut rust.clip, &mut rust.doc)
    }

    /// The rows from `top` to `bottom` that the filter shows, where it hides
    /// any of them: what a copy or a cut takes is what can be seen.
    fn rows_shown(&self, top: usize, bottom: usize) -> Option<Vec<usize>> {
        let shown = self.rust().shown.borrow();
        let shown = shown.as_ref()?;
        let visible = |r: &usize| shown.pos.get(*r).is_none_or(|&p| p >= 0);
        let rows: Vec<usize> = (top.min(bottom)..=top.max(bottom))
            .filter(visible)
            .collect();
        (rows.len() < top.abs_diff(bottom) + 1).then_some(rows)
    }

    /// A paste, published if it changed anything: why not, if it was refused.
    fn pasted(
        mut self: Pin<&mut Self>,
        act: impl FnOnce(&mut Clip, &mut Document) -> Result<bool, String>,
    ) -> QString {
        match self.as_mut().clip(act) {
            Ok(changed) => {
                if changed {
                    self.refresh("");
                }
                QString::default()
            }
            Err(message) => QString::from(&message),
        }
    }

    fn copy_cells(&self, sheet: i32, row0: i32, col0: i32, row1: i32, col1: i32) -> QString {
        let (from, to) = ((index(row0), index(col0)), (index(row1), index(col1)));
        QString::from(&Clip::text(&self.rust().doc, index(sheet), from, to))
    }

    fn clip_out(self: Pin<&mut Self>, text: &QString) -> QString {
        let text = text.to_string();
        QString::from(&self.clip(|clip, _| clip.clipboard_out(&text)))
    }

    fn clip_in(self: Pin<&mut Self>, text: &QString) -> QString {
        let text = text.to_string();
        QString::from(&self.clip(|clip, _| clip.clipboard_in(&text)))
    }

    fn copy_block(
        self: Pin<&mut Self>,
        sheet: i32,
        row0: i32,
        col0: i32,
        row1: i32,
        col1: i32,
    ) -> QString {
        let (from, to) = ((index(row0), index(col0)), (index(row1), index(col1)));
        if let Some(rows) = self.rows_shown(from.0, to.0) {
            let cols = (from.1, to.1);
            return QString::from(
                &self.clip(|clip, doc| clip.copy_rows(doc, index(sheet), &rows, cols)),
            );
        }
        QString::from(&self.clip(|clip, doc| clip.copy(doc, index(sheet), from, to)))
    }

    fn copy_lines(self: Pin<&mut Self>, sheet: i32, rows: bool, lines: &QString) -> QString {
        let sheet = index(sheet);
        let mut picked: Vec<usize> = lines
            .to_string()
            .split(',')
            .filter_map(|s| s.trim().parse().ok())
            .collect();
        if rows {
            let shown = self.rust().shown.borrow();
            if let Some(shown) = shown.as_ref() {
                picked.retain(|r| shown.pos.get(*r).is_none_or(|&p| p >= 0));
            }
        }
        QString::from(&self.clip(|clip, doc| {
            let Some((nrows, ncols)) = doc
                .snapshot()
                .sheets
                .get(sheet)
                .map(|t| (t.nrows, t.columns.len()))
            else {
                return String::new();
            };
            if nrows == 0 || ncols == 0 {
                return String::new();
            }
            if rows {
                clip.copy_rows(doc, sheet, &picked, (0, ncols - 1))
            } else {
                clip.copy_cols(doc, sheet, &picked, (0, nrows - 1))
            }
        }))
    }

    fn cut_cells(
        self: Pin<&mut Self>,
        sheet: i32,
        row0: i32,
        col0: i32,
        row1: i32,
        col1: i32,
    ) -> QString {
        let (from, to) = ((index(row0), index(col0)), (index(row1), index(col1)));
        if let Some(rows) = self.rows_shown(from.0, to.0) {
            let cols = (from.1, to.1);
            return QString::from(
                &self.clip(|clip, doc| clip.cut_rows(doc, index(sheet), &rows, cols)),
            );
        }
        QString::from(&self.clip(|clip, doc| clip.cut(doc, index(sheet), from, to)))
    }

    fn forget_cut(self: Pin<&mut Self>) {
        self.clip(|clip, _| clip.forget_cut());
    }

    fn paste_cells(
        self: Pin<&mut Self>,
        sheet: i32,
        row0: i32,
        col0: i32,
        row1: i32,
        col1: i32,
        text: &QString,
    ) -> QString {
        let text = text.to_string();
        let (from, to) = ((index(row0), index(col0)), (index(row1), index(col1)));
        self.pasted(|clip, doc| clip.paste(doc, index(sheet), from, to, &text))
    }

    fn paste_reference(
        mut self: Pin<&mut Self>,
        sheet: i32,
        row0: i32,
        col0: i32,
        row1: i32,
        col1: i32,
        text: &QString,
        by_row: bool,
        by_col: bool,
    ) -> QString {
        let text = text.to_string();
        let (from, to) = ((index(row0), index(col0)), (index(row1), index(col1)));
        let said = self.as_mut().clip(|clip, doc| {
            clip.paste_reference_in(doc, index(sheet), from, to, &text, by_row, by_col)
        });
        match said {
            Ok(Some(said)) => {
                self.refresh(&said);
                QString::default()
            }
            Ok(None) => QString::default(),
            Err(message) => QString::from(&message),
        }
    }

    fn paste_values(
        self: Pin<&mut Self>,
        sheet: i32,
        row0: i32,
        col0: i32,
        row1: i32,
        col1: i32,
        text: &QString,
    ) -> QString {
        let text = text.to_string();
        let (from, to) = ((index(row0), index(col0)), (index(row1), index(col1)));
        self.pasted(|clip, doc| clip.paste_values(doc, index(sheet), from, to, &text))
    }

    fn paste_transposed(
        self: Pin<&mut Self>,
        sheet: i32,
        row0: i32,
        col0: i32,
        row1: i32,
        col1: i32,
        text: &QString,
    ) -> QString {
        let text = text.to_string();
        let (from, to) = ((index(row0), index(col0)), (index(row1), index(col1)));
        self.pasted(|clip, doc| clip.paste_transposed(doc, index(sheet), from, to, &text))
    }

    fn clear_cells(self: Pin<&mut Self>, sheet: i32, row0: i32, col0: i32, row1: i32, col1: i32) {
        let (from, to) = ((index(row0), index(col0)), (index(row1), index(col1)));
        self.edit_sheet(sheet, |doc| Clip::clear(doc, index(sheet), from, to));
    }

    fn insert_rows(self: Pin<&mut Self>, sheet: i32, at: i32, count: i32) {
        self.edit_sheet(sheet, |doc| {
            doc.insert_rows(index(sheet), index(at), index(count))
        });
    }

    fn set_column_style(self: Pin<&mut Self>, sheet: i32, col: i32, align: &QString, bits: i32) {
        let align = match align.to_string().as_str() {
            "l" => Align::Left,
            "c" => Align::Center,
            "r" => Align::Right,
            _ => Align::Auto,
        };
        let style = CellStyle {
            align,
            ..style_of(bits)
        };
        self.edit_sheet(sheet, |doc| {
            doc.set_column_style(index(sheet), index(col), style)
        });
    }

    fn set_columns_width(self: Pin<&mut Self>, sheet: i32, first: i32, count: i32, width: i32) {
        self.edit_sheet(sheet, |doc| {
            doc.set_columns_width(
                index(sheet),
                index(first),
                index(count),
                width.clamp(0, 999) as u16,
            )
        });
    }

    fn set_row_style(self: Pin<&mut Self>, sheet: i32, first: i32, count: i32, bits: i32) {
        self.edit_sheet(sheet, |doc| {
            doc.set_row_style(index(sheet), index(first), index(count), style_of(bits))
        });
    }

    fn delete_rows(self: Pin<&mut Self>, sheet: i32, first: i32, count: i32) {
        self.edit_sheet(sheet, |doc| {
            doc.delete_rows(index(sheet), index(first), index(count))
        });
    }

    fn add_column(self: Pin<&mut Self>, sheet: i32, name: &QString) -> QString {
        let name = name.to_string();
        self.try_edit(|doc| doc.add_column(index(sheet), &name))
    }

    fn insert_column(self: Pin<&mut Self>, sheet: i32, at: i32, name: &QString) -> QString {
        let name = name.to_string();
        self.try_edit(|doc| doc.insert_column(index(sheet), index(at), &name))
    }

    fn insert_computed(
        self: Pin<&mut Self>,
        sheet: i32,
        at: i32,
        name: &QString,
        expr: &QString,
    ) -> QString {
        let (name, expr) = (name.to_string(), expr.to_string());
        self.try_edit(|doc| doc.insert_computed(index(sheet), index(at), &name, &expr))
    }

    fn set_column_as_formula(
        self: Pin<&mut Self>,
        sheet: i32,
        col: i32,
        name: &QString,
        expr: &QString,
    ) -> QString {
        let (name, expr) = (name.to_string(), expr.to_string());
        self.try_edit(|doc| doc.set_column_as_formula(index(sheet), index(col), &name, &expr))
    }

    fn add_computed(self: Pin<&mut Self>, sheet: i32, name: &QString, expr: &QString) -> QString {
        let (name, expr) = (name.to_string(), expr.to_string());
        self.try_edit(|doc| doc.add_computed(index(sheet), &name, &expr))
    }

    fn rename_column(self: Pin<&mut Self>, sheet: i32, col: i32, name: &QString) -> QString {
        let name = name.to_string();
        self.try_edit(|doc| doc.rename_column(index(sheet), index(col), &name))
    }

    fn delete_columns(self: Pin<&mut Self>, sheet: i32, first: i32, count: i32) -> QString {
        self.try_edit(|doc| doc.delete_columns(index(sheet), index(first), index(count)))
    }

    fn set_column_types(self: Pin<&mut Self>, sheet: i32, first: i32, count: i32, ty: &QString) {
        let ty = ty.to_string();
        let cols: Vec<usize> = (index(first)..index(first) + index(count)).collect();
        self.edit_sheet(sheet, |doc| {
            doc.set_column_types(
                index(sheet),
                &cols,
                Some(ty.as_str()).filter(|t| !t.is_empty()),
            )
        });
    }

    fn set_columns_general(self: Pin<&mut Self>, sheet: i32, first: i32, count: i32) -> QString {
        let cols: Vec<usize> = (index(first)..index(first) + index(count)).collect();
        self.try_edit(|doc| doc.set_columns_general(index(sheet), &cols))
    }

    fn set_column_format(
        self: Pin<&mut Self>,
        sheet: i32,
        first: i32,
        count: i32,
        format: &QString,
    ) -> QString {
        let format = format.to_string();
        let format = format.trim();
        let cols: Vec<usize> = (index(first)..index(first) + index(count)).collect();
        self.try_edit(|doc| {
            doc.set_column_format(index(sheet), &cols, Some(format).filter(|f| !f.is_empty()))
        })
    }

    fn sheet_general(&self, sheet: i32) -> bool {
        self.rust().doc.sheet_general(index(sheet))
    }

    fn set_sheet_general(self: Pin<&mut Self>, sheet: i32, on: bool) -> QString {
        self.try_edit(|doc| doc.set_sheet_general(index(sheet), on))
    }

    fn unit_question(&self) -> QString {
        QString::from(self.rust().doc.unit_question().unwrap_or(""))
    }

    fn rewrite_units(self: Pin<&mut Self>, sheet: i32) {
        self.edit_sheet(sheet, Document::rewrite_units);
    }

    fn const_format(&self) -> QString {
        QString::from(self.rust().doc.const_format())
    }

    fn set_const_format(self: Pin<&mut Self>, format: &QString) -> QString {
        let format = format.to_string();
        let format = format.trim();
        self.try_edit(|doc| doc.set_const_format(Some(format).filter(|f| !f.is_empty())))
    }

    fn check_const_format(&self, format: &QString) -> QString {
        let format = format.to_string();
        let format = format.trim();
        let found = Document::check_const_format(Some(format).filter(|f| !f.is_empty()));
        QString::from(&found.err().unwrap_or_default())
    }

    fn move_rows(self: Pin<&mut Self>, sheet: i32, first: i32, count: i32, to: i32) -> QString {
        self.try_edit(|doc| doc.move_rows(index(sheet), index(first), index(count), index(to)))
    }

    fn filter_rows(&self, sheet: i32, filters: &QString) -> i32 {
        let filters: Vec<(String, String)> = filters
            .to_string()
            .split('\u{1e}')
            .filter_map(|column| {
                let (name, expr) = column.split_once('\u{1f}')?;
                Some((name.to_string(), expr.to_string())).filter(|(_, e)| !e.trim().is_empty())
            })
            .collect();
        let rust = self.rust();
        let asked = rust.filter_asked.get() + 1;
        rust.filter_asked.set(asked);
        if filters.is_empty() {
            return self.all_rows(sheet);
        }
        let job = match rust.doc.filter_job(index(sheet), &filters) {
            Ok(job) => job,
            Err(why) => {
                *rust.filter_problem.borrow_mut() = why;
                return -2;
            }
        };
        // A big one is run on a worker, so that the window goes on
        // answering the desktop; the rows shown stay as they were until it
        // comes back, and -3 says so.
        if job.rows() > WORKER_ROWS {
            rust.busy_jobs.set(rust.busy_jobs.get() + 1);
            let thread = self.qt_thread();
            std::thread::spawn(move || {
                let rows = job.run();
                let _ = thread.queue(move |file| file.filter_ran(asked, sheet, filters, rows));
            });
            return -3;
        }
        let rows = match job.run() {
            Some(rows) => Ok(rows),
            None => rust.doc.shown_rows(index(sheet), &filters),
        };
        match rows {
            Ok(rows) => self.show_rows(sheet, rows),
            Err(why) => {
                *rust.filter_problem.borrow_mut() = why;
                -2
            }
        }
    }

    /// Every row but the ones the reader hid: -1 where none is.
    fn all_rows(&self, sheet: i32) -> i32 {
        let rust = self.rust();
        let hidden = rust
            .reader_hidden
            .borrow()
            .get(&sheet)
            .map_or(0, |h| h.len());
        if hidden == 0 {
            *rust.shown.borrow_mut() = None;
            return -1;
        }
        let n = rust.doc.row_count(index(sheet));
        self.show_rows(sheet, (0..n).collect())
    }

    /// The rows the reader hid in sheet `sheet`, numbers with commas
    /// between; the next filter or fold leaves them out.
    fn hide_rows(&self, sheet: i32, rows: &QString) {
        let rows: Vec<usize> = rows
            .to_string()
            .split(',')
            .filter_map(|r| r.trim().parse().ok())
            .collect();
        self.rust().reader_hidden.borrow_mut().insert(sheet, rows);
    }

    /// Keep `rows` as the rows the filter shows, and give their count.
    fn show_rows(&self, sheet: i32, mut rows: Vec<usize>) -> i32 {
        let rust = self.rust();
        if let Some(hidden) = rust.reader_hidden.borrow().get(&sheet) {
            rows.retain(|r| !hidden.contains(r));
        }
        let n = rust.doc.row_count(index(sheet));
        let mut pos = vec![-1; n];
        for (k, &r) in rows.iter().enumerate() {
            if let Some(p) = pos.get_mut(r) {
                *p = k as i32;
            }
        }
        let count = rows.len() as i32;
        *rust.shown.borrow_mut() = Some(Shown { rows, pos });
        count
    }

    fn fold_rows(&self, sheet: i32, heads: &QString) -> i32 {
        let heads: Vec<usize> = heads
            .to_string()
            .split(',')
            .filter_map(|h| h.trim().parse().ok())
            .collect();
        let rust = self.rust();
        let n = rust.doc.row_count(index(sheet));
        let away: Vec<usize> = rust
            .reader_hidden
            .borrow()
            .get(&sheet)
            .cloned()
            .unwrap_or_default();
        let rows = rust.doc.unfolded_rows_without(index(sheet), &heads, &away);
        if rows.len() == n {
            return self.all_rows(sheet);
        }
        self.show_rows(sheet, rows)
    }

    fn filter_problem(&self) -> QString {
        QString::from(&*self.rust().filter_problem.borrow())
    }

    fn check_filter(&self, sheet: i32, col: i32, expr: &QString) -> QString {
        match self
            .rust()
            .doc
            .check_filter(index(sheet), index(col), &expr.to_string())
        {
            Ok(()) => QString::default(),
            Err(why) => QString::from(&why),
        }
    }

    fn row_at(&self, pos: i32) -> i32 {
        match &*self.rust().shown.borrow() {
            None => pos,
            Some(shown) => usize::try_from(pos)
                .ok()
                .and_then(|p| shown.rows.get(p))
                .map_or(-1, |&r| r as i32),
        }
    }

    fn pos_of(&self, row: i32) -> i32 {
        match &*self.rust().shown.borrow() {
            None => row,
            Some(shown) => usize::try_from(row)
                .ok()
                .and_then(|r| shown.pos.get(r))
                .copied()
                .unwrap_or(-1),
        }
    }

    fn hides_between(&self, top: i32, bottom: i32) -> bool {
        match &*self.rust().shown.borrow() {
            None => false,
            Some(shown) => {
                let (top, bottom) = (index(top.min(bottom)), index(top.max(bottom)));
                shown
                    .pos
                    .get(top..=bottom.min(shown.pos.len().saturating_sub(1)))
                    .is_some_and(|block| block.iter().any(|&p| p < 0))
            }
        }
    }

    fn sort_rows(mut self: Pin<&mut Self>, sheet: i32, col: i32, descending: bool) -> QString {
        // A big table is put in order on a worker; `sorted` says when, and
        // the "…" returned now says it is coming.
        let job = self
            .rust()
            .doc
            .sort_job(index(sheet), index(col), descending);
        if let Some(job) = job.filter(|_| self.rust().doc.row_count(index(sheet)) > WORKER_ROWS) {
            self.rust().busy_jobs.set(self.rust().busy_jobs.get() + 1);
            self.as_mut().set_working(true);
            let thread = self.qt_thread();
            std::thread::spawn(move || {
                let shown = job.run();
                let _ = thread.queue(move |file| file.sort_ran(job, shown, col, descending));
            });
            return QString::from("\u{2026}");
        }
        self.try_edit(|doc| doc.sort_rows(index(sheet), index(col), descending))
    }

    /// A sort run on a worker has come back: the table is put in that
    /// order, unless it has changed meanwhile and is sorted again here.
    fn sort_ran(
        mut self: Pin<&mut Self>,
        job: omasheet_engine::doc::SortJob,
        shown: Vec<usize>,
        col: i32,
        descending: bool,
    ) {
        self.rust()
            .busy_jobs
            .set(self.rust().busy_jobs.get().saturating_sub(1));
        let problem = self
            .as_mut()
            .try_edit(move |doc| doc.finish_sort(job, shown));
        self.as_mut().update_working();
        self.as_mut().sorted(col, descending, problem);
    }

    /// A filter run on a worker has come back: kept, unless another has
    /// been asked for since.
    fn filter_ran(
        mut self: Pin<&mut Self>,
        asked: u64,
        sheet: i32,
        filters: Vec<(String, String)>,
        rows: Option<Vec<usize>>,
    ) {
        self.rust()
            .busy_jobs
            .set(self.rust().busy_jobs.get().saturating_sub(1));
        self.as_mut().update_working();
        if asked != self.rust().filter_asked.get() {
            return;
        }
        let rows = match rows {
            Some(rows) => Ok(rows),
            None => self.rust().doc.shown_rows(index(sheet), &filters),
        };
        let count = match rows {
            Ok(rows) => self.show_rows(sheet, rows),
            Err(why) => {
                *self.rust().filter_problem.borrow_mut() = why;
                -2
            }
        };
        self.as_mut().filtered(count);
    }

    /// Whether anything is being done on a worker, for the spinner.
    fn update_working(mut self: Pin<&mut Self>) {
        let rust = self.rust();
        let busy =
            !rust.reading.is_empty() || !rust.converting.is_empty() || rust.busy_jobs.get() > 0;
        self.as_mut().set_working(busy);
    }

    fn move_columns(self: Pin<&mut Self>, sheet: i32, first: i32, count: i32, to: i32) -> QString {
        self.try_edit(|doc| doc.move_columns(index(sheet), index(first), index(count), index(to)))
    }

    fn add_sheet(self: Pin<&mut Self>, name: &QString, formula: &QString) -> QString {
        let formula = formula.to_string();
        let name = name.to_string();
        self.try_edit(|doc| doc.add_sheet(&name, Some(formula.as_str())))
    }

    fn omarchy_available(&self) -> bool {
        omasheet_interop::omarchy::available()
    }

    fn can_pick_color(&self) -> bool {
        omasheet_interop::omarchy::can_pick()
    }

    fn load_omarchy_theme(self: Pin<&mut Self>, at: i32) -> QString {
        use omasheet_interop::omarchy;
        let (theme, toml) = match omarchy::current() {
            Ok(found) => found,
            Err(why) => return QString::from(&why),
        };
        // `Theme`, or `Theme_001` and on where that is taken, as a copy of
        // a sheet is numbered.
        let taken: Vec<String> = {
            let snap = self.rust().doc.snapshot();
            snap.sheets
                .iter()
                .map(|t| t.name.clone())
                .chain(snap.consts.iter().map(|c| c.name.clone()))
                .collect()
        };
        let name = (0..)
            .map(|n| {
                if n == 0 {
                    "Theme".to_string()
                } else {
                    format!("Theme_{n:03}")
                }
            })
            .find(|n| !taken.contains(n))
            .unwrap_or_default();
        let block = match omarchy::sheet(&name, &theme, &toml) {
            Ok(block) => block,
            Err(why) => return QString::from(&why),
        };
        self.try_edit(|doc| doc.insert_sheet_source(index(at), &name, &block))
    }

    fn suggested_theme_name(&self) -> QString {
        QString::from(&omasheet_interop::omarchy::suggested_name())
    }

    fn pick_color(self: Pin<&mut Self>) {
        let thread = self.qt_thread();
        std::thread::spawn(move || {
            let picked = omasheet_interop::omarchy::pick();
            let _ = thread.queue(move |file| {
                let (hex, problem) = match picked {
                    Ok(hex) => (hex.unwrap_or_default(), String::new()),
                    Err(why) => (String::new(), why),
                };
                file.color_picked(QString::from(&hex), QString::from(&problem));
            });
        });
    }

    fn apply_omarchy_theme(mut self: Pin<&mut Self>, sheet: i32, name: &QString) {
        let name = name.to_string();
        let text = self.rust().doc.text().to_string();
        let sheet_name = self
            .rust()
            .doc
            .snapshot()
            .sheets
            .get(index(sheet))
            .map(|t| t.name.clone())
            .unwrap_or_default();
        let shown = self
            .rust()
            .path
            .as_ref()
            .and_then(|p| p.file_name())
            .map_or("file".to_string(), |n| n.to_string_lossy().into_owned());
        self.rust().busy_jobs.set(self.rust().busy_jobs.get() + 1);
        self.as_mut().update_working();
        let thread = self.qt_thread();
        std::thread::spawn(move || {
            let done = omasheet_interop::omarchy::apply(&shown, &text, &sheet_name, &name);
            let named = omasheet_interop::omarchy::valid_name(&name).unwrap_or(name);
            let _ = thread.queue(move |mut file| {
                file.rust()
                    .busy_jobs
                    .set(file.rust().busy_jobs.get().saturating_sub(1));
                file.as_mut().update_working();
                let (problem, notes) = match done {
                    Ok(notes) => (String::new(), notes.join("; ")),
                    Err(errors) => (errors.join("\n").trim().to_string(), String::new()),
                };
                file.as_mut().theme_applied(
                    QString::from(&named),
                    QString::from(&problem),
                    QString::from(&notes),
                );
            });
        });
    }

    fn insert_sheet(self: Pin<&mut Self>, at: i32, name: &QString, formula: &QString) -> QString {
        let formula = formula.to_string();
        let name = name.to_string();
        self.try_edit(|doc| doc.insert_sheet(index(at), &name, Some(formula.as_str())))
    }

    fn insert_view(self: Pin<&mut Self>, at: i32, name: &QString, url: &QUrl) -> QString {
        let name = name.to_string();
        let file = PathBuf::from(url.to_local_file_or_default().to_string());
        // Always relative: to the saved file's folder, or to where the app runs.
        let dir = self
            .rust()
            .path
            .as_ref()
            .and_then(|p| p.parent().map(|d| d.to_path_buf()))
            .or_else(|| std::env::current_dir().ok());
        let shown = match dir {
            Some(dir) => relative_path(&file, &dir),
            None => file,
        };
        let shown = shown.to_string_lossy().to_string();
        self.try_edit(|doc| doc.insert_view(index(at), &name, &shown, omasheet_interop::identifier))
    }

    fn rename_sheet(self: Pin<&mut Self>, sheet: i32, name: &QString) -> QString {
        let name = name.to_string();
        self.try_edit(|doc| doc.rename_sheet(index(sheet), &name))
    }

    fn delete_sheet(self: Pin<&mut Self>, sheet: i32) -> QString {
        self.try_edit(|doc| doc.delete_sheet(index(sheet)))
    }

    fn copy_into_document(self: Pin<&mut Self>, sheet: i32) -> QString {
        self.try_edit(|doc| {
            let at = index(sheet);
            let name = doc
                .snapshot()
                .sheets
                .get(at)
                .map(|t| t.name.clone())
                .ok_or("there is no such sheet")?;
            let block = table_as_sheet(doc, at, &name)?;
            doc.copy_table_into_document(at, &block)
        })
    }

    fn move_sheet(self: Pin<&mut Self>, from: i32, to: i32) -> QString {
        self.try_edit(|doc| doc.move_sheet(index(from), index(to)))
    }

    fn duplicate_sheet(self: Pin<&mut Self>, sheet: i32) -> QString {
        self.try_edit(|doc| doc.duplicate_sheet(index(sheet)).map(|_| ()))
    }

    fn sheet_text(&self, sheet: i32) -> QString {
        QString::from(
            &self
                .rust()
                .doc
                .sheet_block(index(sheet))
                .unwrap_or_default(),
        )
    }

    fn is_sheet_text(&self, text: &QString) -> bool {
        let text = text.to_string();
        let mut diags = Vec::new();
        let ast = omasheet_engine::omx::file::parse_file(&text, 0, &mut diags);
        ast.sheets.len() == 1
            && ast.consts.is_empty()
            && ast.funcs.is_empty()
            && !text.trim_start().starts_with('|')
    }

    fn paste_sheet_text(mut self: Pin<&mut Self>, text: &QString, after: i32) -> QString {
        let text = text.to_string();
        let mut missing = Vec::new();
        let said = self.as_mut().try_edit(|doc| {
            let (_, names) = doc.paste_sheet_block(&text, index(after))?;
            missing = names;
            Ok(())
        });
        if said.is_empty() && !missing.is_empty() {
            return QString::from(&format!("warning:{}", missing.join(", ")));
        }
        said
    }

    fn paste_sheet(self: Pin<&mut Self>, from: i32, to: i32) -> QString {
        self.try_edit(|doc| doc.paste_sheet(index(from), index(to)).map(|_| ()))
    }

    fn add_const(self: Pin<&mut Self>, name: &QString, expr: &QString) -> QString {
        let (name, expr) = (name.to_string(), expr.to_string());
        self.try_edit(|doc| doc.add_const(&name, &expr))
    }

    fn set_const(self: Pin<&mut Self>, index_: i32, expr: &QString) {
        let expr = expr.to_string();
        self.edit(|doc| doc.set_const(index(index_), &expr));
    }

    fn delete_const(self: Pin<&mut Self>, index_: i32) -> QString {
        self.try_edit(|doc| doc.delete_const(index(index_)))
    }

    fn delete_all_consts(self: Pin<&mut Self>) {
        self.edit(|doc| doc.delete_all_consts());
    }

    fn add_function(self: Pin<&mut Self>, head: &QString, expr: &QString) -> QString {
        let (head, expr) = (head.to_string(), expr.to_string());
        self.try_edit(|doc| doc.add_function(&head, &expr))
    }

    fn delete_function(self: Pin<&mut Self>, name: &QString) -> QString {
        let name = name.to_string();
        self.try_edit(|doc| doc.delete_function(&name))
    }

    fn undo(self: Pin<&mut Self>) {
        self.edit(|doc| doc.undo());
    }

    fn redo(self: Pin<&mut Self>) {
        self.edit(|doc| doc.redo());
    }

    fn filters_state(&self) -> QString {
        QString::from(self.rust().doc.filters())
    }

    fn set_filters(self: Pin<&mut Self>, filters: &QString) {
        let filters = filters.to_string();
        self.edit(|doc| doc.set_filters(&filters));
    }

    fn retract_filters(self: Pin<&mut Self>) {
        self.edit(|doc| doc.retract_filters());
    }

    fn undo_mark(&self) -> i32 {
        self.rust().doc.undo_mark() as i32
    }

    fn edit_count(&self) -> i32 {
        self.rust().doc.edit_count() as i32
    }

    fn join_since(mut self: Pin<&mut Self>, mark: i32) {
        // Nothing to show: the text is as it was.
        self.as_mut().rust_mut().doc.join_since(index(mark));
    }

    fn locale_hint(&self) -> QString {
        let style = style();
        let name = match locale::os_name() {
            _ if style.is_iso() => "ISO".to_string(),
            name if name.is_empty() => "Locale".to_string(),
            name => name,
        };
        let clock = if style.hour12 { "12h" } else { "24h" };
        QString::from(&format!("{name}: {} {clock}", style.date_pattern()))
    }

    fn help_text(&self) -> QString {
        let text = include_str!("../help.txt")
            .trim_end()
            .replace("{locale}", &self.locale_hint().to_string())
            .replace("{version}", env!("CARGO_PKG_VERSION"));
        QString::from(&text)
    }

    fn functions_json(&self) -> QString {
        QString::from(&json::functions(
            &self.rust().doc.snapshot().funcs,
            omasheet_engine::omx::funcs::FUNCTIONS,
            omasheet_engine::omx::funcs::ABOUT,
        ))
    }

    fn has_custom_functions(&self) -> bool {
        !self.rust().doc.snapshot().funcs.is_empty()
    }

    fn functions_intro(&self) -> QString {
        QString::from(omasheet_engine::omx::funcs::INTRO)
    }

    fn desktop_font_size(&self) -> i32 {
        crate::theme::base_font_size().map_or(0, |size| size as i32)
    }

    fn saved_font_size(&self) -> i32 {
        crate::theme::saved_font_size().map_or(0, |size| size as i32)
    }

    fn save_font_size(&self, size: i32) {
        crate::theme::save_font_size(size.max(0) as u32);
    }

    fn saved_plot_settings(&self) -> bool {
        crate::theme::read_config("plot-settings").trim() == "1"
    }

    fn save_plot_settings(&self, shown: bool) {
        crate::theme::write_config("plot-settings", if shown { "1" } else { "0" });
    }

    fn saved_plot_settings_below(&self) -> bool {
        crate::theme::read_config("plot-settings-place").trim() == "below"
    }

    fn save_plot_settings_below(&self, below: bool) {
        crate::theme::write_config(
            "plot-settings-place",
            if below { "below" } else { "beside" },
        );
    }

    fn saved_notes_place(&self) -> QString {
        let text = crate::theme::read_config("notes-place");
        match text.trim() {
            "top" => QString::from("top"),
            "bottom" => QString::from("bottom"),
            _ => QString::from("left"),
        }
    }

    fn save_notes_place(&self, place: &QString) {
        crate::theme::write_config("notes-place", &place.to_string());
    }

    fn last_file(&self) -> QString {
        let text = crate::theme::read_config("last-file");
        let path = text.trim();
        if !path.is_empty() && std::path::Path::new(path).is_file() {
            QString::from(path)
        } else {
            QString::default()
        }
    }

    fn keep_last_file(&self, path: &QString) {
        // In full: it may have been given as a path from the folder the
        // program was started in.
        let path = path.to_string();
        let full = std::fs::canonicalize(&path).map_or(path, |p| p.to_string_lossy().into_owned());
        crate::theme::write_config("last-file", &full);
    }

    fn saved_windows(&self) -> QString {
        QString::from(crate::theme::read_config("windows").trim())
    }

    fn save_windows(&self, windows: &QString) {
        crate::theme::write_config("windows", &windows.to_string());
    }

    fn entry_hint(&self, ty: &QString) -> QString {
        let ty = ty.to_string();
        // The header shows the type already.
        let hint = entry_hint(&style(), &ty);
        let hint = hint.strip_prefix(&format!("{ty}: ")).unwrap_or(&hint);
        // `String` has nothing to add to its name.
        QString::from(if hint == ty { "" } else { hint })
    }

    fn check_column_format(&self, sheet: i32, first: i32, count: i32, format: &QString) -> QString {
        let format = format.to_string();
        let format = format.trim();
        let cols: Vec<usize> = (index(first)..index(first) + index(count)).collect();
        let found = self.rust().doc.check_column_format(
            index(sheet),
            &cols,
            Some(format).filter(|f| !f.is_empty()),
        );
        QString::from(&found.err().unwrap_or_default())
    }

    fn unit_words(&self, ty: &QString, format: &QString) -> QString {
        QString::from(&omasheet_engine::doc::unit_words(
            &ty.to_string(),
            &format.to_string(),
        ))
    }

    fn format_choices(&self, ty: &QString, unit: &QString) -> QString {
        let lines: Vec<String> = format_suggestions(&ty.to_string(), &unit.to_string())
            .into_iter()
            .map(|(f, what)| format!("{f}\t{what}"))
            .collect();
        QString::from(&lines.join("\n"))
    }

    fn quantity_types(&self) -> QString {
        QString::from(&omasheet_engine::omx::types::QId::names().join("\n"))
    }

    fn quantity_kinds(&self) -> QString {
        let reg = siquant::Registry::builtin();
        let mut lines = Vec::new();
        for group in reg.groups() {
            for t in reg.quantity_types().filter(|t| t.group() == group) {
                let unit = t
                    .preferred_unit()
                    .map(|u| u.to_string())
                    .unwrap_or_default();
                lines.push(format!("{group}\t{}\t{unit}", t.name()));
            }
        }
        QString::from(&lines.join("\n"))
    }

    fn unit_choices(&self) -> QString {
        QString::from(&unit_lines())
    }

    fn filter_help(&self, ty: &QString) -> QString {
        QString::from(&omasheet_engine::doc::filter_help(&ty.to_string()))
    }

    fn format_help(&self, ty: &QString) -> QString {
        QString::from(&omasheet_engine::doc::format_help(&ty.to_string()))
    }

    fn format_group(&self, ty: &QString) -> QString {
        QString::from(omasheet_engine::doc::format_group(&ty.to_string()))
    }

    fn scale_table(&self) -> QString {
        // A `-` row is a rule, after the last of each run: the parts per, the
        // short scale and its fractions, the finance words, and the Indian.
        let mut lines: Vec<String> = Vec::new();
        for s in siquant::scales() {
            lines.push(format!("{}\t{}\t{}", s.symbol, s.name, s.exp));
            if ["bp", "decillion", "decillionth", "tn"].contains(&s.symbol.as_str()) {
                lines.push("-\t-\t0".to_string());
            }
        }
        QString::from(&lines.join("\n"))
    }

    fn prefix_table(&self) -> QString {
        let lines: Vec<String> = siquant::Registry::builtin()
            .prefixes()
            .map(|p| format!("{}\t{}\t{}\t{}", p.symbol, p.name, p.base, p.exp))
            .collect();
        QString::from(&lines.join("\n"))
    }

    fn unit_parts(&self, unit: &QString) -> QString {
        let reg = siquant::Registry::builtin();
        let text = unit.to_string();
        let text = text.trim();
        let Ok(u) = siquant::Unit::parse(text, siquant::Scope::Live) else {
            return QString::default();
        };
        if u.terms().len() != 1 || u.terms()[0].exp != 1 {
            return QString::default();
        }
        let shown = u.to_string();
        // A unit of its own name, `Pa` or `cd`, has no prefix.
        if let Some(r) = reg.units().find(|r| r.symbol == shown) {
            return QString::from(&format!("\t\t{}\t{}", r.symbol, r.name));
        }
        // Otherwise a prefix and a unit: the longest prefix that leaves one.
        let mut best: Option<(String, String, String, String)> = None;
        for p in reg.prefixes() {
            let Some(rest) = shown.strip_prefix(p.symbol) else {
                continue;
            };
            let Some(r) = reg.units().find(|r| r.symbol == rest) else {
                continue;
            };
            if best.as_ref().is_none_or(|b| p.symbol.len() > b.0.len()) {
                best = Some((
                    p.symbol.to_string(),
                    p.name.to_string(),
                    r.symbol.to_string(),
                    r.name.to_string(),
                ));
            }
        }
        match best {
            Some((ps, pn, us, un)) => QString::from(&format!("{ps}\t{pn}\t{us}\t{un}")),
            None => QString::default(),
        }
    }

    fn unit_spec(&self, unit: &QString) -> QString {
        QString::from(&unit_spec(&unit.to_string()).unwrap_or_default())
    }

    fn unit_problem(&self, unit: &QString) -> QString {
        let text = unit.to_string();
        // `Mass[kg]` is checked whole, so that a kind and a unit that do not
        // go together are caught; a unit alone is checked as one.
        if text.contains('[') {
            return QString::from(&omasheet_engine::doc::type_spec_problem(&text));
        }
        QString::from(&unit_spec(&text).err().unwrap_or_default())
    }

    fn selection_summary(&self, sheet: i32, row0: i32, col0: i32, row1: i32, col1: i32) -> QString {
        let doc = &self.rust().doc;
        let from = (index(row0), index(col0));
        // Under a filter, only the rows it shows are added up.
        if let Some(rows) = self.rows_shown(from.0, index(row1)) {
            let cols = (from.1.min(index(col1)), from.1.max(index(col1)));
            return QString::from(&summary_text(doc.summary_of_rows(
                index(sheet),
                &rows,
                cols,
            )));
        }
        QString::from(&summary_text(doc.summary(
            index(sheet),
            from,
            (index(row1), index(col1)),
        )))
    }

    fn ask_summary(
        mut self: Pin<&mut Self>,
        asked: i32,
        sheet: i32,
        row0: i32,
        col0: i32,
        row1: i32,
        col1: i32,
    ) -> QString {
        // Under a filter the rows hidden are left out, one value at a time.
        if self.rows_shown(index(row0), index(row1)).is_some() {
            return self.selection_summary(sheet, row0, col0, row1, col1);
        }
        let rows = index(row0)..index(row1) + 1;
        let cols = index(col0)..index(col1) + 1;
        let job = self.rust().doc.summary_job(index(sheet), rows, cols);
        let Some(job) = job.filter(|j| j.rows() > WORKER_ROWS) else {
            return self.selection_summary(sheet, row0, col0, row1, col1);
        };
        self.rust().busy_jobs.set(self.rust().busy_jobs.get() + 1);
        self.as_mut().update_working();
        let thread = self.qt_thread();
        std::thread::spawn(move || {
            let added = job.run();
            let _ = thread.queue(move |mut file| {
                file.rust()
                    .busy_jobs
                    .set(file.rust().busy_jobs.get().saturating_sub(1));
                file.as_mut().update_working();
                let text = match added {
                    Some(added) => summary_text(file.rust().doc.summary_from(added)),
                    // What Polars would not add up is added a value at a time.
                    None => file
                        .selection_summary(sheet, row0, col0, row1, col1)
                        .to_string(),
                };
                file.as_mut().summarized(asked, QString::from(&text));
            });
        });
        QString::from("\u{2026}")
    }

    /// Read whole, on a worker, each paged table that fits in half the memory
    /// there is free, so that it is given from memory once it arrives
    /// (D157); and say of one that does not fit that it is kept on disk,
    /// and why. Returns what to say, if anything.
    fn hold_tables(mut self: Pin<&mut Self>) -> String {
        let wanted = self.rust().doc.to_hold();
        if wanted.is_empty() {
            return String::new();
        }
        let Some(free) = mem_available() else {
            return String::new();
        };
        let mut note = String::new();
        for want in wanted {
            let name = file_name(&self.rust().doc.source_file(&want.path));
            if self.rust().reading.contains(&want.path) {
                continue;
            }
            if want.bytes >= free / 2 {
                if self.as_mut().rust_mut().told.insert(want.path.clone()) {
                    note = format!(
                        "{name} kept on disk: {} to hold, {} free",
                        bytes_text(want.bytes),
                        bytes_text(free)
                    );
                }
                continue;
            }
            self.as_mut().rust_mut().reading.insert(want.path.clone());
            self.as_mut().set_working(true);
            note = format!(
                "Reading {name} into memory ({})\u{2026}",
                bytes_text(want.bytes)
            );
            let thread = self.qt_thread();
            std::thread::spawn(move || {
                let got = omasheet_engine::table::read_whole(&want.path, &want.columns);
                let _ = thread.queue(move |file| file.whole_read(want.path, want.bytes, got));
            });
        }
        note
    }

    /// Copy to Parquet, on a worker each, the CSV files the document's
    /// tables read that have no copy yet (open-a-big-csv D153). Returns
    /// what to say, if anything.
    fn convert_tables(mut self: Pin<&mut Self>) -> String {
        let mut note = String::new();
        for csv in self.rust().doc.to_convert() {
            if !self.as_mut().rust_mut().converting.insert(csv.clone()) {
                continue;
            }
            self.as_mut().set_working(true);
            note = format!(
                "Showing the first {} rows of {}, read-only, while the rest is read\u{2026}",
                omasheet_engine::table::SAMPLE_ROWS,
                file_name(&csv)
            );
            let thread = self.qt_thread();
            std::thread::spawn(move || {
                let got = omasheet_engine::table::convert(&csv).map(|_| ());
                let _ = thread.queue(move |file| file.csv_converted(csv, got));
            });
        }
        note
    }

    /// A CSV's copy has been written, or could not be.
    fn csv_converted(mut self: Pin<&mut Self>, csv: PathBuf, got: Result<(), String>) {
        self.as_mut().rust_mut().converting.remove(&csv);
        self.as_mut().update_working();
        let name = file_name(&csv);
        match got {
            Ok(()) => {
                if self.as_mut().rust_mut().doc.converted(&csv) {
                    let rows = self
                        .rust()
                        .doc
                        .snapshot()
                        .sheets
                        .first()
                        .map_or(0, |t| t.nrows);
                    self.refresh(&format!("{name} read: {rows} rows"));
                }
            }
            Err(why) => self
                .as_mut()
                .set_status(QString::from(&format!("Cannot read all of {name}: {why}"))),
        }
    }

    /// A table's file has been read whole, or could not be. `bytes` is what
    /// it was estimated to take, which is what it takes (measured within 3%
    /// of the memory it adds), where Polars' own `estimated_size` counts
    /// little of a column of text.
    fn whole_read(
        mut self: Pin<&mut Self>,
        path: PathBuf,
        bytes: usize,
        got: Result<omasheet_engine::table::Whole, String>,
    ) {
        self.as_mut().rust_mut().reading.remove(&path);
        self.as_mut().update_working();
        let name = file_name(&self.rust().doc.source_file(&path));
        match got {
            Ok(whole) => {
                let size = bytes_text(bytes);
                if self.as_mut().rust_mut().doc.hold(path, whole) {
                    self.refresh(&format!("{name} held in memory ({size})"));
                }
            }
            Err(why) => self.as_mut().set_status(QString::from(&format!(
                "Cannot read {name} into memory: {why}"
            ))),
        }
    }

    fn follow_theme(mut self: Pin<&mut Self>, system_dark: bool) {
        self.as_mut().rust_mut().system_dark = system_dark;
        self.as_mut().reload_theme();
        if !self.watching {
            self.as_mut().rust_mut().watching = true;
            let thread = self.qt_thread();
            theme::watch(move || thread.queue(|file| file.reload_theme()).is_ok());
        }
    }

    /// Says what the rates are as of, if the file has money in it.
    fn show_rates(mut self: Pin<&mut Self>) {
        let note = if omasheet_engine::rates::mentions(self.rust().doc.text()) {
            let mut note = omasheet_engine::rates::status().short();
            if self.rust().rates_failed {
                note += ", not updated";
            }
            note
        } else {
            String::new()
        };
        if self.rates_note().to_string() != note {
            self.as_mut().set_rates_note(QString::from(&note));
        }
    }

    fn update_rates(self: Pin<&mut Self>) {
        if self.rust().rates_updating.replace(true) {
            return;
        }
        let thread = self.qt_thread();
        std::thread::spawn(move || {
            let fetched = omasheet_engine::rates::update();
            let _ = thread.queue(move |mut file| {
                file.rust().rates_updating.set(false);
                // Only a fetch that came changes what is shown: the sums are
                // by the new rates, so the file is calculated again.
                file.as_mut().rust_mut().rates_failed = fetched.is_err();
                if fetched.is_ok() && omasheet_engine::rates::mentions(file.rust().doc.text()) {
                    file.as_mut().rust_mut().doc.recalculate();
                    file.as_mut().refresh("");
                } else {
                    file.as_mut().show_rates();
                }
            });
        });
    }

    fn reload_theme(mut self: Pin<&mut Self>) {
        let theme = theme::load(self.system_dark);
        self.as_mut().set_dark_mode(theme.dark);
        self.as_mut()
            .set_theme_background(QString::from(&theme.background));
        self.as_mut()
            .set_theme_foreground(QString::from(&theme.foreground));
        self.as_mut().set_theme_accent(QString::from(&theme.accent));
        self.as_mut()
            .set_theme_selection(QString::from(&theme.selection));
        self.as_mut().set_theme_muted(QString::from(&theme.muted));
        self.as_mut().set_theme_error(QString::from(&theme.error));
        self.as_mut()
            .set_theme_warning(QString::from(&theme.warning));
    }
}

/// The memory the system says can be had without swapping, in bytes:
/// `MemAvailable` in `/proc/meminfo`. `None` where there is no such file,
/// and then no table is held whole.
fn mem_available() -> Option<usize> {
    let info = std::fs::read_to_string("/proc/meminfo").ok()?;
    let line = info.lines().find(|l| l.starts_with("MemAvailable:"))?;
    let kb: usize = line.split_whitespace().nth(1)?.parse().ok()?;
    Some(kb * 1024)
}

/// A size as the status bar says it: `501 MB`, `3.2 GB`.
fn bytes_text(bytes: usize) -> String {
    let mb = bytes as f64 / 1e6;
    if mb < 1000.0 {
        format!("{mb:.0} MB")
    } else {
        format!("{:.1} GB", mb / 1000.0)
    }
}

/// The last part of a path, for the status bar.
fn file_name(path: &std::path::Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// What another program did to the open file since it was opened or saved.
#[derive(Debug, PartialEq)]
enum Outside {
    Changed,
    Missing,
    /// It is there and cannot be read, so nobody knows.
    Unreadable,
}

impl Outside {
    fn kind(&self) -> &'static str {
        match self {
            Outside::Changed => "changed",
            Outside::Missing => "missing",
            Outside::Unreadable => "unreadable",
        }
    }

    fn note(&self) -> &'static str {
        match self {
            Outside::Changed => "was changed by another program",
            Outside::Missing => "was moved or deleted",
            Outside::Unreadable => "cannot be read to see if it has changed",
        }
    }
}

/// Write `text` to the open file at `path`, unless it holds something other
/// than the `known` texts: the one last opened or saved, and the one last
/// kept over. A file that already holds `text` has nothing to lose.
fn save_over(
    path: &std::path::Path,
    known: [&str; 2],
    text: &str,
) -> Result<std::io::Result<()>, Outside> {
    match std::fs::read_to_string(path) {
        Ok(now) if now == text || known.contains(&now.as_str()) => Ok(std::fs::write(path, text)),
        Ok(_) => Err(Outside::Changed),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Err(Outside::Missing),
        Err(_) => Err(Outside::Unreadable),
    }
}

/// `file` as a path from folder `dir`, climbing with `..` where it must.
fn relative_path(file: &std::path::Path, dir: &std::path::Path) -> PathBuf {
    let file: Vec<_> = file.components().collect();
    let dir: Vec<_> = dir.components().collect();
    let common = file.iter().zip(&dir).take_while(|(a, b)| a == b).count();
    let mut out = PathBuf::new();
    for _ in common..dir.len() {
        out.push("..");
    }
    for part in &file[common..] {
        out.push(part);
    }
    out
}

/// The rows of the file that table `sheet` reads, written as an inline sheet
/// of the table's name: what an import writes, so the two are alike. Refused
/// for a file that is too big to be written into the text, which is what a
/// table is for, and for one of several sheets, which an import would write
/// as several.
fn table_as_sheet(doc: &Document, sheet: usize, name: &str) -> Result<String, String> {
    let path = doc
        .table_file(sheet)
        .ok_or("only a table over a file can be copied into the document")?;
    let shown = path.to_string_lossy().to_string();
    if shown.contains('#') {
        return Err(format!(
            "`{name}` is one sheet of a workbook or JSON file: import the file to edit it"
        ));
    }
    let big = std::fs::metadata(&path)
        .map(|m| m.len() > omasheet_engine::table::BIG_FILE)
        .map_err(|e| format!("cannot read {shown}: {e}"))?;
    let kind = path
        .extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_ascii_lowercase();
    let rows = doc.row_count(sheet);
    if rows > PAGED_ROWS || (big && kind != "parquet") {
        return Err(format!(
            "`{name}` has too many rows to be copied into the document ({rows}): it stays a table"
        ));
    }
    let bytes = std::fs::read(&path).map_err(|e| format!("cannot read {shown}: {e}"))?;
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    let imported = match kind.as_str() {
        "xlsx" | "xlsm" => omasheet_interop::xlsx::import(&bytes, Options::default()),
        "json" => omasheet_interop::json::import(&stem, &bytes),
        "parquet" => omasheet_interop::parquet::import(&stem, &bytes),
        _ => omasheet_interop::csv::import(&stem, &bytes),
    }?;
    let source = imported.source;
    if source.matches("\n=sheet ").count() > 0 || !source.starts_with("=sheet ") {
        return Err(format!(
            "`{name}` is a file of several sheets: import it to edit it"
        ));
    }
    // The table's name, so that what refers to it still does.
    let (_, rest) = source.split_once('\n').unwrap_or((&source, ""));
    Ok(format!("=sheet {name}\n\n{rest}"))
}

/// The units of `Set unit…`, a line each: group, symbol, hint. The groups and
/// the order of the units in them are those of siquant's `menu.txt`.
fn unit_lines() -> String {
    let reg = siquant::Registry::builtin();
    let mut lines = Vec::new();
    for (group, entries) in reg.menu() {
        for symbol in entries {
            // The kind the unit is held in, else the kind of its dimension
            // that is filed under the same heading (`Radioactivity`, not
            // `Frequency`, for the curie), else the inferred type of the
            // dimension.
            let dims = siquant::Unit::parse(symbol, siquant::Scope::Live)
                .ok()
                .map(|u| u.dims());
            let kind = reg
                .quantity_types()
                .find(|t| t.preferred_unit().is_some_and(|u| u.to_string() == *symbol))
                .or_else(|| {
                    reg.quantity_types_for(dims?)
                        .into_iter()
                        .find(|t| t.group() == group)
                })
                .or_else(|| reg.infer_type(dims?))
                .map(|t| t.name().to_string());
            // A prefixed unit is named for its prefix and its unit: `kg` is
            // the kilogram.
            let prefixed = || {
                const PREFIXES: [(&str, &str); 8] = [
                    ("k", "kilo"),
                    ("M", "mega"),
                    ("G", "giga"),
                    ("m", "milli"),
                    ("u", "micro"),
                    ("\u{b5}", "micro"),
                    ("n", "nano"),
                    ("c", "centi"),
                ];
                PREFIXES.iter().find_map(|(p, word)| {
                    let rest = symbol.strip_prefix(p)?;
                    let r = reg.units().find(|r| r.symbol == rest)?;
                    Some(format!("{word}{}", r.name))
                })
            };
            let name = reg
                .units()
                .find(|r| r.symbol == symbol)
                .map(|r| r.name.to_string())
                .or_else(prefixed)
                .or_else(|| kind.clone())
                .unwrap_or_else(|| symbol.clone());
            let name = name.replace("degree ", "");
            let mut hint = match kind {
                Some(k) if k != name => format!("{k} ({name})"),
                _ => name,
            };
            // The other symbols it is written with, `€` for `EUR`, are in the
            // description too, so that a search for the sign finds the unit.
            if let Some(row) = reg.units().find(|r| r.symbol == symbol)
                && !row.alts.is_empty()
            {
                hint = format!("{hint} {}", row.alts.join(" "));
            }
            // The sector of the unit, for the buttons of the picker: metric
            // (nothing), `other` for a non-metric one, or `currency`.
            // A prefixed one, `kft`, goes with the unit it is a prefix of, and a
            // compound one, `ft.s^-1`, is non-metric if any of its parts is.
            let row_of = |sym: &str| {
                reg.units().find(|r| r.symbol == sym).or_else(|| {
                    ["k", "M", "G", "m", "u", "\u{b5}", "n", "c"]
                        .iter()
                        .find_map(|p| {
                            let rest = sym.strip_prefix(p)?;
                            reg.units().find(|r| r.symbol == rest)
                        })
                })
            };
            let mut sector = "";
            let parts = symbol
                .split(['.', '/', '*', '(', ')', '\u{b7}'])
                .map(|p| p.split('^').next().unwrap_or(p))
                .filter(|p| !p.is_empty() && !p.chars().all(|c| c.is_ascii_digit() || c == '-'));
            for part in parts {
                match row_of(part) {
                    Some(r) if r.currency => sector = "currency",
                    Some(r) if !r.metric && sector != "currency" => sector = "other",
                    _ => {}
                }
            }
            lines.push(format!("{group}\t{symbol}\t{hint}\t{sector}"));
        }
    }
    lines.join("\n")
}

#[cfg(test)]
mod relative_tests {
    use super::relative_path;
    use std::path::Path;

    #[test]
    fn a_path_is_made_relative_to_a_folder() {
        let rel = |f, d| relative_path(Path::new(f), Path::new(d));
        assert_eq!(rel("/a/b/data/x.csv", "/a/b"), Path::new("data/x.csv"));
        assert_eq!(rel("/a/data/x.csv", "/a/b"), Path::new("../data/x.csv"));
        assert_eq!(rel("/a/b/x.csv", "/a/b"), Path::new("x.csv"));
    }
}

#[cfg(test)]
mod unit_order_tests {
    use super::unit_lines;

    fn group(name: &str) -> Vec<(String, String)> {
        unit_lines()
            .lines()
            .filter_map(|l| {
                let mut f = l.split('\t');
                (f.next()? == name).then(|| {
                    let symbol = f.next().unwrap().to_string();
                    (symbol, f.next().unwrap_or("").to_string())
                })
            })
            .collect()
    }

    #[test]
    fn a_unit_describes_the_symbols_it_is_also_written_with() {
        let hint = |g: &str, s: &str| group(g).into_iter().find(|(u, _)| u == s).unwrap().1;
        assert!(
            hint("Europe", "EUR").contains('€'),
            "{}",
            hint("Europe", "EUR")
        );
        assert!(hint("Americas", "USD").contains('$'));
        assert!(hint("Asia-Pacific", "JPY").contains('¥'));
        assert!(hint("Asia-Pacific", "JPY").contains('￥'));
        // Not for a unit with only the one symbol.
        assert!(!hint("SI Base", "m").contains("  "));
    }

    #[test]
    fn units_go_in_the_order_of_the_menu() {
        let symbols = |g: &str| group(g).into_iter().map(|(s, _)| s).collect::<Vec<_>>();
        assert_eq!(symbols("SI Base"), ["m", "kg", "s", "A", "K", "mol", "cd"]);
        let contextual = symbols("Contextual");
        let at = |s: &str| contextual.iter().position(|x| x == s).unwrap();
        assert_eq!(at("rpm"), at("rev") + 1);
        // A unit is named for its kind where the registry has one for it.
        let radiation = group("Radiation");
        let hint = |s: &str| radiation.iter().find(|(u, _)| u == s).unwrap().1.clone();
        assert_eq!(hint("Ci"), "Radioactivity (curie)");
        assert_eq!(hint("Gy"), "Dose (gray)");
    }
}

#[cfg(test)]
mod save_tests {
    use super::{Outside, save_over};
    use std::path::PathBuf;

    /// A file of this test's own, holding `text`.
    fn file(name: &str, text: &str) -> PathBuf {
        let name = format!("omasheet-save-{name}-{}.omx", std::process::id());
        let path = std::env::temp_dir().join(name);
        std::fs::write(&path, text).unwrap();
        path
    }

    #[test]
    fn a_save_leaves_what_another_program_wrote() {
        let path = file("changed", "x := 2\n");
        let saved = save_over(&path, ["x := 1\n", ""], "x := 3\n");
        let on_disk = std::fs::read_to_string(&path).unwrap();
        std::fs::remove_file(&path).unwrap();
        assert_eq!(on_disk, "x := 2\n");
        assert_eq!(saved.unwrap_err(), Outside::Changed);
    }

    #[test]
    fn a_save_writes_over_what_it_knows() {
        let path = file("known", "x := 1\n");
        // As it was opened.
        save_over(&path, ["x := 1\n", ""], "x := 3\n")
            .unwrap()
            .unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "x := 3\n");
        // Changed by another program, and kept over.
        std::fs::write(&path, "x := 2\n").unwrap();
        save_over(&path, ["x := 3\n", "x := 2\n"], "x := 4\n")
            .unwrap()
            .unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "x := 4\n");
        // Already what is being saved, by another's hand.
        save_over(&path, ["x := 1\n", ""], "x := 4\n")
            .unwrap()
            .unwrap();
        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn a_save_forgets_what_was_kept_over_before_it() {
        let mut rust = super::FileRust {
            seen: "x := 2\n".to_string(),
            ..Default::default()
        };
        rust.set_saved("x := 3\n".to_string());
        assert!(rust.seen.is_empty());
    }

    #[test]
    fn a_save_does_not_bring_back_a_deleted_file() {
        let path = file("deleted", "x := 1\n");
        std::fs::remove_file(&path).unwrap();
        let saved = save_over(&path, ["x := 1\n", ""], "x := 3\n");
        assert_eq!(saved.unwrap_err(), Outside::Missing);
        assert!(!path.exists());
    }

    #[test]
    fn a_save_leaves_a_file_it_cannot_read() {
        let path = file("unreadable", "");
        std::fs::write(&path, b"\xff\xfe").unwrap();
        let saved = save_over(&path, ["x := 1\n", ""], "x := 3\n");
        let on_disk = std::fs::read(&path).unwrap();
        std::fs::remove_file(&path).unwrap();
        assert_eq!(saved.unwrap_err(), Outside::Unreadable);
        assert_eq!(on_disk, b"\xff\xfe");
    }
}
