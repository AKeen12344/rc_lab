//! Just enough CSV for problem files, with no extra dependency.
//!
//! Reading is forgiving, because these files get opened and saved by Excel, Numbers, Google
//! Sheets and text editors:
//!   * a UTF-8 or UTF-16 byte-order mark is skipped (see [`decode`] for the bytes);
//!   * the delimiter may be a comma, a semicolon (Excel in many countries) or a tab;
//!   * quoted cells may hold commas, doubled quotes and line breaks;
//!   * `\n`, `\r\n` and `\r` all end a row, and blank rows are skipped.
//!
//! Writing starts with a byte-order mark, which is what makes Excel show Ω and µ correctly,
//! and ends rows with `\r\n`.

/// One non-blank row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Record {
    /// Where the row starts in the file, counting from 1, for error messages.
    pub line: usize,
    pub cells: Vec<String>,
}

/// Turn a file's bytes into text. UTF-8 (with or without a byte-order mark) and UTF-16 (what
/// Excel calls "Unicode Text") are read as they are. Anything else is taken to be Windows-1252,
/// which is what Excel's plain "CSV (Comma delimited)" writes on Windows: µ survives, and Ω
/// arrives as `?` (the units column forgives that).
pub fn decode(bytes: &[u8]) -> String {
    if let Some(rest) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        return utf16(rest, u16::from_le_bytes);
    }
    if let Some(rest) = bytes.strip_prefix(&[0xFE, 0xFF]) {
        return utf16(rest, u16::from_be_bytes);
    }
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    match std::str::from_utf8(bytes) {
        Ok(text) => text.to_owned(),
        Err(_) => bytes.iter().map(|&b| windows_1252(b)).collect(),
    }
}

fn utf16(bytes: &[u8], word: fn([u8; 2]) -> u16) -> String {
    let words: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|p| word(*p))
        .collect();
    String::from_utf16_lossy(&words)
}

fn windows_1252(b: u8) -> char {
    const HIGH: [char; 32] = [
        '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8D}', 'Ž',
        '\u{8F}', '\u{90}', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9D}',
        'ž', 'Ÿ',
    ];
    match b {
        0x80..=0x9F => HIGH[(b - 0x80) as usize],
        _ => b as char, // ASCII, and 0xA0..=0xFF are the same as Unicode (Latin-1)
    }
}

/// Comma, semicolon or tab: whichever the first row uses most (a comma if it uses none).
/// A first line of `sep=;`, which Excel understands, names the delimiter outright.
fn sniff_delimiter(text: &str) -> char {
    let mut lines = text
        .lines()
        .filter(|l| !l.trim().is_empty() && !l.trim_start().starts_with('#'));
    let Some(mut first) = lines.next() else {
        return ',';
    };
    if let Some(hint) = first.trim().to_ascii_lowercase().strip_prefix("sep=") {
        if let Some(c) = hint.chars().next() {
            return c;
        }
    }
    if first.trim().to_ascii_lowercase().starts_with("sep=") {
        first = lines.next().unwrap_or("");
    }
    let mut counts = [(',', 0usize), (';', 0), ('\t', 0)];
    let mut quoted = false;
    for c in first.chars() {
        match c {
            '"' => quoted = !quoted,
            _ if !quoted => {
                if let Some(slot) = counts.iter_mut().find(|(d, _)| *d == c) {
                    slot.1 += 1;
                }
            }
            _ => {}
        }
    }
    // `max_by_key` keeps the last of equal maxima, so walk the list backwards to prefer ','.
    counts
        .iter()
        .rev()
        .max_by_key(|(_, n)| *n)
        .filter(|(_, n)| *n > 0)
        .map_or(',', |(d, _)| *d)
}

pub fn parse(text: &str) -> Result<Vec<Record>, String> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let delimiter = sniff_delimiter(text);

    let mut records: Vec<Record> = Vec::new();
    let mut cells: Vec<String> = Vec::new();
    let mut cell = String::new();
    let mut quoted = false; // inside a "..." section
    let (mut line, mut start) = (1usize, 1usize);

    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if quoted {
            match c {
                '"' if chars.peek() == Some(&'"') => {
                    cell.push('"');
                    chars.next();
                }
                '"' => quoted = false,
                '\n' => {
                    line += 1;
                    cell.push('\n');
                }
                _ => cell.push(c),
            }
            continue;
        }
        match c {
            // A quote that opens a cell starts a quoted section; a stray one stays as text.
            '"' if cell.trim().is_empty() => {
                cell.clear();
                quoted = true;
            }
            c if c == delimiter => cells.push(std::mem::take(&mut cell).trim().to_owned()),
            '\r' | '\n' => {
                if c == '\r' && chars.peek() == Some(&'\n') {
                    chars.next();
                }
                cells.push(std::mem::take(&mut cell).trim().to_owned());
                end_row(&mut records, &mut cells, start);
                line += 1;
                start = line;
            }
            _ => cell.push(c),
        }
    }
    if quoted {
        return Err(format!(
            "Row {start}: a quoted cell is never closed (a \" is missing)."
        ));
    }
    cells.push(cell.trim().to_owned());
    end_row(&mut records, &mut cells, start);

    // Excel's `sep=;` hint is not data.
    if records
        .first()
        .is_some_and(|r| r.cells[0].to_ascii_lowercase().starts_with("sep="))
    {
        records.remove(0);
    }
    Ok(records)
}

fn end_row(records: &mut Vec<Record>, cells: &mut Vec<String>, line: usize) {
    let row = std::mem::take(cells);
    if row.iter().any(|c| !c.is_empty()) {
        records.push(Record { line, cells: row });
    }
}

fn quote(cell: &str) -> String {
    if cell.contains([',', '"', '\n', '\r']) || cell != cell.trim() {
        format!("\"{}\"", cell.replace('"', "\"\""))
    } else {
        cell.to_owned()
    }
}

/// An empty row (`vec![]`) writes a blank line, which spreadsheets show as a gap.
pub fn write(rows: &[Vec<String>]) -> String {
    let mut out = String::from('\u{feff}');
    for row in rows {
        let line: Vec<String> = row.iter().map(|c| quote(c)).collect();
        out.push_str(&line.join(","));
        out.push_str("\r\n");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cells(text: &str) -> Vec<Vec<String>> {
        parse(text).unwrap().into_iter().map(|r| r.cells).collect()
    }

    fn row(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn plain_rows_in_any_line_ending() {
        let expect = vec![row(&["a", "b"]), row(&["c", "d"])];
        assert_eq!(cells("a,b\nc,d\n"), expect);
        assert_eq!(cells("a,b\r\nc,d\r\n"), expect);
        assert_eq!(cells("a,b\rc,d"), expect);
        assert_eq!(cells("a,b\nc,d"), expect); // no final newline
    }

    #[test]
    fn quotes_hold_commas_quotes_and_line_breaks() {
        let rows = cells("\"a,b\",\"say \"\"hi\"\"\",\"two\nlines\"\nx,y,z");
        assert_eq!(rows[0], row(&["a,b", "say \"hi\"", "two\nlines"]));
        assert_eq!(rows[1], row(&["x", "y", "z"]));
    }

    #[test]
    fn rows_know_their_line_even_after_a_multiline_cell() {
        let r = parse("a\n\"x\ny\"\nb").unwrap();
        assert_eq!(r.iter().map(|r| r.line).collect::<Vec<_>>(), [1, 2, 4]);
    }

    #[test]
    fn blank_rows_are_skipped_and_spaces_trimmed() {
        let r = parse("a , b\n\n  \n,\nc,d\n").unwrap();
        assert_eq!(r.len(), 2);
        assert_eq!(r[0].cells, row(&["a", "b"]));
        assert_eq!(r[1].line, 5);
    }

    #[test]
    fn empty_cells_are_kept_in_place() {
        assert_eq!(
            cells("a,,c\n,b,"),
            vec![row(&["a", "", "c"]), row(&["", "b", ""])]
        );
    }

    #[test]
    fn semicolons_and_tabs_are_understood() {
        assert_eq!(
            cells("a;b;c\n1;2;3"),
            vec![row(&["a", "b", "c"]), row(&["1", "2", "3"])]
        );
        assert_eq!(
            cells("a\tb\n1\t2"),
            vec![row(&["a", "b"]), row(&["1", "2"])]
        );
        assert_eq!(
            cells("sep=;\na;b\n1;2"),
            vec![row(&["a", "b"]), row(&["1", "2"])]
        );
        // A delimiter inside quotes is not counted when guessing.
        assert_eq!(
            cells("\"a;b\",c\n1,2"),
            vec![row(&["a;b", "c"]), row(&["1", "2"])]
        );
        // Decimal commas in a semicolon file stay inside their cell.
        assert_eq!(
            cells("a;b\n1,5;2"),
            vec![row(&["a", "b"]), row(&["1,5", "2"])]
        );
    }

    #[test]
    fn a_byte_order_mark_is_ignored() {
        assert_eq!(cells("\u{feff}a,b"), vec![row(&["a", "b"])]);
    }

    #[test]
    fn an_unclosed_quote_is_reported_with_its_row() {
        let e = parse("a,b\n1,\"oops\n2,3").unwrap_err();
        assert!(e.starts_with("Row 2:"), "{e}");
    }

    #[test]
    fn writing_quotes_only_when_needed_and_starts_with_a_bom() {
        let out = write(&[
            row(&["a", "b,c", "say \"x\"", " pad "]),
            vec![],
            row(&["z"]),
        ]);
        assert_eq!(
            out,
            "\u{feff}a,\"b,c\",\"say \"\"x\"\"\",\" pad \"\r\n\r\nz\r\n"
        );
    }

    #[test]
    fn what_is_written_can_be_read_back() {
        let rows = vec![
            row(&["Problem", "Item", "Note"]),
            row(&["1", "R", "4.7 kΩ, \"nominal\""]),
            row(&["2", "two", "line\nbreak"]),
        ];
        assert_eq!(cells(&write(&rows)), rows);
    }

    #[test]
    fn decoding_handles_excels_encodings() {
        assert_eq!(decode("kΩ µF".as_bytes()), "kΩ µF");
        assert_eq!(decode(&[0xEF, 0xBB, 0xBF, b'a']), "a");
        // UTF-16 little and big endian, with a byte-order mark.
        assert_eq!(
            decode(&[0xFF, 0xFE, b'a', 0, 0xA9, 0x03]),
            "aω".replace('ω', "\u{3A9}")
        );
        assert_eq!(decode(&[0xFE, 0xFF, 0, b'a', 0x03, 0xA9]), "a\u{3A9}");
        // Windows-1252: 0xB5 is µ, 0x80 is €, and an Ω saved as plain `?` stays a `?`.
        assert_eq!(decode(&[b'1', 0xB5, b'F', 0x80, b'?']), "1µF€?");
    }
}
