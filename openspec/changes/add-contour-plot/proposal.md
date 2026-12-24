# Proposal: Contour plots of GPS points

## Why

A `GPS` column can be measured and shown as text, but not seen as a map. Points with an altitude or another value (temperature, rainfall, depth) are read most naturally as contour lines over longitude and latitude, and points with no value as a map of where they crowd.

## What Changes

- **file-format** — ADDED: a plot `type: contour`. `x` names a `GPS` column of `data`, and longitude runs across and latitude up.
- **file-format** — ADDED: what is contoured is `y`, one column of numbers or quantities. With no `y`, a `GPS_PointXYZ` or `GPS_PointXYZM` column gives its altitude, and a `GPS` column gives the density of its points.
- **file-format** — ADDED: a control `levels`, how many contour lines (2 to 30, 8 if left out). Lines fall on round numbers, so the count is close to what was asked and not always exact.
- **plot** — `omasheet-plot` draws filled bands shaded from the palette, the lines between them with their values, each point as a small dot, axes in degrees with `E W N S`, and a scale bar in km.
- **app** — the type list, the `+ Plot` prompt and the settings offer it; a click on a point lights up its row, as for other plots.

```omx
=plot Terrain

type: contour
data: Survey
x: Where
levels: 10

=end plot
```

## How it is drawn

- **A value at points** — the points are joined into triangles (Delaunay), the value is taken as linear across each, and the lines are traced triangle by triangle. It goes through the measured values, invents nothing outside the area the points cover, and has no tuning to get wrong. It looks angular where points are few.
- **Density** — a Gaussian kernel on a grid, its width set from the spread of the points, traced by marching squares.
- **Shape** — longitude is narrowed by the cosine of the middle latitude, so that shapes look right at the scale of a country. This is not a map projection.

## Limits

- `map` draws a background: `outline` (coastlines bundled with the app, about 700 KB) or `detail` (OpenStreetMap tiles, fetched when the plot is drawn and cached), then `color` or `mono` and `muted` or `sharp`.
- Data that crosses the 180° meridian, or reaches the poles, is drawn wrongly and is refused with a message.
- Fewer than three points in a line-free arrangement cannot be contoured and say so. Points at one place take the mean of their values.
- The limit of 10,000 rows that a plot has applies.

## Impact

- `omasheet-plot/src/lib.rs` (or a new `contour.rs` beside it), `omasheet-omx/src/file.rs` (`PLOT_KINDS`, `PLOT_KEYS`), `check.rs`, `omasheet-engine/src/plot.rs` (the longitudes and latitudes of a point column)
- A dependency, `delaunator`: small, pure Rust, for the triangles
- `omasheet-ui/qml/Main.qml` (the kind lists and settings), `docs/format.md`, `docs/app.md`, the skill
- Example: a `Survey` sheet of a few dozen `GPS_PointXYZ` heights in `examples/gps.omx`, with the plot

## Open questions

1. Is a value at points what you meant, or is density the main case? The first stage could be either alone.
2. Triangles (faithful, angular) or a smoothed surface (prettier, invents detail)? Triangles are proposed, with smoothing left for later.
3. Should a coastline be a later change? It would mean shipping a small Natural Earth outline with the app.
