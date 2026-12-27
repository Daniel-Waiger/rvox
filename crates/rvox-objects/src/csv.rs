//! The object table as CSV text.

use rvox_core::{BorderNote, Error, ObjectRecord, ObjectState, Result, VoxelBox};
use std::fmt::Write as _;
use std::path::Path;

const HEADER: [&str; 27] = [
    "id",
    "class",
    "state",
    "voxels",
    "volume_um3",
    "bbox_x",
    "bbox_y",
    "bbox_z",
    "bbox_nx",
    "bbox_ny",
    "bbox_nz",
    "centroid_vox_x",
    "centroid_vox_y",
    "centroid_vox_z",
    "centroid_um_x",
    "centroid_um_y",
    "centroid_um_z",
    "equiv_diameter_um",
    "sphericity",
    "elongation",
    "mean",
    "min",
    "max",
    "confidence",
    "count",
    "region",
    "border",
];

/// Columns of a table written before the `border` column existed. It still loads.
const OLD_COLUMNS: usize = HEADER.len() - 1;

const STATES: [(ObjectState, &str); 5] = [
    (ObjectState::Found, "found"),
    (ObjectState::Picked, "picked"),
    (ObjectState::NeedsReview, "needs_review"),
    (ObjectState::Accepted, "accepted"),
    (ObjectState::Rejected, "rejected"),
];

const BORDERS: [(BorderNote, &str); 4] = [
    (BorderNote::Inside, "inside"),
    (BorderNote::NearBorder, "near_border"),
    (BorderNote::Reprocessed, "reprocessed"),
    (BorderNote::Piece, "piece"),
];

/// A text field, quoted when it holds a comma, a quote or a line break.
fn text_field(s: &str) -> String {
    if s.contains([',', '"', '\n', '\r']) { format!("\"{}\"", s.replace('"', "\"\"")) } else { s.to_string() }
}

/// Header plus one row per object. Numbers use `.` as the decimal point and are written with
/// as many digits as needed to read back exactly.
pub fn objects_to_csv(objects: &[ObjectRecord]) -> String {
    objects_to_csv_with(objects, &[])
}

/// [`objects_to_csv`] with more columns at the end that hold the same value in every row,
/// for example the limits that made the classes. `columns` are (name, value). Such a table is
/// for other programs: [`objects_from_csv`] does not read it.
pub fn objects_to_csv_with(objects: &[ObjectRecord], columns: &[(&str, String)]) -> String {
    let mut out = HEADER.join(",");
    let mut tail = String::new();
    for (name, value) in columns {
        out.push(',');
        out.push_str(&text_field(name));
        tail.push(',');
        tail.push_str(&text_field(value));
    }
    out.push('\n');
    for o in objects {
        let state = STATES.iter().find(|s| s.0 == o.state).map_or("found", |s| s.1);
        let (b, v, u) = (o.bbox, o.centroid_vox, o.centroid_um);
        let border = BORDERS.iter().find(|s| s.0 == o.border).map_or("inside", |s| s.1);
        // Writing to a String cannot fail.
        let _ = writeln!(
            out,
            "{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{}{tail}",
            o.id,
            text_field(&o.class),
            state,
            o.voxels,
            o.volume_um3,
            b.origin[0],
            b.origin[1],
            b.origin[2],
            b.size[0],
            b.size[1],
            b.size[2],
            v[0],
            v[1],
            v[2],
            u[0],
            u[1],
            u[2],
            o.equiv_diameter_um,
            o.sphericity,
            o.elongation,
            o.mean,
            o.min,
            o.max,
            o.confidence,
            o.count,
            text_field(&o.region),
            border,
        );
    }
    out
}

/// Split CSV text into rows of fields; quoted fields may hold commas, quotes and line breaks.
fn parse_rows(text: &str) -> Result<Vec<Vec<String>>> {
    let mut rows = Vec::new();
    let mut row: Vec<String> = Vec::new();
    let mut field = String::new();
    let mut quoted = false;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if quoted {
            if c != '"' {
                field.push(c);
            } else if chars.peek() == Some(&'"') {
                chars.next();
                field.push('"');
            } else {
                quoted = false;
            }
            continue;
        }
        match c {
            '"' if field.is_empty() => quoted = true,
            ',' => row.push(std::mem::take(&mut field)),
            '\r' if chars.peek() == Some(&'\n') => {}
            '\n' => {
                row.push(std::mem::take(&mut field));
                rows.push(std::mem::take(&mut row));
            }
            _ => field.push(c),
        }
    }
    if quoted {
        return Err(Error::invalid("object table: a quoted field is not closed"));
    }
    if !field.is_empty() || !row.is_empty() {
        row.push(field);
        rows.push(row);
    }
    // Empty lines (for example at the end of the file) carry nothing.
    rows.retain(|r| !(r.len() == 1 && r[0].is_empty()));
    Ok(rows)
}

/// One row. `columns` is the number of columns of the header of this table.
fn record(f: &[String], row: usize, columns: usize) -> Result<ObjectRecord> {
    fn num<T: std::str::FromStr>(f: &[String], i: usize, row: usize) -> Result<T> {
        f[i].trim()
            .parse()
            .map_err(|_| Error::invalid(format!("object table row {row}, column {}: bad number {:?}", HEADER[i], f[i])))
    }
    if f.len() != columns {
        return Err(Error::invalid(format!("object table row {row}: {} columns, expected {columns}", f.len())));
    }
    let border = match f.get(OLD_COLUMNS) {
        None => BorderNote::Inside,
        Some(text) => BORDERS
            .iter()
            .find(|s| s.1 == text)
            .map(|s| s.0)
            .ok_or_else(|| Error::invalid(format!("object table row {row}: unknown border note {text:?}")))?,
    };
    let state = STATES
        .iter()
        .find(|s| s.1 == f[2])
        .map(|s| s.0)
        .ok_or_else(|| Error::invalid(format!("object table row {row}: unknown state {:?}", f[2])))?;
    let three = |i: usize| -> Result<[f64; 3]> { Ok([num(f, i, row)?, num(f, i + 1, row)?, num(f, i + 2, row)?]) };
    let ints = |i: usize| -> Result<[u32; 3]> { Ok([num(f, i, row)?, num(f, i + 1, row)?, num(f, i + 2, row)?]) };
    Ok(ObjectRecord {
        id: num(f, 0, row)?,
        class: f[1].clone(),
        state,
        voxels: num(f, 3, row)?,
        volume_um3: num(f, 4, row)?,
        bbox: VoxelBox::new(ints(5)?, ints(8)?),
        centroid_vox: three(11)?,
        centroid_um: three(14)?,
        equiv_diameter_um: num(f, 17, row)?,
        sphericity: num(f, 18, row)?,
        elongation: num(f, 19, row)?,
        mean: num(f, 20, row)?,
        min: num(f, 21, row)?,
        max: num(f, 22, row)?,
        confidence: num(f, 23, row)?,
        count: num(f, 24, row)?,
        region: f[25].clone(),
        border,
    })
}

/// Reads what [`objects_to_csv`] wrote. A table without the `border` column (written by an
/// older version) loads with [`BorderNote::Inside`]. A different header, a wrong number of
/// columns, an unknown state or border note, or a bad number is an error.
pub fn objects_from_csv(text: &str) -> Result<Vec<ObjectRecord>> {
    let rows = parse_rows(text.strip_prefix('\u{feff}').unwrap_or(text))?;
    let Some((header, rows)) = rows.split_first() else {
        return Err(Error::invalid("object table is empty (no header line)"));
    };
    let columns = header.len();
    if !(columns == HEADER.len() || columns == OLD_COLUMNS) || header.iter().ne(HEADER[..columns].iter()) {
        return Err(Error::invalid("object table has an unexpected header line"));
    }
    rows.iter().enumerate().map(|(i, r)| record(r, i + 1, columns)).collect()
}

/// Write the table to a file. The text goes to a temporary file next to it first, so that a
/// failed write does not destroy an older table.
pub fn save_objects_csv(path: &Path, objects: &[ObjectRecord]) -> Result<()> {
    let mut name = path.file_name().ok_or_else(|| Error::invalid(format!("not a file path: {path:?}")))?.to_os_string();
    name.push(".tmp");
    let tmp = path.with_file_name(name);
    std::fs::write(&tmp, objects_to_csv(objects)).map_err(|e| Error::io(&tmp, e))?;
    std::fs::rename(&tmp, path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        Error::io(path, e)
    })
}

/// Read a table written by [`save_objects_csv`].
pub fn load_objects_csv(path: &Path) -> Result<Vec<ObjectRecord>> {
    let text = std::fs::read_to_string(path).map_err(|e| Error::io(path, e))?;
    objects_from_csv(&text)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table() -> Vec<ObjectRecord> {
        let a = ObjectRecord {
            id: 1,
            class: "particle, \"small\"\nsecond line".into(),
            state: ObjectState::NeedsReview,
            voxels: u64::MAX,
            volume_um3: 1.0 / 3.0,
            bbox: VoxelBox::new([1, 2, 3], [4, 5, u32::MAX]),
            centroid_vox: [0.1, -2.5e-300, 1.7976931348623157e308],
            centroid_um: [f64::MIN_POSITIVE, 123456.789, 2.0 / 7.0],
            equiv_diameter_um: 20.000000000000004,
            sphericity: 0.9999999999999999,
            elongation: f64::INFINITY,
            mean: 1234.5678,
            min: 0,
            max: 65535,
            confidence: 0.625,
            count: 3,
            region: " left, upper ".into(),
            border: BorderNote::Reprocessed,
        };
        let mut all = vec![a.clone()];
        for (i, (state, _)) in STATES.iter().enumerate() {
            all.push(ObjectRecord { id: i as u32 + 2, state: *state, class: String::new(), region: String::new(), ..a.clone() });
        }
        all
    }

    #[test]
    fn round_trip() {
        let t = table();
        let text = objects_to_csv(&t);
        assert!(text.starts_with("id,class,state,voxels,volume_um3,bbox_x,"));
        assert!(text.contains("\"particle, \"\"small\"\"\nsecond line\",needs_review,"));
        assert!(text.contains("\" left, upper \"") && text.contains(",0.625,3,"));
        assert_eq!(objects_from_csv(&text).unwrap(), t);
        // A table re-saved by another program: byte order mark and Windows line ends.
        let plain = &t[1..];
        let other = format!("\u{feff}{}", objects_to_csv(plain).replace('\n', "\r\n"));
        assert_eq!(objects_from_csv(&other).unwrap(), plain);
        assert!(objects_from_csv(&objects_to_csv(&[])).unwrap().is_empty());
    }

    #[test]
    fn border_notes_and_old_tables() {
        let mut t: Vec<ObjectRecord> = Vec::new();
        for (i, (border, name)) in BORDERS.iter().enumerate() {
            let o = ObjectRecord { id: i as u32 + 1, border: *border, ..table()[1].clone() };
            let text = objects_to_csv(std::slice::from_ref(&o));
            assert!(text.lines().next().unwrap().ends_with(",region,border"));
            assert!(text.trim_end().ends_with(name), "{text}");
            t.push(o);
        }
        assert_eq!(objects_from_csv(&objects_to_csv(&t)).unwrap(), t);
        // A table of an older version: no border column.
        let plain = ObjectRecord { border: BorderNote::Inside, class: "particle".into(), ..table()[1].clone() };
        let new = objects_to_csv(std::slice::from_ref(&plain));
        let old = new.replace(",region,border", ",region").replace(",inside\n", "\n");
        assert_ne!(old, new);
        assert_eq!(objects_from_csv(&old).unwrap(), std::slice::from_ref(&plain));
        // The number of columns of a row must match the header of its own table.
        assert!(objects_from_csv(&new.replace(",region,border", ",region")).is_err());
        assert!(objects_from_csv(&new.replace(",inside\n", "\n")).is_err());
        assert!(objects_from_csv(&new.replace(",inside", ",outside")).is_err());
    }

    #[test]
    fn not_a_number_survives() {
        let mut o = table().remove(1);
        o.mean = f64::NAN;
        o.confidence = f32::NAN;
        let back = objects_from_csv(&objects_to_csv(&[o])).unwrap();
        assert!(back[0].mean.is_nan() && back[0].confidence.is_nan());
    }

    #[test]
    fn bad_text() {
        let good = objects_to_csv(&table()[1..2]);
        for bad in [
            String::new(),
            "a,b,c\n".to_string(),
            good.replace(",found,", ",lost,"),
            good.replace("0.625", "x"),
            good.replace(",65535,", ",-1,"),
            format!("{good}1,2,3\n"),
            format!("{good}\"open"),
        ] {
            assert!(matches!(objects_from_csv(&bad), Err(Error::Invalid(_))), "{bad:?}");
        }
    }

    #[test]
    fn files() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("object table.csv");
        let t = table();
        save_objects_csv(&path, &t[..2]).unwrap();
        save_objects_csv(&path, &t).unwrap(); // replaces the older file
        assert_eq!(load_objects_csv(&path).unwrap(), t);
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
        assert!(matches!(load_objects_csv(&dir.path().join("none.csv")), Err(Error::Io { .. })));
        assert!(matches!(save_objects_csv(&dir.path().join("no/such.csv"), &t), Err(Error::Io { .. })));
        assert!(save_objects_csv(Path::new("/"), &t).is_err());
    }
}
