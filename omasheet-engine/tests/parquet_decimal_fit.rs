// Copyright (c) 2026 Stephen Roe

//! A Parquet decimal column with a value that is no `Decimal` is read as the
//! text it prints as; one that fits is read as it is.

use omasheet_engine::Document;
use omasheet_engine::datefmt::Names;
use omasheet_engine::omx::date::Style;
use polars::prelude::*;

fn write(dir: &std::path::Path, scale: usize, digits: &[i128]) {
    let wide: Int128Chunked = digits.iter().map(|d| Some(*d)).collect_ca("W".into());
    let narrow: Int128Chunked = (0..digits.len())
        .map(|i| Some(i as i128 * 25))
        .collect_ca("N".into());
    let mut frame = DataFrame::new_infer_height(vec![
        wide.into_decimal_unchecked(38, scale)
            .into_series()
            .into_column(),
        narrow
            .into_decimal_unchecked(38, 2)
            .into_series()
            .into_column(),
    ])
    .unwrap();
    let mut file = std::fs::File::create(dir.join("d.parquet")).unwrap();
    ParquetWriter::new(&mut file).finish(&mut frame).unwrap();
}

fn kinds(dir: &std::path::Path) -> Vec<String> {
    let text = "=view T := dataframe['d.parquet']\n";
    let mut doc = Document::on_screen(text, Style::ISO, Names::default());
    doc.set_base(dir.to_str().unwrap());
    let snap = doc.snapshot();
    assert!(snap.problems.is_empty(), "{:?}", snap.problems);
    snap.sheets[0]
        .columns
        .iter()
        .map(|c| c.ty.clone())
        .collect()
}

#[test]
fn a_decimal_with_more_places_than_it_holds_is_text_and_one_that_fits_is_not() {
    let dir = std::env::temp_dir().join(format!("omasheet-pq-fit-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    // SAFETY: this test is the only one in this binary.
    unsafe { std::env::set_var("OMASHEET_CACHE", dir.join("cache")) };

    // Scale 30, and a value with a digit past the eighteenth place.
    write(&dir, 30, &[1_500_000_000_000_000_000_000_000_000_000, 1]);
    assert_eq!(kinds(&dir), ["String", "Decimal"]);
    let mut doc = Document::on_screen(
        "=view T := dataframe['d.parquet']\n",
        Style::ISO,
        Names::default(),
    );
    doc.set_base(dir.to_str().unwrap());
    assert_eq!(
        doc.rows(0, 0, 2)[1][0].display,
        "0.000000000000000000000000000001"
    );

    // The same scale, every value within 18 places: still a `Decimal`.
    let _ = std::fs::remove_dir_all(dir.join("cache"));
    write(
        &dir,
        30,
        &[1_500_000_000_000_000_000_000_000_000_000, 2_000_000_000_000],
    );
    assert_eq!(kinds(&dir), ["Decimal", "Decimal"]);
    let _ = std::fs::remove_dir_all(&dir);
}
