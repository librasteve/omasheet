# omx-expressions

## ADDED Requirements

### Requirement: GPS literal and functions

`<lat,lon>` SHALL be a `GPS` literal. `GPS(lat, lon)` SHALL make a point from two numbers, or from two angles, which are converted to degrees. `x.GPS()` SHALL read a point from text, and an error if it does not read.

`p.lat()` and `p.lon()` SHALL give the parts as angles in degrees, exact as a `Decimal` is. `a.distance(b)` SHALL be the great-circle distance as a `Length`, by the haversine on a sphere of radius 6371.0088 km. `a.bearing(b)` SHALL be the initial bearing from `a` to `b` as a number of degrees from north, 0 to under 360. A `GPS` SHALL be refused by `+ - * /`, by `<`, `>`, `min`, `max` and a sort, with an error naming the type.

#### Scenario: The parts

- **GIVEN** `<51.5074,-0.1278>.lat()`
- **WHEN** it is evaluated
- **THEN** the result is the `Angle` `51.5074°`

#### Scenario: Distance

- **GIVEN** the points of London and Paris
- **WHEN** `a.distance(b)` is evaluated
- **THEN** the result is a `Length` of about 343 km

#### Scenario: No arithmetic

- **GIVEN** the expression `<1.0,2.0> + <1.0,2.0>`
- **WHEN** it is checked
- **THEN** it is an error saying `GPS` has no arithmetic
