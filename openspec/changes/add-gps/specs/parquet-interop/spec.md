# parquet-interop

## MODIFIED Requirements

### Requirement: A failed cell, and what Parquet cannot hold

A nested column SHALL still be dropped on import with a notice naming it, except a struct of exactly two `Float64` fields `re` and `im`, which is a `Complex`, **and a struct of exactly two `Decimal(38,18)` fields `lat` and `lon`, in that order, which SHALL be read as a `GPS` column**. A `GPS` column SHALL be written as that struct. A CSV, an XLSX workbook or JSON SHALL have a point as the text it is written as.

#### Scenario: A GPS column is a struct

- **GIVEN** a sheet with a `GPS` column
- **WHEN** it is exported to Parquet and imported
- **THEN** the column is a struct of `Decimal(38,18)` fields `lat` and `lon`
- **AND** the import gives a `GPS` column with the same points
