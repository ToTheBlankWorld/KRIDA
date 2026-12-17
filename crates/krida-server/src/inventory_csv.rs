//! Inventory bulk import: CSV parsing and row validation.
//!
//! The import contract is deliberately the same field policy as manual
//! registration ([`crate::assets`]): a label is trimmed and bounded, a category
//! is one of the twelve the fleet reports, a serial is normalised by
//! [`krida_core::device::normalise_serial`] and placeholder serials are refused,
//! and a note is trimmed and bounded. Sharing those validators is what keeps a
//! spreadsheet import from accepting a unit the register dialog would reject.
//!
//! The parser is RFC 4180 over UTF-8: quoted fields may contain commas, doubled
//! quotes and line breaks, and both CRLF and LF terminate records. It is strict
//! where a spreadsheet is forgiving (a quote inside an unquoted field, text after
//! a closing quote, a wrong column count) because a silently shifted column is
//! how a note becomes a serial number.
//!
//! An export is a report, not a backup: it carries derived columns such as
//! `state`, `observation` and `registered_at`, and defuses leading formula
//! characters with a single quote. Import accepts only the five authorable
//! columns (`label`, `category`, `serial`, `notes`, `pc`) and stores text as
//! supplied; it does not strip the export's formula guard.

use std::collections::HashMap;

use crate::assets;
use crate::error::{ApiError, ApiResult};

/// Largest number of data rows one import may carry.
///
/// A bulk import is a file an operator reviews and fixes, not a migration path.
/// The request body is already capped at 512 KiB; this cap is the product limit
/// that gives the error message a number an operator can act on.
pub const MAX_IMPORT_ROWS: usize = 1_000;

/// Header-only template served for download.
pub const IMPORT_TEMPLATE: &str = "label,category,serial,notes,pc\n";

/// Columns the import accepts.
const IMPORT_COLUMNS: [&str; 5] = ["label", "category", "serial", "notes", "pc"];

/// Most row problems quoted back in one 400 message.
///
/// The full file is bounded by the request-body cap; this keeps the response a
/// message an operator can read rather than a dump of a thousand lines.
const MAX_REPORTED_PROBLEMS: usize = 20;

/// One validated data row, ready for the transactional writer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportDraft {
    /// Logical 1-based record number in the file (the header is row 1), used in
    /// error messages so the operator can find the offending line.
    pub row: usize,
    /// Trimmed, bounded label.
    pub label: String,
    /// Canonical category code.
    pub category: &'static str,
    /// Normalised serial, when the row carries one.
    pub serial: Option<String>,
    /// Trimmed note, when the row carries one.
    pub notes: Option<String>,
    /// Trimmed PC name from the `pc` column, when the row asks for assignment.
    pub pc_name: Option<String>,
}

/// One parsed CSV record.
struct Record {
    /// Logical 1-based record number, with the header as row 1.
    row: usize,
    fields: Vec<String>,
}

/// Builds the standard row-numbered import failure.
///
/// Every caller that rejects rows — the parser and the database checks alike —
/// goes through this one formatter so the error shape cannot drift between the
/// file-level and row-level checks.
pub(crate) fn invalid_rows(problems: Vec<String>) -> ApiError {
    debug_assert!(!problems.is_empty());
    let total = problems.len();
    let shown = total.min(MAX_REPORTED_PROBLEMS);
    let mut message = if total == 1 {
        String::from("The import could not be saved: ")
    } else {
        format!("The import could not be saved ({total} problems): ")
    };
    message.push_str(&problems[..shown].join(" "));
    if total > shown {
        message.push_str(&format!(" And {} more.", total - shown));
    }
    ApiError::invalid("invalid_import", message)
}

fn csv_error(row: usize, detail: impl AsRef<str>) -> ApiError {
    ApiError::invalid(
        "invalid_import",
        format!(
            "The CSV could not be read (row {row}): {}.",
            detail.as_ref()
        ),
    )
}

fn message_of(error: ApiError) -> String {
    match error {
        ApiError::Invalid { message, .. } => message,
        other => format!("{other:?}"),
    }
}

/// Parses RFC 4180 records from UTF-8 CSV text.
///
/// A trailing newline does not produce an extra empty record; a blank line in
/// the middle does produce a record of empty fields so later row numbers still
/// match what the operator sees in a spreadsheet. A leading UTF-8 BOM is
/// stripped because Excel writes one when saving CSV.
fn parse_records(input: &str) -> ApiResult<Vec<Record>> {
    let input = input.strip_prefix('\u{feff}').unwrap_or(input);
    let mut records = Vec::new();
    let mut fields: Vec<String> = Vec::new();
    let mut field = String::new();
    let mut in_quotes = false;
    let mut quote_closed = false;
    let mut field_started = false;
    let mut current_row = 1usize;
    let mut chars = input.chars().peekable();

    while let Some(ch) = chars.next() {
        if ch == '\0' {
            return Err(csv_error(current_row, "NUL characters are not allowed"));
        }
        if in_quotes {
            match ch {
                '"' => {
                    if chars.peek() == Some(&'"') {
                        chars.next();
                        field.push('"');
                    } else {
                        in_quotes = false;
                        quote_closed = true;
                    }
                }
                '\r' => {
                    if chars.peek() == Some(&'\n') {
                        chars.next();
                    }
                    field.push('\n');
                }
                '\n' => field.push('\n'),
                other => field.push(other),
            }
            continue;
        }
        if quote_closed {
            match ch {
                ',' => {
                    fields.push(std::mem::take(&mut field));
                    quote_closed = false;
                    field_started = false;
                }
                '\r' | '\n' => {
                    if ch == '\r' && chars.peek() == Some(&'\n') {
                        chars.next();
                    }
                    fields.push(std::mem::take(&mut field));
                    records.push(Record {
                        row: current_row,
                        fields: std::mem::take(&mut fields),
                    });
                    current_row += 1;
                    quote_closed = false;
                    field_started = false;
                }
                other => {
                    return Err(csv_error(
                        current_row,
                        format!("unexpected character {other:?} after a closing quote"),
                    ));
                }
            }
            continue;
        }
        match ch {
            '"' => {
                if field_started {
                    return Err(csv_error(
                        current_row,
                        "a quote may only open a field, not appear inside an unquoted one",
                    ));
                }
                in_quotes = true;
                field_started = true;
            }
            ',' => {
                fields.push(std::mem::take(&mut field));
                field_started = false;
            }
            '\r' | '\n' => {
                if ch == '\r' && chars.peek() == Some(&'\n') {
                    chars.next();
                }
                fields.push(std::mem::take(&mut field));
                records.push(Record {
                    row: current_row,
                    fields: std::mem::take(&mut fields),
                });
                current_row += 1;
                field_started = false;
            }
            other => {
                field.push(other);
                field_started = true;
            }
        }
    }

    if in_quotes {
        return Err(csv_error(current_row, "a quoted field is not closed"));
    }
    if field_started || quote_closed || !field.is_empty() || !fields.is_empty() {
        fields.push(field);
        records.push(Record {
            row: current_row,
            fields,
        });
    }
    Ok(records)
}

fn is_blank(record: &Record) -> bool {
    record.fields.iter().all(|field| field.trim().is_empty())
}

fn column_index(names: &[String], wanted: &str) -> Option<usize> {
    names.iter().position(|name| name == wanted)
}

/// Parses and validates an import file.
///
/// # Errors
///
/// Returns `400 invalid_import` for malformed CSV, an unusable header, or any
/// row that fails the register's field policy or repeats a serial within the
/// file. Returns `400 too_many_rows` above [`MAX_IMPORT_ROWS`].
pub fn parse_import(input: &str) -> ApiResult<Vec<ImportDraft>> {
    let records = parse_records(input)?;
    let Some(header) = records.first() else {
        return Err(ApiError::invalid(
            "invalid_import",
            "The file is empty. Expected a CSV header with label and category.",
        ));
    };

    let names: Vec<String> = header
        .fields
        .iter()
        .map(|field| field.trim().to_ascii_lowercase())
        .collect();
    for (index, name) in names.iter().enumerate() {
        if name.is_empty() {
            return Err(ApiError::invalid(
                "invalid_import",
                format!(
                    "Column {} of the header has no name. Supported columns are label, category, serial, notes and pc.",
                    index + 1
                ),
            ));
        }
        if !IMPORT_COLUMNS.contains(&name.as_str()) {
            let mut shown: String = name.chars().take(40).collect();
            if name.chars().count() > 40 {
                shown.push('…');
            }
            return Err(ApiError::invalid(
                "invalid_import",
                format!(
                    "Unknown column {shown:?}. Supported columns are label, category, serial, notes and pc."
                ),
            ));
        }
        if names[..index].contains(name) {
            return Err(ApiError::invalid(
                "invalid_import",
                format!("The header repeats the {name:?} column."),
            ));
        }
    }

    let missing: Vec<&str> = ["label", "category"]
        .into_iter()
        .filter(|wanted| column_index(&names, wanted).is_none())
        .collect();
    if !missing.is_empty() {
        let message = if missing.len() == 2 {
            String::from("The header must include the label and category columns.")
        } else {
            format!(
                "The header is missing the required {:?} column.",
                missing[0]
            )
        };
        return Err(ApiError::invalid("invalid_import", message));
    }

    let label_index = column_index(&names, "label");
    let category_index = column_index(&names, "category");
    let serial_index = column_index(&names, "serial");
    let notes_index = column_index(&names, "notes");
    let pc_index = column_index(&names, "pc");

    let data: Vec<&Record> = records.iter().skip(1).filter(|r| !is_blank(r)).collect();
    if data.len() > MAX_IMPORT_ROWS {
        return Err(ApiError::invalid(
            "too_many_rows",
            format!(
                "An import may contain at most {MAX_IMPORT_ROWS} rows; split the file and try again."
            ),
        ));
    }
    if data.is_empty() {
        return Err(ApiError::invalid(
            "invalid_import",
            "The file has a header but no data rows to import.",
        ));
    }

    let mut drafts = Vec::with_capacity(data.len());
    let mut problems = Vec::new();
    let mut seen_serials: HashMap<String, usize> = HashMap::new();

    for record in data {
        let row = record.row;
        if record.fields.len() != names.len() {
            problems.push(format!(
                "row {row}: expected {} columns but found {}.",
                names.len(),
                record.fields.len()
            ));
            continue;
        }
        let field = |index: Option<usize>| index.map_or("", |at| record.fields[at].as_str());

        let label = match assets::check_label(field(label_index)) {
            Ok(value) => Some(value),
            Err(error) => {
                problems.push(format!("row {row}: {}", message_of(error)));
                None
            }
        };
        let category = match assets::check_category(field(category_index)) {
            Ok(value) => Some(value),
            Err(error) => {
                problems.push(format!("row {row}: {}", message_of(error)));
                None
            }
        };
        let serial = match assets::check_serial(Some(field(serial_index))) {
            Ok(value) => {
                if let Some(serial) = value.as_deref() {
                    let key = serial.to_ascii_lowercase();
                    if let Some(first_row) = seen_serials.get(&key) {
                        let mut shown: String = serial.chars().take(80).collect();
                        if serial.chars().count() > 80 {
                            shown.push('…');
                        }
                        problems.push(format!(
                            "row {row}: serial {shown:?} appears more than once in this file (first on row {first_row})."
                        ));
                    } else {
                        seen_serials.insert(key, row);
                    }
                }
                Some(value)
            }
            Err(error) => {
                problems.push(format!("row {row}: {}", message_of(error)));
                None
            }
        };
        let notes = match assets::check_notes(Some(field(notes_index))) {
            Ok(value) => Some(value),
            Err(error) => {
                problems.push(format!("row {row}: {}", message_of(error)));
                None
            }
        };
        let pc_name = {
            let raw = field(pc_index).trim();
            if raw.is_empty() {
                None
            } else {
                Some(raw.to_owned())
            }
        };

        if let (Some(label), Some(category), Some(serial), Some(notes)) =
            (label, category, serial, notes)
        {
            drafts.push(ImportDraft {
                row,
                label,
                category,
                serial,
                notes,
                pc_name,
            });
        }
    }

    if !problems.is_empty() {
        return Err(invalid_rows(problems));
    }
    Ok(drafts)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn invalid_code(error: &ApiError) -> &'static str {
        match error {
            ApiError::Invalid { code, .. } => code,
            other => panic!("expected a validation error, got {other:?}"),
        }
    }

    fn invalid_message(error: &ApiError) -> String {
        match error {
            ApiError::Invalid { message, .. } => message.clone(),
            other => panic!("expected a validation error, got {other:?}"),
        }
    }

    #[test]
    fn the_template_is_accepted_as_a_header() {
        let records = parse_records(IMPORT_TEMPLATE).expect("template parses");
        assert_eq!(records.len(), 1);
        assert_eq!(
            records[0].fields,
            vec!["label", "category", "serial", "notes", "pc"]
        );
        let error = parse_import(IMPORT_TEMPLATE).expect_err("header only is not an import");
        assert_eq!(invalid_code(&error), "invalid_import");
    }

    #[test]
    fn a_bom_crlf_quoted_and_blank_row_file_parses() {
        let input = concat!(
            "\u{feff}Label,Category,Serial,Notes,PC\r\n",
            "\"KB, 01\",keyboard,kb 01,\"line one\r\nline \"\"two\"\"\",Desk-1\r\n",
            "\r\n",
            "MS-02,mouse,,,desk-1\r\n",
        );
        let drafts = parse_import(input).expect("valid file");
        assert_eq!(drafts.len(), 2);
        assert_eq!(drafts[0].row, 2);
        assert_eq!(drafts[0].label, "KB, 01");
        assert_eq!(drafts[0].category, "keyboard");
        assert_eq!(drafts[0].serial.as_deref(), Some("KB01"));
        assert_eq!(drafts[0].notes.as_deref(), Some("line one\nline \"two\""));
        assert_eq!(drafts[0].pc_name.as_deref(), Some("Desk-1"));
        assert_eq!(drafts[1].row, 4);
        assert_eq!(drafts[1].serial, None);
        assert_eq!(drafts[1].notes, None);
        assert_eq!(drafts[1].pc_name.as_deref(), Some("desk-1"));
    }

    #[test]
    fn optional_columns_may_be_omitted_and_other_orders_work() {
        let drafts = parse_import("pc,label,category\nPC-1,KB-01,keyboard\n").expect("valid");
        assert_eq!(drafts[0].pc_name.as_deref(), Some("PC-1"));
        let drafts = parse_import("label,category\nKB-01,keyboard\n").expect("valid");
        assert_eq!(drafts[0].serial, None);
    }

    #[test]
    fn malformed_quotes_and_nul_are_rejected_with_the_record() {
        let err = parse_import("label,category\n\"KB,keyboard\n").expect_err("unclosed");
        assert_eq!(invalid_code(&err), "invalid_import");
        assert!(invalid_message(&err).contains("row 2"), "{err:?}");

        let err = parse_import("label,category\nK\"B,keyboard\n").expect_err("inner quote");
        assert!(invalid_message(&err).contains("row 2"));

        let err = parse_import("label,category\n\"KB\"x,keyboard\n").expect_err("after quote");
        assert!(invalid_message(&err).contains("row 2"));

        let err = parse_import("label,category\nKB\0,keyboard\n").expect_err("nul");
        assert!(invalid_message(&err).contains("row 2"));
    }

    #[test]
    fn header_problems_are_specific() {
        let err = parse_import("").expect_err("empty");
        assert_eq!(invalid_code(&err), "invalid_import");

        let err = parse_import("label,serial\nKB-1,X1\n").expect_err("missing category");
        assert!(invalid_message(&err).contains("category"), "{err:?}");

        let err = parse_import("serial,notes\nX1,a\n").expect_err("missing both");
        assert!(invalid_message(&err).contains("label and category"));

        let err = parse_import("label,category,state\nKB-1,keyboard,in_stock\n")
            .expect_err("unknown column");
        assert!(invalid_message(&err).contains("Unknown column \"state\""));

        let err = parse_import("label,category,label\nKB-1,keyboard,KB-2\n").expect_err("repeat");
        assert!(invalid_message(&err).contains("repeats"), "{err:?}");

        let err = parse_import("label,category,\nKB-1,keyboard,x\n").expect_err("blank header");
        assert!(invalid_message(&err).contains("no name"));
    }

    #[test]
    fn row_validation_reuses_the_register_policy_and_numbers_rows() {
        let err = parse_import(concat!(
            "label,category,serial,notes,pc\n",
            "KB-1,teapot,,,\n",
            "MS-1,mouse,N/A,,\n",
            ",keyboard,,,\n",
        ))
        .expect_err("three bad rows");
        let message = invalid_message(&err);
        assert!(message.contains("row 2"), "{message}");
        assert!(message.contains("category"), "{message}");
        assert!(message.contains("row 3"), "{message}");
        assert!(message.contains("serial"), "{message}");
        assert!(message.contains("row 4"), "{message}");
    }

    #[test]
    fn a_wrong_column_count_is_a_row_error() {
        let err = parse_import("label,category\nKB-1,keyboard,extra\n").expect_err("columns");
        assert!(invalid_message(&err).contains("row 2: expected 2 columns but found 3"));
    }

    #[test]
    fn duplicate_serials_in_file_are_refused_case_insensitively() {
        let err = parse_import(concat!(
            "label,category,serial\n",
            "KB-1,keyboard,ABC-1\n",
            "KB-2,keyboard,abc-1\n",
        ))
        .expect_err("duplicate serial");
        let message = invalid_message(&err);
        assert!(message.contains("row 3"), "{message}");
        assert!(message.contains("first on row 2"), "{message}");
    }

    #[test]
    fn row_limit_is_enforced_before_any_validation() {
        let mut body = String::from("label,category\n");
        for n in 0..=MAX_IMPORT_ROWS {
            body.push_str(&format!("KB-{n},keyboard\n"));
        }
        let err = parse_import(&body).expect_err("too many rows");
        assert_eq!(invalid_code(&err), "too_many_rows");
        assert!(invalid_message(&err).contains("1000"));
    }

    #[test]
    fn blank_lines_do_not_count_as_rows_or_hide_numbering() {
        let mut body = String::from("label,category\n\n");
        for n in 0..MAX_IMPORT_ROWS {
            body.push_str(&format!("KB-{n},keyboard\n"));
        }
        let drafts = parse_import(&body).expect("at the cap");
        assert_eq!(drafts.len(), MAX_IMPORT_ROWS);
        assert_eq!(drafts[0].row, 3);
    }

    #[test]
    fn many_problems_are_capped_in_the_message() {
        let mut body = String::from("label,category\n");
        for _ in 0..30 {
            body.push_str(",keyboard\n");
        }
        let message = invalid_message(&parse_import(&body).expect_err("bad rows"));
        assert!(message.contains("(30 problems)"), "{message}");
        assert!(message.contains("And 10 more."), "{message}");
    }

    #[test]
    fn a_header_only_or_blank_file_says_there_are_no_data_rows() {
        let err = parse_import("label,category\n\n  \n").expect_err("no rows");
        assert!(invalid_message(&err).contains("no data rows"));
    }
}
