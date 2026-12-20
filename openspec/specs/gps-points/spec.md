# gps-points

A standing specification, not a change: the `GPS` family of types, built on floating point and on the three point geometries of GeoArrow and GeoPolars (`PointXY`, `PointXYZ` and `PointXYZM`), so that a column of points is a GeoParquet column and nothing is lost between omasheet and the geospatial tools. It replaces the exact-`Decimal` point of `add-gps`; nothing is kept for files or code that held that, as no release has carried it.

## Requirements

### Requirement: The three point types

There SHALL be three types, `GPS_PointXY`, `GPS_PointXYZ` and `GPS_PointXYZM`, named for the GeoPolars geometries they are. `GPS` SHALL be a synonym for `GPS_PointXY`, and what is written back and shown of a column declared `GPS` SHALL be `GPS`. A point SHALL be a longitude and a latitude in decimal degrees on WGS84, in that order, the order of GeoParquet and GeoPolars (x, then y) everywhere: in a cell, in a literal, in a function and in a join. Each is a `Float` (f64), the longitude within 180 and the latitude within 90; `GPS_PointXYZ` SHALL add an altitude in metres, and `GPS_PointXYZM` an altitude and a measure, each a finite `Float`. A column SHALL hold one of the three: every cell has the dimensions of the column.

#### Scenario: A synonym

- **GIVEN** a column declared `Pos : GPS` and one declared `Pos : GPS_PointXY`
- **WHEN** each is read
- **THEN** both are columns of `GPS_PointXY`

#### Scenario: Out of range

- **GIVEN** a column declared `GPS` holding `0.0,91.0`
- **WHEN** the file is read
- **THEN** the cell is an error that the latitude is past 90

#### Scenario: Not finite

- **GIVEN** a column declared `GPS_PointXYZ` holding `-0.1,51.5,NaN`
- **WHEN** the file is read
- **THEN** the cell is an error that the altitude is not a finite number

### Requirement: The cell text

A cell SHALL be written longitude, latitude, then for `GPS_PointXYZ` the altitude, and for `GPS_PointXYZM` the altitude and the measure, separated by commas: `-0.1278,51.5074`, `-0.1278,51.5074,35.2`, `-0.1278,51.5074,35.2,12`. A column with no declared type SHALL be inferred as the type whose count of parts its cells have, where the longitude and the latitude each have a decimal point; cells of different counts SHALL leave the column as it is, untyped. The text written back SHALL be the shortest that reads back to the same floats.

#### Scenario: A point is inferred

- **GIVEN** an undeclared column holding `-0.1278,51.5074,35.2`
- **WHEN** the file is read
- **THEN** its type is `GPS_PointXYZ`

#### Scenario: Not a point

- **GIVEN** an undeclared column holding `1,000` and `3,4`
- **WHEN** the file is read
- **THEN** the cells are what they were, not a point type

#### Scenario: A cell of the wrong dimensions

- **GIVEN** a column declared `GPS_PointXYZ` holding `-0.1,51.5`
- **WHEN** the file is read
- **THEN** the cell is an error that a point of this column has an altitude

#### Scenario: A round trip

- **GIVEN** the cell `-0.1278,51.5074`
- **WHEN** the file is read, and written back
- **THEN** the cell is `-0.1278,51.5074`

### Requirement: The format

A point column's format, in brackets, SHALL be `dms`, which shows the longitude and latitude as degrees, minutes and seconds with the hemisphere, `GPS[dms]`: `0°7′40″W 51°30′27″N`, and `dms.N` SHALL give N places of a second, to 9. Where the type has an altitude it SHALL follow in metres, `35.2m`, and a measure after that, `M12`. With no format a point SHALL be shown as it is written.

#### Scenario: Degrees, minutes and seconds

- **GIVEN** the point `-0.1278,51.5074,35.2` in a column `GPS_PointXYZ[dms.1]`
- **WHEN** it is shown
- **THEN** it is `0°7′40.1″W 51°30′26.6″N 35.2m`

### Requirement: Making and reading a point

`<lon,lat>`, `<lon,lat,alt>` and `<lon,lat,alt,m>` SHALL be literals of the type with that many parts. `GPS(lon, lat)`, `GPS(lon, lat, alt)` and `GPS(lon, lat, alt, m)` SHALL make a point by the count of their arguments, from numbers, or for the first two from angles, which are converted to degrees; the altitude may be a `Length`, which is converted to metres. `GPS_PointXY`, `GPS_PointXYZ` and `GPS_PointXYZM` SHALL be functions of those counts alone. `p.lon()` and `p.lat()` SHALL give the parts as angles in degrees, `p.alt()` a `Length` in metres, and `p.measure()` a `Float`; of a point that has no such part each SHALL be an error before the file runs. `x.GPS()` SHALL read a point from text, and an error if it does not read. A point SHALL have no arithmetic and no order, and SHALL be equal to another when each part is.

#### Scenario: The parts

- **GIVEN** the point `<-0.1278,51.5074,35.2,12>`
- **WHEN** `p.lat()`, `p.alt()` and `p.measure()` are asked for
- **THEN** they are `51.5074°`, `35.2m` and `12.0`

#### Scenario: A part the point has not

- **GIVEN** a column of `GPS` and the formula `Pos.alt()`
- **WHEN** the file is checked
- **THEN** it is an error that a `GPS_PointXY` has no altitude

### Requirement: Distance and bearing

`a.distance(b)` SHALL be the great-circle distance as a `Length`, by the haversine on a sphere of radius 6371008.8 metres, and `a.bearing(b)` the initial bearing as an `Angle` in degrees from north, over the latitude and longitude alone, whatever the other dimensions. Both SHALL take a point of any of the three types on either side.

#### Scenario: Different dimensions

- **GIVEN** a `GPS_PointXYZ` and a `GPS_PointXY` at the same place
- **WHEN** `a.distance(b)` is asked for
- **THEN** it is `0m`

### Requirement: Timestamp, speed and heading stay apart

A point SHALL hold geometry alone. A timestamp, a speed or a heading of an observation SHALL be columns of their own, a `Datetime`, a `Quantity` and an `Angle`, and no function SHALL read them from the point. The measure SHALL be a number of the geometry and SHALL NOT be taken for a time.

#### Scenario: Beside the point

- **GIVEN** a sheet with the columns `Pos : GPS`, `At : Datetime` and `Speed : Speed[m.s^-1]`
- **WHEN** it is read
- **THEN** each is a column of its own type, and none of them is in the point

### Requirement: Splitting and joining a point

A point SHALL list its parts for `split()` and `join()` as the `join-split` specification has them: the longitude, the latitude, the altitude and the measure, as many as the type has. `Pos.lon()` and `GPS(lon, lat)` SHALL be the same as `Pos.split()[0]` and `join('GPS', lon, lat)`.
A view SHALL declare a point column made of the columns of its file by `from` with the names in the order of the cell text: `Pos : GPS_PointXYZ from Lon, Lat, Alt`.

#### Scenario: A view

- **GIVEN** a Parquet file with the Float64 columns `lon`, `lat` and `alt`
- **WHEN** a view declares `Pos : GPS_PointXYZ from lon, lat, alt`
- **THEN** its cells are points of those columns

### Requirement: GeoParquet

A column of points SHALL be written to Parquet as a GeoParquet geometry column of points in that same order, in the native `point` encoding (GeoArrow's struct of floats, as Polars holds it) for `Point` and `Point Z`, and as `WKB` for `Point ZM`, which GeoParquet 1.1 takes no other way, with the `geo` metadata of the file naming it as the primary geometry, its geometry type `Point`, `Point Z` or `Point ZM` by the column's type, and no CRS, which GeoParquet takes as OGC:CRS84, longitude then latitude on WGS84. It SHALL be read from a GeoParquet column of those types, as WKB or as GeoArrow native points (`PointXY`, `PointXYZ`, `PointXYZM`), marked with GeoArrow's extension type or not, and no other form of a point, a struct of `lat` and `lon` included, SHALL be written or read as one. A file whose geometry is of another CRS SHALL be an error that says so, and a geometry that is not a point SHALL be an error.

#### Scenario: Written as GeoParquet

- **GIVEN** a sheet with a `GPS_PointXYZ` column
- **WHEN** it is exported to Parquet
- **THEN** the column is a native `Point Z`, and the file's `geo` metadata names it, with no CRS, which is OGC:CRS84

#### Scenario: Read from another tool

- **GIVEN** a GeoParquet file of points, written by GeoPandas
- **WHEN** it is opened as a view
- **THEN** the column is a `GPS_PointXY`, with the longitude and latitude where they were

#### Scenario: Not a point

- **GIVEN** a GeoParquet column of polygons
- **WHEN** it is opened as a view
- **THEN** the column is an error that only points are read
